//! Recovery codes for everyone with a passkey, also with two-factor sign-in off (record 0003, Decisions 43
//! and 44).

use crate::support::authenticator::{Device, RECOVERY, TURN_ON, code};
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::stand_in::SETTINGS;
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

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

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

const CONFIRM: &str = "/account/confirm?next=/account";
const GET_NEW_ONES: &str = "<a class=\"link\" href=\"/account/recovery-codes\">";

/// Ann with a passkey and saved codes, and two-factor sign-in off.
async fn with_codes(app: &Application) -> (Browser<'_>, Device, Vec<String>) {
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    let codes = ann.save_codes(RECOVERY).await;
    (ann, phone, codes)
}

/// The address that removes the oldest passkey.
async fn removal() -> String {
    let id: Option<Uuid> = db::table("passkeys").order_by(col("id")).value("id").await.unwrap();
    format!("/account/passkeys/{}/remove", id.unwrap())
}

#[laravel::test(app = create)]
async fn the_first_passkey_leads_to_codes_that_count_once_saved(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut phone = Device::new();
    let options = ann.ask_for_new().await;
    let reply = phone.make(&options);
    ann.keep_passkey(&reply, "Phone").await.assert_redirect_to(RECOVERY);
    let page = ann.get(RECOVERY).await;
    assert_says(&page, "Now save recovery codes");
    assert_says(&page, "You still sign in with a login first.");
    page.assert_dont_see("Two-factor sign-in turns on");
    let codes = ann.see_codes(RECOVERY).await;
    assert_eq!(codes.len(), 10);

    // Nothing counts before one of them is typed back.
    for wrong in ["", "aaaa-aaaa-aaaa", &codes[0][..13]] {
        ann.post(RECOVERY, &[("code", wrong)])
            .await
            .assert_redirect_to(RECOVERY);
    }
    assert_eq!(count("recovery_codes").await, 0);
    ann.post("/account/confirm", &[("code", &codes[0])])
        .await
        .assert_redirect_to(CONFIRM);
    assert_says(&ann.get("/account/security").await, "You have no recovery codes.");

    assert_eq!(ann.save_codes(RECOVERY).await, codes);
    assert_eq!(count("recovery_codes").await, 10);
    let page = ann.get("/account/security").await;
    assert_says(&page, "10 of 10 left");
    assert_says(&page, "Recovery codes were saved");
    page.assert_dont_see("You have no recovery codes.");
    // The next passkey doesn't ask again.
    let options = ann.ask_for_new().await;
    let reply = Device::new().make(&options);
    ann.keep_passkey(&reply, "Tablet")
        .await
        .assert_redirect_to("/account/security");

    // Two-factor sign-in is still off, and a login is enough to sign in.
    assert_eq!((count("second_steps").await, logged("two_factor_on").await), (0, 0));
    Browser::new(&app).sign_in("google", ANN).await;
}

/// An app that was set up halfway is waiting in the same browser.
#[laravel::test(app = create)]
async fn saving_codes_never_turns_on_two_factor(app: Application) {
    let _http = honest();
    let (mut ann, _, _) = with_codes(&app).await;
    let secret = ann.scan().await;
    ann.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to(TURN_ON);
    ann.save_codes(RECOVERY).await;
    assert_eq!((count("second_steps").await, logged("two_factor_on").await), (0, 0));
    assert_eq!(logged("recovery_codes_replaced").await, 1);
    Browser::new(&app).sign_in("google", ANN).await;
}

#[laravel::test(app = create)]
async fn whoever_loses_their_only_passkey_can_still_change_how_they_sign_in(app: Application) {
    let _http = honest();
    let (_, _, codes) = with_codes(&app).await;
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.post(&removal().await, &[])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    let page = ann.get(CONFIRM).await;
    assert_says(&page, "Use a recovery code");
    page.assert_dont_see("Authenticator app")
        .assert_dont_see("Continue with Google");
    ann.post("/account/confirm", &[("code", &codes[0])])
        .await
        .assert_redirect_to("/account");
    let page = ann.get("/account/security").await;
    assert_says(
        &page,
        "We won’t ask again for the next 10 minutes. You used a recovery code",
    );
    assert_says(&page, "You have 9 left.");
    ann.post(&removal().await, &[])
        .await
        .assert_redirect_to("/account/security");
    assert_says(&ann.get("/account/security").await, "Your recovery codes went with it");

    // The rest of the codes stood in for that passkey, and mean nothing to the next one.
    assert_eq!((count("passkeys").await, count("recovery_codes").await), (0, 0));
    ann.add_passkey(&mut Device::new(), "New phone").await;
    ann.post("/account/confirm", &[("code", &codes[1])])
        .await
        .assert_redirect_to(CONFIRM);
}

