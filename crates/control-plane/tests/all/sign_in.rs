//! Attacks on signing in, and the rules in record 0003, Decisions 11 to 17, 31, 41 and 44.

use std::collections::BTreeSet;

use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::{CLIENT_ID, SETTINGS};
use app::sign_in::{Answer, Identity, Proved, Provider, Providers, Refused, Secrets};
use componentor_email::Suppliers;
use laravel::db::{self, col, values};
use laravel::http::Redirect;
use laravel::http::client;
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// What the audit log says happened, in alphabetical order: entries of one request can share a moment.
async fn log() -> Vec<String> {
    db::table("audit_log").order_by("action").pluck("action").await.unwrap()
}

async fn person(email: &str) -> Uuid {
    let id = db::table("people").filter(col("email").eq(email)).value("id").await;
    id.unwrap().expect("the person exists")
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

/// ID of each login on the account page.
async fn login_ids(person: Uuid) -> Vec<Uuid> {
    db::table("identities")
        .filter(col("person_id").eq(person))
        .order_by("provider")
        .pluck("id")
        .await
        .unwrap()
}

// Which providers exist.

const ADDRESSES: [&str; 45] = [
    "/sign-in",
    "/sign-in/new-login",
    "/sign-in/new-login/create",
    "/sign-in/new-login/forget",
    "/sign-in/second-step",
    "/sign-in/second-step/forget",
    "/sign-in/passkey",
    "/sign-in/passkey/answer",
    "/account",
    "/account/security",
    "/account/organizations",
    "/tokens.css",
    "/parts.css",
    "/frame.js",
    "/account-pages.css",
    "/account.js",
    "/account/confirm",
    "/account/data",
    "/account/delete",
    "/account/details",
    "/account/keep",
    "/account/details/email",
    "/account/details/name",
    "/account/logins",
    "/account/passkeys",
    "/account/passkeys/new",
    "/account/passkeys/ask",
    "/account/two-factor/app",
    "/account/two-factor/app/remove",
    "/account/two-factor/codes",
    "/account/two-factor/off",
    "/sign-out",
    "/sign-out-everywhere",
    "/terms",
    "/privacy",
    "/terms/no",
    "/privacy/no",
    "/auth/google",
    "/auth/google/callback",
    "/auth/github",
    "/auth/github/callback",
    "/auth/apple",
    "/auth/apple/callback",
    "/auth/apple/return",
    "/auth/apple/notices",
];

#[laravel::test(app = app::testing::create)]
async fn without_a_provider_there_is_nothing_to_find(app: Application) {
    let (get, post) = (app.get("/no-such-page").await, app.post("/no-such-page").await);
    for address in ADDRESSES {
        for (response, missing) in [(app.get(address).await, &get), (app.post(address).await, &post)] {
            response.assert_not_found().assert_cookie_missing("componentor_session");
            assert_eq!(response.text(), missing.text(), "{address}");
        }
    }
    for page in ["/", "/download"] {
        let text = app.get(page).await.text();
        assert!(
            ["/sign-in", "account-pages.css", "/terms", "/privacy"]
                .iter()
                .all(|never| !text.contains(never)),
            "{page}"
        );
    }
    assert_eq!(count("rate_limits").await, 0);
}

/// The links appear together with the pages they lead to.
#[tokio::test]
async fn the_public_pages_link_to_the_terms_when_people_can_sign_in() {
    let app = app::testing::configure()
        .with_envs([("GITHUB_CLIENT_ID", "a"), ("GITHUB_CLIENT_SECRET", "a")])
        .create();
    app.scope(async || {
        for page in ["/", "/download", "/no-such-page"] {
            app.get(page)
                .await
                .assert_see(r#"<a href="/terms">Terms of service</a>"#)
                .assert_see(r#"<a href="/privacy">Privacy policy</a>"#)
                .assert_header_missing("set-cookie");
        }
        for page in ["/terms", "/privacy"] {
            app.get(page).await.assert_ok();
        }
    })
    .await;
}

#[tokio::test]
async fn a_provider_needs_both_an_id_and_a_secret() {
    for (settings, on) in [
        (vec![("GOOGLE_CLIENT_ID", "a")], vec![]),
        (vec![("GOOGLE_CLIENT_SECRET", "a")], vec![]),
        (vec![("GITHUB_CLIENT_ID", " "), ("GITHUB_CLIENT_SECRET", "a")], vec![]),
        (vec![("GITHUB_CLIENT_ID", "a"), ("GITHUB_CLIENT_SECRET", "")], vec![]),
        // Laravel knows this one too, but we haven't chosen it.
        (
            vec![("MICROSOFT_CLIENT_ID", "a"), ("MICROSOFT_CLIENT_SECRET", "a")],
            vec![],
        ),
        (
            vec![("GITHUB_CLIENT_ID", "a"), ("GITHUB_CLIENT_SECRET", "a")],
            vec!["github"],
        ),
    ] {
        let app = app::testing::configure().with_envs(settings.clone()).create();
        app.scope(async || {
            for provider in ["google", "github", "microsoft"] {
                let response = app.post(format!("/auth/{provider}")).form([("for", "sign-in")]).await;
                let expected = if on.contains(&provider) { 303 } else { 404 };
                assert_eq!(response.status(), expected, "{provider} with {settings:?}");
                let back = app.get(format!("/auth/{provider}/callback")).await;
                assert_eq!(back.status(), expected, "{provider} with {settings:?}");
            }
            let page = app.get("/sign-in").await;
            assert_eq!(page.status(), if on.is_empty() { 404 } else { 200 });
            assert!(!page.text().contains("Continue with Google"));
        })
        .await;
    }
}

#[tokio::test]
async fn no_setting_sends_people_to_another_provider_or_address() {
    let app = app::testing::configure()
        .with_envs(SETTINGS)
        .with_envs([
            ("GITHUB_URL", "https://evil.example"),
            ("GOOGLE_REDIRECT_URI", "https://evil.example/callback"),
            ("GITHUB_REDIRECT_URI", "https://evil.example/callback"),
        ])
        .create();
    app.scope(async || {
        for (provider, address) in [
            ("google", "https://accounts.google.com/o/oauth2/v2/auth?"),
            ("github", "https://github.com/login/oauth/authorize?"),
        ] {
            let response = app.post(format!("/auth/{provider}")).form([("for", "sign-in")]).await;
            let location = response.header("location").unwrap();
            assert!(location.starts_with(address), "{location}");
            assert!(!location.contains("evil"), "{location}");
        }
    })
    .await;
}

#[derive(Debug)]
struct Pigeon;

impl Provider for Pigeon {
    fn key(&self) -> &'static str {
        "pigeon"
    }

    fn name(&self) -> &'static str {
        "Pigeon Post"
    }

    fn start<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, laravel::Result<Redirect>> {
        Box::pin(async move { Ok(Redirect::to(format!("https://pigeon.example/?nonce={}", secrets.nonce))) })
    }

    fn finish<'a>(&'a self, _secrets: &'a Secrets) -> Answer<'a, Result<Proved, Refused>> {
        Box::pin(async { Identity::new("pigeon", "coo", [Some("Ann".to_owned())], None).map(Proved::from) })
    }
}

#[tokio::test]
async fn a_new_provider_needs_no_change_to_the_flow() {
    let app = app::testing::prepare(app::configure_with(
        |config| Providers::configured(config).with(Pigeon),
        Suppliers::ours(),
    ))
    .with_envs(SETTINGS)
    .create();
    app.scope(async || {
        let _http = honest();
        let mut browser = Browser::new(&app);
        browser.get("/sign-in").await.assert_see("Continue with Pigeon Post");
        browser.sign_up("google", ANN).await;
        assert_eq!(browser.leave("pigeon", "connect").await.get("nonce").len(), 43);
        browser
            .arrive("pigeon", "")
            .await
            .assert_redirect_to("/account/security");
        browser
            .get("/account/security")
            .await
            .assert_see("Pigeon Post is connected.");

        // This provider checks nothing itself. Still, only a trip to it that this browser started counts,
        // and only once.
        let mut elsewhere = Browser::new(&app);
        elsewhere.arrive("pigeon", "").await;
        assert_eq!(elsewhere.who().await, None);
        elsewhere.leave("google", "sign-in").await;
        elsewhere.arrive("pigeon", "").await;
        assert_eq!(elsewhere.who().await, None);
        elsewhere.leave("pigeon", "sign-in").await;
        elsewhere.arrive("pigeon", "").await;
        assert_eq!(elsewhere.who().await.as_deref(), Some(ANN.email));
        elsewhere.leave("pigeon", "confirm").await;
        elsewhere.arrive("pigeon", "").await;
        elsewhere.get("/account").await.assert_see("Thank you.");
        elsewhere.arrive("pigeon", "").await;
        elsewhere.get("/account").await.assert_see("Please try again");
    })
    .await;
}

// The way it should go.

#[laravel::test(app = create)]
async fn a_first_sign_in_makes_a_person_with_an_account_of_their_own(app: Application) -> laravel::Result<()> {
    let _http = honest();
    for (provider, someone) in [("google", ANN), ("github", BO)] {
        let mut browser = Browser::new(&app);
        browser.go(provider, "sign-in", someone).await;
        // Nothing is made before they say so.
        assert_eq!(
            db::table("people")
                .filter(col("email").eq(someone.email))
                .count()
                .await?,
            0
        );
        let page = browser.get("/sign-in/new-login").await;
        assert_says(&page, "Are you new here?");
        browser.create().await.assert_redirect_to("/account");
        assert_eq!(browser.who().await.as_deref(), Some(someone.email));

        let person = person(someone.email).await;
        let account: Uuid = db::table("memberships")
            .filter(col("person_id").eq(person) & col("role").eq("owner"))
            .value("account_id")
            .await?
            .unwrap();
        let kind: String = db::table("accounts")
            .filter(col("id").eq(account))
            .value("kind")
            .await?
            .unwrap();
        assert_eq!(kind, "personal");
    }
    for table in ["people", "identities", "accounts", "memberships"] {
        assert_eq!(count(table).await, 2, "{table}");
    }
    assert_eq!(
        log().await,
        ["account_created", "account_created", "signed_in", "signed_in"]
    );

    // Next time there's no question, and nothing new.
    let mut browser = Browser::new(&app);
    browser.sign_in("google", ANN).await;
    assert_eq!(browser.who().await.as_deref(), Some(ANN.email));
    assert_eq!(count("people").await, 2);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_provider_is_asked_for_little_and_the_right_way(app: Application) {
    let mut browser = Browser::new(&app);
    let google = browser.leave("google", "sign-in").await;
    assert_eq!(google.get("scope"), "openid email profile");
    assert_eq!(google.get("nonce").len(), 43);
    let github = browser.leave("github", "sign-in").await;
    assert_eq!(github.get("scope"), "user:email");
    for trip in [&google, &github] {
        assert_eq!(trip.get("response_type"), "code");
        assert_eq!(trip.get("client_id"), CLIENT_ID);
        assert_eq!(trip.get("code_challenge_method"), "S256");
        assert_eq!(trip.get("prompt"), "select_account");
        assert_eq!(trip.get("state").len(), 40);
        assert_eq!(
            trip.get("redirect_uri"),
            format!("http://localhost/auth/{}/callback", trip.provider)
        );
    }
    let again = browser.leave("google", "sign-in").await;
    for name in ["state", "nonce", "code_challenge"] {
        assert_ne!(google.get(name), again.get(name), "{name}");
    }
}

#[laravel::test(app = create)]
async fn the_database_keeps_no_code_token_or_profile(app: Application) {
    let _http = honest();
    let mut browser = Browser::new(&app);
    let trip = browser.leave("github", "sign-in").await;
    let (query, code) = (trip.answer(ANN), trip.code(&trip.claims(ANN)));
    browser.arrive("github", &query).await;
    browser.create().await;

    let database = db::default_connection().unwrap();
    let all = format!("{:?}", componentor_migrations::testing::rows(&database).await);
    assert!(all.contains(ANN.email));
    for secret in [&code, trip.get("state"), trip.get("code_challenge"), "someone"] {
        assert!(!all.contains(secret), "{secret}");
    }
}

// `state`: the reply must belong to an attempt in this browser.

async fn assert_refused(browser: &mut Browser<'_>, provider: &str, query: &str) {
    let has_session = browser.cookie.is_some();
    let answer = browser.arrive(provider, query).await;
    // Someone without a session gets none for the message.
    answer.assert_redirect_to(if has_session {
        "/account"
    } else {
        "/sign-in?say=too-late-attempt"
    });
    assert_eq!(browser.cookie.is_some(), has_session);
    let page = browser.follow(&answer).await;
    assert_says(&page, "Please try again");
    assert_eq!(browser.who().await, None, "{query}");
    assert_eq!(count("people").await, 0);
}

#[laravel::test(app = create)]
async fn a_forged_or_missing_state_is_refused(app: Application) {
    let http = honest();
    for provider in ["google", "github"] {
        for forge in [
            |code: &str, _: &str| format!("code={code}"),
            |code: &str, _: &str| format!("code={code}&state="),
            |code: &str, _: &str| format!("code={code}&state={}", "a".repeat(40)),
            |code: &str, state: &str| format!("code={code}&state={}", &state[..39]),
            |code: &str, state: &str| format!("code={code}&state={state}a"),
            |_: &str, state: &str| format!("state={state}"),
        ] {
            let mut browser = Browser::new(&app);
            browser.ip = [10, 0, 0, u8::try_from(count("rate_limits").await).unwrap()].into();
            let trip = browser.leave(provider, "sign-in").await;
            let query = forge(&trip.code(&trip.claims(ANN)), trip.get("state"));
            assert_refused(&mut browser, provider, &query).await;
            // One guess is all there is.
            assert_refused(&mut browser, provider, &trip.answer(ANN)).await;
        }
        // Nobody started anything.
        assert_refused(&mut Browser::new(&app), provider, "code=a&state=b").await;
    }
    http.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn a_reply_works_once_and_only_in_the_browser_that_asked(app: Application) {
    let http = honest();
    for provider in ["google", "github"] {
        // Someone tricks a visitor into finishing the attacker's own sign-in.
        let (mut attacker, mut visitor) = (Browser::new(&app), Browser::new(&app));
        let trip = attacker.leave(provider, "sign-in").await;
        assert_refused(&mut visitor, provider, &trip.answer(BO)).await;
        // Also when the visitor is signing in as well.
        visitor.leave(provider, "sign-in").await;
        assert_refused(&mut visitor, provider, &trip.answer(BO)).await;
        http.assert_nothing_sent();
    }

    let mut browser = Browser::new(&app);
    let trip = browser.leave("google", "sign-in").await;
    browser
        .arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in/new-login");
    let before = http.sent().len();
    browser
        .arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account");
    assert_eq!(http.sent().len(), before, "a used reply reached the provider");

    // A reply for one provider doesn't fit the other.
    let mut browser = Browser::new(&app);
    let trip = browser.leave("google", "sign-in").await;
    assert_refused(&mut browser, "github", &trip.answer(ANN)).await;
}

#[laravel::test(app = create)]
async fn a_swapped_code_is_useless(app: Application) {
    let _http = honest();
    for provider in ["google", "github"] {
        // Bo's code, stolen on its way, in Ann's own attempt. PKCE ties a code to the browser.
        let bo = Browser::new(&app).leave(provider, "sign-in").await;
        let mut thief = Browser::new(&app);
        let own = thief.leave(provider, "sign-in").await;
        let query = format!("code={}&state={}", bo.code(&bo.claims(BO)), own.get("state"));
        assert_refused(&mut thief, provider, &query).await;
    }
}

#[laravel::test(app = create)]
async fn a_reply_that_comes_too_late_is_refused(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut browser = Browser::new(&app);
    let trip = browser.leave("google", "sign-in").await;
    app.travel(10.minutes());
    assert_refused(&mut browser, "google", &trip.answer(ANN)).await;

    let trip = browser.leave("google", "sign-in").await;
    app.travel(599.seconds());
    browser
        .arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in/new-login");

    // And the question waits just as long for an answer.
    app.travel(10.minutes());
    browser.create().await.assert_redirect_to("/sign-in");
    assert_eq!(count("people").await, 0);
}

// The ID token.

#[laravel::test(app = create)]
async fn an_id_token_for_another_time_place_or_attempt_is_refused(app: Application) {
    let _http = honest();
    let now = laravel::now().timestamp().as_second();
    for (name, value) in [
        ("iss", json!("https://accounts.example.com")),
        ("iss", Value::Null),
        ("aud", json!("another-app")),
        ("aud", json!([CLIENT_ID, "another-app"])),
        ("aud", Value::Null),
        ("azp", json!("another-app")),
        ("exp", json!(now - 1)),
        ("exp", Value::Null),
        ("nonce", json!("another-attempt")),
        ("nonce", Value::Null),
        ("sub", json!("")),
        ("sub", json!("1 ")),
        ("sub", Value::Null),
    ] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 0, 0, u8::try_from(count("rate_limits").await).unwrap()].into();
        let trip = browser.leave("google", "sign-in").await;
        let mut claims = trip.claims(ANN);
        claims[name] = value;
        assert_refused(&mut browser, "google", &trip.answer_with(&claims)).await;
    }

    // An ID token that was really made for this browser, but for an earlier attempt.
    let mut browser = Browser::new(&app);
    let earlier = browser.leave("google", "sign-in").await;
    let trip = browser.leave("google", "sign-in").await;
    assert_refused(&mut browser, "google", &trip.answer_with(&earlier.claims(ANN))).await;
}

/// A token's signature isn't checked, because Google hands it to us directly (Decision 16). So one
/// from anywhere else must never be read.
#[laravel::test(app = create)]
async fn an_id_token_that_comes_through_the_browser_is_ignored(app: Application) {
    let _http = honest();
    let mut browser = Browser::new(&app);
    browser.sign_up("google", ANN).await;

    let mut attacker = Browser::new(&app);
    let trip = attacker.leave("google", "sign-in").await;
    let forged = crate::support::stand_in::id_token(&trip.claims(ANN));
    let query = format!("{}&id_token={forged}&access_token=a", trip.answer(BO));
    attacker
        .arrive("google", &query)
        .await
        .assert_redirect_to("/sign-in/new-login");
    attacker.get("/sign-in/new-login").await.assert_see(BO.email);

    let trip = attacker.leave("google", "sign-in").await;
    let query = format!("state={}&id_token={forged}", trip.get("state"));
    attacker.arrive("google", &query).await.assert_redirect_to("/account");
    assert_eq!(attacker.who().await, None);
}

// Providers that fail.

#[laravel::test(app = create)]
async fn cancelling_at_the_provider_is_fine(app: Application) {
    let mut browser = Browser::new(&app);
    browser.leave("github", "sign-in").await;
    browser
        .arrive("github", "error=access_denied&error_description=x")
        .await;
    let page = browser.get("/sign-in").await;
    assert_says(&page, "You cancelled at GitHub. Nothing has changed.");
}

#[laravel::test(app = create)]
async fn a_github_address_counts_only_when_github_says_it_is_verified(app: Application) {
    // GitHub answers who it is, but not which addresses are verified.
    let _http = client::fake()
        .with(
            "https://github.com/login/oauth/access_token",
            json!({ "access_token": "a", "token_type": "bearer" }),
        )
        .with("https://api.github.com/user/emails", 500)
        .with(
            "https://api.github.com/user",
            json!({ "id": 1, "login": "ann", "email": ANN.email }),
        );
    let mut browser = Browser::new(&app);
    let trip = browser.leave("github", "sign-in").await;
    browser
        .arrive("github", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in/new-login");
    let page = browser.get("/sign-in/new-login").await;
    assert_says(&page, "Verify your email address first");
    browser.create().await.assert_redirect_to("/sign-in/new-login");
    assert_eq!(count("people").await, 0);
}

/// <https://docs.github.com/en/rest/users/users#get-the-authenticated-user>: without `read:user` it's the
/// public profile, where the address is what the person shows to everyone, or nothing.
#[laravel::test(app = create)]
async fn github_says_who_it_is_without_the_whole_profile(app: Application) {
    let exchange = json!({ "access_token": "a", "token_type": "bearer", "scope": "user:email" });
    let http = client::fake()
        .with("https://github.com/login/oauth/access_token", exchange)
        .with(
            "https://api.github.com/user/emails",
            json!([
                { "email": "old@example.com", "primary": false, "verified": true, "visibility": null },
                { "email": "Ann@Example.com", "primary": true, "verified": true, "visibility": "private" },
            ]),
        )
        .with(
            "https://api.github.com/user",
            json!({ "id": 583_231, "login": "ann-codes", "name": "Ann", "email": "shown@example.com" }),
        )
        .prevent_stray_requests();
    let mut ann = Browser::new(&app);
    let trip = ann.leave("github", "sign-in").await;
    assert_eq!(trip.get("scope"), "user:email");
    ann.arrive("github", &trip.answer(ANN)).await;
    ann.create().await.assert_redirect_to("/account");

    let everything = format!(
        "{:?}",
        componentor_migrations::testing::rows(&db::default_connection().unwrap()).await
    );
    for kept in ["\"583231\"", "\"Ann\"", "\"ann@example.com\""] {
        // SQLite shows text in quotes of its own.
        let quoted = kept.replace('"', "'");
        assert!(everything.contains(kept) || everything.contains(&quoted), "{kept}");
    }
    for never in ["ann-codes", "shown@example.com", "old@example.com"] {
        assert!(!everything.contains(never), "{never}");
    }
    http.assert_sent(|request| {
        request.url() == "https://api.github.com/user/emails" && request.header("authorization") == Some("Bearer a")
    });
}

// Where people end up.

#[laravel::test(app = create)]
async fn people_come_back_only_to_our_own_pages(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    for (next, expected) in [
        ("/download?a=b#c", "/download?a=b#c"),
        ("https://evil.example", "/account"),
        ("//evil.example", "/account"),
        ("/\\evil.example", "/account"),
        ("/\t/evil.example", "/account"),
        ("javascript:alert(1)", "/account"),
        ("", "/account"),
    ] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 0, 0, u8::try_from(count("rate_limits").await).unwrap()].into();
        let trip = browser.leave_for("google", &[("for", "sign-in"), ("next", next)]).await;
        // Whoever changes the address on the way back changes nothing.
        let query = format!("{}&next=https://evil.example", trip.answer(ANN));
        let response = browser.arrive("google", &query).await;
        assert_eq!(response.header("location"), Some(expected), "{next:?}");

        let query: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
        let page = Browser::new(&app).get(&format!("/sign-in?next={query}")).await;
        assert!(!page.text().contains("evil"), "{next:?}");
    }
}

