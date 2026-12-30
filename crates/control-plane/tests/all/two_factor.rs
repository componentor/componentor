//! Attacks on two-factor sign-in, and the rules in record 0003, Decisions 18, 31 and 42 to 44.

use std::collections::BTreeSet;

use crate::support::authenticator::{Device, RECOVERY, TURN_ON, code};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::protected_long_ago;
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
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

/// Someone with two-factor sign-in on, their app's secret and their recovery codes.
async fn with_app(app: &Application, someone: Someone) -> (Browser<'_>, String, Vec<String>) {
    let mut browser = Browser::new(app);
    browser.sign_up("google", someone).await;
    let (secret, codes) = browser.turn_on().await;
    (browser, secret, codes)
}

/// Someone who has only got into the login.
async fn half(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser
        .go("google", "sign-in", someone)
        .await
        .assert_redirect_to("/sign-in/second-step");
    browser
}

const CONFIRM: &str = "/account/confirm?next=/account";

/// Every address behind a session, straight from the router, so a new one can't be forgotten.
async fn addresses(app: &Application) -> Vec<(String, String)> {
    let list = app.command("route:list").await.output().to_owned();
    let all: Vec<_> = list
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?.to_owned(), words.next()?.to_owned()))
        })
        .filter(|(_, path)| {
            path.starts_with("/account")
                || path.starts_with("/sign")
                || path.starts_with("/auth")
                || path.starts_with("/invitation")
        })
        .filter(|(_, path)| !path.ends_with(".css") && !path.ends_with(".js"))
        .map(|(method, path)| {
            let method = method.split('|').next().unwrap().to_owned();
            let id = "01970000-0000-7000-8000-000000000001";
            (
                method,
                path.replace("{id}", id)
                    .replace("{person}", id)
                    .replace("{invitation}", id),
            )
        })
        .collect();
    assert!(all.len() >= 25, "{list}");
    all
}

/// Everything in the database that a request could change, except for sessions and the counted tries.
async fn everything() -> String {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
    format!("{rows:?}")
}

// Nothing opens before the second step.

#[laravel::test(app = create)]
async fn no_address_opens_between_the_two_steps(app: Application) {
    let _http = honest();
    app.freeze_second();
    with_app(&app, ANN).await;
    let before = everything().await;
    for (number, (method, path)) in addresses(&app).await.into_iter().enumerate() {
        // Some of them end it, so each gets a new one.
        app.travel(10.minutes());
        let mut browser = half(&app, ANN).await;
        browser.ip = [10, 0, 0, u8::try_from(number).unwrap()].into();
        let form = [
            ("for", "confirm"),
            ("code", "000000"),
            ("name", "x"),
            ("reply", "{}"),
            ("delete_empty", "true"),
        ];
        let response = if method == "GET" {
            browser.get(&path).await
        } else {
            browser.post(&path, &form).await
        };
        let text = response.text();
        for secret in [
            "Overview</h1>",
            "class=\"app\"",
            "otpauth",
            "class=\"codes\"",
            "publicKey",
        ] {
            assert!(
                !text.contains(secret) || path == "/sign-in/passkey",
                "{method} {path}:\n{text}"
            );
        }
        let leads_to = response.header("location").unwrap_or_default().to_owned();
        if path.starts_with("/account") && path != "/account/passkeys/ask" {
            assert_eq!(leads_to, "/sign-in", "{method} {path}");
        }
        assert!(
            !text.contains("Sign out</button>") && browser.who().await.is_none(),
            "{method} {path} signs in"
        );
        // A wrong code is logged, and nothing else changes.
        let logged = db::table("audit_log").filter(col("action").eq("second_step_failed"));
        let tried_a_code = path == "/sign-in/second-step" && method == "POST";
        assert_eq!(
            logged.delete().await.unwrap(),
            u64::from(tried_a_code),
            "{method} {path}"
        );
        assert_eq!(everything().await, before, "{method} {path}");
    }
}

#[laravel::test(app = create)]
async fn every_provider_asks_for_the_second_step(app: Application) {
    let _http = honest();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    ann.connect("github", ANN).await;
    for (number, provider) in (1..).zip(["google", "github"]) {
        let mut browser = Browser::new(&app);
        browser
            .go(provider, "sign-in", ANN)
            .await
            .assert_redirect_to("/sign-in/second-step");
        assert_eq!(browser.who().await, None);
        // The next page may ask again, or go somewhere else first.
        browser.get("/sign-in/second-step").await.assert_ok();
        if number == 1 {
            browser
                .second_step(&code(&secret, 1))
                .await
                .assert_redirect_to("/account");
            assert_eq!(browser.who().await.as_deref(), Some(ANN.email));
        }
    }
}

/// Someone who is signed in as Bo signs in as Ann, but only halfway.
#[laravel::test(app = create)]
async fn halfway_in_nobody_else_is_signed_in(app: Application) {
    let _http = honest();
    with_app(&app, ANN).await;
    let mut browser = Browser::new(&app);
    browser.sign_up("google", BO).await;
    browser.go("google", "sign-in", ANN).await;
    assert_eq!(browser.who().await, None);
}

