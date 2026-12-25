//! Changing and deleting an account while something else happens to it, through two copies of the app (record 0001,
//! Decision 76).

use crate::support::authenticator::Device;
use crate::support::copies::with_two_copies;
use crate::support::providers::{ANN, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use app::leaving;
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::foundation::ApplicationBuilder;

const ROUNDS: u8 = 12;

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

async fn count(app: &Application, table: &str) -> u64 {
    app.scope(async || db::table(table).count().await).await.unwrap()
}

async fn logged(app: &Application, action: &str) -> u64 {
    let entries = async || db::table("audit_log").filter(col("action").eq(action)).count().await;
    app.scope(entries).await.unwrap()
}

/// As if everyone had asked 7 days ago.
async fn due(app: &Application) {
    let update = async || {
        let past = laravel::now().timestamp() - std::time::Duration::from_secs(2);
        db::table("people").update(values! { delete_at: past }).await
    };
    app.scope(update).await.unwrap();
}

/// How many accounts wait to be deleted.
async fn waiting(app: &Application) -> u64 {
    let waiting = async || db::table("people").filter(col("delete_at").is_not_null()).count().await;
    app.scope(waiting).await.unwrap()
}

/// Whatever is added while the account goes is either deleted with it or never added.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_added_to_an_account_that_is_being_deleted() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let mut here = Browser::new(one);
            here.ip = [10, 0, round, 1].into();
            here.sign_up("google", ANN).await;
            let mut there = Browser::new(two);
            there.ip = [10, 0, round, 2].into();
            there.sign_in("google", ANN).await;

            let trip = there.leave("github", "connect").await;
            let answer = two.scope(async || trip.answer(Someone { id: 5, ..ANN })).await;
            let adds = async {
                match round % 4 {
                    0 => {
                        there.arrive("github", &answer).await;
                    }
                    1 => {
                        let options = there.ask_for_new().await;
                        // There is nothing to answer when the account is already gone.
                        if options["publicKey"].is_object() {
                            let reply = two.scope(async || Device::new()).await.make(&options);
                            there.keep_passkey(&reply, "Phone").await;
                        }
                    }
                    2 => {
                        there.post("/account/details/name", &[("name", "Late")]).await;
                    }
                    _ => {
                        let mut new = Browser::new(two);
                        new.ip = [10, 0, round, 3].into();
                        new.go("google", "sign-in", ANN).await;
                    }
                }
            };
            due(one).await;
            let (gone, ()) = tokio::join!(one.scope(async || leaving::delete_due().await), adds);
            gone.unwrap();
            for table in [
                "people",
                "identities",
                "accounts",
                "memberships",
                "accepted_terms",
                "passkeys",
            ] {
                assert_eq!(count(one, table).await, 0, "{table} in round {round}");
            }
            assert_eq!(there.who().await, None);
        }
        assert_eq!(logged(one, "account_deleted").await, u64::from(ROUNDS));
    })
    .await
}

/// Every copy of the app has the same job, and they can start it at the same moment.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_deleted_once() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        for round in 0..ROUNDS {
            let mut ann = Browser::new(one);
            ann.ip = [10, 0, round, 1].into();
            ann.sign_up("google", ANN).await;
            due(one).await;
            let (first, second) = tokio::join!(
                one.scope(async || leaving::delete_due().await),
                two.scope(async || leaving::delete_due().await)
            );
            first.unwrap();
            second.unwrap();
            assert_eq!(count(one, "people").await, 0);
            assert_eq!(logged(one, "account_deleted").await, u64::from(round) + 1);
        }
    })
    .await
}