// The session.

#[laravel::test(app = create)]
async fn a_token_that_someone_knew_before_is_worth_nothing_after(app: Application) {
    let _http = honest();
    let mut browser = Browser::new(&app);
    let trip = browser.leave("google", "sign-in").await;
    // An attacker planted this token, or read it.
    let mut attacker = browser.clone();
    browser.arrive("google", &trip.answer(ANN)).await;
    browser.create().await;
    assert_ne!(attacker.cookie, browser.cookie);
    assert_eq!(attacker.who().await, None);
    assert_eq!(browser.who().await.as_deref(), Some(ANN.email));

    // A token of the attacker's own making is never taken over.
    let mut victim = Browser::new(&app);
    let planted = format!("{}={}", crate::support::COOKIE, "a".repeat(43));
    victim.cookie = Some(planted.clone());
    victim.sign_in("google", ANN).await;
    assert_ne!(victim.cookie, Some(planted));

    // Proving it once more gives a new token as well.
    let mut old = victim.clone();
    victim.go("google", "confirm", ANN).await.assert_redirect_to("/account");
    assert_eq!(old.who().await, None);
    assert_eq!(victim.who().await.as_deref(), Some(ANN.email));
}

#[laravel::test(app = create)]
async fn signing_in_as_someone_else_leaves_nothing_of_the_first_person(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("github", BO).await;
    let mut browser = Browser::new(&app);
    browser.sign_up("google", ANN).await;
    let mut before = browser.clone();
    browser.go("github", "sign-in", BO).await.assert_redirect_to("/account");
    assert_eq!(browser.who().await.as_deref(), Some(BO.email));
    assert_eq!(before.who().await, None);
}

