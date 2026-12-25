//! Deleting accounts that nobody has used for 24 months: never without an email, and never someone who is back
//! (record 0007, Decision 12).

use crate::support::mailbox::{self, Mail, Mailbox, News, SIGNATURE, create, try_again};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::id_of;
use crate::support::stand_in::SETTINGS;
use app::unused::{look, note_that_it_runs};
use app::{emails, session};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_email::{Outcome, Problem};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

/// On this day after the last sign-in the email goes out, and 30 days later the account can go.
const TOLD_AFTER: i64 = 731 + 14 - 30;

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn exists(person: Uuid) -> bool {
    let row = db::table("people").filter(col("id").eq(person)).exists();
    row.await.unwrap()
}

async fn told_at(person: Uuid) -> Option<Timestamp> {
    let row = db::table("people").filter(col("id").eq(person));
    let at: Option<Option<Timestamp>> = row.value("told_unused_at").await.unwrap();
    at.flatten()
}

/// Days go by, and the app runs all the time.
async fn days(app: &Application, days: i64) {
    app.travel((days * 24).hours());
    db::table("last_runs")
        .update(values! { ran_at: laravel::now().timestamp() })
        .await
        .unwrap();
}

/// One round: look, and send what is due.
async fn round() -> Vec<Mail> {
    emails::clean_up().await.unwrap();
    look().await.unwrap();
    match laravel::resolve::<Mailbox>().await {
        Ok(mailbox) => mailbox.open().await,
        Err(_) => Vec::new(),
    }
}

/// Ann signed up with one login, and never came back.
async fn ann(app: &Application) -> Uuid {
    app.freeze_second();
    Browser::new(app).sign_up("google", ANN).await;
    note_that_it_runs().await.unwrap();
    id_of(ANN.email).await
}

#[laravel::test(app = create)]
async fn an_unused_account_goes_30_days_after_the_email(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    days(&app, TOLD_AFTER - 1).await;
    assert_eq!(round().await.len(), 0);
    days(&app, 1).await;
    let mails = round().await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ANN.email);
    let on = (laravel::now().timestamp() + (30 * 24).hours())
        .strftime("%B %-d, %Y")
        .to_string();
    assert_eq!(mails[0].subject, format!("Your unused account will be deleted on {on}"));
    assert!(mails[0].text.contains(&format!("sign in once before {on}")));
    assert!(mails[0].text.contains("/sign-in\n") && !mails[0].text.contains("Ann"));
    assert_eq!(told_at(person).await, Some(laravel::now().timestamp()));

    days(&app, 29).await;
    assert_eq!(round().await.len(), 0, "it's told once");
    assert!(exists(person).await);
    days(&app, 1).await;
    let mails = round().await;
    assert!(!exists(person).await);
    assert_eq!(mails[0].subject, "Your Componentor account is deleted");
    assert!(mails[0].text.contains("Nobody had signed in for 24 months"));
    assert!(!mails[0].text.contains("If it wasn’t"));
    let entries = db::table("audit_log").filter(col("action").eq("unused_account_deleted"));
    assert_eq!(entries.count().await.unwrap(), 1);
    // It's on the list of deleted accounts, like any other.
    assert_eq!(count("deleted_accounts").await, 1);
}

#[laravel::test(app = create)]
async fn one_sign_in_keeps_it_for_another_24_months(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    days(&app, TOLD_AFTER).await;
    assert_eq!(round().await.len(), 1);
    days(&app, 30).await;
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    assert_eq!(told_at(person).await, None);
    assert_eq!(round().await.len(), 0);
    assert!(exists(person).await);
    days(&app, TOLD_AFTER - 1).await;
    assert_eq!(round().await.len(), 0);
    days(&app, 1).await;
    assert_eq!(round().await.len(), 1);
}

/// Someone who has lost the second step is still someone, and may need the recovery codes from a drawer.
#[laravel::test(app = create)]
async fn the_first_of_two_steps_is_enough(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.turn_on().await;
    emails::send_due().await.unwrap();
    days(&app, TOLD_AFTER).await;
    Mailbox::here().await.take();
    assert_eq!(round().await.len(), 1);
    days(&app, 30).await;
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/sign-in/second-step");
    round().await;
    assert!(exists(person).await);
}

