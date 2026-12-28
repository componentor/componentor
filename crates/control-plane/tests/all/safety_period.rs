//! For 7 days after the first passkey or second step, a login that was connected before can undo it
//! (record 0003, Decision 44).

use crate::support::authenticator::{Device, RECOVERY, TURN_ON, code};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::people::Asker;
use app::safety;
use app::sign_in::Identity;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

const UNDO: &str = "/sign-in/undo";
const ACCOUNT: &str = "/account";
const SECURITY: &str = "/account/security";
const CONFIRM: &str = "/account/confirm?next=/account";
const SECOND_STEP: &str = "/sign-in/second-step";
const LINK: &str = "href=\"/sign-in/undo\"";
const BUTTON: &str = "Undo it all";

/// Whoever got into Ann's Google login. This is the login that they connect for themselves.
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

/// Passkeys, second steps and recovery codes.
async fn protection() -> [u64; 3] {
    [
        count("passkeys").await,
        count("second_steps").await,
        count("recovery_codes").await,
    ]
}

async fn ann() -> Uuid {
    let id = db::table("people").filter(col("email").eq(ANN.email)).value("id").await;
    id.unwrap().unwrap()
}

async fn since() -> Option<Timestamp> {
    let since: Option<Option<Timestamp>> = db::table("people")
        .filter(col("email").eq(ANN.email))
        .value("protected_since")
        .await
        .unwrap();
    since.flatten()
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

/// A browser at an address of its own, so that no limit on sign-ins is in the way.
fn browser(app: &Application, number: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, number].into();
    browser
}

/// Ann has had her account for a month, with Google.
async fn old_account(app: &Application) {
    app.freeze_second();
    browser(app, 1).sign_up("google", ANN).await;
    app.travel(30.days());
}

/// A thief with Ann's Google login who connects their own login and adds a passkey, with codes.
async fn thief(app: &Application) -> (Browser<'_>, Device) {
    let mut thief = browser(app, 66);
    thief.sign_in("google", ANN).await;
    thief.connect("github", THIEF).await.assert_redirect_to(SECURITY);
    app.travel(1.minute());
    let mut phone = Device::new();
    thief.add_passkey(&mut phone, "Not Ann’s").await;
    thief.save_codes(RECOVERY).await;
    (thief, phone)
}

async fn undo(browser: &mut Browser<'_>) {
    browser.post(UNDO, &[]).await.assert_redirect_to(SECURITY);
}

#[laravel::test(app = create)]
async fn the_owner_throws_out_a_thief_who_added_a_passkey_first(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let (mut thief, passkey) = thief(&app).await;
    app.travel(3.days());

    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    let page = owner.get(ACCOUNT).await;
    assert_says(&page, "Your account has new protection");
    assert_says(&page, LINK);
    // They can't change anything in the usual way, and that page shows the way out too.
    let id: Option<Uuid> = db::table("passkeys").value("id").await.unwrap();
    let remove = format!("/account/passkeys/{}/remove", id.unwrap());
    owner
        .post(&remove, &[])
        .await
        .assert_redirect_to("/account/confirm?next=/account/security");
    assert_says(&owner.get(CONFIRM).await, LINK);

    // Looking changes nothing.
    let page = owner.get(UNDO).await;
    for text in ["The passkey “Not Ann’s”", "10 recovery codes", BUTTON] {
        assert_says(&page, text);
    }
    page.assert_dont_see("Two-factor sign-in");
    assert_eq!(protection().await, [1, 0, 10]);

    let mut thief_again = browser(&app, 67);
    thief_again.use_passkey(&passkey, "sign-in").await;
    assert!(thief_again.who().await.is_some());
    let before = owner.clone();
    undo(&mut owner).await;
    assert_eq!((protection().await, since().await), ([0, 0, 0], None));
    assert_eq!(logged("protection_undone").await, 1);
    let page = owner.get(SECURITY).await;
    assert_says(&page, "disconnect every login below that isn’t yours");
    assert_says(&page, "change your password at Google");
    assert_says(&page, "Every passkey and two-factor sign-in were undone with Google");
    page.assert_dont_see("Your account has new protection");
    // Everyone else is out, and so is the owner's old token.
    for browser in [&mut thief, &mut thief_again, &mut before.clone()] {
        assert_eq!(browser.who().await, None);
    }
    let options = thief.ask("sign-in").await;
    thief
        .reply(&passkey.answer(&options))
        .await
        .assert_redirect_to("/sign-in");
    assert_eq!(thief.who().await, None);

    // A login is enough again, so the owner can disconnect the thief's.
    let theirs: Option<Uuid> = db::table("identities")
        .filter(col("provider").eq("github"))
        .value("id")
        .await
        .unwrap();
    let remove = format!("/account/logins/{}/remove", theirs.unwrap());
    owner.post(&remove, &[]).await.assert_redirect_to(SECURITY);
    assert_says(&owner.get(SECURITY).await, "GitHub is disconnected");
    owner.add_passkey(&mut Device::new(), "Phone").await;
}