#[laravel::test(app = create)]
async fn a_token_from_before_either_step_is_worth_nothing_after(app: Application) {
    let _http = honest();
    let (_, secret, _) = with_app(&app, ANN).await;
    let mut ann = Browser::new(&app);
    let trip = ann.leave("google", "sign-in").await;
    let mut before = ann.clone();
    ann.arrive("google", &trip.answer(ANN)).await;
    let mut halfway = ann.clone();
    before.get("/sign-in/second-step").await.assert_redirect_to("/sign-in");
    ann.second_step(&code(&secret, 1)).await.assert_redirect_to("/account");
    assert!(ann.who().await.is_some());
    assert_eq!((before.who().await, halfway.who().await), (None, None));
    halfway.get("/sign-in/second-step").await.assert_redirect_to("/sign-in");
    let tokens = BTreeSet::from([before.cookie, halfway.cookie, ann.cookie]);
    assert_eq!(tokens.len(), 3);
}

#[laravel::test(app = create)]
async fn halfway_lasts_ten_minutes_and_ends_with_another_sign_in(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, secret, _) = with_app(&app, ANN).await;
    let mut late = half(&app, ANN).await;
    app.travel(10.minutes());
    late.second_step(&code(&secret, 0)).await.assert_redirect_to("/sign-in");
    assert_says(&late.get("/sign-in").await, "That took too long");

    for forget in ["/sign-in/second-step/forget", "/auth/github", "/sign-in/passkey"] {
        let mut browser = half(&app, ANN).await;
        browser.post(forget, &[("for", "sign-in")]).await;
        browser
            .second_step(&code(&secret, 0))
            .await
            .assert_redirect_to("/sign-in");
        assert_eq!(browser.who().await, None, "{forget}");
    }
}

/// Ann disconnects a login that someone else got into, while they look for the second step.
#[laravel::test(app = create)]
async fn a_login_that_is_removed_halfway_opens_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, codes) = with_app(&app, ANN).await;
    ann.connect("github", ANN).await;
    app.travel(7.days());
    ann.go("google", "sign-in", ANN).await;
    ann.second_step(&codes[1]).await.assert_redirect_to("/account");
    let mut thief = half(&app, ANN).await;
    let google: Uuid = db::table("identities")
        .filter(col("provider").eq("google"))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    ann.post(&format!("/account/logins/{google}/remove"), &[]).await;
    thief
        .second_step(&code(&secret, 1))
        .await
        .assert_redirect_to("/sign-in");
    thief.second_step(&codes[0]).await.assert_redirect_to("/sign-in");
    assert_eq!(thief.who().await, None);
}

#[laravel::test(app = create)]
async fn a_waiting_login_is_connected_after_both_steps(app: Application) {
    let _http = honest();
    let (_, secret, _) = with_app(&app, ANN).await;
    let mut ann = Browser::new(&app);
    let new = Someone {
        id: 5,
        email: "new@example.com",
        ..ANN
    };
    ann.go("github", "sign-in", new).await;
    ann.go("google", "join", ANN)
        .await
        .assert_redirect_to("/sign-in/second-step");
    ann.post("/account/logins", &[]).await.assert_redirect_to("/sign-in");
    assert_eq!(count("identities").await, 1);
    ann.second_step(&code(&secret, 1))
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 2);
}

#[laravel::test(app = create)]
async fn people_come_back_to_where_they_were_after_both_steps(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, secret, _) = with_app(&app, ANN).await;
    for (next, to) in [("/download", "/download"), ("https://evil.example", "/account")] {
        app.travel(30.seconds());
        let mut ann = Browser::new(&app);
        let trip = ann.leave_for("google", &[("for", "sign-in"), ("next", next)]).await;
        ann.arrive("google", &trip.answer(ANN)).await;
        ann.second_step(&code(&secret, 0)).await.assert_redirect_to(to);
    }
}

// Turning it on.

#[laravel::test(app = create)]
async fn it_turns_on_only_when_the_codes_are_saved(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    // No app and no passkey yet.
    ann.get("/account/two-factor/codes")
        .await
        .assert_redirect_to("/account/security");
    ann.post("/account/two-factor/codes", &[("code", "aaaa-aaaa-aaaa")])
        .await
        .assert_redirect_to("/account/two-factor/codes");

    // A wrong first code.
    let secret = ann.scan().await;
    for wrong in ["", "000", "abcdef", &code(&secret, 9), &code(&secret, -9)] {
        ann.post("/account/two-factor/app", &[("code", wrong)])
            .await
            .assert_redirect_to("/account/two-factor/app");
    }
    ann.get("/account/two-factor/codes")
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(ann.scan().await, secret, "the QR code changed under their hands");
    ann.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account/two-factor/codes");

    let codes = ann.see_codes(TURN_ON).await;
    assert_eq!(codes.len(), 10);
    for wrong in ["", "aaaa-aaaa-aaaa", &codes[0][..13]] {
        ann.post("/account/two-factor/codes", &[("code", wrong)])
            .await
            .assert_redirect_to("/account/two-factor/codes");
    }
    // Until now nothing asks for a second step, so nobody can be locked out halfway.
    assert_eq!((count("second_steps").await, count("recovery_codes").await), (0, 0));
    Browser::new(&app).sign_in("google", ANN).await;

    assert_eq!(ann.save_codes(TURN_ON).await, codes);
    assert_eq!((count("second_steps").await, count("recovery_codes").await), (1, 10));
    assert_says(&ann.get("/account/security").await, "Two-factor sign-in was turned on");
    // The code that they typed to show that they have them isn't used up.
    let mut other = half(&app, ANN).await;
    other.second_step(&codes[3]).await.assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn a_setup_that_is_never_finished_is_forgotten(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.travel(5.minutes());
    ann.go("google", "confirm", ANN).await;
    let secret = ann.scan().await;
    app.travel(5.minutes());
    ann.go("google", "confirm", ANN).await;
    app.travel(5.minutes());
    ann.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account/two-factor/app");
    assert_ne!(ann.scan().await, secret);
    assert_eq!(count("second_steps").await, 0);
}

#[laravel::test(app = create)]
async fn a_passkey_alone_can_be_the_second_step(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    let mut phone = Device::new();
    ann.sign_up("google", ANN).await;
    ann.add_passkey(&mut phone, "Phone").await;
    ann.save_codes(TURN_ON).await;
    let mut browser = half(&app, ANN).await;
    browser
        .get("/sign-in/second-step")
        .await
        .assert_dont_see("Authenticator app")
        .assert_see("Use a recovery code");
    browser
        .use_passkey(&phone, "second-step")
        .await
        .assert_redirect_to("/account");
    // An app can come later, and doesn't touch the codes.
    let secret = ann.scan().await;
    ann.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("recovery_codes").await, 10);
    half(&app, ANN)
        .await
        .second_step(&code(&secret, 1))
        .await
        .assert_redirect_to("/account");
}

