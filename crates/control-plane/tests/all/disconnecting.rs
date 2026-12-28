//! The oldest login stays until another one has been connected for 7 days, so that whoever steals it can't
//! leave its owner without a way to undo what they did (record 0003, Decision 17).

use crate::support::authenticator::{Device, TURN_ON, code};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const ACCOUNT: &str = "/account";
const SECURITY: &str = "/account/security";
const UNDO: &str = "/sign-in/undo";
const NOT_YET: &str = "can’t be disconnected yet";
const GONE: &str = "is disconnected. It no longer opens your account";

/// The login that a thief connects for themselves.
const THIEF: Someone = Someone {
    id: 66,
    name: "Thief",
    email: "thief@example.com",
    verified: true,
};

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

/// The logins at a provider, by the ID of the person there.
async fn logins() -> Vec<String> {
    let logins = db::table("identities")
        .order_by(col("connected_at"))
        .order_by(col("id"));
    logins.pluck("provider_user_id").await.unwrap()
}

/// Disconnect the login of someone at a provider, and see what the account page says.
async fn disconnect(browser: &mut Browser<'_>, someone: Someone) -> TestResponse {
    let id: Option<Uuid> = db::table("identities")
        .filter(col("provider_user_id").eq(someone.id.to_string()))
        .value("id")
        .await
        .unwrap();
    let path = format!("/account/logins/{}/remove", id.unwrap());
    browser.post(&path, &[]).await.assert_redirect_to(SECURITY);
    browser.get(SECURITY).await
}

/// Sign in again, at an address that has no tries behind it.
async fn again(browser: &mut Browser<'_>, provider: &'static str, someone: Someone) {
    browser.app.travel(10.minutes());
    browser.sign_in(provider, someone).await;
}

/// A month after Ann made her account with Google, a thief has her login, and has connected their own.
async fn thief(app: &Application) -> Browser<'_> {
    app.freeze_second();
    Browser::new(app).sign_up("google", ANN).await;
    app.travel(30.days());
    let mut thief = Browser::new(app);
    thief.sign_in("google", ANN).await;
    thief.connect("github", THIEF).await.assert_redirect_to(SECURITY);
    thief
}

#[laravel::test(app = create)]
async fn a_thief_cant_swap_the_logins_before_adding_a_passkey(app: Application) {
    let _http = honest();
    let mut thief = thief(&app).await;
    let page = disconnect(&mut thief, ANN).await;
    assert_says(&page, "Google can’t be disconnected yet");
    assert_says(&page, "none of your other logins has been connected for 7 days");
    let day = (laravel::now().timestamp() + app::safety::PERIOD).strftime("%B %-d, %Y at %H:%M");
    assert_says(&page, &format!("You can disconnect it from {day} UTC."));

    // Nor with their own login, their new passkey, or two-factor sign-in.
    again(&mut thief, "github", THIEF).await;
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
    let mut phone = Device::new();
    thief.add_passkey(&mut phone, "Phone").await;
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
    thief.save_codes(TURN_ON).await;
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
    // Nor with a passkey that they add again.
    thief.post("/account/two-factor/off", &[]).await;
    let passkey: Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    thief.post(&format!("/account/passkeys/{passkey}/remove"), &[]).await;
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
    thief.add_passkey(&mut phone, "Phone").await;
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
    assert_eq!(logins().await, ["1", "66"]);

    let mut owner = Browser::new(&app);
    owner.sign_in("google", ANN).await;
    owner.post(UNDO, &[]).await.assert_redirect_to(SECURITY);
    assert_says(&disconnect(&mut owner, THIEF).await, GONE);
    assert_eq!(logins().await, ["1"]);
}

#[laravel::test(app = create)]
async fn after_exactly_seven_days_the_other_login_is_enough(app: Application) {
    let _http = honest();
    let mut ann = thief(&app).await;
    app.travel((7 * 24 * 60 * 60 - 1).seconds());
    ann.sign_in("google", ANN).await;
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    app.travel(1.second());
    assert_says(&disconnect(&mut ann, ANN).await, GONE);
    assert_eq!(logins().await, ["66"]);
}

/// In an account where no login is that old, the first one stays.
#[laravel::test(app = create)]
async fn in_a_new_account_the_first_login_stays(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    // In the same second, which the order of the IDs decides.
    ann.connect("github", BO).await;
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    app.travel(1.day());
    ann.sign_in("google", ANN).await;
    ann.connect("github", THIEF).await;
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    // Any other may go, in any order, and connecting it again makes it new.
    assert_says(&disconnect(&mut ann, BO).await, GONE);
    ann.connect("github", BO).await;
    assert_eq!(logins().await, ["1", "66", "2"]);
    assert_says(&disconnect(&mut ann, THIEF).await, GONE);
    app.travel(6.days());
    ann.sign_in("google", ANN).await;
    // Google is 7 days old now, and the other one 6.
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    app.travel(1.day());
    ann.sign_in("google", ANN).await;
    assert_says(&disconnect(&mut ann, ANN).await, GONE);
    assert_eq!(logins().await, ["2"]);
}