/// The owner is stuck before they are signed in, and the thief has used up every limit on codes.
#[laravel::test(app = create)]
async fn it_works_at_the_second_step_whatever_the_limits_say(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut thief = browser(&app, 66);
    thief.sign_in("google", ANN).await;
    let (secret, codes) = thief.turn_on().await;
    app.travel(1.day());

    let mut guesser = browser(&app, 67);
    guesser.go("google", "sign-in", ANN).await;
    for _ in 0..7 {
        for _ in 0..5 {
            guesser.second_step("000000").await;
        }
        app.travel(10.minutes());
        guesser.go("google", "sign-in", ANN).await;
    }
    let mut owner = browser(&app, 1);
    owner.go("google", "sign-in", ANN).await.assert_redirect_to(SECOND_STEP);
    for _ in 0..5 {
        owner.second_step(&codes[0][..13]).await;
    }
    owner.second_step("wrong").await.assert_status(429);

    let page = owner.get(SECOND_STEP).await;
    assert_says(&page, "Codes from your app are paused");
    assert_says(&page, LINK);
    let page = owner.get(UNDO).await;
    assert_says(&page, "Two-factor sign-in, with its authenticator app");
    page.assert_dont_see("Not signed in");
    assert_eq!(owner.who().await, None);
    undo(&mut owner).await;
    assert_eq!(owner.who().await.as_deref(), Some(ANN.email));
    assert_eq!((protection().await, since().await), ([0, 0, 0], None));

    // The other sign-in that waited for its second step is over, and so are the codes.
    assert_eq!((thief.who().await, guesser.who().await), (None, None));
    guesser.get(SECOND_STEP).await.assert_redirect_to("/sign-in");
    guesser
        .second_step(&code(&secret, 0))
        .await
        .assert_redirect_to("/sign-in");
    guesser.post(UNDO, &[]).await.assert_redirect_to("/sign-in");
    assert_eq!(logged("protection_undone").await, 1);
}

#[laravel::test(app = create)]
async fn it_lasts_exactly_seven_days(app: Application) {
    let _http = honest();
    old_account(&app).await;
    thief(&app).await;
    app.travel((7 * 24 * 60 * 60 - 1).seconds());
    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    assert_says(&owner.get(UNDO).await, BUTTON);
    assert_says(&owner.get(ACCOUNT).await, LINK);

    // The page is open while the period ends.
    app.travel(1.second());
    owner.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    owner.get(UNDO).await.assert_redirect_to(SECURITY);
    assert_says(&owner.get(SECURITY).await, "There’s nothing to undo.");
    for page in [ACCOUNT, SECURITY] {
        owner.get(page).await.assert_dont_see(LINK);
    }
    owner.get(CONFIRM).await.assert_dont_see(LINK);
    assert_eq!(protection().await, [1, 0, 10]);
}

