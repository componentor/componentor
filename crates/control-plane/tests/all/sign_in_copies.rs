//! Signing in through two copies of the app at the same moment (record 0001, Decision 76). These
//! tests commit what they write, so the requests really do meet in the database.

use std::net::IpAddr;

use crate::support::authenticator::{Device, TURN_ON, code_at};
use crate::support::copies::{run, with_two_copies};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::people::{self, Asker, Connected, Removed};
use app::rate_limits::{self, SECOND_STEP_IN_A_DAY, SIGN_IN, Who};
use app::safety;
use app::second_step::{self, SIGNING_IN, Tried, Used};
use app::session::Proof;
use app::sign_in::Identity;
use componentor_accounts::testing::tries;
use laravel::Application;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db::{self, col};
use laravel::foundation::ApplicationBuilder;
use laravel::str::Uuid;

const ROUNDS: u8 = 12;

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

/// Each round has an address of its own, so that the limit on sign-ins isn't in the way.
fn browsers<'a>(one: &'a Application, two: &'a Application, round: u8) -> (Browser<'a>, Browser<'a>) {
    let mut both = (Browser::new(one), Browser::new(two));
    both.0.ip = [10, 0, round, 1].into();
    both.1.ip = [10, 0, round, 2].into();
    both
}

/// The code that comes after the one for now.
fn next_code(secret: &str) -> String {
    code_at(laravel::time::Timestamp::now().as_second(), secret, 1)
}

async fn count(app: &Application, table: &str) -> u64 {
    app.scope(async || db::table(table).count().await).await.unwrap()
}

async fn person(app: &Application, email: &str) -> Uuid {
    let id = app.scope(async || db::table("people").filter(col("email").eq(email)).value("id").await);
    id.await.unwrap().unwrap()
}

/// As if every login had been connected a month ago.
async fn older(app: &Application) {
    let then = laravel::time::Timestamp::now().as_second() - 30 * 24 * 60 * 60;
    let then = laravel::time::Timestamp::from_second(then).unwrap();
    let logins = async || db::table("identities").update(db::values! { connected_at: then }).await;
    app.scope(logins).await.unwrap();
}