#[laravel::test(app = create)]
async fn sign_out_everywhere_ends_every_session(app: Application) {
    let _http = honest();
    let mut one = Browser::new(&app);
    one.sign_up("google", ANN).await;
    let mut two = Browser::new(&app);
    two.sign_in("google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;

    let mut three = Browser::new(&app);
    three.sign_in("google", ANN).await;
    three.post("/sign-out", &[]).await.assert_redirect_to("/sign-in");
    assert_eq!((three.who().await, two.who().await.is_some()), (None, true));

    one.post("/sign-out-everywhere", &[])
        .await
        .assert_redirect_to("/sign-in");
    assert_eq!((one.who().await, two.who().await), (None, None));
    assert_eq!(bo.who().await.as_deref(), Some(BO.email));
    assert!(log().await.contains(&"signed_out_everywhere".to_owned()));
}

#[laravel::test(app = create)]
async fn a_session_of_a_person_who_is_gone_is_over(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut browser = Browser::new(&app);
    browser.sign_up("google", ANN).await;
    db::table("people").delete().await?;
    assert_eq!(browser.who().await, None);
    assert_eq!(browser.cookie, None);
    Ok(())
}

#[laravel::test(app = create)]
async fn nothing_changes_on_a_request_from_another_site(app: Application) {
    let _http = honest();
    let mut browser = Browser::new(&app);
    browser.sign_up("google", ANN).await;
    browser.connect("github", ANN).await;
    let person = person(ANN.email).await;
    let login = login_ids(person).await[0];
    let entries = log().await;
    for path in [
        "/auth/google",
        "/sign-in/new-login/create",
        "/sign-in/new-login/forget",
        "/account/data",
        "/account/delete",
        "/account/details/email",
        "/account/details/name",
        "/account/logins",
        &format!("/account/logins/{login}/remove"),
        "/sign-out",
        "/sign-out-everywhere",
    ] {
        for site in ["cross-site", "same-site", "none", ""] {
            let request = app.post(path).header("cookie", browser.cookie.as_ref().unwrap());
            request.header("sec-fetch-site", site).await.assert_forbidden();
        }
    }
    assert_eq!(browser.who().await.as_deref(), Some(ANN.email));
    assert_eq!(login_ids(person).await.len(), 2);
    assert_eq!(log().await, entries);
}

// Taking over an account through an email address.

#[laravel::test(app = create)]
async fn the_same_address_at_another_provider_opens_nothing(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    let same_address = Someone {
        id: 99,
        email: "ANN@example.com",
        ..ANN
    };

    let mut other = Browser::new(&app);
    other
        .go("github", "sign-in", same_address)
        .await
        .assert_redirect_to("/sign-in/new-login");
    let page = other.get("/sign-in/new-login").await;
    assert_says(&page, "You already have an account");
    assert_says(&page, "Sign in with Google, then connect GitHub.");
    page.assert_dont_see("Create an account")
        .assert_dont_see("Continue with GitHub");
    assert_eq!(other.who().await, None);
    // Not even by asking anyway.
    other.create().await.assert_redirect_to("/sign-in/new-login");
    other.post("/account/logins", &[]).await.assert_redirect_to("/sign-in");
    assert_eq!((count("people").await, count("identities").await), (1, 1));

    // An address that only belongs to a connected login counts too.
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.connect(
        "github",
        Someone {
            id: 5,
            email: "work@example.com",
            ..ANN
        },
    )
    .await;
    let mut other = Browser::new(&app);
    other
        .go(
            "google",
            "sign-in",
            Someone {
                id: 98,
                email: "work@example.com",
                ..ANN
            },
        )
        .await;
    assert_says(&other.get("/sign-in/new-login").await, "You already have an account");
    other.create().await.assert_redirect_to("/sign-in/new-login");
    assert_eq!(count("people").await, 1);
}

#[laravel::test(app = create)]
async fn an_unverified_address_opens_nothing_and_says_nothing(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    for provider in ["google", "github"] {
        let mut other = Browser::new(&app);
        other
            .go(
                provider,
                "sign-in",
                Someone {
                    id: 99,
                    verified: false,
                    ..ANN
                },
            )
            .await;
        let page = other.get("/sign-in/new-login").await;
        assert_says(&page, "Verify your email address first");
        // It would tell anyone who has an account here.
        page.assert_dont_see("already an account with this email address");
        other.create().await.assert_redirect_to("/sign-in/new-login");
        assert_eq!(other.who().await, None);
    }
    assert_eq!(count("people").await, 1);

    // Nor does it keep the real owner out.
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.connect(
        "github",
        Someone {
            id: 3,
            email: BO.email,
            verified: false,
            ..ANN
        },
    )
    .await;
    Browser::new(&app).sign_up("google", BO).await;
}

#[laravel::test(app = create)]
async fn a_provider_id_decides_and_not_the_address(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    // Ann changes her address at Google. It's still her account, and still her contact address here.
    let moved = Someone {
        email: "new@example.com",
        ..ANN
    };
    let mut ann = Browser::new(&app);
    ann.sign_in("google", moved).await;
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    let known: String = db::table("identities").value("email").await.unwrap().unwrap();
    assert_eq!(known, "new@example.com");

    // The same number at another provider is another person.
    let mut other = Browser::new(&app);
    other
        .go("github", "sign-in", Someone { id: ANN.id, ..BO })
        .await
        .assert_redirect_to("/sign-in/new-login");
    other.create().await;
    assert_eq!(other.who().await.as_deref(), Some(BO.email));
}

// Several logins, one account.

#[laravel::test(app = create)]
async fn i_already_have_one_signs_in_first_and_then_asks(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    let hidden = Someone {
        id: 7,
        email: "hidden@example.com",
        ..ANN
    };
    let mut browser = Browser::new(&app);
    browser.go("github", "sign-in", hidden).await;
    browser
        .go("google", "join", ANN)
        .await
        .assert_redirect_to("/sign-in/new-login");
    let page = browser.get("/sign-in/new-login").await;
    assert_says(&page, "Connect this login?");
    assert_eq!(count("identities").await, 1);
    browser
        .post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_says(&browser.get("/account/security").await, "GitHub is connected.");

    let mut later = Browser::new(&app);
    later.sign_in("github", hidden).await;
    assert_eq!(later.who().await.as_deref(), Some(ANN.email));
    assert_eq!(count("people").await, 1);
}

/// Someone leaves their own login waiting on a shared computer, and hopes that the next person
/// connects it to an account.
#[laravel::test(app = create)]
async fn a_login_left_waiting_is_not_offered_to_the_next_person(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", ANN).await;
    let mut shared = Browser::new(&app);
    shared
        .go("github", "sign-in", BO)
        .await
        .assert_redirect_to("/sign-in/new-login");
    shared.sign_in("google", ANN).await;
    shared.get("/sign-in/new-login").await.assert_redirect_to("/account");
    shared
        .post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 1);

    // "Not now" really means no.
    let mut shared = Browser::new(&app);
    shared.go("github", "sign-in", BO).await;
    shared.go("google", "join", ANN).await;
    shared
        .post("/sign-in/new-login/forget", &[])
        .await
        .assert_redirect_to("/account");
    shared
        .post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 1);
}

