//! Passwords, for people whose devices have no passkeys (record 0001, Decision 66).

use app::people::links::{self, About, Purpose};
use app::people::passwords::{self, Tried, Typed};
use argon2::password_hash::PasswordHasher as _;
use argon2::password_hash::phc::PasswordHash;
use argon2::{Algorithm, Argon2, Params, Version};
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

use crate::dashboard::save_codes;
use crate::support::*;

const PAGE: &str = "/dashboard/profile/password";
const PROFILE: &str = "/dashboard/profile";
const SITE: &str = "/dashboard/setup/site";
const WRONG: &str = "some other few words";

async fn hash() -> String {
    db::table("passwords").value("hash").await.unwrap().unwrap()
}

/// A link that `login` on the server prints.
async fn server_link(app: &Application, email: &str) -> String {
    let about = About {
        person: Some(id_of(app, email).await),
        ..About::default()
    };
    links::make(Purpose::SignIn, about).await.unwrap().1
}

#[laravel::test]
async fn a_site_is_set_up_with_a_password_and_no_passkey(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    assert_eq!((count("passwords").await, count("passkeys").await), (1, 0));
    assert_eq!((logged("password_added").await, logged("site_set_up").await), (1, 1));
    assert!(hash().await.starts_with("$argon2id$v=19$m=32768,t=2,p=1$"));

    // They are told about recovery codes, and can have them.
    ann.get("/dashboard")
        .await
        .assert_see("You have no recovery codes")
        .assert_dont_see("You can’t sign in by yourself yet");
    assert_eq!(save_codes(&mut ann).await.len(), 10);

    let mut later = ann.another();
    later
        .get("/dashboard/sign-in")
        .await
        .assert_see("autocomplete=\"username\"")
        .assert_see("autocomplete=\"current-password\"")
        .assert_see("Sign in with a passkey");
    later.sign_in_with(" ANN@example.com ", PASSWORD).await;
    assert_eq!(later.who().await.as_deref(), Some("Ann Berg"));
    let log = later.get("/dashboard/log").await.text();
    assert!(log.contains("with a password"), "{log}");
}

#[laravel::test]
async fn an_invitation_is_accepted_with_a_password(app: Application) {
    let mut ann = ann(&app).await;
    let link = ann.invite(BO.1, "editor").await;
    let mut bo = Browser::new(&app).await;
    bo.open(&link).await;
    let page = "/dashboard/invitation";
    for (form, says) in [
        (vec![("name", "Bo")], "Choose a password first."),
        (vec![("name", "Bo"), ("password", "short one")], "too short"),
        (
            vec![("name", "Bo"), ("password", "bo@example.com")],
            "too easy to guess from",
        ),
        (vec![("name", ""), ("password", PASSWORD)], "at most 100 letters"),
    ] {
        bo.post(page, &form)
            .await
            .assert_status(422)
            .assert_see(says)
            .assert_see("data-way=\"password\"")
            .assert_dont_see(PASSWORD)
            .assert_dont_see("short one");
    }
    assert_eq!(count("people").await, 1);
    bo.post(page, &[("name", "Bo"), ("password", PASSWORD)])
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    assert_eq!(bo.who().await.as_deref(), Some("Bo"));
    bo.another().sign_in_with(BO.1, PASSWORD).await;
    assert_eq!((count("passwords").await, count("passkeys").await), (1, 1));
}

#[laravel::test]
async fn passwords_that_are_easily_guessed_are_refused_everywhere(app: Application) {
    let bad = [
        ("", "Choose a password first."),
        ("eleven char", "too short"),
        ("Password2026!", "Many people use that one"),
        ("the shop 2026", "too easy to guess from"),
        ("Ann Berg Ann Berg", "too easy to guess from"),
    ];
    let long = "ab c".repeat(126);
    let bad = bad.into_iter().chain([(long.as_str(), "too long")]);
    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    for (password, says) in bad.clone() {
        let page = ann
            .post(SITE, &[&site(ANN)[..], &[("password", password)]].concat())
            .await;
        page.assert_status(422)
            .assert_see(says)
            .assert_see("value=\"The Shop\"");
        assert!(password.is_empty() || !page.text().contains(password), "{password}");
    }
    assert_eq!(count("setup").await, 0);
    ann.make_passkey("/dashboard/setup/passkey", SITE, &site(ANN)).await;
    for (password, says) in bad {
        let page = ann.post(PAGE, &[("password", password)]).await;
        page.assert_status(422).assert_see(says);
        assert!(password.is_empty() || !page.text().contains(password), "{password}");
    }
    assert_eq!(count("passwords").await, 0);
}

