//! The 7 days before an account is deleted (record 0003, Decision 30).

use crate::support::authenticator::{Device, RECOVERY, code};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use app::leaving;
use app::session::Proof;
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

const ACCOUNT: &str = "/account";
const SECURITY: &str = "/account/security";
const DELETE: &str = "/account/delete";
const KEEP: &str = "/account/keep";
const UNDO: &str = "/sign-in/undo";
const SECOND_STEP: &str = "/sign-in/second-step";
const AT_ONCE: &[(&str, &str)] = &[("at_once", "true")];
const WEEK: i64 = 7 * 24 * 60 * 60;

const BANNER: &str = "This account will be deleted on";
const BUTTON: &str = "action=\"/account/keep\"";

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

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

async fn person(email: &str) -> Uuid {
    let id = db::table("people").filter(col("email").eq(email)).value("id").await;
    id.unwrap().unwrap()
}

async fn delete_at(email: &str) -> Option<Timestamp> {
    leaving::waits(person(email).await).await.unwrap()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

#[track_caller]
fn assert_warns(page: &TestResponse) {
    assert_says(page, BANNER);
    assert_says(page, BUTTON);
}

fn browser(app: &Application, number: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, number].into();
    browser
}

/// The hourly job.
async fn job() {
    leaving::delete_due().await.unwrap();
}

/// The time of the sign-up is over, so the login counts as an earlier one.
async fn sign_up(app: &Application) -> Browser<'_> {
    app.freeze_second();
    let mut ann = browser(app, 1);
    ann.sign_up("google", ANN).await;
    app.travel(30.days());
    ann.sign_in("google", ANN).await;
    ann
}

#[laravel::test(app = create)]
async fn with_only_a_login_it_takes_exactly_seven_days(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    let mut elsewhere = browser(&app, 2);
    elsewhere.sign_in("google", ANN).await;
    browser(&app, 3).sign_up("google", BO).await;

    let page = ann.get(DELETE).await;
    for says in [
        "7 days from now, on",
        "Delete my account in 7 days",
        "every page has a button to keep it",
    ] {
        assert_says(&page, says);
    }
    page.assert_dont_see("This happens at once").assert_dont_see("at_once");
    let at = laravel::now().timestamp() + std::time::Duration::from_secs(WEEK.cast_unsigned());
    assert_says(&page, &format!("datetime=\"{at}\""));
    // Asking for it at once is no way around.
    ann.post(DELETE, AT_ONCE).await.assert_redirect_to(ACCOUNT);
    assert_eq!(delete_at(ANN.email).await, Some(at));
    assert_eq!(
        (logged("deletion_asked").await, logged("account_deleted").await),
        (1, 0)
    );
    assert_eq!((elsewhere.who().await, delete_at(BO.email).await), (None, None));
    let page = ann.get(ACCOUNT).await;
    assert_warns(&page);
    assert_says(&page, &format!("datetime=\"{at}\""));
    assert_says(&page, "Someone asked to delete the account");

    // Asking again changes nothing, neither the day nor who is signed in.
    app.travel(1.day());
    ann.sign_in("google", ANN).await;
    elsewhere.sign_in("google", ANN).await;
    ann.get(DELETE).await.assert_dont_see("Delete my account");
    for form in [&[], AT_ONCE] {
        ann.post(DELETE, form).await.assert_redirect_to(DELETE);
    }
    assert_eq!(
        (delete_at(ANN.email).await, logged("deletion_asked").await),
        (Some(at), 1)
    );
    assert!(elsewhere.who().await.is_some());

    app.travel((WEEK - 24 * 60 * 60 - 1).seconds());
    app.tick("accounts:delete-due").await.unwrap();
    assert_eq!(count("people").await, 2);
    ann.sign_in("google", ANN).await;
    app.travel(1.second());
    app.tick("accounts:delete-due").await.unwrap();
    assert_eq!((count("people").await, count("identities").await), (1, 1));
    assert_eq!((ann.who().await, logged("account_deleted").await), (None, 1));
    // Nobody did that from an address.
    let from_nowhere = db::table("audit_log").filter(col("ip_address").is_null() & col("action").eq("account_deleted"));
    assert_eq!(from_nowhere.count().await.unwrap(), 1);
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/sign-in/new-login");
}