async fn log(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

fn identity(someone: Someone) -> Identity {
    Identity {
        provider: "github".to_owned(),
        user_id: someone.id.to_string(),
        name: someone.name.to_owned(),
        email: Some(someone.email.to_owned()),
        email_verified: someone.verified,
    }
}

async fn clear(app: &Application) {
    app.scope(async || {
        for table in [
            "people",
            "accepted_terms",
            "identities",
            "accounts",
            "memberships",
            "sessions",
            "audit_log",
            "passkeys",
            "second_steps",
            "recovery_codes",
        ] {
            db::table(table).delete().await.unwrap();
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_that_starts_at_one_copy_can_finish_at_another() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = two.scope(async || honest()).await;
        let mut there = Browser::new(one);
        let trip = there.leave("google", "sign-in").await;
        let mut here = there.through(two);
        here.arrive("google", &two.scope(async || trip.answer(ANN)).await)
            .await
            .assert_redirect_to("/sign-in/new-login");
        let mut there = here.through(one);
        there.create().await.assert_redirect_to("/account");
        assert_eq!(there.through(two).who().await.as_deref(), Some(ANN.email));

        // Used at one copy means used at the other.
        let mut again = trip_again(one).await;
        again.0.arrive("google", &again.1).await;
        let mut other = again.0.through(two);
        other.arrive("google", &again.1).await.assert_redirect_to("/account");
        assert_eq!(count(one, "people").await, 1);
    })
    .await
}

async fn trip_again(app: &Application) -> (Browser<'_>, String) {
    let mut browser = Browser::new(app);
    let trip = browser.leave("google", "sign-in").await;
    let query = app.scope(async || trip.answer(ANN)).await;
    // The first arrival fails at the provider, which nobody answers for at this copy.
    let _http = app.scope(async || laravel::http::client::fake().with("*", 503)).await;
    browser.arrive("google", &query).await;
    (browser, query)
}

#[tokio::test(flavor = "multi_thread")]
async fn two_first_sign_ins_at_the_same_moment_make_one_account() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            // The same login in two browsers.
            let (mut a, mut b) = browsers(one, two, round);
            a.go("google", "sign-in", ANN).await;
            b.go("google", "sign-in", ANN).await;
            let (first, second) = tokio::join!(a.create(), b.create());
            first.assert_redirect_to("/account");
            second.assert_redirect_to("/account");
            assert_eq!(a.who().await, b.who().await);
            for table in ["people", "identities", "accounts", "memberships"] {
                assert_eq!(count(one, table).await, 1, "{table}");
            }
            assert_eq!(log(one, "account_created").await, 1);
            clear(one).await;

            // Two logins with the same address.
            let (mut a, mut b) = browsers(one, two, round + 100);
            a.go("google", "sign-in", ANN).await;
            b.go("github", "sign-in", ANN).await;
            let (first, second) = tokio::join!(a.create(), b.create());
            let mut went: Vec<_> = [&first, &second]
                .map(|answer| answer.header("location").unwrap())
                .to_vec();
            went.sort_unstable();
            assert_eq!(went, ["/account", "/sign-in/new-login"]);
            for table in ["people", "identities", "accounts", "memberships"] {
                assert_eq!(count(one, table).await, 1, "{table}");
            }
            clear(one).await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn two_removals_at_the_same_moment_leave_a_way_in() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            a.connect("github", ANN).await;
            b.sign_in("google", ANN).await;
            let ann = person(one, ANN.email).await;
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            let [first, second] = [&logins[0], &logins[1]].map(|login| format!("/account/logins/{}/remove", login.id));
            tokio::join!(a.post(&first, &[]), b.post(&second, &[]));
            assert_eq!(count(one, "identities").await, 1);
            assert_eq!(log(one, "login_removed").await, 1);
            clear(one).await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_is_connected_to_one_account_only() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let shared = Someone {
            id: 5,
            email: "shared@example.com",
            ..ANN
        };
        for round in 0..ROUNDS {
            let (mut ann, mut bo) = browsers(one, two, round);
            ann.sign_up("google", ANN).await;
            bo.sign_up("google", BO).await;
            let (first, second) = tokio::join!(ann.connect("github", shared), bo.connect("github", shared));
            let mut went = [&first, &second].map(|answer| answer.header("location").unwrap());
            went.sort_unstable();
            assert_eq!(went, ["/account/security", "/sign-in/new-login"]);
            assert_eq!(count(one, "identities").await, 3);
            assert_eq!(log(one, "login_connected").await, 1);
            clear(one).await;
        }
    })
    .await
}

/// Bo's account is empty when Ann looks at it. While she takes its login, Bo connects another one.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_is_no_longer_empty_is_never_deleted() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut ann, mut bo) = browsers(one, two, round);
            ann.sign_up("google", ANN).await;
            bo.sign_up("github", BO).await;
            ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
            let id = person(one, BO.email).await;
            let by = By { person: id, ip: bo.ip };
            let asker = Asker { by, round: 0 };
            let second = Identity {
                user_id: "22".to_owned(),
                ..identity(BO)
            };
            tokio::join!(
                ann.post("/account/logins", &[("delete_empty", "true")]),
                two.scope(async || people::connect(asker, &second).await.unwrap()),
            );

            // One of them came first, and nothing is lost or left over either way.
            let kept = one.scope(async || people::find(id).await).await.unwrap().is_some();
            let theirs = one.scope(async || people::logins(id).await).await.unwrap().len();
            assert_eq!(theirs, if kept { 2 } else { 0 });
            assert_eq!(count(one, "people").await, if kept { 2 } else { 1 });
            assert_eq!(count(one, "accounts").await, count(one, "people").await);
            assert_eq!(count(one, "memberships").await, count(one, "people").await);
            assert_eq!(count(one, "identities").await, if kept { 3 } else { 2 });
            clear(one).await;
        }
    })
    .await
}