/// Whatever is wrong, the answer is the same, and so is what it costs.
#[laravel::test]
async fn nobody_learns_who_is_a_user_here(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    invited(&mut ann, BO, "editor").await;
    let mut said = Vec::new();
    let mut written = Vec::new();
    for (email, password) in [
        (ANN.1, WRONG),
        // Bo has only a passkey, and nobody has the next address.
        (BO.1, PASSWORD),
        ("cy@example.com", PASSWORD),
        ("not an address", PASSWORD),
        (ANN.1, ""),
    ] {
        let mut stranger = Browser::new(&app).await;
        let before = count("rate_limits").await + count("audit_log").await;
        let page = stranger.try_password(email, password).await;
        page.assert_status(422)
            .assert_see("That address and password don’t match")
            .assert_see(&format!("value=\"{email}\""))
            .assert_header_missing("set-cookie");
        said.push(page.text().replace(email, ""));
        written.push(count("rate_limits").await + count("audit_log").await - before);
        assert_eq!(stranger.who().await, None);
    }
    said.dedup();
    written.dedup();
    assert_eq!((said.len(), written), (1, vec![3]));
    // The log names only those who are here.
    assert_eq!(logged("sign_in_failed").await, 3);
    let log = ann.get("/dashboard/log?what=sign-in").await.text();
    assert!(log.contains("Couldn’t sign in"), "{log}");
}

#[laravel::test]
async fn signing_in_with_a_password_leads_back_but_never_to_another_site(app: Application) {
    ann_with_a_password(&app).await;
    for (next, to) in [
        ("/dashboard/users", "/dashboard/users"),
        ("//evil.example", "/dashboard"),
    ] {
        let mut later = Browser::new(&app).await;
        let form = [("email", ANN.1), ("password", PASSWORD), ("next", next)];
        later
            .post("/dashboard/sign-in/password", &form)
            .await
            .assert_redirect_to(to);
    }
    // It isn't lost with a mistake.
    let form = [("email", ANN.1), ("password", WRONG), ("next", "/dashboard/users")];
    Browser::new(&app)
        .await
        .post("/dashboard/sign-in/password", &form)
        .await
        .assert_see("name=\"next\" value=\"/dashboard/users\"");
}

/// Whoever guesses has to wait. Everyone else gets in, and the owner always has another way.
#[laravel::test]
async fn guessing_ends_and_locks_nobody_out(app: Application) {
    app.freeze_second();
    let mut ann = ann(&app).await;
    let codes = save_codes(&mut ann).await;
    ann.post(PAGE, &[("password", PASSWORD)]).await;
    let guess = async |from: [u8; 4], email: &str| {
        let mut stranger = Browser::new(&app).await;
        stranger.ip = from.into();
        stranger.try_password(email, WRONG).await
    };
    // A right one doesn't count, however often.
    for _ in 0..25 {
        ann.another().sign_in_with(ANN.1, PASSWORD).await;
    }
    for _ in 0..20 {
        guess([203, 0, 113, 9], ANN.1).await.assert_status(422);
    }
    guess([203, 0, 113, 9], ANN.1).await.assert_status(429);
    ann.another().sign_in_with(ANN.1, PASSWORD).await;

    // From many addresses, whether or not anybody has the email address.
    for (email, already) in [(ANN.1, 20), ("cy@example.com", 0)] {
        for number in already..50 {
            guess([198, 51, 100, number], email).await.assert_status(422);
        }
        guess([198, 51, 100, 99], email).await.assert_status(429);
    }
    ann.another().try_password(ANN.1, PASSWORD).await.assert_status(429);
    // Nor does it keep her from confirming.
    ann.post(
        "/dashboard/confirm/password",
        &[("password", PASSWORD), ("next", PROFILE)],
    )
    .await
    .assert_redirect_to(PROFILE);
    ann.another().sign_in().await;
    let mut lost = Browser::new(&app).await;
    lost.post("/dashboard/sign-in/code", &[("email", ANN.1), ("code", &codes[0])])
        .await
        .assert_status(303);
    assert_eq!(lost.who().await.as_deref(), Some("Ann Berg"));
    let mut lost = Browser::new(&app).await;
    lost.open(&server_link(&app, ANN.1).await).await;
    lost.post("/dashboard/sign-in/link", &[]).await;
    assert_eq!(lost.who().await.as_deref(), Some("Ann Berg"));
    // Only the first ten in a day are written down.
    assert_eq!(logged("sign_in_failed").await, 10);
    app.travel(1.hour());
    ann.another().sign_in_with(ANN.1, PASSWORD).await;
}

