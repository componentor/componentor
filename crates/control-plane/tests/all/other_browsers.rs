//! Disconnecting a login and turning on two-factor sign-in sign out every other browser (record 0003,
//! Decision 18).

use crate::support::authenticator::{Device, RECOVERY, TURN_ON, code};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::stand_in::SETTINGS;
use crate::support::{sent_cookie, with_test_routes};
use app::audit::By;
use app::passkeys;
use app::people::{self, Asker, Connected, Entry, Removed};
use app::second_step;
use app::session::Proof;
use app::sign_in::Identity;
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::prelude::*;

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

fn with_routes() -> Application {
    with_test_routes(app::testing::configure().with_envs(SETTINGS)).create()
}

async fn ann() -> Uuid {
    let id = db::table("people").filter(col("email").eq(ANN.email)).value("id").await;
    id.unwrap().unwrap()
}

/// The address that disconnects Ann's login at a provider.
async fn disconnect(provider: &str) -> String {
    let id: Option<Uuid> = db::table("identities")
        .filter(col("provider").eq(provider) & col("person_id").eq(ann().await))
        .value("id")
        .await
        .unwrap();
    format!("/account/logins/{}/remove", id.unwrap())
}

/// Two browsers of Ann's, and one of Bo's.
async fn three(app: &Application) -> (Browser<'_>, Browser<'_>, Browser<'_>) {
    let mut all = (Browser::new(app), Browser::new(app), Browser::new(app));
    all.0.sign_up("google", ANN).await;
    all.0.connect("github", ANN).await;
    all.1.sign_in("github", ANN).await;
    all.2.sign_up("google", BO).await;
    all
}

async fn assert_only_this_one(
    this: &mut Browser<'_>,
    before: &mut Browser<'_>,
    other: &mut Browser<'_>,
    bo: &mut Browser<'_>,
) {
    assert_eq!(count("sessions").await, 2, "the others' rows are gone too");
    assert_ne!(this.cookie, before.cookie);
    assert_eq!((other.who().await, before.who().await), (None, None));
    assert_eq!(this.who().await.as_deref(), Some(ANN.email));
    assert_eq!(bo.who().await.as_deref(), Some(BO.email));
}

#[laravel::test(app = create)]
async fn disconnecting_a_login_signs_out_every_other_browser(app: Application) {
    let _http = honest();
    let (mut one, mut two, mut bo) = three(&app).await;
    let mut before = one.clone();
    let path = disconnect("github").await;
    one.post(&path, &[]).await.assert_redirect_to("/account/security");
    let page = one.get("/account/security").await;
    assert!(page.text().contains("every other browser is signed out"));
    assert_only_this_one(&mut one, &mut before, &mut two, &mut bo).await;

    // The next one works as well, from this browser and at others that sign in again.
    two.sign_in("google", ANN).await;
    two.connect("github", ANN).await;
    // Either may go once both have been there for a week.
    let long_ago = laravel::now().timestamp() - 2 * app::safety::PERIOD;
    let older = db::table("identities")
        .update(db::values! { connected_at: long_ago })
        .await;
    older.unwrap();
    let path = disconnect("google").await;
    two.post(&path, &[]).await;
    assert_eq!((one.who().await, two.who().await.is_some()), (None, true));
}

#[laravel::test(app = create)]
async fn turning_on_two_factor_signs_out_every_other_browser(app: Application) {
    let _http = honest();
    let (mut one, mut two, mut bo) = three(&app).await;
    let secret = one.scan().await;
    one.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await;
    one.see_codes(TURN_ON).await;
    // Not before it's on.
    assert!(two.who().await.is_some());
    let mut before = one.clone();
    one.save_codes(TURN_ON).await;
    assert_only_this_one(&mut one, &mut before, &mut two, &mut bo).await;
    // This browser has just proved itself.
    one.get("/account/passkeys/new").await.assert_ok();
}

#[laravel::test(app = create)]
async fn no_other_change_signs_anyone_out(app: Application) {
    let _http = honest();
    let (mut one, mut two, _) = three(&app).await;
    let secret = one.scan().await;
    one.post("/account/two-factor/app", &[("code", &code(&secret, 0))])
        .await;
    one.save_codes(TURN_ON).await;
    two.go("google", "sign-in", ANN).await;
    two.second_step(&code(&secret, 1)).await.assert_redirect_to("/account");

    one.add_passkey(&mut Device::new(), "Phone").await;
    one.save_codes(RECOVERY).await;
    one.post("/account/two-factor/app/remove", &[]).await;
    one.post("/account/two-factor/off", &[]).await;
    let passkey: Uuid = db::table("passkeys").value("id").await.unwrap().unwrap();
    one.post(&format!("/account/passkeys/{passkey}/remove"), &[]).await;
    assert_eq!(logged("passkey_removed").await, 1);
    assert!(one.who().await.is_some() && two.who().await.is_some());
    // Nor does a change that is refused.
    let id = Uuid::nil();
    one.post(&format!("/account/logins/{id}/remove"), &[]).await;
    assert!(two.who().await.is_some());
}

// Halfway through a sign-in.