/// It moves here from another account, where it was for a year.
#[laravel::test(app = create)]
async fn a_login_from_an_empty_account_starts_from_nothing(app: Application) {
    let _http = honest();
    app.freeze_second();
    Browser::new(&app).sign_up("github", THIEF).await;
    app.travel(365.days());
    let mut thief = Browser::new(&app);
    thief.sign_up("google", ANN).await;
    app.travel(1.day());
    thief.sign_in("google", ANN).await;
    thief.connect("github", THIEF).await;
    thief
        .post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to(SECURITY);
    assert_eq!(logins().await, ["1", "66"]);
    assert_says(&disconnect(&mut thief, ANN).await, NOT_YET);
}

/// Of two old logins, either may go.
#[laravel::test(app = create)]
async fn with_two_old_logins_either_can_go(app: Application) {
    let _http = honest();
    let mut ann = thief(&app).await;
    app.travel(8.days());
    ann.sign_in("google", ANN).await;
    ann.connect("github", BO).await;
    assert_says(&disconnect(&mut ann, ANN).await, GONE);
    // The one that is left is the oldest now.
    assert_says(&disconnect(&mut ann, THIEF).await, NOT_YET);
    assert_eq!(logins().await, ["66", "2"]);
}

/// Whoever proves themselves with something that no login can undo any more doesn't have to wait.
#[laravel::test(app = create)]
async fn a_passkey_that_is_there_for_good_is_enough(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.travel(1.minute());
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    app.travel((7 * 24 * 60 * 60 - 60).seconds());
    ann.use_passkey(&phone, "sign-in").await;
    ann.connect("github", BO).await.assert_redirect_to(SECURITY);
    // The safety period ends in a minute, long before GitHub has been there for 7 days.
    let page = disconnect(&mut ann, ANN).await;
    let day = (laravel::now().timestamp() + 1.minute()).strftime("%B %-d, %Y at %H:%M");
    assert_says(&page, &format!("You can disconnect it from {day} UTC."));
    app.travel(1.minute());
    assert_says(&disconnect(&mut ann, ANN).await, GONE);
    assert_eq!(logins().await, ["2"]);
}

/// The proof is still fresh when the passkey behind it is gone. It counts for less then.
#[laravel::test(app = create)]
async fn a_passkey_that_is_gone_is_not_enough(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    app.travel(30.days());
    ann.use_passkey(&phone, "sign-in").await;
    ann.connect("github", BO).await.assert_redirect_to(SECURITY);
    let passkey: Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    ann.post(&format!("/account/passkeys/{passkey}/remove"), &[]).await;
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    // And one that takes its place starts from nothing.
    ann.add_passkey(&mut phone, "Phone").await;
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    assert_eq!(logins().await, ["1", "2"]);
}

/// Someone may have only a login, and nothing that is stronger, however old the account's passkey is.
#[laravel::test(app = create)]
async fn a_second_step_that_is_there_for_good_is_enough(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let (secret, _) = ann.turn_on().await;
    app.travel(30.days());
    ann.go("google", "sign-in", ANN).await;
    let path = db::table("identities").value::<Uuid>("id").await.unwrap().unwrap();
    ann.post(&format!("/account/logins/{path}/remove"), &[])
        .await
        .assert_redirect_to("/sign-in");
    ann.second_step(&code(&secret, 0)).await.assert_redirect_to(ACCOUNT);
    ann.connect("github", BO).await.assert_redirect_to(SECURITY);
    assert_says(&disconnect(&mut ann, ANN).await, GONE);
}

/// A login whose provider is off can't undo anything.
#[laravel::test(app = create)]
async fn an_old_login_whose_provider_is_off_doesnt_count(app: Application) {
    let _http = honest();
    let mut ann = thief(&app).await;
    ann.connect("github", BO).await;
    // Bo's is older than Ann's, and is off.
    let long_ago = laravel::now().timestamp() - std::time::Duration::from_hours(24 * 365);
    db::table("identities")
        .filter(col("provider_user_id").eq("2"))
        .update(values! { provider: "closed-down", connected_at: long_ago })
        .await
        .unwrap();
    assert_says(&disconnect(&mut ann, ANN).await, NOT_YET);
    // It can go itself, because Google stays.
    assert_says(&disconnect(&mut ann, BO).await, GONE);
    assert_eq!(logins().await, ["1", "66"]);
}