/// As a site that we host has it: a front on another machine, then the proxy of the cluster.
fn behind_two_proxies() -> Application {
    app::testing::configure()
        .with_env("TRUSTED_PROXIES", "10.42.0.0/16,192.0.2.10")
        .create()
}

/// Each proxy adds who called it. The visitor is the last one who isn't a proxy, whatever they say themselves.
#[laravel::test(app = behind_two_proxies)]
async fn behind_two_proxies_each_visitor_has_a_limit_of_their_own(app: Application) {
    app.freeze_second();
    ann(&app).await;
    let guess = async |forwarded: &str, number: u8| {
        let mut stranger = Browser::new(&app).await;
        stranger.ip = [10, 42, 0, 7].into();
        let email = format!("nobody-{number}@example.com");
        let form = [("email", email.as_str()), ("password", WRONG)];
        let request = app.post("/dashboard/sign-in/password").form(form);
        stranger.send(request.header("x-forwarded-for", forwarded)).await
    };
    for number in 0..20 {
        let made_up = format!("198.51.100.{number}, 203.0.113.9, 192.0.2.10");
        guess(&made_up, number).await.assert_status(422);
    }
    guess("203.0.113.9, 192.0.2.10", 20).await.assert_status(429);
    guess("203.0.113.10, 192.0.2.10", 21).await.assert_status(422);
}

#[laravel::test]
async fn a_password_is_added_changed_and_removed(app: Application) {
    let mut ann = ann(&app).await;
    ann.get(PROFILE).await.assert_see("Add a password");
    // The first one tells about recovery codes.
    ann.post(PAGE, &[("password", PASSWORD)])
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    save_codes(&mut ann).await;
    let mut other = ann.another();
    other.sign_in_with(ANN.1, PASSWORD).await;
    ann.get(PROFILE)
        .await
        .assert_see("Change your password")
        .assert_see("Remove your password");

    // The other browser may be the reason for the change.
    let before = hash().await;
    ann.post(PAGE, &[("password", "another few Good words")])
        .await
        .assert_redirect_to(PROFILE);
    assert_ne!(hash().await, before);
    assert_eq!(other.who().await, None);
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    ann.another().try_password(ANN.1, PASSWORD).await.assert_status(422);
    other.sign_in_with(ANN.1, "another few Good words").await;

    ann.post(&format!("{PAGE}/remove"), &[])
        .await
        .assert_redirect_to(PROFILE);
    assert_eq!((other.who().await, count("passwords").await), (None, 0));
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    ann.another()
        .try_password(ANN.1, "another few Good words")
        .await
        .assert_status(422);
    // The passkey still needs its recovery codes.
    assert_eq!(count("recovery_codes").await, 10);
    for did in ["password_added", "password_changed", "password_removed"] {
        assert_eq!(logged(did).await, 1, "{did}");
    }
    let log = ann.get("/dashboard/log?what=sign-in").await.text();
    for text in ["Added a password", "Changed their password", "Removed their password"] {
        assert!(log.contains(text), "{text}");
    }
}

#[laravel::test]
async fn the_last_way_in_stays(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    save_codes(&mut ann).await;
    let remove = format!("{PAGE}/remove");
    ann.get(PROFILE).await.assert_dont_see("Remove your password");
    ann.post(&remove, &[]).await;
    ann.get(PROFILE).await.assert_see("That’s your only way in");
    assert_eq!(count("passwords").await, 1);

    // With a passkey beside it, either of them can go.
    ann.make_passkey(
        "/dashboard/profile/passkeys/ask",
        "/dashboard/profile/passkeys",
        &[("name", "")],
    )
    .await
    .assert_redirect_to(PROFILE);
    let passkey: laravel::str::Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    ann.post(&format!("/dashboard/profile/passkeys/{passkey}/remove"), &[])
        .await;
    assert_eq!((count("passkeys").await, count("recovery_codes").await), (0, 10));
    ann.post(&remove, &[]).await;
    assert_eq!(count("passwords").await, 1);
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
}