#[laravel::test(app = create)]
async fn a_login_of_an_account_in_use_cannot_be_connected(app: Application) {
    let _http = honest();
    let mut bo = Browser::new(&app);
    bo.sign_up("github", BO).await;
    bo.connect("google", Someone { id: 22, ..BO }).await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;

    ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
    let page = ann.get("/sign-in/new-login").await;
    assert_says(&page, "This login belongs to another account");
    page.assert_dont_see("Delete the empty account");
    for form in [&[][..], &[("delete_empty", "true")]] {
        ann.post("/account/logins", form)
            .await
            .assert_redirect_to("/sign-in/new-login");
    }

    let mut later = Browser::new(&app);
    later.sign_in("github", BO).await;
    assert_eq!(later.who().await.as_deref(), Some(BO.email));
    assert_eq!((count("people").await, count("identities").await), (2, 3));
}

#[laravel::test(app = create)]
async fn an_empty_account_can_be_replaced_after_a_question(app: Application) {
    let _http = honest();
    let mut bo = Browser::new(&app);
    bo.sign_up("github", BO).await;
    let empty = person(BO.email).await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
    let page = ann.get("/sign-in/new-login").await;
    assert_says(
        &page,
        "This login opens another account, which is empty. Delete that one and connect the login here?",
    );
    // Without the answer nothing is deleted.
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/sign-in/new-login");
    assert_eq!(count("people").await, 2);

    ann.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to("/account/security");
    for (table, left) in [("people", 1), ("accounts", 1), ("memberships", 1), ("identities", 2)] {
        assert_eq!(count(table).await, left, "{table}");
    }
    let sessions = db::table("sessions").filter(col("person_id").eq(empty)).count().await;
    assert_eq!(sessions.unwrap(), 0);
    assert_eq!(bo.who().await, None);
    let mut later = Browser::new(&app);
    later.sign_in("github", BO).await;
    assert_eq!(later.who().await.as_deref(), Some(ANN.email));

    let removed: Uuid = db::table("audit_log")
        .filter(col("action").eq("account_removed"))
        .value("target_id")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(removed, empty);
}

