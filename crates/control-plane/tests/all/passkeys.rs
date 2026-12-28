//! Attacks on passkeys, and the rules in record 0003, Decisions 42 to 44.

use crate::support::authenticator::{Device, TURN_ON};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use laravel::db::{self, col, values};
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

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

async fn person(email: &str) -> Uuid {
    let id = db::table("people").filter(col("email").eq(email)).value("id").await;
    id.unwrap().expect("the person exists")
}

async fn passkey_ids() -> Vec<Uuid> {
    db::table("passkeys").order_by("name").pluck("id").await.unwrap()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

/// Someone with an account, and a device with a passkey for it.
async fn with_passkey<'a>(app: &'a Application, someone: Someone) -> (Browser<'a>, Device) {
    let (mut browser, mut device) = (Browser::new(app), Device::new());
    browser.sign_up("google", someone).await;
    browser.add_passkey(&mut device, "Phone").await;
    (browser, device)
}

type Lie = (&'static str, fn(&mut Device));

/// What a dishonest page or device could say.
const LIES: [Lie; 7] = [
    ("another site's page", |device| {
        device.origin = "https://componentor.example".to_owned();
    }),
    ("a page on a subdomain", |device| {
        device.origin = device.origin.replace("://", "://ann.");
    }),
    ("another port", |device| device.origin.push('9')),
    ("without encryption, or with", |device| {
        device.origin = if device.origin.starts_with("https") {
            device.origin.replace("https", "http")
        } else {
            device.origin.replace("http", "https")
        };
    }),
    ("a passkey for another site", |device| {
        device.site = "componentor.example".to_owned();
    }),
    ("nobody checked the person", |device| {
        device.checks_the_person = false;
    }),
    ("inside another site's page", |device| device.framed = true),
];

// Signing in.

#[laravel::test(app = create)]
async fn a_passkey_signs_in_without_saying_who_and_counts_as_both_steps(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    ann.save_codes(TURN_ON).await;
    assert_eq!(count("second_steps").await, 1);

    let mut elsewhere = Browser::new(&app);
    let options = elsewhere.ask("sign-in").await;
    let asked = &options["publicKey"];
    assert_eq!(asked["allowCredentials"], json!([]));
    assert_eq!(asked["userVerification"], "required");
    assert_eq!(options.get("mediation"), None);
    elsewhere
        .reply(&phone.answer(&options))
        .await
        .assert_redirect_to("/account");
    assert_eq!(elsewhere.who().await.as_deref(), Some(ANN.email));
    // It's a fresh check too.
    elsewhere.get("/account/two-factor/app").await.assert_ok();
    assert_eq!(count("passkeys").await, 1);
    let used: Option<i64> = db::table("passkeys")
        .filter(col("last_used_at").is_not_null())
        .value("counter")
        .await
        .unwrap();
    assert_eq!(used, Some(0));
}

#[laravel::test(app = create)]
async fn a_passkey_leads_only_to_our_own_pages(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    let codes = ann.save_codes(TURN_ON).await;
    for (next, to) in [
        ("/download", "/download"),
        ("https://evil.example", "/account"),
        ("//evil.example", "/account"),
        ("/\\evil.example", "/account"),
        ("javascript:alert(1)", "/account"),
    ] {
        for purpose in ["sign-in", "confirm"] {
            let asked = ann.post("/sign-in/passkey", &[("for", purpose), ("next", next)]).await;
            let options: Value = serde_json::from_str(&asked.text()).unwrap();
            ann.reply(&phone.answer(&options)).await.assert_redirect_to(to);
        }
    }
    ann.post("/account/confirm", &[("code", &codes[0]), ("next", "//evil.example")])
        .await
        .assert_redirect_to("/account");
}

#[laravel::test(app = create)]
async fn a_new_passkey_can_be_found_without_a_name_and_is_not_made_twice(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    let options = ann.ask_for_new().await;
    let asked = &options["publicKey"];
    assert_eq!(asked["authenticatorSelection"]["residentKey"], "required");
    assert_eq!(asked["authenticatorSelection"]["userVerification"], "required");
    assert_eq!(asked["excludeCredentials"].as_array().unwrap().len(), phone.passkeys());
    assert_eq!(asked["attestation"], "none");
}

#[laravel::test(app = create)]
async fn a_passkey_answer_from_the_wrong_place_proves_nothing(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    ann.save_codes(TURN_ON).await;
    let tokens = count("sessions").await;
    for (number, (what, lie)) in LIES.iter().enumerate() {
        let mut dishonest = phone.clone();
        lie(&mut dishonest);

        let mut browser = Browser::new(&app);
        browser.ip = [10, 0, 0, u8::try_from(number).unwrap()].into();
        browser
            .use_passkey(&dishonest, "sign-in")
            .await
            .assert_redirect_to("/sign-in");
        assert_eq!(browser.who().await, None, "{what}");

        browser.go("google", "sign-in", ANN).await;
        browser
            .use_passkey(&dishonest, "second-step")
            .await
            .assert_redirect_to("/sign-in/second-step");
        assert_eq!(browser.who().await, None, "{what}");

        let mut signed_in = ann.clone();
        signed_in.ip = browser.ip;
        signed_in
            .use_passkey(&dishonest, "confirm")
            .await
            .assert_redirect_to("/account/confirm?next=/account");
        // An honest answer is fine, so nothing else was wrong.
        browser
            .use_passkey(&phone, "second-step")
            .await
            .assert_redirect_to("/account");
    }
    assert!(count("sessions").await > tokens);
    assert_eq!(logged("confirmed").await, 0);
    assert_eq!(logged("second_step_passed").await, LIES.len() as u64);
}

#[laravel::test(app = create)]
async fn a_new_passkey_from_the_wrong_place_is_not_kept(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    for (what, lie) in LIES {
        let mut device = Device::new();
        lie(&mut device);
        let options = ann.ask_for_new().await;
        ann.keep_passkey(&device.make(&options), "Phone")
            .await
            .assert_redirect_to("/account/passkeys/new");
        assert_eq!(count("passkeys").await, 0, "{what}");
    }
    assert_eq!(logged("passkey_added").await, 0);
}

#[laravel::test(app = create)]
async fn a_passkey_answer_works_once_in_time_and_in_the_browser_that_asked(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, phone) = with_passkey(&app, ANN).await;

    // Another browser.
    let (mut victim, mut thief) = (Browser::new(&app), Browser::new(&app));
    let answer = phone.answer(&victim.ask("sign-in").await);
    thief
        .reply(&answer)
        .await
        .assert_redirect_to("/sign-in?say=too-late-passkey");
    assert_eq!(thief.who().await, None);
    thief.ask("sign-in").await;
    thief.reply(&answer).await.assert_redirect_to("/sign-in");
    assert_eq!(thief.who().await, None);

    // Twice.
    victim.reply(&answer).await.assert_redirect_to("/account");
    assert!(victim.who().await.is_some());
    victim.post("/sign-out", &[]).await;
    victim.reply(&answer).await;
    assert_eq!(victim.who().await, None);
    victim.ask("sign-in").await;
    victim.reply(&answer).await;
    assert_eq!(victim.who().await, None);

    // Only the newest question counts, and a wrong answer uses it up.
    let first = phone.answer(&victim.ask("sign-in").await);
    let second = phone.answer(&victim.ask("sign-in").await);
    victim.reply(&first).await;
    assert_eq!(victim.who().await, None);
    victim.reply(&second).await;
    assert_eq!(victim.who().await, None);

    // Too late.
    for (wait, signed_in) in [(299, true), (300, false)] {
        let mut late = Browser::new(&app);
        let answer = phone.answer(&late.ask("sign-in").await);
        app.travel(wait.seconds());
        late.reply(&answer).await;
        assert_eq!(late.who().await.is_some(), signed_in, "{wait} seconds");
    }
}