#[laravel::test]
async fn a_password_is_a_fresh_check(app: Application) {
    app.freeze_second();
    let mut ann = ann_with_a_password(&app).await;
    app.travel(10.minutes());
    let next = "/dashboard/users/invite";
    for page in [next, PAGE, "/dashboard/profile/codes"] {
        ann.get(page)
            .await
            .assert_redirect_to(format!("/dashboard/confirm?next={page}"));
    }
    ann.post(PAGE, &[("password", "another few Good words")])
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={PAGE}"));
    ann.post(&format!("{PAGE}/remove"), &[]).await;
    assert_eq!(logged("password_changed").await, 0);

    let confirm = "/dashboard/confirm/password";
    ann.get(&format!("/dashboard/confirm?next={next}"))
        .await
        .assert_see("Confirm with your password")
        .assert_dont_see("Confirm with a passkey");
    ann.post(confirm, &[("password", WRONG), ("next", next)])
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={next}"));
    ann.get(&format!("/dashboard/confirm?next={next}"))
        .await
        .assert_see("That isn’t your password");
    ann.post(confirm, &[("password", PASSWORD), ("next", next)])
        .await
        .assert_redirect_to(next);
    ann.get(next).await.assert_ok();
    assert_eq!((logged("confirmed").await, logged("confirm_failed").await), (1, 1));

    app.travel(10.minutes());
    for _ in 0..10 {
        ann.post(confirm, &[("password", WRONG)]).await.assert_status(303);
    }
    ann.post(confirm, &[("password", PASSWORD)]).await.assert_status(429);
    // Someone else's password proves nothing.
    let mut bo = Browser::new(&app).await;
    app.travel(10.minutes());
    ann.post(confirm, &[("password", PASSWORD)]).await;
    let link = ann.invite(BO.1, "editor").await;
    bo.accept(&link, "Bo").await;
    app.travel(10.minutes());
    bo.post(confirm, &[("password", PASSWORD), ("next", next)])
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={next}"));
}

#[laravel::test]
async fn whoever_forgets_a_password_chooses_a_new_one(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    let codes = save_codes(&mut ann).await;
    let mut lost = Browser::new(&app).await;
    lost.get("/dashboard/sign-in")
        .await
        .assert_see("Lost your passkey, or forgotten your password?");
    let answer = lost
        .post("/dashboard/sign-in/code", &[("email", ANN.1), ("code", &codes[0])])
        .await;
    answer.assert_redirect_to(PAGE);
    lost.follow(&answer).await.assert_see("choose a new one now");
    lost.post(PAGE, &[("password", "another few Good words")])
        .await
        .assert_redirect_to(PROFILE);
    assert_eq!(ann.who().await, None);
    ann.sign_in_with(ANN.1, "another few Good words").await;

    let mut lost = Browser::new(&app).await;
    lost.open(&server_link(&app, ANN.1).await).await;
    let answer = lost.post("/dashboard/sign-in/link", &[]).await;
    answer.assert_redirect_to(PAGE);
    lost.follow(&answer).await.assert_see("choose a new one now");
    lost.post(PAGE, &[("password", PASSWORD)])
        .await
        .assert_redirect_to(PROFILE);
    lost.another().sign_in_with(ANN.1, PASSWORD).await;
}

fn on_plain_http() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "http://shop.example")
        .create()
}

/// Passkeys don't work there. So everything is done with a password.
#[laravel::test(app = on_plain_http)]
async fn where_passkeys_can_not_work_a_password_does(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    save_codes(&mut ann).await;
    ann.get(PAGE).await.assert_see("isn’t encrypted");
    let mut later = ann.another();
    later
        .get("/dashboard/sign-in")
        .await
        .assert_dont_see("Sign in with a passkey");
    later.sign_in_with(ANN.1, PASSWORD).await;
    let link = ann.invite(BO.1, "editor").await;
    let mut bo = Browser::new(&app).await;
    bo.open(&link).await;
    bo.get("/dashboard/invitation")
        .await
        .assert_see("Passkeys don’t work at this address")
        .assert_dont_see("Go on without a password");
    // Nobody can get in later without one, so it's needed.
    bo.post("/dashboard/invitation", &[("name", "Bo"), ("way", "none")])
        .await
        .assert_status(422);
    bo.post("/dashboard/invitation", &[("name", "Bo"), ("password", PASSWORD)])
        .await
        .assert_redirect_to("/dashboard/profile/codes");

    // Whoever has only a passkey, from when the site had another address, is told and offered a password.
    db::table("passwords").delete().await.unwrap();
    db::table("passkeys")
        .insert(values! {
            id: laravel::str::uuid7(),
            person_id: id_of(&app, ANN.1).await,
            credential_hash: "of another address",
            credential: "{}",
            counter: 0_i64,
            name: "Old",
            added_at: componentor_accounts::session::now(),
        })
        .await
        .unwrap();
    ann.get("/dashboard")
        .await
        .assert_see("You can’t sign in by yourself yet");
    let mut lost = Browser::new(&app).await;
    lost.open(&server_link(&app, ANN.1).await).await;
    lost.post("/dashboard/sign-in/link", &[]).await.assert_redirect_to(PAGE);
}

