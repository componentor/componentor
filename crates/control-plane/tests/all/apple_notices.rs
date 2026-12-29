//! What Apple tells us by itself, and those who pretend to be Apple (record 0003, Decision 40).

use crate::support::apple::{NOTICES, create, login_id, notice, tell, tell_signed};
use crate::support::authenticator::Device;
use crate::support::mailbox::{Mail, Mailbox};
use crate::support::organizations::code_in;
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::apple_keys::{self, Apple};
use laravel::db::{self, col, values};
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

const DAY: i64 = 24 * 60 * 60;

/// Ann's login at Apple, behind a hidden address.
const HIDDEN: Someone = Someone {
    id: 9,
    name: "Ann",
    email: "dpdcnf87nu@privaterelay.appleid.com",
    verified: true,
};

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// What came, also what waited for more. The fresh check is over after it.
async fn mails(app: &Application) -> Vec<Mail> {
    app.travel(10.minutes());
    Mailbox::here().await.open().await
}

async fn unreachable() -> Vec<String> {
    let rows = db::table("unreachable_addresses").order_by("address");
    rows.pluck("address").await.unwrap()
}

async fn no_way_in_since() -> Option<Timestamp> {
    let since: Option<Option<Timestamp>> = db::table("people").value("no_way_in_since").await.unwrap();
    since.flatten()
}

fn who_got(mails: &[Mail]) -> Vec<&str> {
    mails.iter().map(|mail| mail.to.as_str()).collect()
}

/// Everything but what every request writes.
async fn everything() -> Value {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
    json!(rows)
}

// Each kind.