#[laravel::test(app = create)]
async fn at_the_second_step_it_ends_after_seven_days_too(app: Application) {
    let _http = honest();
    old_account(&app).await;
    browser(&app, 66).sign_in("google", ANN).await;
    let mut thief = browser(&app, 66);
    thief.sign_in("google", ANN).await;
    thief.turn_on().await;
    app.travel((7 * 24 * 60 * 60 - 1).seconds());
    let mut owner = browser(&app, 1);
    owner.go("google", "sign-in", ANN).await;
    assert_says(&owner.get(SECOND_STEP).await, LINK);
    app.travel(1.second());
    owner.get(SECOND_STEP).await.assert_dont_see(LINK);
    owner.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    owner.get(UNDO).await.assert_redirect_to(SECOND_STEP);
    assert_eq!((owner.who().await, count("second_steps").await), (None, 1));
}

/// Otherwise nobody would know how long it lasts, or a thief could start it again and again.
#[laravel::test(app = create)]
async fn only_the_first_protection_starts_it(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    assert_eq!(since().await, None);
    let mut phone = Device::new();
    ann.add_passkey(&mut phone, "Phone").await;
    let start = since().await;
    assert_eq!(start, Some(laravel::now().timestamp()));

    app.travel(2.minutes());
    ann.save_codes(RECOVERY).await;
    ann.add_passkey(&mut Device::new(), "Tablet").await;
    ann.turn_on().await;
    assert_eq!(since().await, start, "adding more");
    ann.post("/account/two-factor/off", &[]).await;
    let passkeys: Vec<Uuid> = db::table("passkeys").order_by(col("id")).pluck("id").await.unwrap();
    ann.post(&format!("/account/passkeys/{}/remove", passkeys[0]), &[])
        .await;
    assert_eq!((since().await, count("passkeys").await), (start, 1), "removing some");

    // The last one ends it, and the next begins another.
    ann.post(&format!("/account/passkeys/{}/remove", passkeys[1]), &[])
        .await;
    assert_eq!((since().await, count("passkeys").await), (None, 0));
    app.travel(2.minutes());
    ann.turn_on().await;
    assert_eq!(since().await, Some(laravel::now().timestamp()));
    let app_first = since().await;
    app.travel(2.minutes());
    ann.add_passkey(&mut phone, "Phone").await;
    ann.post("/account/two-factor/off", &[]).await;
    assert_eq!((since().await, count("passkeys").await), (app_first, 1));
    ann.post(&format!("/account/passkeys/{}/remove", passkeys[1]), &[])
        .await;
    assert_eq!(since().await, app_first);

    // Turning it off is enough when there's no passkey.
    let id: Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    ann.post(&format!("/account/passkeys/{id}/remove"), &[]).await;
    ann.turn_on().await;
    assert!(since().await.is_some());
    ann.post("/account/two-factor/off", &[]).await;
    assert_eq!((since().await, protection().await), (None, [0, 0, 0]));
}

/// Someone who had a passkey before there was a safety period.
#[laravel::test(app = create)]
async fn protection_from_before_has_no_period(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    let nothing = values! { protected_since: None::<Timestamp> };
    db::table("people").update(nothing).await.unwrap();
    for page in [ACCOUNT, SECURITY] {
        ann.get(page).await.assert_dont_see(LINK);
    }
    ann.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    ann.get(UNDO).await.assert_redirect_to(SECURITY);
    // One more doesn't begin one either.
    ann.add_passkey(&mut Device::new(), "Tablet").await;
    ann.turn_on().await;
    assert_eq!((since().await, count("passkeys").await), (None, 2));
}