/// Every table with something of a person or an account in it. A new one must be added here, and to
/// `people::is_empty`: otherwise an account that holds something could be deleted as empty.
#[laravel::test(app = create)]
async fn an_account_with_anything_in_it_is_not_empty(app: Application) -> laravel::Result<()> {
    let schema = componentor_migrations::testing::schema(&db::default_connection()?).await;
    let theirs: BTreeSet<_> = schema
        .iter()
        .filter(|(_, columns)| {
            let columns = columns.join("");
            columns.contains("\"person_id\"") || columns.contains("\"account_id\"")
        })
        .map(|(table, _)| table.as_str())
        .collect();
    // A session, a log entry, a closed notice, a notice from Apple and the note about the terms aren't something to miss. Neither is a review or a complaint
    // before anyone was warned. `bans.rs`, `fair_names.rs`, `site_names.rs` and `staff.rs` have tests of their own for
    // theirs. A site has a name, so whoever has one isn't empty. Invitations, stops and searches for an owner are about an organization, and whoever belongs to one isn't empty.
    assert_eq!(
        theirs,
        BTreeSet::from([
            "accepted_terms",
            "apple_notices",
            "audit_log",
            "bans",
            "closed_notices",
            "deleted_accounts",
            "emails",
            "former_addresses",
            "hosted_sites",
            "identities",
            "invitations",
            "memberships",
            "name_cases",
            "name_complaints",
            "name_reviews",
            "owner_refusals",
            "owner_searches",
            "ownership_offers",
            "passkeys",
            "recovery_codes",
            "reserving_stops",
            "second_steps",
            "sessions",
            "site_names",
            "site_sign_ins",
            "staff",
            "unreachable_addresses"
        ])
    );

    let _http = honest();
    let bo = {
        Browser::new(&app).sign_up("github", BO).await;
        person(BO.email).await
    };
    let account: Uuid = db::table("accounts").value("id").await?.unwrap();
    let now = laravel::now().timestamp();
    let member = |account: Uuid, person: Uuid| {
        values! { account_id: account, person_id: person, role: "member", created_at: now }
    };
    let organization = uuid7();
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "Org", created_at: now })
        .await?;
    assert!(app::people::is_empty(bo).await?);

    db::table("memberships").insert(member(organization, bo)).await?;
    assert!(!app::people::is_empty(bo).await?, "a member of an organization");
    db::table("memberships")
        .filter(col("account_id").eq(account))
        .delete()
        .await?;
    assert!(!app::people::is_empty(bo).await?, "only a member of an organization");
    db::table("memberships").delete().await?;
    assert!(!app::people::is_empty(bo).await?, "no account at all");

    db::table("memberships").insert(member(account, bo)).await?;
    assert!(app::people::is_empty(bo).await?);
    db::table("memberships").insert(member(account, uuid7())).await?;
    assert!(!app::people::is_empty(bo).await?, "someone else is in it");
    Ok(())
}