// Codes from the app.

#[laravel::test(app = create)]
async fn an_app_code_works_once_and_only_now(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, secret, _) = with_app(&app, ANN).await;
    let (_, bos, _) = with_app(&app, BO).await;
    let tries = async |code: &str, ip: u8| {
        let mut browser = half(&app, ANN).await;
        browser.ip = [10, 0, 0, ip].into();
        browser.second_step(code).await;
        browser.who().await.is_some()
    };
    // The one that turned it on is used up.
    assert!(!tries(&code(&secret, 0), 1).await);
    app.travel(10.minutes());
    // Clocks differ a little, but not a lot.
    assert!(!tries(&code(&secret, -2), 2).await);
    assert!(!tries(&code(&secret, 2), 2).await);
    assert!(tries(&code(&secret, 0), 2).await);
    assert!(!tries(&code(&secret, 0), 2).await);
    // Not one from before it either.
    assert!(!tries(&code(&secret, -1), 2).await);
    app.travel(10.minutes());
    assert!(tries(&code(&secret, 1), 3).await);
    assert!(!tries(&code(&secret, 0), 3).await && !tries(&code(&secret, 1), 3).await);
    assert!(!tries(&code(&bos, 0), 3).await);
    app.travel(60.seconds());
    let spaced = code(&secret, 0);
    assert!(tries(&format!(" {} {}", &spaced[..3], &spaced[3..]), 4).await);

    // The same rules for a fresh check, with the same count of what was used.
    app.travel(10.minutes());
    let mut ann = half(&app, ANN).await;
    ann.second_step(&code(&secret, 0)).await.assert_redirect_to("/account");
    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to(CONFIRM);
    ann.post(
        "/account/confirm",
        &[("code", &code(&secret, 1)), ("next", "/download")],
    )
    .await
    .assert_redirect_to("/download");
}

#[laravel::test(app = create)]
async fn another_app_ends_the_first_one(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, old, codes) = with_app(&app, ANN).await;
    let new = ann.scan().await;
    assert_ne!(new, old);
    ann.post("/account/two-factor/app", &[("code", &code(&new, 0))])
        .await
        .assert_redirect_to("/account/security");
    // It goes there too when nothing has changed.
    assert_says(&ann.get("/account/security").await, "Your authenticator app is ready.");
    app.travel(1.minutes());
    // Of a million codes, three are right at any time. By chance, that of the old app can be one of them.
    while [-1, 0, 1].map(|at| code(&new, at)).contains(&code(&old, 0)) {
        app.travel(30.seconds());
    }
    let mut browser = half(&app, ANN).await;
    browser.second_step(&code(&old, 0)).await;
    assert_eq!(browser.who().await, None);
    browser.second_step(&code(&new, 0)).await.assert_redirect_to("/account");
    half(&app, ANN)
        .await
        .second_step(&codes[0])
        .await
        .assert_redirect_to("/account");
}

// Recovery codes.

#[laravel::test(app = create)]
async fn a_recovery_code_works_once_however_it_is_typed(app: Application) {
    let _http = honest();
    let (mut ann, _, codes) = with_app(&app, ANN).await;
    let (_, _, bos) = with_app(&app, BO).await;
    let typed = codes[0].to_uppercase().replace('-', " ");
    let mut first = half(&app, ANN).await;
    first.second_step(&bos[0]).await;
    assert_eq!(first.who().await, None);
    first.second_step(&typed).await.assert_redirect_to("/account");
    assert_says(&first.get("/account").await, "You have 9 left");
    let mut second = half(&app, ANN).await;
    second.second_step(&codes[0]).await;
    assert_eq!(second.who().await, None);
    assert_eq!(logged("recovery_code_used").await, 1);
    assert_says(&ann.get("/account/security").await, "A recovery code was used");
    // It's good for a fresh check too.
    ann.post("/account/confirm", &[("code", &codes[1])])
        .await
        .assert_redirect_to("/account");
    assert_says(&ann.get("/account/security").await, "8 of 10 left");
}

#[laravel::test(app = create)]
async fn new_recovery_codes_end_the_old_ones(app: Application) {
    let _http = honest();
    let (mut ann, _, old) = with_app(&app, ANN).await;
    half(&app, ANN).await.second_step(&old[0]).await;
    // Looking at new ones changes nothing yet.
    let new = ann.see_codes(RECOVERY).await;
    let mut browser = half(&app, ANN).await;
    browser.second_step(&new[1]).await;
    assert_eq!(browser.who().await, None);
    browser.second_step(&old[1]).await.assert_redirect_to("/account");

    ann.save_codes(RECOVERY).await;
    assert_eq!(count("recovery_codes").await, 10);
    let mut browser = half(&app, ANN).await;
    browser.second_step(&old[2]).await;
    assert_eq!(browser.who().await, None);
    browser.second_step(&new[2]).await.assert_redirect_to("/account");
    assert_eq!(logged("recovery_codes_replaced").await, 1);
}