/// The owner presses the button at the moment in which the time is up. The account is there with everything,
/// or it's gone with everything.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_kept_or_deleted_but_never_half() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let (mut kept, mut deleted) = (0, 0);
        for round in 0..3 * ROUNDS {
            let mut ann = Browser::new(one);
            ann.ip = [10, 0, round, 1].into();
            ann.sign_up("google", ANN).await;
            due(one).await;
            let (answer, done) = tokio::join!(ann.post("/account/keep", &[]), async {
                tokio::time::sleep(std::time::Duration::from_micros(u64::from(round) * 200)).await;
                two.scope(async || leaving::delete_due().await).await
            });
            done.unwrap();
            assert_eq!(answer.status().as_u16(), 303);
            if ann.who().await.is_some() {
                kept += 1;
                for table in ["people", "identities", "accounts", "memberships", "accepted_terms"] {
                    assert_eq!(count(one, table).await, 1, "{table} in round {round}");
                }
                // And nothing deletes it later.
                assert_eq!(waiting(one).await, 0);
                due(one).await;
                one.scope(async || leaving::delete_due().await).await.unwrap();
            } else {
                deleted += 1;
            }
            for table in ["people", "identities", "accounts", "memberships", "accepted_terms"] {
                assert_eq!(count(one, table).await, 0, "{table} in round {round}");
            }
            assert_eq!(logged(one, "account_kept").await, kept);
        }
        assert_eq!(kept + deleted, 3 * u64::from(ROUNDS));
    })
    .await
}

/// Two browsers ask at the same moment, or one asks while another one keeps it. One of them wins.
#[tokio::test(flavor = "multi_thread")]
async fn asking_and_keeping_at_the_same_moment_have_one_winner() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let mut here = Browser::new(one);
            here.ip = [10, 0, round, 1].into();
            here.sign_up("google", ANN).await;
            let mut there = Browser::new(two);
            there.ip = [10, 0, round, 2].into();
            there.sign_in("google", ANN).await;
            let asked = logged(one, "deletion_asked").await;
            tokio::join!(here.post("/account/delete", &[]), there.post("/account/delete", &[]));
            assert_eq!(logged(one, "deletion_asked").await, asked + 1);
            assert_eq!(waiting(one).await, 1);
            let who = (here.who().await.is_some(), there.who().await.is_some());
            assert!(who.0 != who.1, "one is signed out: {who:?}");

            // Now two browsers that are both signed in.
            let mut again = Browser::new(two);
            again.ip = [10, 0, round, 3].into();
            again.sign_in("google", ANN).await;
            let first = if who.0 { &mut here } else { &mut there };
            let kept = logged(one, "account_kept").await;
            tokio::join!(first.post("/account/keep", &[]), again.post("/account/keep", &[]));
            assert_eq!((logged(one, "account_kept").await, waiting(one).await), (kept + 1, 0));
            assert!(first.who().await.is_some() != again.who().await.is_some());
            due(one).await;
            one.scope(async || leaving::delete_due().await).await.unwrap();
        }
    })
    .await
}

/// With one change left for today, two browsers save another name at the same moment.
#[tokio::test(flavor = "multi_thread")]
async fn the_limit_holds_at_the_same_moment() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..ROUNDS {
            let mut here = Browser::new(one);
            here.ip = [10, 0, round, 1].into();
            here.sign_up("google", ANN).await;
            let mut there = Browser::new(two);
            there.ip = [10, 0, round, 2].into();
            there.sign_in("google", ANN).await;
            for number in 0..9 {
                let name = format!("Ann {number}");
                let saved = here.post("/account/details/name", &[("name", name.as_str())]).await;
                saved.assert_redirect_to("/account/details");
            }
            let before = logged(one, "name_changed").await;
            let (first, second) = tokio::join!(
                here.post("/account/details/name", &[("name", "Here")]),
                there.post("/account/details/name", &[("name", "There")])
            );
            let mut answers = [first.status().as_u16(), second.status().as_u16()];
            answers.sort_unstable();
            assert_eq!(answers, [303, 429], "round {round}");
            assert_eq!(logged(one, "name_changed").await, before + 1);
            due(one).await;
            one.scope(async || leaving::delete_due().await).await.unwrap();
        }
    })
    .await
}