#[laravel::test(app = create)]
async fn the_last_way_in_stays(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let id = person(ANN.email).await;
    let google = login_ids(id).await[0];
    let remove = |login: Uuid| format!("/account/logins/{login}/remove");
    ann.get("/account/security").await.assert_dont_see("Disconnect<");
    ann.post(&remove(google), &[])
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "That’s your only login");

    ann.connect("github", ANN).await;
    assert_eq!(login_ids(id).await.len(), 2);
    app.travel(7.days());
    ann.sign_in("google", ANN).await;
    ann.post(&remove(google), &[])
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "Google is disconnected.");
    let left = login_ids(id).await;
    assert_eq!(left.len(), 1);
    ann.post(&remove(left[0]), &[]).await;
    assert_eq!(login_ids(id).await, left);

    // The login that was removed opens nothing any more.
    let mut later = Browser::new(&app);
    later
        .go(
            "google",
            "sign-in",
            Someone {
                email: "x@example.com",
                ..ANN
            },
        )
        .await
        .assert_redirect_to("/sign-in/new-login");
}

#[laravel::test(app = create)]
async fn a_login_whose_provider_is_off_is_not_a_way_in(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", ANN).await;
    db::table("identities")
        .filter(col("provider").eq("github"))
        .update(values! { provider: "closed-down" })
        .await?;
    let id = person(ANN.email).await;
    // Ordered by the provider's name.
    let [closed, google] = login_ids(id).await[..] else {
        panic!("there are two logins")
    };
    ann.post(&format!("/account/logins/{google}/remove"), &[]).await;
    assert_eq!(login_ids(id).await.len(), 2);
    ann.post(&format!("/account/logins/{closed}/remove"), &[]).await;
    assert_eq!(login_ids(id).await, [google]);
    Ok(())
}