/// When the costs rise, each hash is made again as soon as its password is there.
#[laravel::test]
async fn an_old_hash_is_made_again_at_the_next_sign_in(app: Application) {
    let ann = ann_with_a_password(&app).await;
    let old = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(1024, 1, 1, None).unwrap(),
    );
    let old: PasswordHash = old.hash_password(PASSWORD.as_bytes()).unwrap();
    let id = async || -> Option<laravel::str::Uuid> { db::table("passwords").value("id").await.unwrap() };
    let before = id().await;
    db::table("passwords")
        .update(values! { hash: old.to_string() })
        .await
        .unwrap();
    ann.another().try_password(ANN.1, WRONG).await.assert_status(422);
    assert_eq!(hash().await, old.to_string());
    ann.another().sign_in_with(ANN.1, PASSWORD).await;
    assert!(hash().await.starts_with("$argon2id$v=19$m=32768,t=2,p=1$"));
    assert_eq!(id().await, before, "it's the same password");
    assert_eq!(logged("password_changed").await, 0);
    ann.another().sign_in_with(ANN.1, PASSWORD).await;
}

/// A sign-in that has just compared the old password doesn't outlive it.
#[laravel::test]
async fn a_change_ends_a_sign_in_that_has_only_begun(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    let person = id_of(&app, ANN.1).await;
    let tried = passwords::sign_in(ANN.1, &Typed::new(PASSWORD), [192, 0, 2, 7].into())
        .await
        .unwrap();
    let Tried::Right(entry) = tried else {
        panic!("{tried:?}")
    };
    assert_eq!(entry.person, person);
    ann.post(PAGE, &[("password", "another few Good words")]).await;
    let now = componentor_accounts::people::round(person).await.unwrap();
    assert!(now.unwrap() > entry.round);
}

#[laravel::test]
async fn whoever_leaves_takes_their_password_along(app: Application) {
    let mut ann = ann(&app).await;
    let link = ann.invite(BO.1, "editor").await;
    let mut bo = Browser::new(&app).await;
    bo.open(&link).await;
    bo.post("/dashboard/invitation", &[("name", "Bo"), ("password", PASSWORD)])
        .await;
    let user = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{user}/remove"), &[]).await;
    assert_eq!(count("passwords").await, 0);
    bo.another().try_password(BO.1, PASSWORD).await.assert_status(422);
}

/// Neither what was typed nor its hash is anywhere else in the database, or on a page about people.
#[laravel::test]
async fn the_hash_stays_in_its_table(app: Application) {
    let mut ann = ann_with_a_password(&app).await;
    ann.another().sign_in_with(ANN.1, PASSWORD).await;
    ann.another().try_password(ANN.1, WRONG).await;
    ann.post(PAGE, &[("password", "another few Good words")]).await;
    let user = id_of(&app, ANN.1).await;
    let hash = hash().await;
    let mut seen = Vec::new();
    for (table, column) in [("changes", "fields"), ("revisions", "snapshot"), ("users", "fields")] {
        let texts: Vec<Option<serde_json::Value>> = db::table(table).pluck(column).await.unwrap();
        seen.extend(texts.into_iter().flatten().map(|text| text.to_string()));
    }
    seen.extend(db::table("sessions").pluck::<String>("content").await.unwrap());
    let providers = db::table("audit_log").filter(col("provider").is_not_null());
    seen.extend(providers.pluck::<String>("provider").await.unwrap());
    for page in [
        PROFILE.to_owned(),
        PAGE.to_owned(),
        "/dashboard/users".to_owned(),
        format!("/dashboard/users/{user}"),
        "/dashboard/log".to_owned(),
        "/dashboard/log/report".to_owned(),
    ] {
        let page = ann.get(&page).await;
        page.assert_ok();
        seen.push(page.text());
    }
    for text in seen {
        for secret in [PASSWORD, WRONG, "another few Good words", "$argon2", hash.as_str()] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
    }
}