/// No email, no deletion: whatever goes wrong with it, the 30 days don't begin.
#[laravel::test(app = create)]
async fn no_email_means_no_deletion(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let person = ann(&app).await;
    days(&app, TOLD_AFTER).await;
    // The supplier is down for 3 days, and then refuses.
    mailbox.always(Some(try_again(None)));
    for _ in 0..4 {
        round().await;
        assert_eq!(told_at(person).await, None);
        days(&app, 1).await;
    }
    mailbox.always(Some(Outcome::Refused {
        reason: Problem::Rejected.into(),
    }));
    days(&app, 40).await;
    round().await;
    assert_eq!(told_at(person).await, None);

    // It accepts, and says a day later that it didn't arrive.
    mailbox.always(None);
    days(&app, 40).await;
    let mails = round().await;
    assert!(told_at(person).await.is_some());
    days(&app, 1).await;
    let news = News {
        event: "1".to_owned(),
        id: mails[0].id.clone(),
        address: ANN.email.to_owned(),
        why: "blocked".to_owned(),
    };
    app.post("/email/reports")
        .header(SIGNATURE.0, SIGNATURE.1)
        .json(serde_json::to_value([news]).unwrap())
        .await
        .assert_status(204);
    assert_eq!(told_at(person).await, None);
    assert_eq!(round().await.len(), 0, "not again at once");
    days(&app, 40).await;
    assert!(exists(person).await);
    assert_eq!(round().await.len(), 1);

    // An address that never works gets no more emails, and the account stays.
    let news = News {
        event: "2".to_owned(),
        id: db::table("emails")
            .value::<Uuid>("id")
            .await
            .unwrap()
            .unwrap()
            .to_string(),
        address: ANN.email.to_owned(),
        why: "address".to_owned(),
    };
    app.post("/email/reports")
        .header(SIGNATURE.0, SIGNATURE.1)
        .json(serde_json::to_value([news]).unwrap())
        .await
        .assert_status(204);
    days(&app, 60).await;
    assert_eq!(round().await.len(), 0);
    assert!(exists(person).await);
}

fn only_the_log() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "log")
        .create()
}

/// A supplier that delivers nothing starts nothing, and nor does none.
#[laravel::test(app = only_the_log)]
async fn the_log_tells_nobody(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    for _ in 0..3 {
        days(&app, TOLD_AFTER).await;
        round().await;
        emails::send_due().await.unwrap();
    }
    assert_eq!((told_at(person).await, count("emails").await), (None, 0));
    assert!(exists(person).await);
}

#[laravel::test(app = create)]
async fn the_only_owner_of_an_organization_and_someone_who_leaves_anyway_are_not_told(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    let (organization, now) = (uuid7(), laravel::now().timestamp());
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "We", created_at: now })
        .await
        .unwrap();
    db::table("memberships")
        .insert(values! { account_id: organization, person_id: person, role: "owner", created_at: now })
        .await
        .unwrap();
    // With somebody else in it.
    let member = values! { account_id: organization, person_id: uuid7(), role: "member", created_at: now };
    db::table("memberships").insert(member).await.unwrap();
    days(&app, TOLD_AFTER).await;
    assert_eq!(round().await.len(), 0);

    // They were told, and became the only owner after that.
    db::table("memberships")
        .filter(col("account_id").eq(organization) & col("role").eq("owner"))
        .delete()
        .await
        .unwrap();
    assert_eq!(round().await.len(), 1);
    db::table("memberships")
        .insert(values! { account_id: organization, person_id: person, role: "owner", created_at: now })
        .await
        .unwrap();
    days(&app, 31).await;
    round().await;
    assert!(exists(person).await);

    // It waits to be deleted anyway, and has an email about that.
    db::table("memberships")
        .filter(col("account_id").eq(organization) & col("role").eq("owner"))
        .delete()
        .await
        .unwrap();
    db::table("people")
        .update(values! { delete_at: laravel::now().timestamp() + 1.hours(), told_unused_at: None::<Timestamp> })
        .await
        .unwrap();
    assert_eq!(round().await.len(), 0);
}