#[laravel::test(app = create)]
async fn codes_stay_while_another_passkey_does(app: Application) {
    let _http = honest();
    let (mut ann, _, codes) = with_codes(&app).await;
    ann.add_passkey(&mut Device::new(), "Tablet").await;
    ann.post(&removal().await, &[]).await;
    assert_eq!((count("passkeys").await, count("recovery_codes").await), (1, 10));
    ann.post("/account/confirm", &[("code", &codes[0])])
        .await
        .assert_redirect_to("/account");
}

/// With two-factor sign-in off, a code takes the place of a passkey, never of a login.
#[laravel::test(app = create)]
async fn a_code_opens_no_account(app: Application) {
    let _http = honest();
    let (_, _, codes) = with_codes(&app).await;
    let mut stranger = Browser::new(&app);
    for (address, to) in [
        ("/sign-in/second-step", "/sign-in?say=too-late-second-step"),
        ("/account/confirm", "/sign-in"),
        (RECOVERY, "/sign-in"),
    ] {
        stranger
            .post(address, &[("code", &codes[0])])
            .await
            .assert_redirect_to(to);
        assert_eq!(stranger.who().await, None, "{address}");
    }
    // Nor does it say anything about anyone else.
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    bo.add_passkey(&mut Device::new(), "Phone").await;
    bo.post("/account/confirm", &[("code", &codes[0])])
        .await
        .assert_redirect_to(CONFIRM);
    assert_eq!(logged("recovery_code_used").await, 0);
}

/// Codes from before two-factor sign-in were made for less than a second step.
#[laravel::test(app = create)]
async fn turning_two_factor_on_ends_the_codes_from_before(app: Application) {
    let _http = honest();
    let (mut ann, _, old) = with_codes(&app).await;
    let page = ann.get(TURN_ON).await;
    assert_says(&page, "The recovery codes you had before stop working.");
    assert_says(&page, "Two-factor sign-in isn’t on yet.");
    assert_says(&page, "Turn on two-factor sign-in</button>");
    assert_says(&page, "Every other browser is signed out when it turns on.");
    let new = ann.save_codes(TURN_ON).await;
    assert_ne!(old, new);
    assert_eq!((count("second_steps").await, count("recovery_codes").await), (1, 10));
    let mut browser = Browser::new(&app);
    browser.go("google", "sign-in", ANN).await;
    browser
        .second_step(&old[0])
        .await
        .assert_redirect_to("/sign-in/second-step");
    browser.second_step(&new[0]).await.assert_redirect_to("/account");
    let page = ann.get("/account/security").await;
    assert_says(&page, "The recovery codes were replaced");
    // New codes later turn nothing on, so that page doesn’t say it.
    let page = ann.get(RECOVERY).await;
    assert_says(&page, "I’ve saved them</button>");
    assert!(!page.text().contains("isn’t on yet"), "{}", page.text());

    // Turning it off leaves the codes to whoever has a passkey, and takes them back to what they were.
    ann.post("/account/two-factor/off", &[]).await;
    assert_says(
        &ann.get("/account/security").await,
        "Recovery codes now only help you change how you sign in.",
    );
    assert_eq!((count("second_steps").await, count("recovery_codes").await), (0, 10));
    let mut browser = Browser::new(&app);
    browser.sign_in("google", ANN).await;
    browser.get("/account/passkeys/new").await.assert_status(303);
    browser
        .post("/account/confirm", &[("code", &new[1])])
        .await
        .assert_redirect_to("/account");
    browser.get("/account/passkeys/new").await.assert_ok();
    ann.post(&removal().await, &[]).await;
    assert_eq!(count("recovery_codes").await, 0);
}