/// Each of two people takes the other's login at the same moment. Neither may wait forever, and
/// somebody's account must be left.
#[tokio::test(flavor = "multi_thread")]
async fn two_empty_accounts_cannot_delete_each_other() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        for round in 0..ROUNDS {
            let ip = [10, 0, round, 1].into();
            let (ann, bo) = (identity(ANN), identity(BO));
            let made = one.scope(async || (people::create(&ann, ip).await, people::create(&bo, ip).await));
            let made = made.await;
            assert!(made.0.is_ok() && made.1.is_ok());
            let by = async |email: &str| Asker {
                by: By {
                    person: person(one, email).await,
                    ip,
                },
                round: 0,
            };
            let (for_ann, for_bo) = (by(ANN.email).await, by(BO.email).await);
            let answers = tokio::join!(
                one.scope(async || people::connect_from_empty(for_ann, &bo).await),
                two.scope(async || people::connect_from_empty(for_bo, &ann).await),
            );
            let answers = [answers.0.unwrap(), answers.1.unwrap()];
            assert_eq!(
                answers.iter().filter(|answer| **answer == Connected::Done).count(),
                1,
                "{answers:?}"
            );
            assert_eq!((count(one, "people").await, count(one, "identities").await), (1, 2));

            let left: Uuid = one
                .scope(async || db::table("people").value("id").await)
                .await
                .unwrap()
                .unwrap();
            let logins = one.scope(async || people::logins(left).await).await.unwrap();
            assert_eq!(logins.len(), 2);
            let by = By { person: left, ip };
            let removed = one
                .scope(async || {
                    people::remove_login(Asker { by, round: 0 }, logins[1].id, &["github"], Proof::Login).await
                })
                .await;
            assert_eq!(removed.unwrap(), Removed::Done("github".to_owned()));
            clear(one).await;
        }
    })
    .await
}

/// Someone signs in, or finishes a sign-in, at the moment in which the owner throws every other browser
/// out. Whichever comes first, they aren't in afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_slips_in_while_the_others_are_signed_out() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..3 * ROUNDS {
            let (mut owner, mut thief) = browsers(one, two, round);
            owner.sign_up("google", ANN).await;
            owner.connect("github", ANN).await;

            // The login is disconnected while the thief comes back from it.
            let trip = thief.leave("github", "sign-in").await;
            let answer = two.scope(async || trip.answer(ANN)).await;
            let ann = person(one, ANN.email).await;
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            let remove = format!("/account/logins/{}/remove", logins[1].id);
            let (removed, came) = tokio::join!(owner.post(&remove, &[]), async {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round) * 300)).await;
                thief.arrive("github", &answer).await
            });
            removed.assert_redirect_to("/account/security");
            assert_eq!(came.status(), 303);
            assert_eq!(thief.who().await, None, "disconnecting, round {round}");
            assert!(owner.who().await.is_some());

            // Two-factor sign-in is turned on while the thief comes back from Google.
            let secret = owner.scan().await;
            let code = code_at(laravel::time::Timestamp::now().as_second(), &secret, 0);
            owner.post("/account/two-factor/app", &[("code", &code)]).await;
            let codes = owner.see_codes(TURN_ON).await;
            let trip = thief.leave("google", "sign-in").await;
            let answer = two.scope(async || trip.answer(ANN)).await;
            let saved = [("code", codes[0].as_str())];
            let (turned_on, _) = tokio::join!(owner.post(TURN_ON, &saved), async {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round) * 300)).await;
                thief.arrive("google", &answer).await
            });
            turned_on.assert_redirect_to("/account/security");
            assert_eq!(thief.who().await, None, "turning it on, round {round}");
            assert!(owner.who().await.is_some());
            assert_eq!(count(one, "second_steps").await, 1);

            // Another login is disconnected while the thief, who has a code too, passes the second step.
            owner.connect("github", ANN).await;
            thief.go("google", "sign-in", ANN).await;
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            let remove = format!("/account/logins/{}/remove", logins[1].id);
            let (removed, _) = tokio::join!(owner.post(&remove, &[]), async {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round) * 300)).await;
                thief.second_step(&codes[1]).await
            });
            removed.assert_redirect_to("/account/security");
            assert_eq!(thief.who().await, None, "the second step, round {round}");
            assert!(owner.who().await.is_some());
            clear(one).await;
        }
    })
    .await
}