/// After a stop or a restored backup, sign-ins may be missing. Everyone has another 30 days.
#[laravel::test(app = create)]
async fn a_pause_starts_the_30_days_again(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    days(&app, TOLD_AFTER).await;
    round().await;
    days(&app, 29).await;
    note_that_it_runs().await.unwrap();
    // Short stops don't matter.
    app.travel(29.minutes());
    note_that_it_runs().await.unwrap();
    assert!(told_at(person).await.is_some());

    // The database is from an hour ago. She signed in since then, and it knows nothing of it.
    app.travel((24 + 1).hours());
    assert_eq!(round().await.len(), 1);
    assert!(exists(person).await);
    assert_eq!(told_at(person).await, Some(laravel::now().timestamp()));
    days(&app, 30).await;
    round().await;
    assert!(!exists(person).await);
}

/// A browser can stay signed in for days after the last sign-in, and the account counts as used that long.
#[laravel::test(app = create)]
async fn the_time_has_room_for_the_longest_session(app: Application) {
    let _http = honest();
    ann(&app).await;
    let two_years = std::time::Duration::from_hours(731 * 24);
    assert_eq!(app::unused::UNUSED_FOR, two_years + session::AT_MOST);
}

/// She signs in through one copy while the other deletes. Either she is in, and the account stays, or it was gone
/// before she came. And two copies tell her once.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_at_the_last_moment_wins() {
    let mailbox = Mailbox::default();
    let copy = || mailbox::configure(&mailbox);
    let mut stayed = 0;
    with_two_copies(copy, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let _http = (one.scope(async || honest()).await, two.scope(async || honest()).await);
        for round in 0..16_u8 {
            let mut ann = Browser::new(two);
            ann.ip = [10, 2, round, 1].into();
            let someone = if round % 2 == 0 { ANN } else { BO };
            let someone = Someone {
                id: 100 + u64::from(round),
                ..someone
            };
            ann.sign_up("google", someone).await;
            let person = one
                .scope(async || {
                    let long_ago = laravel::now().timestamp() - (24 * (TOLD_AFTER + 40)).hours();
                    let person = id_of(someone.email).await;
                    db::table("people")
                        .filter(col("id").eq(person))
                        .update(values! { last_signed_in_at: long_ago })
                        .await
                        .unwrap();
                    person
                })
                .await;
            let look = async || look().await.unwrap();
            tokio::join!(one.scope(look), two.scope(look));
            let send = async || emails::send_due().await.unwrap();
            tokio::join!(one.scope(send), two.scope(send));
            assert_eq!(mailbox.take().len(), 1, "round {round}");
            one.scope(async || {
                assert!(told_at(person).await.is_some());
                let before = laravel::now().timestamp() - (24 * 31).hours();
                db::table("people")
                    .filter(col("id").eq(person))
                    .update(values! { told_unused_at: before })
                    .await
                    .unwrap();
            })
            .await;

            let trip = ann.leave("google", "sign-in").await;
            let answer = two.scope(async || trip.answer(someone)).await;
            let (back, ()) = tokio::join!(ann.arrive("google", &answer), one.scope(look));
            back.assert_status(303);
            let is_there = one.scope(async || exists(person).await).await;
            let is_in = ann.who().await.is_some();
            assert_eq!(is_there, is_in, "round {round}");
            stayed += usize::from(is_there);
            one.scope(async || {
                for table in ["people", "identities", "accounts", "memberships", "emails"] {
                    db::table(table).delete().await.unwrap();
                }
            })
            .await;
        }
    })
    .await
    .unwrap();
    println!("{stayed} of 16 were faster than the deletion");
}

/// Nobody else would miss it (record 0007, Decision 12), so it goes with its only member.
#[laravel::test(app = create)]
async fn an_organization_with_nobody_else_in_it_keeps_no_unused_account(app: Application) {
    let _http = honest();
    let person = ann(&app).await;
    let (organization, now) = (uuid7(), laravel::now().timestamp());
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "We", created_at: now })
        .await
        .unwrap();
    db::table("memberships")
        .insert(values! { account_id: organization, person_id: person, role: "owner", created_at: now })
        .await
        .unwrap();
    db::table("site_names")
        .insert(values! { id: uuid7(), name: "bakery", account_id: organization, reserved_at: now })
        .await
        .unwrap();
    days(&app, TOLD_AFTER).await;
    assert_eq!(round().await.len(), 1);
    days(&app, 31).await;
    round().await;
    assert!(!exists(person).await);
    assert_eq!((count("accounts").await, count("memberships").await), (0, 0));
    // Released, like the names of the person.
    let released = db::table("site_names").filter(col("account_id").is_null() & col("released_at").is_not_null());
    assert_eq!(released.count().await.unwrap(), 1);
}