/// The login of a thief is newer than that, or they connected it after their passkey.
#[laravel::test(app = create)]
async fn a_login_from_after_the_start_undoes_nothing(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    ann.turn_on().await;
    // In the same second doesn't count as before.
    ann.connect("github", BO).await.assert_redirect_to(SECURITY);
    app.travel(1.hour());

    let mut other = browser(&app, 2);
    other.go("github", "sign-in", BO).await.assert_redirect_to(SECOND_STEP);
    other.get(SECOND_STEP).await.assert_dont_see(LINK);
    other.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    other.get(UNDO).await.assert_redirect_to(SECOND_STEP);
    assert_says(&other.get(SECOND_STEP).await, "it can’t undo that");
    assert_eq!((other.who().await, count("second_steps").await), (None, 1));

    // Signed in, it's told which login to use.
    ann.go("github", "undo", BO).await.assert_redirect_to(UNDO);
    let page = ann.get(UNDO).await;
    assert_says(&page, "The login that you used is too new for this.");
    assert_says(&page, "Continue with Google");
    page.assert_dont_see("Continue with GitHub").assert_dont_see(BUTTON);
    ann.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    assert_eq!(count("second_steps").await, 1);
}

/// A login that moves here from an empty account is as new as any other.
#[laravel::test(app = create)]
async fn a_login_from_an_empty_account_is_new(app: Application) {
    let _http = honest();
    old_account(&app).await;
    browser(&app, 2).sign_up("github", THIEF).await;
    app.travel(30.days());
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    app.travel(1.minute());
    ann.connect("github", THIEF)
        .await
        .assert_redirect_to("/sign-in/new-login");
    ann.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to(SECURITY);
    let mut thief = browser(&app, 2);
    thief.sign_in("github", THIEF).await;
    thief.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    thief.get(UNDO).await.assert_dont_see(BUTTON);
    assert_eq!(count("passkeys").await, 1);
}

#[laravel::test(app = create)]
async fn the_login_must_have_been_proved_in_the_last_ten_minutes(app: Application) {
    let _http = honest();
    old_account(&app).await;
    thief(&app).await;
    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    app.travel((10 * 60 - 1).seconds());
    assert_says(&owner.get(UNDO).await, BUTTON);
    app.travel(1.second());
    let page = owner.get(UNDO).await;
    page.assert_dont_see(BUTTON).assert_dont_see("too new for this");
    assert_says(&page, "Continue with Google");
    owner.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    assert_eq!(count("passkeys").await, 1);

    // Someone else's login proves nothing, and neither does cancelling.
    owner.go("google", "undo", BO).await.assert_redirect_to(ACCOUNT);
    assert_says(&owner.get(ACCOUNT).await, "doesn’t open this account");
    owner.get(UNDO).await.assert_dont_see(BUTTON);
    let trip = owner.leave("google", "undo").await;
    let query = format!("error=access_denied&state={}", trip.get("state"));
    owner.arrive("google", &query).await;
    owner.get(UNDO).await.assert_dont_see(BUTTON);

    owner.go("google", "undo", ANN).await.assert_redirect_to(UNDO);
    assert_says(&owner.get(UNDO).await, BUTTON);
    undo(&mut owner).await;
    assert_eq!(count("passkeys").await, 0);
}

/// Undoing doesn't make the proof any fresher than it was.
#[laravel::test(app = create)]
async fn afterwards_the_login_counts_from_when_it_was_proved(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut thief = browser(&app, 66);
    thief.sign_in("google", ANN).await;
    thief.turn_on().await;
    app.travel(1.hour());
    let mut owner = browser(&app, 1);
    owner.go("google", "sign-in", ANN).await.assert_redirect_to(SECOND_STEP);
    app.travel(9.minutes());
    undo(&mut owner).await;
    owner.get("/account/passkeys/new").await.assert_ok();
    app.travel(1.minute());
    owner
        .get("/account/passkeys/new")
        .await
        .assert_redirect_to("/account/confirm?next=/account/passkeys/new");
}

/// A passkey proves more than a login everywhere else, but it's what a thief has here.
#[laravel::test(app = create)]
async fn a_passkey_is_no_login(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let (_, passkey) = thief(&app).await;
    let mut other = browser(&app, 2);
    other.use_passkey(&passkey, "sign-in").await.assert_redirect_to(ACCOUNT);
    other.use_passkey(&passkey, "confirm").await;
    other.get(UNDO).await.assert_dont_see(BUTTON);
    other.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    assert_eq!(count("passkeys").await, 1);
}