/// Two browsers of one person each sign out the other. One of them wins, and only its change happens.
#[tokio::test(flavor = "multi_thread")]
async fn two_browsers_that_sign_out_each_other_leave_one() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            a.connect("github", ANN).await;
            b.sign_in("google", ANN).await;
            let mut phone = one.scope(async || Device::new()).await;
            let options = b.ask_for_new().await;
            let passkey = phone.make(&options);
            let ann = person(one, ANN.email).await;
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            let remove = format!("/account/logins/{}/remove", logins[1].id);
            if round % 2 == 0 {
                b.keep_passkey(&passkey, "Phone").await;
                let codes = b.see_codes(TURN_ON).await;
                let saved = [("code", codes[0].as_str())];
                tokio::join!(a.post(&remove, &[]), b.post(TURN_ON, &saved));
                assert_ne!(a.who().await.is_some(), b.who().await.is_some());
                let changes = log(one, "login_removed").await + log(one, "two_factor_on").await;
                assert_eq!(changes, 1);
            } else {
                // A thief who is signed in adds a passkey at the same moment. It's there only if it was first.
                // Now and then one after the other, so that this also happens for certain.
                let (removed, _) = if round % 4 == 1 {
                    let kept = b.keep_passkey(&passkey, "Phone").await;
                    (a.post(&remove, &[]).await, kept)
                } else {
                    tokio::join!(a.post(&remove, &[]), b.keep_passkey(&passkey, "Phone"))
                };
                if removed.header("location") == Some("/account/confirm?next=/account/security") {
                    // The passkey was there before the fresh check, for which a login is then too little
                    // (Decision 44). So nothing was disconnected, and nobody was signed out.
                    assert_eq!((count(one, "passkeys").await, log(one, "login_removed").await), (1, 0));
                    assert!(a.who().await.is_some() && b.who().await.is_some());
                    clear(one).await;
                    continue;
                }
                assert_ne!(round % 4, 1);
                removed.assert_redirect_to("/account/security");
                assert_eq!((a.who().await.is_some(), b.who().await), (true, None));
                let order = async || {
                    db::table("audit_log")
                        .order_by(col("id"))
                        .pluck::<String>("action")
                        .await
                };
                let log = one.scope(order).await.unwrap();
                let place = |action: &str| log.iter().position(|one| one == action);
                assert!(place("passkey_added") < place("login_removed"), "{log:?}");
            }
            clear(one).await;
        }
    })
    .await
}

/// The same code in two browsers at the same moment, each at another copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_at_the_same_moment_works_for_one() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            let (secret, codes) = a.turn_on().await;
            for (number, code) in (0_u8..).zip([next_code(&secret), codes[0].clone()]) {
                a.go("google", "sign-in", ANN).await;
                b.go("google", "sign-in", ANN).await;
                let (first, second) = tokio::join!(a.second_step(&code), b.second_step(&code));
                let mut went = [&first, &second].map(|answer| answer.header("location").unwrap());
                went.sort_unstable();
                assert_eq!(went, ["/account", "/sign-in/second-step"], "code {number}");
                assert_ne!(a.who().await.is_some(), b.who().await.is_some());
            }
            assert_eq!(log(one, "recovery_code_used").await, 1);
            assert_eq!(log(one, "second_step_passed").await, 2);
            clear(one).await;
        }
    })
    .await
}