#[laravel::test(app = create)]
async fn withdrawing_the_permission_ends_the_sessions_that_began_with_apple(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut with_apple = Browser::new(&app);
    with_apple.sign_up("apple", ANN).await;
    with_apple.connect("google", ANN).await;
    let mut with_google = Browser::new(&app);
    with_google.sign_in("google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("apple", BO).await;
    app.travel(1.minute());

    assert_eq!(tell(&app, &notice("consent-revoked", "1", ANN)).await, 200);
    assert_eq!(with_apple.who().await, None);
    assert!(with_google.who().await.is_some() && bo.who().await.is_some());
    // The login still opens the account, when Apple asks them and they say yes.
    app.travel(1.minute());
    with_apple.sign_in("apple", ANN).await;
    // One that comes late says nothing about who signed in since.
    let mut late = notice("consent-revoked", "2", ANN);
    late["events"]["event_time"] = (laravel::now().timestamp().as_second() - 30).into();
    assert_eq!(tell(&app, &late).await, 200);
    assert!(with_apple.who().await.is_some());
}

#[laravel::test(app = create)]
async fn when_forwarding_stops_we_stop_writing_there(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("apple", HIDDEN).await;
    ann.connect("google", ANN).await;
    mails(&app).await;
    ann.sign_in("google", ANN).await;
    assert_eq!(tell(&app, &notice("email-disabled", "1", HIDDEN)).await, 200);
    assert_eq!(unreachable().await, [HIDDEN.email]);
    assert_says(&ann.get("/account").await, HIDDEN.email);
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    assert_eq!(who_got(&mails(&app).await), [ANN.email]);

    app.travel(1.minute());
    assert_eq!(tell(&app, &notice("email-enabled", "2", HIDDEN)).await, 200);
    assert!(unreachable().await.is_empty());
    ann.use_passkey(&phone, "sign-in").await;
    ann.add_passkey(&mut Device::new(), "Tablet").await;
    assert_eq!(who_got(&mails(&app).await), [ANN.email, HIDDEN.email]);
}

/// The older one comes last.
#[laravel::test(app = create)]
async fn the_newest_word_about_forwarding_counts(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("apple", HIDDEN).await;
    let stopped = notice("email-disabled", "1", HIDDEN);
    app.travel(1.minute());
    assert_eq!(tell(&app, &notice("email-enabled", "2", HIDDEN)).await, 200);
    assert_eq!(tell(&app, &stopped).await, 200);
    assert!(unreachable().await.is_empty());
}

#[laravel::test(app = create)]
async fn an_account_that_is_deleted_at_apple_opens_nothing_here(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("apple", HIDDEN).await;
    let mut elsewhere = Browser::new(&app);
    elsewhere.sign_in("apple", HIDDEN).await;
    mails(&app).await;
    assert_eq!(tell(&app, &notice("account-deleted", "1", HIDDEN)).await, 200);
    assert_eq!((login_id(HIDDEN).await, elsewhere.who().await), (None, None));
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    assert_eq!(no_way_in_since().await, None);
    let page = ann.get("/account/security").await;
    assert_says(
        &page,
        "Apple was disconnected, because that account was deleted at Apple",
    );
    let mails = mails(&app).await;
    assert_eq!(who_got(&mails), [ANN.email, HIDDEN.email]);
    assert!(mails[0].text.contains("Apple was disconnected"), "{}", mails[0].text);
}

/// What was told before somebody connected the login again is about the earlier one.
#[laravel::test(app = create)]
async fn a_late_word_doesnt_take_a_newer_login(app: Application) {
    let _http = honest();
    app.freeze_second();
    let old = notice("account-deleted", "1", ANN);
    app.travel(1.minute());
    Browser::new(&app).sign_up("apple", ANN).await;
    assert_eq!(tell(&app, &old).await, 200);
    assert!(login_id(ANN).await.is_some());
}

// When that was the only way in.

#[laravel::test(app = create)]
async fn an_account_that_nothing_opens_is_deleted_after_thirty_days(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("apple", ANN).await;
    mails(&app).await;
    assert_eq!(tell(&app, &notice("account-deleted", "1", ANN)).await, 200);
    let since = laravel::now().timestamp();
    assert_eq!(no_way_in_since().await, Some(since));
    let told = mails(&app).await;
    let day = (since + app::no_way_in::WAIT).strftime("%B %-d, %Y").to_string();
    assert_eq!(told[0].subject, format!("Your account will be deleted on {day}"));
    assert!(told[0].text.contains("answer this email"), "{}", told[0].text);

    // The same address at another provider hears why it can't have an account yet.
    let mut again = Browser::new(&app);
    again.go("google", "sign-in", ANN).await;
    let page = again.get("/sign-in/new-login").await;
    assert_says(&page, "An account with this address waits to be deleted");
    again.create().await;
    assert_eq!((count("people").await, again.who().await), (1, None));

    // Ten minutes are gone since then.
    app.travel((30 * DAY - 10 * 60 - 1).seconds());
    app.tick("accounts:no-way-in").await.unwrap();
    assert_eq!(count("people").await, 1);
    app.travel(1.second());
    app.tick("accounts:no-way-in").await.unwrap();
    assert_eq!((count("people").await, count("apple_notices").await), (0, 0));
    assert_eq!(who_got(&mails(&app).await), [ANN.email]);
    again.sign_up("google", ANN).await;
}

#[laravel::test(app = create)]
async fn whoever_has_another_way_in_keeps_the_account(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("apple", ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    assert_eq!(tell(&app, &notice("account-deleted", "1", ANN)).await, 200);
    assert_eq!(no_way_in_since().await, None);
    let mut later = Browser::new(&app);
    later
        .use_passkey(&phone, "sign-in")
        .await
        .assert_redirect_to("/account");

    // As if the passkey had come a moment after Apple's word.
    let since = laravel::now().timestamp() - std::time::Duration::from_hours(31 * 24);
    db::table("people")
        .update(values! { no_way_in_since: since })
        .await
        .unwrap();
    app.tick("accounts:no-way-in").await.unwrap();
    assert_eq!((count("people").await, no_way_in_since().await), (1, None));
}

/// Others would miss it, so a person must look first.
#[laravel::test(app = create)]
async fn the_only_owner_of_an_organization_isnt_deleted(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("apple", ANN).await;
    let organization = ann.organize("Example").await;
    let code = code_in(&ann.invite(organization, "member").await);
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    bo.join(&code).await;
    assert_eq!(tell(&app, &notice("account-deleted", "1", ANN)).await, 200);
    app.travel(31.days());
    app.tick("accounts:no-way-in").await.unwrap();
    let left = db::table("people").filter(col("email").eq(ANN.email)).count();
    assert_eq!(left.await.unwrap(), 1);
}

// Those who aren't Apple, and those that aren't for us.

#[laravel::test(app = create)]
async fn a_forged_notice_changes_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("apple", ANN).await;
    let before = everything().await;
    let claims = notice("account-deleted", "1", ANN);
    let forger = Apple::new();
    let real = apple_keys::signed("RS256", &claims);
    let (head_and_claims, signature) = real.rsplit_once('.').unwrap();
    let other = apple_keys::signed("RS256", &notice("account-deleted", "2", BO));
    let (others, _) = other.rsplit_once('.').unwrap();
    let headed =
        |alg: &str, kid: &str| apple_keys::apple().signed_as("RS256", &json!({ "alg": alg, "kid": kid }), &claims);
    for payload in [
        forger.signed("RS256", &claims),
        forger.signed("ES256", &claims),
        // Another one's words with this one's signature.
        format!("{others}.{signature}"),
        format!("{head_and_claims}."),
        format!("{head_and_claims}.AAAA"),
        head_and_claims.to_owned(),
        format!("{real}.x"),
        headed("none", "RS256"),
        headed("HS256", "RS256"),
        headed("RS512", "RS256"),
        // Apple's key of the other kind.
        headed("RS256", "ES256"),
        headed("ES256", "ES256"),
        headed("ES256", "RS256"),
        headed("RS256", "nobody"),
        "a.b.c".to_owned(),
        String::new(),
    ] {
        assert_eq!(tell_signed(&app, &payload).await, 403, "{payload}");
    }
    assert_eq!(everything().await, before);
    assert!(ann.who().await.is_some());
    // The real ones, with either kind of key.
    let enabled = apple_keys::signed("ES256", &notice("email-enabled", "3", ANN));
    assert_eq!(tell_signed(&app, &enabled).await, 200);
    assert_eq!(tell_signed(&app, &real).await, 200);
}

#[laravel::test(app = create)]
async fn one_for_somebody_else_or_from_another_time_changes_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("apple", ANN).await;
    let before = everything().await;
    let now = laravel::now().timestamp().as_second();
    for (name, value) in [
        ("iss", json!("https://example.com")),
        ("iss", Value::Null),
        ("aud", json!("example.someone.else")),
        ("aud", json!([apple_keys::CLIENT_ID, "example.someone.else"])),
        ("aud", Value::Null),
        ("iat", json!(now - 7 * DAY)),
        ("iat", json!(now + 5 * 60)),
        ("iat", json!(now.to_string())),
        ("iat", Value::Null),
    ] {
        let mut claims = notice("account-deleted", "1", ANN);
        claims[name] = value.clone();
        assert_eq!(tell(&app, &claims).await, 403, "{name}: {value}");
    }
    // Apple's, and for us, but not in a form that we know.
    for (name, value) in [
        ("jti", Value::Null),
        ("events", json!({})),
        ("events", json!("nonsense")),
    ] {
        let mut claims = notice("account-deleted", "1", ANN);
        claims[name] = value.clone();
        assert_eq!(tell(&app, &claims).await, 400, "{name}: {value}");
    }
    for body in [json!({}), json!([]), json!({ "payload": 7 })] {
        app.post(NOTICES).json(&body).await.assert_status(400);
    }
    app.post(NOTICES).form([("payload", "a.b.c")]).await.assert_status(400);
    let long = "x".repeat(64 * 1024);
    app.post(NOTICES)
        .json(json!({ "payload": long }))
        .await
        .assert_status(413);
    assert_eq!(everything().await, before);
    // About nobody here. There's nothing to do, and nothing about them is kept.
    assert_eq!(tell(&app, &notice("account-deleted", "2", BO)).await, 200);
    assert_eq!(everything().await, before);
}