#[laravel::test(app = create)]
async fn strangers_and_accounts_without_protection_get_nothing(app: Application) {
    let _http = honest();
    old_account(&app).await;
    thief(&app).await;
    let mut stranger = browser(&app, 3);
    stranger.get(UNDO).await.assert_redirect_to("/sign-in");
    stranger
        .post(UNDO, &[])
        .await
        .assert_redirect_to("/sign-in?say=too-late-undo");
    stranger
        .post("/auth/google", &[("for", "undo")])
        .await
        .assert_redirect_to("/sign-in");
    let mut bo = browser(&app, 2);
    bo.sign_up("google", BO).await;
    bo.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    bo.get(UNDO).await.assert_redirect_to(SECURITY);
    assert_eq!((protection().await, logged("protection_undone").await), ([1, 0, 10], 0));
    // The login that Ann proved belongs to Bo by now.
    let bo_id: Uuid = db::table("people")
        .filter(col("email").eq(BO.email))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    db::table("identities")
        .filter(col("person_id").eq(ann().await) & col("provider").eq("google"))
        .update(values! { person_id: bo_id })
        .await
        .unwrap();
    owner.post(UNDO, &[]).await.assert_redirect_to(UNDO);
    assert_eq!(protection().await, [1, 0, 10]);
}

/// What was being set up in this browser belongs to what is gone.
#[laravel::test(app = create)]
async fn nothing_halfway_survives(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    let secret = ann.scan().await;
    ann.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await
        .assert_redirect_to(TURN_ON);
    let codes = ann.see_codes(TURN_ON).await;
    undo(&mut ann).await;
    ann.post(TURN_ON, &[("code", &codes[0])]).await;
    ann.post(RECOVERY, &[("code", &codes[0])]).await;
    assert_eq!((protection().await, since().await), ([0, 0, 0], None));
    assert_ne!(ann.scan().await, secret);
}

#[laravel::test(app = create)]
async fn people_hear_about_the_seven_days_when_they_begin(app: Application) {
    let _http = honest();
    old_account(&app).await;
    let mut ann = browser(&app, 1);
    ann.sign_in("google", ANN).await;
    let pages = ["/account/passkeys/new", "/account/two-factor/app"];
    for page in pages {
        assert_says(&ann.get(page).await, "For the first 7 days");
    }
    ann.add_passkey(&mut Device::new(), "Phone").await;
    for page in pages {
        ann.get(page).await.assert_dont_see("For the first 7 days");
    }
    let until = laravel::now().timestamp() + safety::PERIOD;
    let day = until.strftime("%B %-d, %Y at %H:%M").to_string();
    assert_says(&ann.get(ACCOUNT).await, &day);
}

/// Another browser signed this one out while its request was on the way.
#[laravel::test(app = create)]
async fn a_browser_that_was_just_signed_out_undoes_nothing(app: Application) -> laravel::Result<()> {
    let _http = honest();
    old_account(&app).await;
    let mut owner = browser(&app, 1);
    owner.sign_in("google", ANN).await;
    // This starts a new round.
    owner.turn_on().await;
    let google = Identity {
        provider: "google".to_owned(),
        user_id: ANN.id.to_string(),
        name: ANN.name.to_owned(),
        email: None,
        email_verified: false,
    };
    let by = By {
        person: ann().await,
        ip: [127, 0, 0, 1].into(),
    };
    for round in [0, 2] {
        assert!(!safety::undo(Asker { by, round }, &google).await?, "round {round}");
    }
    assert_eq!(protection().await, [0, 1, 10]);
    assert!(
        safety::undo(Asker { by, round: 1 }, &google).await?,
        "the test asks in the wrong way"
    );
    Ok(())
}