/// A code in a sign-in and in a fresh check, which are counted apart but use up the same code.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_works_for_a_sign_in_or_a_fresh_check() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            let (secret, _) = a.turn_on().await;
            b.go("google", "sign-in", ANN).await;
            let code = next_code(&secret);
            let form = [("code", code.as_str())];
            tokio::join!(a.post("/account/confirm", &form), b.second_step(&code),);
            let used = log(one, "second_step_passed").await + log(one, "confirmed").await;
            assert_eq!(used, 1);
            clear(one).await;
        }
    })
    .await
}

/// A device that counts gives the same count twice only when it was copied.
#[tokio::test(flavor = "multi_thread")]
async fn a_copied_passkey_at_the_same_moment_works_for_one() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            let mut key = one.scope(async || Device::new()).await;
            key.counter = 1;
            a.add_passkey(&mut key, "Key").await;
            a.post("/sign-out", &[]).await;
            let (first, second) = (a.ask("sign-in").await, b.ask("sign-in").await);
            let key = key.counting(2);
            let (first, second) = (key.answer(&first), key.answer(&second));
            tokio::join!(a.reply(&first), b.reply(&second));
            assert_ne!(a.who().await.is_some(), b.who().await.is_some());
            assert_eq!(log(one, "passkey_refused").await, 1);
            clear(one).await;
        }
    })
    .await
}

/// Two-factor sign-in is on with an app and a passkey, and each is taken away at the same moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_step_is_left_when_both_are_removed_at_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            a.turn_on().await;
            let mut phone = one.scope(async || Device::new()).await;
            a.add_passkey(&mut phone, "Phone").await;
            b.use_passkey(&phone, "sign-in").await;
            let id = one.scope(async || db::table("passkeys").value::<Uuid>("id").await);
            let remove = format!("/account/passkeys/{}/remove", id.await.unwrap().unwrap());
            tokio::join!(a.post("/account/two-factor/app/remove", &[]), b.post(&remove, &[]));
            assert_eq!(log(one, "app_removed").await + log(one, "passkey_removed").await, 1);
            assert_eq!(count(one, "second_steps").await, 1);
            clear(one).await;
        }
    })
    .await
}

/// The sign-in begins at one copy and its second step happens at the other. They also have different app
/// keys, as while a key is being replaced.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_step_works_at_every_copy_also_while_the_key_changes() -> laravel::Result<()> {
    let keys = [(); 2].map(|()| Encrypter::generate_key(Cipher::Aes256Gcm));
    let made = std::sync::atomic::AtomicUsize::new(0);
    let with_a_key_of_its_own = |app: ApplicationBuilder| {
        let own = made.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 2;
        with_providers(app)
            .with_env("APP_KEY", &keys[own])
            .with_env("APP_PREVIOUS_KEYS", &keys[1 - own])
    };
    with_two_copies(with_a_key_of_its_own, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        let mut there = Browser::new(one);
        there.sign_up("google", ANN).await;
        let (secret, codes) = there.turn_on().await;
        for code in [next_code(&secret), codes[0].clone()] {
            let mut there = Browser::new(one);
            there.go("google", "sign-in", ANN).await;
            let mut here = there.through(two);
            here.second_step(&code).await.assert_redirect_to("/account");
            assert_eq!(here.through(one).who().await.as_deref(), Some(ANN.email));
        }
    })
    .await
}