/// Everyone who added a passkey before there were codes with it.
#[laravel::test(app = create)]
async fn people_with_a_passkey_but_no_codes_are_asked_to_get_them(app: Application) {
    let _http = honest();
    let mut phone = Device::new();
    let mut first = Browser::new(&app);
    first.sign_up("google", ANN).await;
    first.add_passkey(&mut phone, "Phone").await;

    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    let page = ann.get("/account/security").await;
    assert_says(
        &page,
        "You have no recovery codes. If you lose your passkey, you can’t change how you sign in",
    );
    assert_says(&page, "Get recovery codes</a>");
    // Whoever only got into the login gets none.
    for _ in 0..2 {
        ann.get(RECOVERY)
            .await
            .assert_redirect_to("/account/confirm?next=/account/recovery-codes");
        ann.post(RECOVERY, &[("code", "aaaa-aaaa-aaaa")])
            .await
            .assert_redirect_to("/account/confirm?next=/account/recovery-codes");
    }
    ann.get(CONFIRM).await.assert_dont_see("Use a recovery code");
    ann.use_passkey(&phone, "confirm").await;
    ann.save_codes(RECOVERY).await;
    assert_eq!((count("recovery_codes").await, count("second_steps").await), (10, 0));
}

/// Without a passkey or two-factor sign-in there is nothing that a code could stand in for.
#[laravel::test(app = create)]
async fn nobody_else_gets_codes(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.get(RECOVERY).await.assert_redirect_to("/account/security");
    ann.get("/account/security").await.assert_dont_see("ecovery codes</h2>");

    // Not even if they were shown while there was a passkey.
    ann.add_passkey(&mut Device::new(), "Phone").await;
    let codes = ann.see_codes(RECOVERY).await;
    ann.post(&removal().await, &[]).await;
    ann.post(RECOVERY, &[("code", &codes[0])])
        .await
        .assert_redirect_to("/account/security");
    assert_eq!(count("recovery_codes").await, 0);
}

#[laravel::test(app = create)]
async fn few_codes_left_is_said_after_each_use_and_on_the_account_page(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, _, _) = with_codes(&app).await;
    let codes = ann.save_codes(TURN_ON).await;
    for (used, code) in (1..).zip(&codes) {
        app.travel(3.minutes());
        // By turns to sign in, and for a fresh check.
        let mut browser = Browser::new(&app);
        if used % 2 == 0 {
            browser.go("google", "sign-in", ANN).await;
            browser.second_step(code).await.assert_redirect_to("/account");
        } else {
            browser = ann.clone();
            browser
                .post("/account/confirm", &[("code", code)])
                .await
                .assert_redirect_to("/account");
        }
        let page = browser.get("/account/security").await;
        let left = 10 - used;
        let says = if left == 0 { "none".to_owned() } else { left.to_string() };
        assert_says(
            &page,
            &format!("You used a recovery code, which works only once. You have {says} left."),
        );
        assert_eq!(page.text().contains(GET_NEW_ONES), left <= 3, "{left} left");

        // It stays on the first page and on the one about signing in after that.
        let page = browser.get("/account").await;
        assert!(!page.text().contains(GET_NEW_ONES));
        assert_eq!(
            page.text().contains("You need them if you lose your passkey"),
            left <= 3,
            "{left} left"
        );
        let page = browser.get("/account/security").await;
        assert!(!page.text().contains(GET_NEW_ONES));
        assert_says(&page, &format!("{left} of 10 left"));
        let warning = match left {
            0 => "You have no recovery codes.",
            1 => "Only 1 recovery code is left.",
            2 | 3 => &format!("Only {left} recovery codes are left. Get new ones before you run out."),
            _ => {
                page.assert_dont_see("Get new ones");
                "Get new codes</a>"
            }
        };
        assert_says(&page, warning);
        if used % 2 == 1 {
            ann = browser;
        }
    }
    ann.save_codes(RECOVERY).await;
    let page = ann.get("/account/security").await;
    assert_says(&page, "10 of 10 left");
    page.assert_dont_see("notice-danger");
}
