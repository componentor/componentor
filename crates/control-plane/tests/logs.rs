//! What a sign-in leaves in the log. These tests have a program of their own, because a program can
//! have only one logger that sees everything.
extern crate componentor_control_plane as app;

mod support;

use std::cell::RefCell;
use std::io;
use std::sync::Once;

use laravel::db;
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;
use support::authenticator::{Device, code};
use support::organizations::{code_in, page_of};
use support::providers::{ANN, BO, Browser, honest};
use support::stand_in::SETTINGS;
use support::token;

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

thread_local! {
    // Each test runs on a thread of its own.
    static SAID: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct ToThisThread;

impl io::Write for ToThisThread {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        SAID.with_borrow_mut(|said| said.extend(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Everything the app and Laravel log while `run` runs, with far more details than in production.
async fn logged(run: impl AsyncFnOnce()) -> String {
    static LOGGER: Once = Once::new();
    LOGGER.call_once(|| {
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            // Its digits can be the same as those of a code.
            .without_time()
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::NEW)
            .with_writer(|| ToThisThread)
            .init();
    });
    run().await;
    String::from_utf8(SAID.take()).unwrap()
}

#[laravel::test(app = create)]
async fn a_provider_that_fails_signs_nobody_in_and_its_words_are_not_repeated(app: Application) {
    let said = logged(async || {
        for provider in ["google", "github"] {
            for reply in [
                client::response().status(500).body("SECRET"),
                client::response()
                    .status(400)
                    .json(json!({ "error": "SECRET", "error_description": "SECRET" })),
                client::response()
                    .status(302)
                    .header("location", "https://evil.example/SECRET"),
                client::response().body("<html>SECRET</html>"),
                client::response().body(""),
                client::response().json(json!(null)),
                client::response().json(json!({ "access_token": 7 })),
                client::response().json(json!({ "access_token": "SECRET", "id_token": "SECRET.SECRET.SECRET" })),
                client::response().json(json!({ "access_token": "SECRET", "id_token": "" })),
            ] {
                let http = client::fake().with("*", reply);
                let mut browser = Browser::new(&app);
                browser.ip = [10, 0, 0, u8::try_from(count("rate_limits").await).unwrap()].into();
                let trip = browser.leave(provider, "sign-in").await;
                browser
                    .arrive(provider, &trip.answer(ANN))
                    .await
                    .assert_redirect_to("/account");
                let page = browser.get("/sign-in").await;
                assert_says(&page, "answer as it should");
                page.assert_dont_see("SECRET");
                assert_eq!(browser.who().await, None);
                http.assert_not_sent(|request| request.url().contains("evil"));
            }
            let mut browser = Browser::new(&app);
            browser.leave(provider, "sign-in").await;
            browser.arrive(provider, "error=SECRET&error_description=SECRET").await;
            browser.get("/sign-in").await.assert_dont_see("SECRET");
        }
        let _http = client::fake().with("*", client::failed_connection());
        let mut browser = Browser::new(&app);
        let trip = browser.leave("google", "sign-in").await;
        browser
            .arrive("google", &trip.answer(ANN))
            .await
            .assert_redirect_to("/account");
        assert_says(&browser.get("/sign-in").await, "Please try again");
        assert_eq!(browser.who().await, None);
    })
    .await;
    assert_eq!(count("people").await, 0);
    assert!(
        said.contains("a sign-in failed: Google refused the token exchange with HTTP 500"),
        "{said}"
    );
    assert!(!said.contains("SECRET"), "{said}");
}

#[laravel::test(app = create)]
async fn a_sign_in_leaves_no_secret_in_the_log(app: Application) {
    let _http = honest();
    let mut secrets = vec![support::stand_in::CLIENT_SECRET.to_owned(), ANN.email.to_owned()];
    let said = logged(async || {
        for provider in ["google", "github"] {
            let mut browser = Browser::new(&app);
            let trip = browser.leave(provider, "sign-in").await;
            secrets.extend([trip.code(&trip.claims(ANN)), trip.get("state").to_owned()]);
            let response = browser.arrive(provider, &trip.answer(ANN)).await;
            secrets.extend([token(&response), browser.cookie.clone().unwrap()]);
            browser.create().await;
        }
    })
    .await;
    assert!(
        said.contains("GET /auth/github/callback 303"),
        "it says too little to prove anything:\n{said}"
    );
    for secret in secrets {
        assert!(!said.contains(&secret), "{secret} is in the log:\n{said}");
    }
}

/// What Apple sends, what we send it, and what others send in its name.
#[laravel::test(app = support::apple::create)]
async fn nothing_of_a_sign_in_with_apple_is_in_the_log(app: Application) {
    let mut secrets = vec![ANN.email.to_owned(), "Annabella".to_owned(), "SECRET".to_owned()];
    let said = logged(async || {
        let http = honest();
        let mut ann = Browser::new(&app);
        let trip = ann.leave("apple", "sign-in").await;
        let answer = format!("{}&user={{\"name\":{{\"firstName\":\"Annabella\"}}}}", trip.answer(ANN));
        ann.arrive("apple", &answer).await;
        ann.create().await;
        let trips = [&trip, &ann.leave("apple", "sign-in").await];
        for trip in trips {
            secrets.extend([trip.get("state").to_owned(), trip.get("nonce").to_owned()]);
            secrets.push(trip.code(&trip.claims(ANN)));
        }
        ann.arrive("apple", &format!("error=SECRET&state={}", trips[1].get("state")))
            .await;
        // An account with only this login goes in 7 days, and the permission now.
        let trip = ann.leave_for("apple", &[("for", "delete")]).await;
        ann.arrive("apple", &trip.answer(ANN)).await;
        assert_eq!(support::providers::revoked(&http).len(), 1);
        for request in http.sent() {
            secrets.extend(support::providers::form_of(&request).remove("client_secret"));
        }
        secrets.push("the refresh token of".to_owned());
        for claims in [
            support::apple::notice("consent-revoked", "SECRET-1", ANN),
            json!({ "iss": "SECRET", "aud": "x" }),
        ] {
            let signed = support::stand_in::apple_keys::signed("RS256", &claims);
            support::apple::tell_signed(&app, &signed).await;
            secrets.push(signed);
        }
    })
    .await;
    assert!(
        said.contains("POST /auth/apple/notices 200"),
        "it says too little to prove anything:\n{said}"
    );
    assert!(
        said.contains("a sign-in failed: it sent an error instead of a code"),
        "{said}"
    );
    for secret in secrets {
        assert!(!said.contains(&secret), "{secret} is in the log:\n{said}");
    }
}

/// Then it's an identifier of ours that we don't know about, or a mistake. Somebody must see which, and not whom it's about.
#[laravel::test(app = support::apple::create)]
async fn a_notice_for_somebody_else_leaves_its_audience_in_the_log(app: Application) {
    let _http = honest();
    let mut notice = support::apple::notice("account-deleted", "NOTICE-1", ANN);
    notice["aud"] = json!("example.another.app");
    notice["events"]["sub"] = json!("SOMEONE");
    notice["events"]["email"] = json!(ANN.email);
    let said = logged(async || {
        assert_eq!(support::apple::tell(&app, &notice).await, 403);
    })
    .await;
    let line = said.lines().find(|line| line.contains("isn't for APPLE_CLIENT_ID"));
    assert!(line.is_some_and(|line| line.contains("example.another.app")), "{said}");
    for secret in ["SOMEONE", "NOTICE-1", ANN.email] {
        assert!(!said.contains(secret), "{secret} is in the log:\n{said}");
    }
}

/// Anyone can send such a header, as often as they like and with anything in it.
#[laravel::test(app = create)]
async fn an_untrusted_proxy_is_said_once_without_what_it_sent(app: Application) {
    let said = logged(async || {
        app.get("/sign-in").await;
        assert!(SAID.with_borrow(|said| !String::from_utf8_lossy(said).contains("TRUSTED_PROXIES")));
        for number in 0..5 {
            for header in ["x-forwarded-for", "forwarded", "x-forwarded-host"] {
                app.get("/SECRET")
                    .with_ip([198, 51, 100, number])
                    .header(header, "203.0.113.99, SECRET")
                    .await
                    .assert_status(404);
            }
        }
    })
    .await;
    let lines: Vec<_> = said.lines().filter(|line| line.contains("TRUSTED_PROXIES")).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("WARN") && lines[0].contains("change nothing"),
        "{lines:?}"
    );
    for sent in ["SECRET", "203.0.113.99", "198.51.100."] {
        assert!(!lines[0].contains(sent), "{lines:?}");
    }
}

#[laravel::test(app = create)]
async fn a_second_step_leaves_no_secret_in_the_log(app: Application) {
    let _http = honest();
    let mut secrets = Vec::new();
    let said = logged(async || {
        let mut ann = Browser::new(&app);
        let mut phone = Device::new();
        ann.sign_up("google", ANN).await;
        ann.add_passkey(&mut phone, "Private name").await;
        let (secret, codes) = ann.turn_on().await;
        let mut browser = Browser::new(&app);
        browser.go("google", "sign-in", ANN).await;
        browser.second_step("424242").await;
        browser.second_step(&code(&secret, 1)).await;
        browser.post("/account/confirm", &[("code", &codes[0])]).await;
        let options = browser.ask("confirm").await;
        let answer = phone.answer(&options);
        browser.reply(&answer).await;
        secrets.extend([options["publicKey"]["challenge"].as_str().unwrap().to_owned()]);
        secrets.extend([answer["response"]["signature"].as_str().unwrap().to_owned()]);
        secrets.extend([code(&secret, 0), code(&secret, 1), secret, "424242".to_owned()]);
        secrets.extend(["Private name".to_owned(), browser.cookie.clone().unwrap()]);
        for code in codes {
            secrets.extend([code.replace('-', ""), code]);
        }
    })
    .await;
    assert!(said.contains("POST /sign-in/second-step 303"), "{said}");
    for secret in secrets {
        assert!(!said.contains(&secret), "{secret} is in the log:\n{said}");
    }
}

/// Whoever has the code can join (record 0003, Decision 14).
#[laravel::test(app = create)]
async fn an_invitation_leaves_no_code_in_the_log(app: Application) {
    let _http = honest();
    let mut code = String::new();
    let said = logged(async || {
        let mut ann = Browser::new(&app);
        ann.sign_up("google", ANN).await;
        let id = ann.organize("Bakers").await;
        code = code_in(&ann.invite(id, "member").await);
        let mut bo = Browser::new(&app);
        bo.sign_up("google", BO).await;
        bo.post("/invitation", &[("code", &format!("{code}x"))]).await;
        bo.join(&code).await.assert_redirect_to(page_of(id));
    })
    .await;
    assert!(!said.contains(&code), "{said}");
}