/// Codes from the app at the same moment, at both copies, with only a few tries left today.
#[tokio::test(flavor = "multi_thread")]
async fn no_guess_too_many_in_a_day_at_the_same_moment() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        for round in 0..ROUNDS {
            let (mut ann, _) = browsers(one, two, round);
            ann.sign_up("google", ANN).await;
            let (secret, codes) = ann.turn_on().await;
            let id = person(one, ANN.email).await;
            let left: u64 = 1 + u64::from(round % 3);
            let used = SECOND_STEP_IN_A_DAY.tries - left;
            one.scope(async || tries::have_been(SECOND_STEP_IN_A_DAY, Who::Person(id), used).await)
                .await
                .unwrap();

            // One of them is right, and it's counted until that is known.
            let right = next_code(&secret);
            let near: Vec<_> = (-2..=3)
                .map(|later| code_at(laravel::time::Timestamp::now().as_second(), &secret, later))
                .collect();
            let wrong = (0..9)
                .map(|number| format!("{number:06}"))
                .find(|code| !near.contains(code));
            let wrong = wrong.unwrap();
            let typed = [&wrong, &wrong, &right, &wrong, &wrong];
            let tries: Vec<_> = (0_u8..)
                .zip(typed)
                .map(|(number, code)| {
                    let app = if number % 2 == 0 { one.clone() } else { two.clone() };
                    let code = code.clone();
                    let by = By {
                        person: id,
                        ip: [10, 1, round, number].into(),
                    };
                    tokio::spawn(async move {
                        // Again and again, to hit the moment in which another try is being checked.
                        let mut wrong = 0;
                        for _ in 0..10 {
                            let tried = app
                                .scope(async || second_step::try_code(by, &code, SIGNING_IN).await)
                                .await
                                .unwrap();
                            wrong += u64::from(tried == Tried::Wrong);
                        }
                        wrong
                    })
                })
                .collect();
            let mut guesses = 0;
            for one in tries {
                guesses += one.await.unwrap();
            }
            assert!(guesses <= left, "{guesses} guesses with {left} left");

            // Use up what may be left, and see it at the other copy. A recovery code still works there.
            // Each try is from an address of its own, and the short limit starts again.
            let clear_short = async || {
                let short = one.scope(async || {
                    let day = laravel::now().timestamp() - std::time::Duration::from_secs(3600);
                    db::table("rate_limits").update(db::values! { tried_at: day }).await
                });
                short.await.unwrap();
            };
            for number in guesses..left + 2 {
                clear_short().await;
                let by = By {
                    person: id,
                    ip: [10, 2, round, u8::try_from(number).unwrap()].into(),
                };
                let app = if number % 2 == 0 { one } else { two };
                let tried = app
                    .scope(async || second_step::try_code(by, &wrong, SIGNING_IN).await)
                    .await
                    .unwrap();
                assert_eq!(
                    tried,
                    if number < left { Tried::Wrong } else { Tried::Paused },
                    "{number}"
                );
            }
            let by = By {
                person: id,
                ip: [10, 3, round, 1].into(),
            };
            let tried = two
                .scope(async || second_step::try_code(by, &codes[0], SIGNING_IN).await)
                .await;
            assert_eq!(tried.unwrap(), Tried::Right(Used::RecoveryCode));
            clear(one).await;
        }
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn copies_share_one_limit() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        // One after the other.
        let ip: IpAddr = [203, 0, 113, 7].into();
        for number in 0..30 {
            let app = if number % 2 == 0 { one } else { two };
            let let_through = app
                .scope(async || rate_limits::attempt(SIGN_IN, ip).await)
                .await
                .unwrap()
                .is_ok();
            assert_eq!(let_through, number < 20, "try {number}");
        }

        // All at once.
        let ip: IpAddr = [203, 0, 113, 8].into();
        let tries: Vec<_> = (0..40)
            .map(|number| {
                let app = if number % 2 == 0 { one.clone() } else { two.clone() };
                tokio::spawn(async move {
                    app.scope(async || rate_limits::attempt(SIGN_IN, ip).await)
                        .await
                        .unwrap()
                        .is_ok()
                })
            })
            .collect();
        let mut let_through = 0;
        for attempt in tries {
            let_through += u8::from(attempt.await.unwrap());
        }
        // So many at once may all be in each other's way. But it's never one too many, and what was
        // refused doesn't count.
        assert!(let_through <= 20, "{let_through} of 40");
        for number in let_through..25 {
            let again = one
                .scope(async || rate_limits::attempt(SIGN_IN, ip).await)
                .await
                .unwrap()
                .is_ok();
            assert_eq!(again, number < 20, "try {number}");
        }
    })
    .await
}