#[laravel::test(app = create)]
async fn the_same_notice_counts_once(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("apple", HIDDEN).await;
    let stopped = notice("email-disabled", "1", HIDDEN);
    assert_eq!(tell(&app, &stopped).await, 200);
    // Ann says that the address works again.
    db::table("unreachable_addresses").delete().await.unwrap();
    for _ in 0..2 {
        assert_eq!(tell(&app, &stopped).await, 200);
    }
    assert_eq!((count("apple_notices").await, unreachable().await.len()), (1, 0));

    // For as long as we would take it again, and a while longer.
    app.travel((7 * DAY - 1).seconds());
    app.tick("apple:clean-up-notices").await.unwrap();
    assert_eq!((tell(&app, &stopped).await, unreachable().await.len()), (200, 0));
    app.travel(1.second());
    assert_eq!(tell(&app, &stopped).await, 403);
    app.travel(1.day());
    app.tick("apple:clean-up-notices").await.unwrap();
    assert_eq!(count("apple_notices").await, 0);
}

// Apple's keys.

#[laravel::test(app = create)]
async fn the_keys_are_fetched_seldom_whatever_anyone_sends(app: Application) {
    let http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("apple", ANN).await;
    let fetched = || {
        let sent = http.sent();
        sent.iter()
            .filter(|request| request.url().ends_with("/auth/keys"))
            .count()
    };
    let made_up = |number: usize| {
        let header = json!({ "alg": "RS256", "kid": format!("made-up-{number}") });
        apple_keys::apple().signed_as("RS256", &header, &notice("account-deleted", "1", ANN))
    };
    // What can't be Apple's isn't worth asking for.
    assert_eq!((tell_signed(&app, "a.b.c").await, fetched()), (403, 0));
    for number in 0..5 {
        assert_eq!((tell_signed(&app, &made_up(number)).await, fetched()), (403, 1));
    }
    app.travel(59.seconds());
    assert_eq!((tell_signed(&app, &made_up(5)).await, fetched()), (403, 1));
    // A key that is new at Apple counts a minute after we last asked.
    app.travel(1.second());
    assert_eq!((tell_signed(&app, &made_up(6)).await, fetched()), (403, 2));
    assert_eq!(
        (tell(&app, &notice("email-enabled", "2", ANN)).await, fetched()),
        (200, 2)
    );
    app.travel(1.hour());
    assert_eq!(
        (tell(&app, &notice("email-enabled", "3", ANN)).await, fetched()),
        (200, 3)
    );
}

/// Then we can't tell, and say so. Whoever calls can try again.
#[laravel::test(app = create)]
async fn without_the_keys_nothing_is_believed_or_refused(app: Application) {
    app.freeze_second();
    {
        let _http = honest();
        Browser::new(&app).sign_up("apple", ANN).await;
    }
    let claims = notice("account-deleted", "1", ANN);
    for reply in [
        client::response().status(503),
        client::response().body("<html>"),
        client::response().json(json!({ "error": "x" })),
    ] {
        let _http = client::fake().with("*", reply);
        assert_eq!(tell(&app, &claims).await, 503);
        app.travel(1.minute());
    }
    assert!(login_id(ANN).await.is_some() && count("apple_notices").await == 0);
    let _http = honest();
    assert_eq!(tell(&app, &claims).await, 200);
    assert_eq!(login_id(ANN).await, None);
}