#[laravel::test(app = create)]
async fn a_new_passkey_answer_works_once_in_time_and_for_who_asked(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, mut bo) = (Browser::new(&app), Browser::new(&app));
    ann.sign_up("google", ANN).await;
    bo.sign_up("google", BO).await;
    let mut device = Device::new();

    // Bo can't put a passkey of theirs into Ann's account, or the other way round.
    let made = device.make(&bo.ask_for_new().await);
    ann.ask_for_new().await;
    ann.keep_passkey(&made, "Phone").await;
    // The same browser, but someone else has signed in.
    let mut shared = ann.clone();
    let made = device.make(&shared.ask_for_new().await);
    shared.sign_in("google", BO).await;
    shared.keep_passkey(&made, "Phone").await;
    assert_eq!(count("passkeys").await, 0);

    let made = device.make(&bo.ask_for_new().await);
    app.travel(300.seconds());
    bo.keep_passkey(&made, "Phone").await;
    assert_eq!(count("passkeys").await, 0);

    let made = device.make(&bo.ask_for_new().await);
    bo.keep_passkey(&made, "Phone").await;
    bo.keep_passkey(&made, "Phone").await;
    // Not even with a question that is open.
    bo.ask_for_new().await;
    bo.keep_passkey(&made, "Phone").await;
    assert_eq!((count("passkeys").await, logged("passkey_added").await), (1, 1));
}