/// What a thief does while the owner undoes their protection: come in with the passkey, pass the second step,
/// confirm, or add more. The thief is out afterwards, and has left nothing behind.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_slips_in_while_protection_is_undone() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..4 * ROUNDS {
            let (mut owner, mut thief) = browsers(one, two, round);
            owner.sign_up("google", ANN).await;
            older(one).await;
            thief.sign_in("google", ANN).await;
            let mut phone = one.scope(async || Device::new()).await;
            thief.add_passkey(&mut phone, "Phone").await;
            let later = std::time::Duration::from_micros(u64::from(round / 4) * 400);
            let what = round % 4;
            let codes = if what == 1 {
                thief.save_codes(TURN_ON).await
            } else {
                Vec::new()
            };
            owner.go("google", "sign-in", ANN).await;
            let mut other = thief.clone();
            let answer = match what {
                0 => {
                    other.cookie = None;
                    let options = other.ask("sign-in").await;
                    phone.answer(&options)
                }
                1 => {
                    other.cookie = None;
                    other.go("google", "sign-in", ANN).await;
                    serde_json::Value::Null
                }
                2 => {
                    let options = other.ask("confirm").await;
                    phone.answer(&options)
                }
                _ => {
                    let options = other.ask_for_new().await;
                    one.scope(async || Device::new()).await.make(&options)
                }
            };
            let (undone, _) = tokio::join!(owner.post("/sign-in/undo", &[]), async {
                tokio::time::sleep(later).await;
                match what {
                    0 | 2 => other.reply(&answer).await,
                    1 => other.second_step(&codes[0]).await,
                    _ => other.keep_passkey(&answer, "Another").await,
                }
            });
            undone.assert_redirect_to("/account/security");
            assert_eq!(log(one, "protection_undone").await, 1, "round {round}");
            assert_eq!(other.who().await, None, "round {round}");
            assert_eq!(thief.who().await, None, "round {round}");
            assert!(owner.who().await.is_some(), "round {round}");
            for table in ["passkeys", "second_steps", "recovery_codes"] {
                assert_eq!(count(one, table).await, 0, "{table}, round {round}");
            }
            clear(one).await;
        }
    })
    .await
}

/// Two browsers that both undo it: one does, and the other is signed out.
#[tokio::test(flavor = "multi_thread")]
async fn protection_is_undone_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            older(one).await;
            a.turn_on().await;
            a.go("google", "sign-in", ANN).await;
            b.go("google", "sign-in", ANN).await;
            tokio::join!(a.post("/sign-in/undo", &[]), b.post("/sign-in/undo", &[]));
            assert_eq!(log(one, "protection_undone").await, 1);
            assert_ne!(a.who().await.is_some(), b.who().await.is_some());
            clear(one).await;
        }
    })
    .await
}

/// Two first passkeys at the same moment begin it, whichever comes first.
#[tokio::test(flavor = "multi_thread")]
async fn two_first_passkeys_begin_a_safety_period() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            b.sign_in("google", ANN).await;
            let (first, second) = (a.ask_for_new().await, b.ask_for_new().await);
            let mut device = one.scope(async || Device::new()).await;
            let (first, second) = (device.make(&first), device.make(&second));
            tokio::join!(a.keep_passkey(&first, "One"), b.keep_passkey(&second, "Two"));
            let ann = person(one, ANN.email).await;
            let period = one.scope(async || safety::period(ann).await).await.unwrap();
            assert!(period.is_some() && count(one, "passkeys").await >= 1);
            clear(one).await;
        }
    })
    .await
}