#[laravel::test(app = create)]
async fn nobody_can_remove_a_login_of_someone_else(app: Application) {
    let _http = honest();
    let mut bo = Browser::new(&app);
    bo.sign_up("github", BO).await;
    bo.connect("google", Someone { id: 22, ..BO }).await;
    let theirs = login_ids(person(BO.email).await).await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", ANN).await;
    for login in &theirs {
        ann.post(&format!("/account/logins/{login}/remove"), &[])
            .await
            .assert_redirect_to("/account/security");
        assert_says(&ann.get("/account/security").await, "isn’t connected to your account");
    }
    assert_eq!(login_ids(person(BO.email).await).await, theirs);
    let mut nobody = Browser::new(&app);
    nobody
        .post(&format!("/account/logins/{}/remove", theirs[0]), &[])
        .await
        .assert_redirect_to("/sign-in");
    assert_eq!(login_ids(person(BO.email).await).await, theirs);
}

#[laravel::test(app = create)]
async fn a_connection_started_by_one_person_is_not_finished_by_another(app: Application) {
    let _http = honest();
    Browser::new(&app).sign_up("google", BO).await;
    let mut browser = Browser::new(&app);
    browser.sign_up("google", ANN).await;
    let trip = browser.leave("github", "connect").await;
    // Ann leaves, and the browser goes on without her.
    browser.post("/sign-out", &[]).await;
    browser
        .arrive("github", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in?say=too-late-attempt");
    assert_eq!(count("identities").await, 2);

    // The attempt survives a change of person only if someone tampers with the session. Even then
    // it's tied to who started it.
    browser.sign_in("google", ANN).await;
    let trip = browser.leave("github", "connect").await;
    let ann = person(ANN.email).await;
    let bo = person(BO.email).await;
    db::table("people").filter(col("id").eq(ann)).delete().await.unwrap();
    browser
        .arrive("github", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account");
    assert_eq!((login_ids(bo).await.len(), login_ids(ann).await.len()), (1, 1));
}

// The fresh check.

#[laravel::test(app = create)]
async fn changing_logins_needs_proof_from_the_last_ten_minutes(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", ANN).await;
    Browser::new(&app).sign_up("github", BO).await;
    let id = person(ANN.email).await;
    let remove = format!("/account/logins/{}/remove", login_ids(id).await[0]);

    app.travel(10.minutes());
    ann.post(&remove, &[])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    ann.post("/auth/google", &[("for", "connect")])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    assert_eq!(login_ids(id).await.len(), 2);
    let page = ann.get("/account/confirm?next=/account").await;
    assert_says(&page, "Sign in again");

    // Someone at Ann's open computer can't use a login of their own.
    ann.go("github", "confirm", BO).await.assert_redirect_to("/account");
    assert_says(&ann.get("/account").await, "nothing was confirmed");
    ann.go("google", "confirm", Someone { id: 77, ..ANN })
        .await
        .assert_redirect_to("/account");
    ann.post(&remove, &[])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    let trip = ann
        .leave_for("google", &[("for", "confirm"), ("next", "/download")])
        .await;
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/download");
    app.travel(599.seconds());
    ann.post(&remove, &[]).await.assert_redirect_to("/account/security");
    assert_eq!(login_ids(id).await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_waiting_login_is_connected_only_after_a_fresh_check(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("google", ANN).await;
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    app.travel(10.minutes());
    let new = Someone {
        id: 5,
        email: "new@example.com",
        ..ANN
    };
    ann.go("github", "sign-in", new)
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/confirm?next=/sign-in/new-login");
    assert_eq!(count("identities").await, 1);
    let trip = ann
        .leave_for("google", &[("for", "confirm"), ("next", "/sign-in/new-login")])
        .await;
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 2);
}

/// The check at the start says nothing about who is at the computer when the provider answers.
#[laravel::test(app = create)]
async fn a_fresh_check_that_ends_on_the_way_is_asked_for_again(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.travel(9.minutes());
    let trip = ann.leave("github", "connect").await;
    app.travel(1.minutes());
    ann.arrive("github", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account/confirm?next=/sign-in/new-login");
    assert_eq!(count("identities").await, 1);

    // The login waits, and is connected after the check and one more question.
    let trip = ann
        .leave_for("google", &[("for", "confirm"), ("next", "/sign-in/new-login")])
        .await;
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/sign-in/new-login");
    assert_eq!(count("identities").await, 1);
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 2);
}

#[laravel::test(app = create)]
async fn a_fresh_check_does_not_make_a_session_last_longer(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    for _ in 0..14 {
        app.travel(23.hours());
        ann.go("google", "confirm", ANN).await.assert_redirect_to("/account");
        assert!(ann.who().await.is_some());
    }
    app.travel(14.hours());
    assert_eq!(ann.who().await, None);
}

#[laravel::test(app = create)]
async fn only_the_browser_that_changes_a_login_gets_a_new_token(app: Application) {
    let _http = honest();
    let (mut one, mut two) = (Browser::new(&app), Browser::new(&app));
    one.sign_up("google", ANN).await;
    two.sign_in("google", ANN).await;
    let (mut old_one, mut old_two) = (one.clone(), two.clone());
    one.connect("github", ANN).await;
    assert_eq!((one.who().await.is_some(), old_one.who().await), (true, None));
    assert!(two.who().await.is_some() && old_two.who().await.is_some());

    // And both see what changed.
    for browser in [&mut one, &mut two] {
        assert_says(&browser.get("/account/security").await, "GitHub was connected");
    }
}

// Limits.

#[laravel::test(app = create)]
async fn twenty_tries_in_ten_minutes_and_no_more(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("google", ANN).await;
    app.travel(10.minutes());

    // Starting and finishing both count.
    for _ in 0..10 {
        Browser::new(&app).sign_in("google", ANN).await;
        app.travel(10.seconds());
    }
    let mut browser = Browser::new(&app);
    for _ in 0..3 {
        let refused = browser.post("/auth/google", &[("for", "sign-in")]).await;
        refused.assert_status(429).assert_header("retry-after", "500");
        assert_says(&refused, "Please wait 9 minutes");
        browser.arrive("google", "code=a&state=b").await.assert_status(429);
    }
    // Someone else isn't held up.
    let mut other = Browser::new(&app);
    other.ip = [203, 0, 113, 7].into();
    other.sign_in("google", ANN).await;

    // The refused tries didn't count, so the first two are free again after ten minutes, and only those.
    app.travel(500.seconds());
    browser.sign_in("google", ANN).await;
    browser
        .post("/auth/google", &[("for", "sign-in")])
        .await
        .assert_status(429);
}

#[laravel::test(app = create)]
async fn limits_keep_no_address_and_forget(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let mut browser = Browser::new(&app);
    browser.ip = [203, 0, 113, 7].into();
    browser.leave("google", "sign-in").await;
    let counted_for: String = db::table("rate_limits").value("counted_for").await?.unwrap();
    assert_eq!(counted_for.len(), 64);
    use sha2::Digest;
    let plain = sha2::Sha256::digest("rate-limit\nsign-in\n203.0.113.7");
    assert_ne!(
        counted_for,
        plain.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    );

    // As long as the longest limit looks back.
    app.travel((24 * 3600 - 1).seconds());
    app.tick("rate-limits:clean-up").await?;
    assert_eq!(count("rate_limits").await, 1);
    app.travel(1.seconds());
    app.tick("rate-limits:clean-up").await?;
    assert_eq!(count("rate_limits").await, 0);
    Ok(())
}

// The log.

#[laravel::test(app = create)]
async fn the_log_says_what_happened_and_nothing_personal(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.ip = [203, 0, 113, 7].into();
    ann.sign_up("google", ANN).await;
    ann.connect("github", ANN).await;
    ann.go("google", "confirm", ANN).await;
    let github = login_ids(person(ANN.email).await).await[0];
    ann.post(&format!("/account/logins/{github}/remove"), &[]).await;
    ann.post("/sign-out-everywhere", &[]).await;
    assert_eq!(
        log().await,
        [
            "account_created",
            "confirmed",
            "login_connected",
            "login_removed",
            "signed_in",
            "signed_out_everywhere"
        ]
    );
    let database = db::default_connection()?;
    let all = componentor_migrations::testing::rows(&database).await;
    let entries = format!("{:?}", all["audit_log"]);
    assert!(entries.contains("203.0.113.7") && entries.contains("google"));
    assert!(
        !entries.contains("example.com") && !entries.contains("Ann"),
        "{entries}"
    );

    // The address goes after 30 days, and the entry after 12 months.
    let with_address = async || {
        db::table("audit_log")
            .filter(col("ip_address").is_not_null())
            .count()
            .await
            .unwrap()
    };
    for (travel, addresses, left) in [
        ((30 * 24 * 3600 - 1).seconds(), 6, 6),
        (1.seconds(), 0, 6),
        ((335 * 24 * 3600 - 1).seconds(), 0, 6),
        (1.seconds(), 0, 0),
    ] {
        app.travel(travel);
        app.tick("audit-log:clean-up").await?;
        assert_eq!((with_address().await, count("audit_log").await), (addresses, left));
    }
    Ok(())
}

// The pages.

#[laravel::test(app = create)]
async fn the_pages_load_nothing_from_outside_and_are_never_kept(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    let mut pages = vec![ann.get("/sign-in").await];
    ann.go("google", "sign-in", ANN).await;
    pages.push(ann.get("/sign-in/new-login").await);
    ann.create().await;
    pages.push(ann.get("/account").await);
    pages.push(ann.get("/account/security").await);
    pages.push(ann.get("/account/confirm").await);
    for page in &pages {
        page.assert_ok()
            .assert_header("cache-control", "no-store")
            .assert_header("x-frame-options", "DENY")
            .assert_header("referrer-policy", "same-origin")
            .assert_header(
                "content-security-policy",
                "default-src 'self'; img-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
            );
        let html = page.text();
        assert!(html.contains(r#"<meta name="robots" content="noindex">"#));
        for never in ["ga.js", "googletagmanager", "style=", "src=\"http", "href=\"http"] {
            assert!(!html.contains(never), "{never} in {html}");
        }
        // One script for passkeys, and one for the menu where there is one. Both are ours.
        let has_menu = usize::from(html.contains("<nav class=\"side\""));
        assert_eq!(html.matches("<script").count(), 1 + has_menu, "{html}");
        assert_eq!(
            html.matches("<script type=\"module\" src=\"/frame.js?v=").count(),
            has_menu
        );
        assert!(html.contains("<script src=\"/account.js?v="));
    }
    for (file, kind) in [
        ("/tokens.css", "text/css"),
        ("/parts.css", "text/css"),
        ("/frame.js", "text/javascript"),
        ("/account-pages.css", "text/css"),
        ("/account.js", "text/javascript"),
    ] {
        app.get(file)
            .await
            .assert_ok()
            .assert_header("content-type", &format!("{kind}; charset=utf-8"));
    }
    ann.get("/sign-in").await.assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn a_name_cannot_become_part_of_the_page(app: Application) {
    let _http = honest();
    let mallory = Someone {
        name: "<script>alert(1)</script>\"'>",
        ..ANN
    };
    let mut browser = Browser::new(&app);
    browser.go("google", "sign-in", mallory).await;
    let question = browser.get("/sign-in/new-login").await;
    browser.create().await;
    let account = browser.get("/account").await;
    let details = browser.get("/account/details").await;
    for page in [question, account, details] {
        assert!(!page.text().contains("<script>"));
        assert_says(&page, "&lt;script&gt;alert(1)");
    }
}