/// What was asked for signing in can't confirm, add or anything else, and the other way round.
#[laravel::test(app = create)]
async fn an_answer_serves_only_what_it_was_asked_for(app: Application) {
    let _http = honest();
    let (mut ann, mut phone) = with_passkey(&app, ANN).await;

    // Asked for a new one, answered with an old one.
    let options = ann.ask_for_new().await;
    ann.reply(&phone.answer(&options)).await;
    assert_eq!(logged("confirmed").await + logged("signed_in").await, 1);
    // Asked for an old one, answered with a new one.
    let options = ann.ask("confirm").await;
    let mut person = options.clone();
    person["publicKey"]["user"] = json!({ "id": "AaKbzd18cAuth2sjQLQ5NA" });
    ann.keep_passkey(&phone.make(&person), "Other").await;
    assert_eq!(count("passkeys").await, 1);

    // Nonsense.
    for reply in ["", "null", "{}", "[]", "{\"id\":\"\"}", "x"] {
        ann.ask("confirm").await;
        ann.post("/sign-in/passkey/answer", &[("reply", reply)])
            .await
            .assert_redirect_to("/account/confirm?next=/account");
        ann.ask_for_new().await;
        ann.post("/account/passkeys", &[("reply", reply)])
            .await
            .assert_redirect_to("/account/passkeys/new");
    }
    assert_eq!(count("passkeys").await, 1);
    assert_eq!(logged("confirmed").await, 0);
}

// Whose it is.

#[laravel::test(app = create)]
async fn a_passkey_of_someone_else_is_worth_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, _) = with_passkey(&app, ANN).await;
    let (_, bos_phone) = with_passkey(&app, BO).await;
    ann.save_codes(TURN_ON).await;
    app.travel(10.minutes());

    ann.use_passkey(&bos_phone, "confirm").await;
    assert_eq!(logged("confirmed").await, 0);
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    ann.post("/account/two-factor/off", &[])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");

    let mut half = Browser::new(&app);
    half.go("google", "sign-in", ANN).await;
    half.use_passkey(&bos_phone, "second-step").await;
    assert_eq!(half.who().await, None);

    // Bo's passkey that says it's Ann's, and one that says nothing.
    let mut browser = Browser::new(&app);
    let options = browser.ask("sign-in").await;
    let mut lie = bos_phone.answer(&options);
    lie["response"]["userHandle"] = json!(encode(person(ANN.email).await));
    browser.reply(&lie).await;
    assert_eq!(browser.who().await, None);
    let mut silent = bos_phone.clone();
    silent.says_whose = false;
    browser.use_passkey(&silent, "sign-in").await;
    assert_eq!(browser.who().await, None);

    // Bo's passkey still opens Bo's account and no other.
    browser.use_passkey(&bos_phone, "sign-in").await;
    assert_eq!(browser.who().await.as_deref(), Some(BO.email));
}