/// A thief who connects their login, adds a passkey and disconnects the owner's, all at the same moment and
/// through both copies. The owner's login is still there, and still undoes it.
#[tokio::test(flavor = "multi_thread")]
async fn no_moment_is_right_to_swap_the_logins() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            older(one).await;
            b.sign_in("google", ANN).await;
            let mut c = a.clone();
            let ann = person(one, ANN.email).await;
            let google = one.scope(async || people::logins(ann).await).await.unwrap()[0].id;
            let remove = format!("/account/logins/{google}/remove");
            let trip = b.leave("github", "connect").await;
            let answer = two.scope(async || trip.answer(BO)).await;
            let options = c.ask_for_new().await;
            let passkey = one.scope(async || Device::new()).await.make(&options);
            tokio::join!(
                async {
                    a.post(&remove, &[]).await;
                    a.post(&remove, &[]).await;
                },
                b.arrive("github", &answer),
                c.keep_passkey(&passkey, "Phone"),
            );
            for browser in [&mut a, &mut b, &mut c] {
                browser.post(&remove, &[]).await;
            }
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            assert_eq!((logins[0].id, log(one, "login_removed").await), (google, 0));
            if count(one, "passkeys").await > 0 {
                let mut owner = Browser::new(two);
                owner.ip = [10, 0, round, 3].into();
                owner.sign_in("google", ANN).await;
                owner
                    .post("/sign-in/undo", &[])
                    .await
                    .assert_redirect_to("/account/security");
                assert_eq!(count(one, "passkeys").await, 0);
            }
            clear(one).await;
        }
    })
    .await
}

/// Two old logins, and each browser disconnects another one while a new one is there. One of the old ones
/// stays, or the new one alone would be left.
#[tokio::test(flavor = "multi_thread")]
async fn two_removals_leave_an_old_login() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let (mut a, mut b) = browsers(one, two, round);
            a.sign_up("google", ANN).await;
            a.connect("github", ANN).await;
            older(one).await;
            a.connect("github", BO).await;
            b.sign_in("google", ANN).await;
            let ann = person(one, ANN.email).await;
            let logins = one.scope(async || people::logins(ann).await).await.unwrap();
            let [first, second] = [&logins[0], &logins[1]].map(|login| format!("/account/logins/{}/remove", login.id));
            tokio::join!(a.post(&first, &[]), b.post(&second, &[]));
            // Whoever is still signed in tries the other one too.
            for browser in [&mut a, &mut b] {
                browser.post(&first, &[]).await;
                browser.post(&second, &[]).await;
            }
            let left = one.scope(async || people::logins(ann).await).await.unwrap();
            assert_eq!((left.len(), log(one, "login_removed").await), (2, 1));
            assert!([logins[0].id, logins[1].id].contains(&left[0].id));
            clear(one).await;
        }
    })
    .await
}

/// The same for a passkey, at the one moment that a test can't meet by trying often: a new round begins right
/// after the passkey was found to be good. The database itself starts it here.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_from_before_a_new_round_opens_nothing() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, _| {
        let _http = one.scope(async || honest()).await;
        let mut ann = Browser::new(one);
        ann.sign_up("google", ANN).await;
        let mut phone = one.scope(async || Device::new()).await;
        ann.add_passkey(&mut phone, "Phone").await;
        let mut thief = Browser::new(one);
        thief.use_passkey(&phone, "sign-in").await;
        assert!(thief.who().await.is_some());

        let server = std::env::var("DATABASE_URL").unwrap_or_default();
        let raise = "UPDATE people SET session_round = session_round + 1";
        let trigger = "CREATE TRIGGER new_round AFTER UPDATE ON passkeys FOR EACH ROW";
        let sql = if server.starts_with("postgres") {
            vec![
                format!("CREATE FUNCTION raise() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN {raise}; RETURN NEW; END'"),
                format!("{trigger} EXECUTE FUNCTION raise()"),
            ]
        } else if server.starts_with("mysql") {
            vec![format!("{trigger} {raise}")]
        } else {
            vec![format!("{trigger} BEGIN {raise}; END")]
        };
        for sql in sql {
            one.scope(async || run(sql).await).await.unwrap();
        }
        let mut late = Browser::new(one);
        late.use_passkey(&phone, "sign-in").await;
        assert_eq!((late.who().await, thief.who().await), (None, None));
    })
    .await
}