/// Wherever they come in, and whatever they open.
#[laravel::test(app = create)]
async fn every_page_says_so_with_a_button_to_keep_it(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    ann.get(ACCOUNT).await.assert_dont_see(BANNER);
    ann.post(DELETE, &[]).await;
    app.travel(2.days());
    let mut ann = browser(&app, 2);
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(ACCOUNT);
    assert_warns(&ann.get(ACCOUNT).await);
    for path in [
        "/account/details",
        "/account/data",
        DELETE,
        "/account/confirm",
        "/account/passkeys/new",
        "/account/two-factor/app",
    ] {
        assert_warns(&ann.get(path).await);
    }
    ann.go("google", "connect", BO).await;
    // Also where the sign-in was to lead somewhere else.
    for next in ["/", "/account/data"] {
        let mut ann = browser(&app, 3);
        let trip = ann.leave_for("google", &[("for", "sign-in"), ("next", next)]).await;
        ann.arrive("google", &trip.answer(ANN))
            .await
            .assert_redirect_to(ACCOUNT);
    }
    // And for someone who has another login waiting.
    let mut join = browser(&app, 4);
    join.go("github", "sign-in", THIEF).await;
    join.get("/sign-in/new-login").await.assert_dont_see(BANNER);
    join.go("google", "join", ANN)
        .await
        .assert_redirect_to("/sign-in/new-login");
    assert_warns(&join.get("/sign-in/new-login").await);
    // Nobody else learns about it.
    browser(&app, 5).get("/sign-in").await.assert_dont_see(BANNER);
    // The page that slows people down says so too.
    for number in 0..10 {
        let name = format!("Ann {number}");
        ann.post("/account/details/name", &[("name", &name)]).await;
    }
    let page = ann.post("/account/details/name", &[("name", "Ann")]).await;
    page.assert_status(429);
    assert_warns(&page);
}

#[laravel::test(app = create)]
async fn being_signed_in_is_enough_to_keep_it(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    ann.post(DELETE, &[]).await;
    app.travel(6.days());
    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    let mut thief = browser(&app, 66);
    thief.sign_in("google", ANN).await;
    // No fresh check: the last one is too old.
    app.travel(11.minutes());
    let mut before = owner.clone();
    owner.post(KEEP, &[]).await.assert_redirect_to(SECURITY);
    assert_eq!(before.who().await, None, "the browser gets a new token");
    assert_eq!((delete_at(ANN.email).await, logged("account_kept").await), (None, 1));
    assert_eq!(thief.who().await, None);
    let page = owner.get(SECURITY).await;
    page.assert_dont_see(BANNER);
    assert_says(&page, "Your account stays, and every other browser is signed out");
    assert_says(&page, "The account was kept");
    thief.post(KEEP, &[]).await.assert_redirect_to("/sign-in");
    app.travel(2.days());
    job().await;
    assert_eq!(count("people").await, 1);

    // There's nothing to keep now, so that signs nobody out.
    owner.sign_in("google", ANN).await;
    thief.sign_in("google", ANN).await;
    owner.post(KEEP, &[]).await.assert_redirect_to(SECURITY);
    assert!(thief.who().await.is_some());
    assert_eq!(logged("account_kept").await, 1);

    // Asking once more starts 7 new days.
    owner.post(DELETE, &[]).await;
    let at = laravel::now().timestamp() + std::time::Duration::from_secs(WEEK.cast_unsigned());
    assert_eq!(delete_at(ANN.email).await, Some(at));
    app.travel((WEEK - 1).seconds());
    job().await;
    assert_eq!(count("people").await, 1);
    app.travel(1.second());
    job().await;
    assert_eq!(count("people").await, 0);
}

/// A thief could add a passkey and delete everything with it.
#[laravel::test(app = create)]
async fn a_first_passkey_doesnt_skip_the_wait_until_it_is_seven_days_old(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    ann.save_codes(RECOVERY).await;
    app.travel((WEEK - 1).seconds());
    let mut ann = browser(&app, 1);
    ann.use_passkey(&phone, "sign-in").await;
    assert_says(&ann.get(DELETE).await, "Delete my account in 7 days");
    ann.post(DELETE, AT_ONCE).await.assert_redirect_to(ACCOUNT);
    assert_eq!((count("people").await, logged("deletion_asked").await), (1, 1));

    // Now no login can undo it, and it needn't wait any longer.
    app.travel(1.second());
    let page = ann.get(DELETE).await;
    assert_says(&page, "This happens at once");
    assert_says(&page, "Delete my account now");
    // Whoever proved only a login still can't, whatever the pages ask for.
    let ann_id = person(ANN.email).await;
    assert!(!leaving::can_at_once(ann_id, Proof::Login).await.unwrap());
    assert!(leaving::can_at_once(ann_id, Proof::Strong).await.unwrap());
    // Someone whose page still talks about 7 days doesn't lose it at once.
    ann.post(DELETE, &[]).await.assert_redirect_to(DELETE);
    assert_eq!(count("people").await, 1);
    assert_says(&ann.post(DELETE, AT_ONCE).await, "Your account is deleted");
    assert_eq!((count("people").await, logged("account_deleted").await), (0, 1));
}