fn encode(id: Uuid) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(id.as_bytes())
}

/// Security keys that are asked for someone's passkeys may leave out whose it is.
#[laravel::test(app = create)]
async fn a_device_may_be_silent_about_whose_it_is_when_we_asked_for_someone(app: Application) {
    let _http = honest();
    let (mut ann, mut key) = with_passkey(&app, ANN).await;
    key.says_whose = false;
    ann.use_passkey(&key, "confirm").await.assert_redirect_to("/account");
    assert_eq!(logged("confirmed").await, 1);
}

#[laravel::test(app = create)]
async fn a_passkey_makes_no_account(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    // One that we never saw.
    let mut stranger = Device::new();
    stranger.make(&json!({ "publicKey": { "user": { "id": encode(uuid7()) }, "challenge": "x" } }));
    let mut browser = Browser::new(&app);
    browser
        .use_passkey(&stranger, "sign-in")
        .await
        .assert_redirect_to("/sign-in");
    assert_eq!((browser.who().await, count("people").await), (None, 1));

    // One that was removed.
    let id = passkey_ids().await[0];
    ann.post(&format!("/account/passkeys/{id}/remove"), &[]).await;
    assert_eq!(count("passkeys").await, 0);
    browser.use_passkey(&phone, "sign-in").await;
    assert_eq!((browser.who().await, count("people").await), (None, 1));
    assert_says(&browser.get("/sign-in").await, "That passkey didn’t work here");
}

/// What a stranger can learn: nothing that depends on who has an account.
#[laravel::test(app = create)]
async fn asking_tells_a_stranger_nothing(app: Application) {
    let _http = honest();
    with_passkey(&app, ANN).await;
    let mut stranger = Browser::new(&app);
    for purpose in ["second-step", "confirm"] {
        assert_eq!(stranger.ask(purpose).await, json!({ "go": "/sign-in" }));
    }
    assert_eq!(stranger.ask("add").await, json!({ "go": "/account/passkeys/new" }));
    assert_eq!(stranger.ask_for_new().await, json!({ "go": "/sign-in" }));
    // Bo has no passkey.
    stranger.sign_up("google", BO).await;
    let answer = stranger.ask("confirm").await;
    assert!(answer["problem"].is_string(), "{answer}");
}

// Copies.

/// A device that counts must count up. If it doesn't, two devices may have the same passkey.
#[laravel::test(app = create)]
async fn a_count_that_goes_back_is_refused_and_shown_to_the_owner(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut key = Device::new();
    key.counter = 4;
    ann.add_passkey(&mut key, "Key").await;
    let uses = async |counter: u32| {
        let mut browser = Browser::new(&app);
        let device = key.counting(counter);
        browser.use_passkey(&device, "sign-in").await;
        browser.who().await.is_some()
    };
    // As many as when it was added, or fewer.
    assert!(!uses(4).await && !uses(3).await);
    assert!(uses(9).await);
    assert!(!uses(9).await && !uses(8).await && !uses(0).await);
    assert_eq!(logged("passkey_refused").await, 5);

    // It isn't taken away, or whoever has a copy could lock the owner out.
    assert_eq!(count("passkeys").await, 1);
    assert!(uses(10).await);
    assert_says(
        &ann.get("/account/security").await,
        "A passkey was refused, because it may have been copied",
    );

    // The same as a second step and as a fresh check.
    ann.use_passkey(&key.counting(10), "confirm").await;
    assert_eq!(logged("confirmed").await, 0);
    assert_says(&ann.get("/account/confirm").await, "it may have been copied");
    // Two questions at once don't get around it: the count is compared when the answer comes.
    let mut other = Browser::new(&app);
    other.use_passkey(&key.counting(11), "sign-in").await;
    let (first, second) = (ann.ask("confirm").await, other.ask("confirm").await);
    ann.reply(&key.counting(12).answer(&first)).await;
    assert_eq!(logged("confirmed").await, 1);
    let mut third = Browser::new(&app);
    third.use_passkey(&key.counting(13), "sign-in").await;
    other.reply(&key.counting(13).answer(&second)).await;
    assert_eq!(logged("confirmed").await, 1);
    assert!(!uses(12).await);
}