// Guessing.

#[laravel::test(app = create)]
async fn guessing_stops_after_five_and_does_not_lock_the_owner_out(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut phone = Device::new();
    let (mut ann, secret, codes) = with_app(&app, ANN).await;
    ann.add_passkey(&mut phone, "Phone").await;
    app.travel(10.minutes());

    // Someone with Ann's Google guesses, each time from another address and in another browser.
    for number in 0..8 {
        let mut thief = half(&app, ANN).await;
        thief.ip = [10, 0, 1, number].into();
        let answer = thief.second_step("000000").await;
        assert_eq!(answer.status(), if number < 5 { 303 } else { 429 }, "try {number}");
        // The right code doesn't help any more either.
        if number >= 5 {
            thief.second_step(&code(&secret, 0)).await.assert_status(429);
            thief.second_step(&codes[0]).await.assert_status(429);
            assert_eq!(thief.who().await, None);
        }
    }

    // Ann can still throw them out, where she's signed in, and sign in with her passkey.
    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account");
    Browser::new(&app)
        .use_passkey(&phone, "sign-in")
        .await
        .assert_redirect_to("/account");
    half(&app, ANN)
        .await
        .use_passkey(&phone, "second-step")
        .await
        .assert_redirect_to("/account");

    // And with a code after ten minutes.
    app.travel(10.minutes());
    half(&app, ANN)
        .await
        .second_step(&code(&secret, 0))
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn a_stranger_without_a_login_uses_up_nothing_of_anyone(app: Application) {
    let _http = honest();
    let (_, secret, _) = with_app(&app, ANN).await;
    let before = count("rate_limits").await;
    let mut stranger = Browser::new(&app);
    for _ in 0..10 {
        stranger
            .second_step("000000")
            .await
            .assert_redirect_to("/sign-in?say=too-late-second-step");
        stranger
            .post("/account/confirm", &[("code", "000000")])
            .await
            .assert_redirect_to("/sign-in");
    }
    assert_eq!(count("rate_limits").await, before);
    half(&app, ANN)
        .await
        .second_step(&code(&secret, 1))
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn guessing_in_a_fresh_check_stops_after_five_too(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    app.travel(10.minutes());
    for number in 0..6 {
        ann.ip = [10, 0, 1, number].into();
        let answer = ann.post("/account/confirm", &[("code", "000000")]).await;
        assert_eq!(answer.status(), if number < 5 { 303 } else { 429 }, "try {number}");
    }
    // Someone at Ann's open computer can't keep Ann from signing in elsewhere.
    half(&app, ANN)
        .await
        .second_step(&code(&secret, 0))
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn codes_have_a_limit_for_each_address_over_all_accounts(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut tried = 0;
    for id in 100..106_u8 {
        let email: &'static str = format!("{id}@example.com").leak();
        let someone = Someone {
            id: id.into(),
            email,
            ..ANN
        };
        // Each signs in from an address of their own, and the codes are all tried from one.
        let mut thief = Browser::new(&app);
        thief.ip = [10, 0, 0, id].into();
        thief.sign_up("google", someone).await;
        thief.turn_on().await;
        thief.go("google", "sign-in", someone).await;
        thief.ip = [203, 0, 113, 7].into();
        for _ in 0..4 {
            let answer = thief.second_step("000000").await;
            assert_eq!(answer.status(), if tried < 20 { 303 } else { 429 }, "try {tried}");
            tried += 1;
        }
        app.travel(1.seconds());
    }
}

/// A code that is wrong now, and in the half-minutes around it.
fn wrong(secret: &str) -> String {
    let right: Vec<_> = (-2..=2).map(|half_minutes| code(secret, half_minutes)).collect();
    let wrong = (1..7)
        .map(|number| format!("{number:06}"))
        .find(|wrong| !right.contains(wrong));
    wrong.unwrap()
}

/// Six times five wrong codes, ten minutes apart: as many as there may be in a day.
async fn guess_for_an_hour(app: &Application, secret: &str) {
    for _ in 0..6 {
        app.travel(10.minutes());
        let mut thief = half(app, ANN).await;
        thief.ip = [203, 0, 113, 7].into();
        for _ in 0..5 {
            thief
                .second_step(&wrong(secret))
                .await
                .assert_redirect_to("/sign-in/second-step");
            assert_says(&thief.get("/sign-in/second-step").await, "That code isn’t right");
        }
    }
    app.travel(10.minutes());
}

/// Someone who keeps a stolen login can't guess slowly for ever, and can't lock the owner out either.
#[laravel::test(app = create)]
async fn thirty_wrong_app_codes_pause_only_the_app(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut phone = Device::new();
    let (mut ann, secret, codes) = with_app(&app, ANN).await;
    ann.add_passkey(&mut phone, "Phone").await;
    guess_for_an_hour(&app, &secret).await;

    let mut browser = half(&app, ANN).await;
    let page = browser.get("/sign-in/second-step").await;
    assert_says(&page, "Codes from your app are paused");
    assert_says(&page, "Your passkey and your recovery codes still work.");
    assert_says(&page, "in 23 hours");
    page.assert_dont_see("The 6 digits");

    // Not even the right one is checked, so it's still good for the fresh check below. And these tries use
    // up nothing: a recovery code works after more than five of them.
    let before = count("rate_limits").await;
    for _ in 0..7 {
        browser
            .second_step(&code(&secret, 0))
            .await
            .assert_redirect_to("/sign-in/second-step");
        assert_says(&browser.get("/sign-in/second-step").await, "we didn’t check that one");
    }
    assert_eq!((count("rate_limits").await, browser.who().await), (before, None));
    browser.second_step(&codes[0]).await.assert_redirect_to("/account");
    assert!(browser.who().await.is_some());
    half(&app, ANN)
        .await
        .use_passkey(&phone, "second-step")
        .await
        .assert_redirect_to("/account");
    // Where Ann is signed in, the app works: that's counted apart.
    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account");

    // The first five were an hour and ten minutes ago.
    app.travel((23 * 60 - 10).minutes());
    let mut late = half(&app, ANN).await;
    assert_says(&late.get("/sign-in/second-step").await, "in 1 hour.");
    app.travel(10.minutes());
    late = half(&app, ANN).await;
    late.get("/sign-in/second-step").await.assert_dont_see("are paused");
    late.second_step(&code(&secret, 0)).await.assert_redirect_to("/account");
}

/// The short limit still holds for recovery codes while the app is paused.
#[laravel::test(app = create)]
async fn recovery_codes_keep_their_own_limit_while_the_app_is_paused(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, secret, codes) = with_app(&app, ANN).await;
    guess_for_an_hour(&app, &secret).await;
    let mut browser = half(&app, ANN).await;
    assert_says(
        &browser.get("/sign-in/second-step").await,
        "Your recovery codes still work.",
    );
    for _ in 0..5 {
        browser
            .second_step("aaaa-aaaa-aaaa")
            .await
            .assert_redirect_to("/sign-in/second-step");
    }
    browser.second_step(&codes[0]).await.assert_status(429);
    app.travel(9.minutes());
    browser.second_step(&codes[0]).await.assert_status(429);
    app.travel(1.minutes());
    half(&app, ANN)
        .await
        .second_step(&codes[0])
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn the_fresh_check_pauses_the_app_too(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, codes) = with_app(&app, ANN).await;
    for _ in 0..6 {
        app.travel(10.minutes());
        for _ in 0..5 {
            ann.post("/account/confirm", &[("code", &wrong(&secret))])
                .await
                .assert_redirect_to(CONFIRM);
        }
    }
    app.travel(10.minutes());
    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to(CONFIRM);
    assert_says(&ann.get(CONFIRM).await, "Codes from your app are paused");
    // Signing in is counted apart.
    half(&app, ANN)
        .await
        .second_step(&code(&secret, 0))
        .await
        .assert_redirect_to("/account");
    ann.post("/account/confirm", &[("code", &codes[0])])
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn right_codes_never_pause_the_app(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    for number in 0..35 {
        app.travel(3.minutes());
        ann.post("/account/confirm", &[("code", &code(&secret, 0))])
            .await
            .assert_redirect_to("/account");
        assert_eq!(logged("confirmed").await, number + 1);
    }
    // But a right code that was used before is a wrong one.
    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to(CONFIRM);
    assert_eq!(logged("confirm_failed").await, 1);
}

/// A try that one limit refuses counts for no other.
#[laravel::test(app = create)]
async fn a_refused_try_uses_up_no_other_limit(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, secret, _) = with_app(&app, ANN).await;
    let mut thief = half(&app, ANN).await;
    for _ in 0..5 {
        thief.second_step(&wrong(&secret)).await;
    }
    let before = count("rate_limits").await;
    for code in [wrong(&secret), "aaaa-aaaa-aaaa".to_owned()] {
        thief.second_step(&code).await.assert_status(429);
        assert_eq!(count("rate_limits").await, before);
    }
}

// What the owner sees of it.

#[laravel::test(app = create)]
async fn the_owner_sees_that_someone_got_past_a_login(app: Application) -> laravel::Result<()> {
    let _http = honest();
    // The page counts days, so neither round of guesses may go past midnight.
    app.travel_to("2027-03-01T08:00:00Z".parse::<Timestamp>()?);
    let mut phone = Device::new();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    ann.add_passkey(&mut phone, "Phone").await;
    ann.connect("github", ANN).await;
    for path in ["/account", "/account/security"] {
        ann.get(path).await.assert_dont_see("Someone got past");
    }
    guess_for_an_hour(&app, &secret).await;
    app.travel(24.hours());
    guess_for_an_hour(&app, &secret).await;

    // Sixty wrong codes, but at most ten entries in any 24 hours, and one line on the page.
    let failed = logged("second_step_failed").await;
    assert!((20..=21).contains(&failed), "{failed}");
    // Too long ago for the browser that Ann had.
    let mut ann = Browser::new(&app);
    ann.use_passkey(&phone, "sign-in").await;
    // The first page has it for a week, and the other for a month.
    ann.get("/account")
        .await
        .assert_see("Someone got past your Google login");
    let page = ann.get("/account/security").await;
    let text = page.text();
    assert_eq!(text.matches("Someone got past your").count(), 1, "{text}");
    assert_says(
        &page,
        "Someone got past your Google login, but not past the second step</b>, on 2 days.",
    );
    assert_says(&page, "Change its password at Google");
    assert_says(&page, "GitHub was connected:");
    assert_says(&page, "Two-factor sign-in was turned on:");

    // Another login gets a line of its own, however often the first was used today.
    let mut thief = Browser::new(&app);
    thief.go("github", "sign-in", ANN).await;
    thief.second_step("").await;
    assert_says(&ann.get("/account").await, "Someone got past your GitHub login");
    assert_says(
        &ann.get("/account/security").await,
        "Someone got past your GitHub login",
    );

    // Nothing that was typed is in the log.
    let all = componentor_migrations::testing::rows(&db::default_connection()?).await;
    let log = format!("{:?}", all["audit_log"]);
    assert!(!log.contains(&wrong(&secret)), "{log}");

    app.travel((30 * 24).hours());
    let mut ann = half(&app, ANN).await;
    ann.second_step(&code(&secret, 0)).await.assert_redirect_to("/account");
    for path in ["/account", "/account/security"] {
        ann.get(path).await.assert_dont_see("Someone got past");
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn the_owner_sees_a_failed_passkey_and_a_failed_fresh_check(app: Application) {
    let _http = honest();
    let mut phone = Device::new();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    ann.add_passkey(&mut phone, "Phone").await;
    let mut stranger = phone.clone();
    stranger.site = "evil.example".to_owned();
    // Signing in with only a passkey says nothing about whose login someone has.
    Browser::new(&app).use_passkey(&stranger, "sign-in").await;
    assert_eq!(logged("second_step_failed").await, 0);
    half(&app, ANN).await.use_passkey(&stranger, "second-step").await;
    assert_eq!(logged("second_step_failed").await, 1);
    ann.use_passkey(&stranger, "confirm").await;
    ann.post("/account/confirm", &[("code", &wrong(&secret))]).await;
    assert_eq!(logged("confirm_failed").await, 2);
    let page = ann.get("/account/security").await;
    assert_says(&page, "Someone got past your Google login");
    assert_says(&page, "Someone at a browser where you’re signed in couldn’t show");
    assert_eq!(page.text().matches("Someone at a browser").count(), 1);
}

// What a stolen database is worth.

#[laravel::test(app = create)]
async fn a_leaked_database_gives_no_second_step(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (_, secret, codes) = with_app(&app, ANN).await;
    let all = componentor_migrations::testing::rows(&db::default_connection()?).await;
    let all = format!("{all:?}").to_lowercase();
    use sha2::Digest;
    let plain = |text: &str| -> String {
        let hash = sha2::Sha256::digest(text);
        hash.iter().map(|byte| format!("{byte:02x}")).collect()
    };
    assert!(!all.contains(&secret.to_lowercase()));
    for code in &codes {
        let short = code.replace('-', "");
        for form in [code.clone(), short.clone(), plain(code), plain(&short)] {
            assert!(!all.contains(&form), "{form}");
        }
    }

    // What is stored depends on the app key, so with any other key there's nothing to compare a guess with.
    let id = person(ANN.email).await;
    let hashes: Vec<String> = db::table("recovery_codes").pluck("code_hash").await?;
    let guess = |key: &[u8]| {
        use hmac::{Hmac, KeyInit, Mac};
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key).unwrap();
        mac.update(format!("recovery-code {id}\n{}", codes[0].replace('-', "")).as_bytes());
        let hash = mac.finalize().into_bytes();
        hash.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let ours = Encrypter::from_config(&laravel::config::config().app)?;
    let other = app::testing::configure()
        .with_env("APP_KEY", Encrypter::generate_key(Cipher::Aes256Gcm))
        .create();
    let theirs = other
        .scope(async || Encrypter::from_config(&laravel::config::config().app).unwrap())
        .await;
    assert!(
        hashes.contains(&guess(ours.key())),
        "the test makes the hash in another way"
    );
    assert!(!hashes.contains(&guess(theirs.key())));
    let sealed: String = db::table("second_steps").value("app_secret").await?.unwrap();
    let (_, sealed) = sealed.split_once(':').unwrap();
    assert!(ours.decrypt_string(sealed).is_ok() && theirs.decrypt_string(sealed).is_err());
    Ok(())
}

/// Whoever can write to the database still can't give Ann a secret or a code they know.
#[laravel::test(app = create)]
async fn a_secret_or_code_moved_to_someone_else_is_worthless(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (_, _, _) = with_app(&app, ANN).await;
    let (_, bos, codes) = with_app(&app, BO).await;
    let (ann, bo) = (person(ANN.email).await, person(BO.email).await);
    let row = |id: Uuid| db::table("second_steps").filter(col("person_id").eq(id));
    let sealed: String = row(bo).value("app_secret").await?.unwrap();
    db::table("recovery_codes")
        .filter(col("person_id").eq(ann))
        .delete()
        .await?;
    db::table("recovery_codes")
        .filter(col("person_id").eq(bo))
        .update(values! { person_id: ann })
        .await?;
    let mut thief = half(&app, ANN).await;
    thief
        .second_step(&codes[0])
        .await
        .assert_redirect_to("/sign-in/second-step");
    assert_eq!(thief.who().await, None);
    row(ann).update(values! { app_secret: sealed }).await?;
    thief.second_step(&code(&bos, 1)).await.assert_status(500);
    assert_eq!(thief.who().await, None);
    Ok(())
}

// Turning it off, and changes in general.

#[laravel::test(app = create)]
async fn every_change_needs_a_fresh_second_step(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, _) = with_app(&app, ANN).await;
    ann.connect("github", ANN).await;
    app.travel(10.minutes());
    // Signing in with a login again isn't enough.
    ann.post("/auth/google", &[("for", "confirm")])
        .await
        .assert_redirect_to(CONFIRM);
    let before = everything().await;
    let harmless = [
        "/account",
        "/account/security",
        "/account/organizations",
        // Only for someone who is blocked. `bans.rs` walks through every address as one.
        "/account/blocked",
        "/account/blocked/appeal",
        "/account/confirm",
        // A name opens nothing.
        "/account/details",
        "/account/details/name",
        // Whoever has only a login must be able to stop a deletion.
        "/account/keep",
        "/account/logins",
        "/account/passkeys/ask",
        // It only tells our supplier of emails to try again.
        "/account/reachable",
    ];
    // In an organization, these are about its owners, the rule about two-factor sign-in, and deleting it. What
    // concerns a member who is an owner is in `organizations.rs`: who that is, isn't in the address.
    let needs_it = ["/two-factor", "/delete", "/ownership"];
    // A notice says the same to everyone. Reserving a name and taking one back give nothing away. Releasing one does. And whoever has only a login must be
    // able to answer a warning in time.
    let is_harmless = |path: &str| {
        harmless.contains(&path)
            || path.starts_with("/account/names") && !path.ends_with("/release")
            || path.starts_with("/account/organizations") && !needs_it.iter().any(|end| path.ends_with(end))
            || path.starts_with("/account/cases/")
            || path.starts_with("/account/notices")
    };
    for (method, path) in addresses(&app).await {
        if !path.starts_with("/account") || is_harmless(&path) {
            continue;
        }
        let answer = if method == "GET" {
            ann.get(&path).await
        } else {
            ann.post(&path, &[("code", &code(&secret, 0))]).await
        };
        let to = answer.header("location").unwrap_or_default();
        assert!(
            to.starts_with("/account/confirm?next=/account"),
            "{method} {path}: {to}"
        );
        assert_eq!(everything().await, before, "{method} {path}");
    }
    ann.post("/auth/github", &[("for", "connect")])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");

    ann.post("/account/confirm", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to("/account");
    let (mut old, mut other) = (ann.clone(), half(&app, ANN).await);
    ann.post("/account/two-factor/off", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!((count("second_steps").await, count("recovery_codes").await), (0, 0));
    assert_eq!(old.who().await, None, "the token from before still works");
    // Codes are worth nothing now, also to whoever was halfway.
    other.second_step(&code(&secret, 1)).await;
    assert_eq!(other.who().await, None);
    Browser::new(&app).sign_in("google", ANN).await;
    assert_says(&ann.get("/account/security").await, "Two-factor sign-in was turned off");
}

#[laravel::test(app = create)]
async fn while_it_is_on_a_second_step_is_always_left(app: Application) {
    let _http = honest();
    let (mut ann, _, _) = with_app(&app, ANN).await;
    ann.post("/account/two-factor/app/remove", &[]).await;
    assert_eq!(logged("app_removed").await, 0);
    assert_says(&ann.get("/account/security").await, "you’d have no second step");

    ann.add_passkey(&mut Device::new(), "Phone").await;
    ann.post("/account/two-factor/app/remove", &[]).await;
    assert_eq!(logged("app_removed").await, 1);
    let sealed: Option<Option<String>> = db::table("second_steps").value("app_secret").await.unwrap();
    assert_eq!(sealed.flatten(), None);

    let id: Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    let remove = format!("/account/passkeys/{id}/remove");
    ann.post(&remove, &[]).await;
    assert_eq!(count("passkeys").await, 1);
    assert_says(&ann.get("/account/security").await, "you’d have no second step");
    ann.post("/account/two-factor/off", &[]).await;
    assert_eq!(count("passkeys").await, 1);
    ann.post(&remove, &[]).await;
    assert_eq!(count("passkeys").await, 0);
}

// Accounts.

#[laravel::test(app = create)]
async fn an_account_with_a_passkey_or_second_step_is_not_empty(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut phone = Device::new();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("github", BO).await;
    let id = person(BO.email).await;
    assert!(app::people::is_empty(id).await?);
    bo.add_passkey(&mut phone, "Phone").await;
    assert!(!app::people::is_empty(id).await?);
    ann.connect("github", BO).await.assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[("delete_empty", "true")]).await;
    assert_eq!((count("people").await, count("passkeys").await), (2, 1));

    let passkey: Uuid = db::table("passkeys").value("id").await?.unwrap();
    bo.post(&format!("/account/passkeys/{passkey}/remove"), &[]).await;
    assert!(app::people::is_empty(id).await?);
    bo.turn_on().await;
    assert!(!app::people::is_empty(id).await?);
    Ok(())
}

/// `people::delete`, for every table that names a person. A new table must have a row here.
#[laravel::test(app = create)]
async fn nothing_of_a_deleted_person_stays(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut phones = Vec::new();
    for someone in [ANN, BO] {
        let (mut browser, _, _) = with_app(&app, someone).await;
        let mut phone = Device::new();
        browser.add_passkey(&mut phone, "Phone").await;
        browser.connect("github", someone).await;
        phones.push(phone);
    }
    let (ann, bo) = (person(ANN.email).await, person(BO.email).await);
    let schema = componentor_migrations::testing::schema(&db::default_connection()?).await;
    // The log stays, and so does a block, for a while. `bans.rs` has its rules, and `deleted.rs` those of the ID.
    let stays = ["audit_log", "bans", "deleted_accounts"];
    for (person, phone) in [ann, bo].into_iter().zip(&phones) {
        // They said no to owning somebody else's organization, and used an invitation to it.
        let now = laravel::now().timestamp();
        db::table("owner_refusals")
            .insert(values! { account_id: uuid7(), person_id: person })
            .await?;
        // Asked by the version before this one.
        db::table("ownership_offers")
            .insert(values! {
                account_id: uuid7(), person_id: person, offered_by: uuid7(), offered_at: now, expires_at: now,
            })
            .await?;
        for (invited_by, used_by) in [(person, uuid7()), (uuid7(), person)] {
            db::table("invitations")
                .insert(values! {
                    id: uuid7(), account_id: uuid7(), role: "admin", code_hash: uuid7().to_string(),
                    invited_by: invited_by, created_at: now, expires_at: now, used_by: used_by, used_at: now,
                })
                .await?;
        }
        protected_long_ago(person).await;
        app.command(&format!("staff:add {person} --by Test"))
            .await
            .assert_successful();
        // That signed them out.
        let mut browser = Browser::new(&app);
        browser
            .use_passkey(phone, "sign-in")
            .await
            .assert_redirect_to("/account");
        let now = laravel::now().timestamp();
        db::table("closed_notices")
            .insert(values! { notice_id: uuid7(), person_id: person, closed_at: now })
            .await?;
        db::table("apple_notices")
            .insert(values! {
                notice: uuid7().to_string(), person_id: person, login_id: uuid7(), what: "email-disabled",
                happened_at: now, heard_at: now,
            })
            .await?;
        db::table("site_sign_ins")
            .insert(values! {
                id: uuid7(), code_hash: uuid7().to_string(), site_id: uuid7(), person_id: person, challenge: "x",
                expires_at: now,
            })
            .await?;
        db::table("former_addresses")
            .insert(values! { person_id: person, address: "old@example.com", until: now })
            .await?;
        db::table("unreachable_addresses")
            .insert(values! { person_id: person, address: "old@example.com", since: now })
            .await?;
        db::table("emails")
            .insert(values! {
                id: uuid7(), person_id: person, address: "old@example.com", kind: "changes", content: "[]",
                can_wait: false, made_at: now, send_at: now, until: now,
            })
            .await?;
    }
    let theirs: Vec<_> = schema
        .iter()
        .filter(|(table, columns)| !stays.contains(&table.as_str()) && columns.join("").contains("\"person_id\""))
        .map(|(table, _)| table.as_str())
        .collect();
    let of = async |table: &str, person: Uuid| {
        let rows = db::table(table).filter(col("person_id").eq(person)).count();
        rows.await.unwrap()
    };
    let mut before = Vec::new();
    for table in &theirs {
        assert!(of(table, ann).await > 0, "the test puts nothing of Ann's in {table}");
        before.push(of(table, bo).await);
    }
    app::people::delete(ann).await?;
    for (table, before) in theirs.iter().zip(before) {
        assert_eq!((of(table, ann).await, of(table, bo).await), (0, before), "{table}");
    }
    assert_eq!((count("people").await, count("accounts").await), (1, 1));
    // Those that Bo made or used.
    assert_eq!(count("invitations").await, 2);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_log_says_what_happened_without_a_code_or_name(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (mut ann, secret, codes) = with_app(&app, ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Private name").await;
    app.travel(1.minutes());
    let mut browser = half(&app, ANN).await;
    browser.second_step(&code(&secret, 0)).await;
    browser.post("/account/confirm", &[("code", &codes[0])]).await;
    Browser::new(&app).use_passkey(&phone, "sign-in").await;
    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    for (action, with) in [
        ("second_step_passed", "app"),
        ("confirmed", "recovery_code"),
        ("signed_in", "passkey"),
        ("signed_in", "google"),
    ] {
        let found = db::table("audit_log")
            .filter(col("action").eq(action) & col("provider").eq(with))
            .count()
            .await?;
        assert!(found >= 1, "{action} with {with}");
        entries.push((action.to_owned(), Some(with.to_owned())));
    }
    let by = By {
        person: person(ANN.email).await,
        ip: [127, 0, 0, 1].into(),
    };
    let shown = app::audit::changes(by.person).await?;
    assert_eq!(shown.len(), 4, "{shown:?}");
    let all = componentor_migrations::testing::rows(&db::default_connection()?).await;
    let log = format!("{:?}", all["audit_log"]);
    for never in [secret.as_str(), &codes[0], "Private name", ANN.email] {
        assert!(!log.contains(never), "{never} in {log}");
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn the_new_pages_are_never_kept_and_load_only_our_own_script(app: Application) {
    let _http = honest();
    let (mut ann, _, _) = with_app(&app, ANN).await;
    let mut pages = vec![
        ann.get("/account").await,
        ann.get("/account/security").await,
        ann.get("/account/confirm").await,
        ann.get("/account/passkeys/new").await,
        ann.get("/account/two-factor/app").await,
        ann.get(RECOVERY).await,
    ];
    pages.push(half(&app, ANN).await.get("/sign-in/second-step").await);
    for page in &pages {
        page.assert_ok().assert_header("cache-control", "no-store");
        let html = page.text();
        let has_menu = usize::from(html.contains("<nav class=\"side\""));
        assert_eq!(html.matches("<script").count(), 1 + has_menu, "{html}");
        assert_eq!(
            html.matches("<script type=\"module\" src=\"/frame.js?v=").count(),
            has_menu
        );
        assert!(html.contains("<script src=\"/account.js?v="));
        for never in ["style=", "src=\"http", "href=\"http", "onclick", "data:"] {
            assert!(!html.contains(never), "{never} in {html}");
        }
    }
    let answer = ann.post("/account/passkeys/ask", &[]).await;
    answer.assert_header("cache-control", "no-store");
    let _: serde_json::Value = serde_json::from_str(&answer.text()).unwrap_or(json!(null));
}