#[laravel::test(app = create)]
async fn a_sign_in_that_waits_for_its_second_step_is_over_too(app: Application) {
    let _http = honest();
    let mut phone = Device::new();
    let mut one = Browser::new(&app);
    one.sign_up("google", ANN).await;
    one.connect("github", ANN).await;
    one.add_passkey(&mut phone, "Phone").await;
    let codes = one.save_codes(TURN_ON).await;

    let mut waiting = Vec::new();
    for _ in 0..4 {
        let mut browser = Browser::new(&app);
        browser.go("google", "sign-in", ANN).await;
        waiting.push(browser);
    }
    let options = waiting[3].ask("second-step").await;
    // It's another login that goes.
    let path = disconnect("github").await;
    one.post(&path, &[]).await.assert_redirect_to("/account/security");

    waiting[0]
        .get("/sign-in/second-step")
        .await
        .assert_redirect_to("/sign-in");
    waiting[1].second_step(&codes[0]).await.assert_redirect_to("/sign-in");
    assert_eq!(
        waiting[2].ask("second-step").await,
        serde_json::json!({ "go": "/sign-in" })
    );
    waiting[3]
        .reply(&phone.answer(&options))
        .await
        .assert_redirect_to("/sign-in");
    for browser in &mut waiting {
        assert_eq!(browser.who().await, None);
    }
    assert_eq!(
        (logged("recovery_code_used").await, logged("second_step_passed").await),
        (0, 0)
    );

    // A new one works.
    waiting[0].go("google", "sign-in", ANN).await;
    waiting[0].second_step(&codes[0]).await.assert_redirect_to("/account");
}

// Someone who loses the race.

/// A sign-in had already found out that it may go on when the change came, and saves its session after it.
#[laravel::test(app = with_routes)]
async fn a_session_that_is_saved_just_after_the_change_opens_nothing(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut one, _, _) = three(&app).await;
    let github = Identity {
        provider: "github".to_owned(),
        user_id: ANN.id.to_string(),
        name: ANN.name.to_owned(),
        email: None,
        email_verified: false,
    };
    let Entry { person, round } = people::entry(&github).await?.unwrap();
    let path = disconnect("github").await;
    one.post(&path, &[]).await;

    let late = async |round: i64| {
        let response = app.post(format!("/t/sign-in/{person}/{round}")).await;
        let mut browser = Browser::new(&app);
        browser.cookie = sent_cookie(&response).map(|set| set.split(';').next().unwrap().to_owned());
        browser
    };
    assert_eq!(late(round).await.who().await, None);
    assert!(
        late(round + 1).await.who().await.is_some(),
        "the test signs in in another way"
    );
    Ok(())
}

/// Every way to change how someone gets in, from a browser that was signed out a moment ago.
#[laravel::test(app = create)]
async fn a_browser_that_was_just_signed_out_changes_nothing(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut one, _, _) = three(&app).await;
    one.connect("google", Someone { id: 7, ..ANN }).await;
    one.add_passkey(&mut Device::new(), "Phone").await;
    let mut bo = Browser::new(&app);
    let person = ann().await;
    let stale = Asker {
        by: By {
            person,
            ip: [127, 0, 0, 1].into(),
        },
        round: 0,
    };
    let path = disconnect("github").await;
    one.post(&path, &[]).await;
    let empty = Someone {
        email: "empty@example.com",
        ..BO
    };
    bo.sign_up("github", empty).await;

    let everything = async || {
        let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
        rows.remove("sessions");
        format!("{rows:?}")
    };
    let new = |id: u64| Identity {
        provider: "github".to_owned(),
        user_id: id.to_string(),
        name: String::new(),
        email: None,
        email_verified: false,
    };
    let codes = second_step::new_codes();
    let app_of_a_thief = || second_step::ProvedApp {
        secret: second_step::new_secret(),
        last_code: 0,
    };
    let on = ["google", "github"];
    let login: Uuid = people::logins(person).await?[0].id;
    let passkey = passkeys::list(person).await?[0].id;

    let before = everything().await;
    assert_eq!(people::connect(stale, &new(99)).await?, Connected::Nobody);
    assert_eq!(people::connect_from_empty(stale, &new(BO.id)).await?, Connected::Nobody);
    assert_eq!(
        people::remove_login(stale, login, &on, Proof::Strong).await?,
        Removed::NotTheirs
    );
    assert_eq!(passkeys::remove(stale, passkey, &on).await?, Removed::NotTheirs);
    assert!(!second_step::save_codes(stale, &codes).await?);
    assert!(!second_step::turn_on(stale, Some(app_of_a_thief()), &codes).await?);
    assert_eq!(everything().await, before);

    one.save_codes(TURN_ON).await;
    second_step::add_app(Asker { round: 2, ..stale }, app_of_a_thief()).await?;
    let before = everything().await;
    for round in [0, 1, 3] {
        let stale = Asker { round, ..stale };
        assert!(!second_step::add_app(stale, app_of_a_thief()).await?);
        assert_eq!(second_step::remove_app(stale).await?, Removed::NotTheirs);
        assert!(!second_step::turn_off(stale).await?);
        assert_eq!(everything().await, before, "round {round}");
    }
    let now = Asker { round: 2, ..stale };
    assert!(second_step::turn_off(now).await?, "the test asks in the wrong way");
    Ok(())
}