// Adding and removing.

#[laravel::test(app = create)]
async fn from_the_first_passkey_on_a_login_is_no_fresh_check(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, phone) = with_passkey(&app, ANN).await;
    let mut ann = Browser::new(&app);
    // Someone who got into Ann's Google.
    ann.sign_in("google", ANN).await;
    let id = passkey_ids().await[0];
    let remove = format!("/account/passkeys/{id}/remove");
    for path in [remove.as_str(), "/account/logins", "/account/two-factor/off"] {
        ann.post(path, &[]).await.assert_redirect_to(match path {
            "/account/logins" => "/account/security",
            _ => "/account/confirm?next=/account/security",
        });
    }
    ann.post("/auth/github", &[("for", "connect")])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    ann.post("/auth/google", &[("for", "confirm"), ("next", "/download")])
        .await
        .assert_redirect_to("/account/confirm?next=/download");
    let page = ann.get("/account/confirm").await;
    page.assert_dont_see("Continue with Google").assert_see("Use a passkey");
    assert_eq!(
        ann.ask_for_new().await,
        json!({ "go": "/account/confirm?next=/account/passkeys/new" })
    );
    assert_eq!(count("passkeys").await, 1);

    ann.use_passkey(&phone, "confirm").await.assert_redirect_to("/account");
    app.travel(599.seconds());
    ann.post(&remove, &[]).await.assert_redirect_to("/account/security");
    assert_eq!(count("passkeys").await, 0);
}

/// A trip to a provider that began before the first passkey was added.
#[laravel::test(app = create)]
async fn a_login_that_confirms_too_late_confirms_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let trip = ann.leave("google", "confirm").await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    app.travel(9.minutes());
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account/confirm?next=/account");
    app.travel(1.minutes());
    ann.get("/account/passkeys/new")
        .await
        .assert_redirect_to("/account/confirm?next=/account/passkeys/new");
}

#[laravel::test(app = create)]
async fn nobody_can_remove_a_passkey_of_someone_else(app: Application) {
    let _http = honest();
    let (_ann, _) = with_passkey(&app, ANN).await;
    let id = passkey_ids().await[0];
    let (mut bo, _) = with_passkey(&app, BO).await;
    for path in [
        format!("/account/passkeys/{id}/remove"),
        format!("/account/passkeys/{}/remove", uuid7()),
    ] {
        bo.post(&path, &[]).await.assert_redirect_to("/account/security");
        assert_says(&bo.get("/account/security").await, "That passkey isn’t on your account");
    }
    bo.post("/account/passkeys/x/remove", &[]).await.assert_not_found();
    assert_eq!(count("passkeys").await, 2);
}

/// Two logins, or a login and a passkey. But a login always stays (Decision 17).
#[laravel::test(app = create)]
async fn a_passkey_never_makes_the_last_login_go_and_is_never_the_last_way_in(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, mut phone) = with_passkey(&app, ANN).await;
    let login: Uuid = db::table("identities").value("id").await?.unwrap();
    ann.post(&format!("/account/logins/{login}/remove"), &[]).await;
    assert_eq!(count("identities").await, 1);
    assert_says(&ann.get("/account/security").await, "That’s your only login");

    // Google is turned off on this server, so the passkey is the only way in.
    db::table("identities").update(values! { provider: "apple" }).await?;
    let ids = passkey_ids().await;
    ann.post(&format!("/account/passkeys/{}/remove", ids[0]), &[]).await;
    assert_eq!(count("passkeys").await, 1);
    assert_says(&ann.get("/account/security").await, "That’s your only way in");
    ann.add_passkey(&mut phone, "Tablet").await;
    ann.post(&format!("/account/passkeys/{}/remove", ids[0]), &[]).await;
    assert_eq!(count("passkeys").await, 1);
    Ok(())
}