#[laravel::test(app = create)]
async fn someone_at_the_second_step_learns_about_it(app: Application) {
    let _http = honest();
    sign_up(&app).await;
    let mut thief = browser(&app, 66);
    thief.sign_in("google", ANN).await;
    thief.turn_on().await;
    let mut before = browser(&app, 2);
    before
        .go("google", "sign-in", ANN)
        .await
        .assert_redirect_to(SECOND_STEP);
    thief.post(DELETE, &[]).await.assert_redirect_to(ACCOUNT);
    // That ended a sign-in that was half done, so it must be proved again before anything is told.
    before.get("/sign-in").await.assert_ok().assert_dont_see(BANNER);
    app.travel(6.days());

    let mut owner = browser(&app, 1);
    owner.go("google", "sign-in", ANN).await.assert_redirect_to(SECOND_STEP);
    for path in [SECOND_STEP, UNDO] {
        let page = owner.get(path).await;
        assert_says(&page, BANNER);
        page.assert_dont_see(BUTTON);
    }
    // They aren't signed in, so they can't keep it that way.
    owner.post(KEEP, &[]).await.assert_redirect_to("/sign-in");
    assert!(delete_at(ANN.email).await.is_some());

    // Undoing the thief's second step keeps it.
    let mut owner = browser(&app, 1);
    owner.go("google", "sign-in", ANN).await;
    owner.post(UNDO, &[]).await.assert_redirect_to(SECURITY);
    let page = owner.get(SECURITY).await;
    assert_says(&page, "Your account won’t be deleted");
    page.assert_dont_see(BANNER);
    assert_eq!((delete_at(ANN.email).await, logged("account_kept").await), (None, 1));
    app.travel(2.days());
    job().await;
    assert_eq!(count("people").await, 1);

    // Without a waiting deletion, undoing says and notes nothing about it.
    owner.sign_in("google", ANN).await;
    owner.turn_on().await;
    app.travel(1.minute());
    let trip = owner.leave_for("google", &[("for", "undo")]).await;
    owner.arrive("google", &trip.answer(ANN)).await;
    owner.post(UNDO, &[]).await.assert_redirect_to(SECURITY);
    owner
        .get(SECURITY)
        .await
        .assert_dont_see("Your account won’t be deleted");
    assert_eq!(logged("account_kept").await, 1);
}

/// After the safety period, a login alone doesn't show anyone what goes on in the account.
#[laravel::test(app = create)]
async fn later_the_second_step_says_nothing_about_it(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    let (secret, _) = ann.turn_on().await;
    app.travel((WEEK - 60).seconds());
    ann.go("google", "sign-in", ANN).await;
    ann.second_step(&code(&secret, 0)).await.assert_redirect_to(ACCOUNT);
    ann.post(DELETE, &[]).await.assert_redirect_to(ACCOUNT);
    app.travel(1.day());
    let mut half = browser(&app, 2);
    half.go("google", "sign-in", ANN).await;
    half.get(SECOND_STEP).await.assert_dont_see(BANNER);
    half.second_step(&code(&secret, 0)).await.assert_redirect_to(ACCOUNT);
    assert_warns(&half.get(ACCOUNT).await);
}

/// They became the only owner during the 7 days.
#[laravel::test(app = create)]
async fn the_only_owner_of_an_organization_is_told_and_stays(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    browser(&app, 2).sign_up("google", BO).await;
    ann.post(DELETE, &[]).await;
    let now = laravel::now().timestamp();
    let organization = uuid7();
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "Org", created_at: now })
        .await?;
    db::table("memberships")
        .insert(
            values! { account_id: organization, person_id: person(ANN.email).await, role: "owner", created_at: now },
        )
        .await?;
    // Bo's request, a second later, isn't held up by that.
    app.travel(1.second());
    let mut bo = browser(&app, 2);
    bo.sign_in("google", BO).await;
    bo.post(DELETE, &[]).await;

    app.travel(7.days());
    job().await;
    assert_eq!((count("people").await, delete_at(ANN.email).await), (1, None));
    assert_eq!(
        (logged("deletion_dropped").await, logged("account_deleted").await),
        (1, 1)
    );
    ann.sign_in("google", ANN).await;
    let page = ann.get(ACCOUNT).await;
    page.assert_dont_see(BANNER);
    assert_says(
        &page,
        "The account wasn’t deleted, because you’re the only owner of an organization",
    );
    job().await;
    assert_eq!((count("people").await, logged("deletion_dropped").await), (1, 1));
    Ok(())
}

/// Connecting its login to another account deletes an empty one at once (Decision 41).
#[laravel::test(app = create)]
async fn an_account_that_waits_isnt_empty(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    ann.post(DELETE, &[]).await;
    let mut thief = browser(&app, 66);
    thief.sign_up("github", THIEF).await;
    thief.go("google", "connect", ANN).await;
    assert_says(&thief.get("/sign-in/new-login").await, "waits to be deleted");
    thief.post("/account/logins", &[("delete_empty", "true")]).await;
    assert_eq!((count("people").await, logged("account_removed").await), (2, 0));

    ann.post(KEEP, &[]).await;
    thief.post("/account/logins", &[("delete_empty", "true")]).await;
    assert_eq!((count("people").await, logged("account_removed").await), (1, 1));
}

#[laravel::test(app = create)]
async fn the_file_says_when_it_will_be_deleted(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app).await;
    ann.post(DELETE, &[]).await;
    let file: serde_json::Value = serde_json::from_str(&ann.post("/account/data", &[]).await.text())?;
    let at: Timestamp = file["person"]["account_will_be_deleted_at"].as_str().unwrap().parse()?;
    assert_eq!(Some(at), delete_at(ANN.email).await);
    Ok(())
}