#[laravel::test(app = create)]
async fn only_the_browser_that_changes_a_passkey_gets_a_new_token(app: Application) {
    let _http = honest();
    let (mut ann, phone) = with_passkey(&app, ANN).await;
    let mut other = Browser::new(&app);
    // Known before, worth nothing after.
    other.get("/sign-in").await;
    other.ask("sign-in").await;
    let mut before = other.clone();
    let options = other.ask("sign-in").await;
    other.reply(&phone.answer(&options)).await;
    assert_ne!(before.cookie, other.cookie);
    assert_eq!(before.who().await, None);

    let (mut old_ann, mut old_other) = (ann.clone(), other.clone());
    let id = passkey_ids().await[0];
    ann.post(&format!("/account/passkeys/{id}/remove"), &[]).await;
    assert_eq!((ann.who().await.is_some(), old_ann.who().await), (true, None));
    assert!(other.who().await.is_some() && old_other.who().await.is_some());
}

#[laravel::test(app = create)]
async fn a_passkey_connects_the_login_that_waits(app: Application) {
    let _http = honest();
    let (_, phone) = with_passkey(&app, ANN).await;
    let mut ann = Browser::new(&app);
    let new = Someone {
        id: 5,
        email: "new@example.com",
        ..ANN
    };
    ann.go("github", "sign-in", new)
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.use_passkey(&phone, "join")
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("identities").await, 2);

    // Signing in without that purpose leaves it behind.
    let mut other = Browser::new(&app);
    other.go("github", "sign-in", BO).await;
    other
        .use_passkey(&phone, "sign-in")
        .await
        .assert_redirect_to("/account");
    other.post("/account/logins", &[]).await;
    assert_eq!(count("identities").await, 2);
}

#[laravel::test(app = create)]
async fn a_name_is_short_readable_and_never_part_of_the_page(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    for (typed, kept) in [
        ("  My\u{202e} phone\n", "My phone".to_owned()),
        ("", "Passkey".to_owned()),
        ("<b>x</b>", "<b>x</b>".to_owned()),
        (&"å".repeat(100), "å".repeat(60)),
    ] {
        ann.add_passkey(&mut Device::new(), typed).await;
        let names: Vec<String> = db::table("passkeys").pluck("name").await.unwrap();
        assert!(names.contains(&kept), "{names:?}");
    }
    let page = ann.get("/account/security").await;
    assert!(!page.text().contains("<b>x</b>"));
    assert_says(&page, "&lt;b&gt;x");
}

// Limits.

#[laravel::test(app = create)]
async fn passkeys_have_a_limit_for_each_address_and_none_for_each_person(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (_, phone) = with_passkey(&app, ANN).await;
    app.travel(10.minutes());
    let mut stranger = Browser::new(&app);
    stranger.ip = [203, 0, 113, 7].into();
    for _ in 0..20 {
        let options = stranger.ask("sign-in").await;
        let mut wrong = phone.answer(&options);
        wrong["response"]["signature"] = Value::from("AAAA");
        stranger.reply(&wrong).await.assert_redirect_to("/sign-in");
    }
    let answer = stranger.post("/sign-in/passkey", &[("for", "sign-in")]).await;
    assert!(answer.text().contains("problem"), "{}", answer.text());
    stranger.reply(&json!({})).await.assert_status(429);

    // Ann isn't held up.
    let mut ann = Browser::new(&app);
    ann.use_passkey(&phone, "sign-in").await.assert_redirect_to("/account");
}
