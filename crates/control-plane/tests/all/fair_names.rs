//! What staff do about site names, and trying to get around the rules in record 0003, Decisions 22, 27, 29, 30, 41 and
//! 50 to 53.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::support::authenticator::Device;
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, appoint, id_of};
use crate::support::stand_in::SETTINGS;
use app::audit::By;
use app::fair_names::cases::{self, Case, Decided, Decision, Outcome, Undone, Warned, Which};
use app::fair_names::complaints::{self, Complaint};
use app::fair_names::reviews::{self, Review};
use app::fair_names::signs::{self, Kind, Sign};
use app::people::{self, Asker};
use app::site_names::rules::Name;
use app::site_names::{self, Reserved};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Span, Timestamp, ToSpan};
use serde_json::Value;

const LOOK: &str = "fair-names:look";
const CLEAN_UP: &str = "fair-names:clean-up";
const RULE: &str = "Hoarding names, or holding them for resale, is not allowed.";
const WHY: &str = "You have many names of shops in one town.";

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

const fn hours(hours: u64) -> Duration {
    Duration::from_hours(hours)
}

const SECOND: Duration = Duration::from_secs(1);

/// One second less than so many days.
fn just_before(days: i64) -> Span {
    (days * 24 * 60 * 60 - 1).seconds()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

/// Everything that a request could change, except for sessions, the counted tries, and that staff looked.
async fn everything() -> BTreeMap<String, Vec<Vec<Option<String>>>> {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
    let looks = ["review_opened", "case_opened", "complaint_opened", "person_opened"];
    let log = rows.get_mut("audit_log").unwrap();
    log.retain(|row| {
        !row.iter()
            .flatten()
            .any(|value| looks.contains(&value.trim_matches('\'')))
    });
    rows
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
fn assert_never_says(page: &TestResponse, text: &str) {
    assert!(!page.text().contains(text), "the page says {text:?}:\n{}", page.text());
}

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

/// Staff who has just signed in, so every check is fresh.
async fn at_work<'a>(app: &'a Application, key: &Device, last: u8) -> Browser<'a> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 9, 2, last].into();
    browser.use_passkey(key, "sign-in").await.assert_redirect_to("/account");
    browser
}

async fn account_of(someone: Someone) -> Uuid {
    let account = people::personal_account_id(id_of(someone.email).await).await;
    account.unwrap().unwrap()
}

async fn asker(someone: Someone) -> Asker {
    let person = people::find(id_of(someone.email).await).await.unwrap().unwrap();
    Asker {
        by: By {
            person: person.id,
            ip: [127, 0, 0, 1].into(),
        },
        round: person.session_round,
    }
}

/// Names that an account reserved at these times, without the pages and their limits.
async fn give(account: Uuid, start: &str, times: impl IntoIterator<Item = Timestamp>) -> Vec<Uuid> {
    let mut ids = Vec::new();
    let mut rows = Vec::new();
    for (number, at) in times.into_iter().enumerate() {
        let id = uuid7();
        rows.push(values! { id: id, name: format!("{start}-{number}"), account_id: account, reserved_at: at });
        ids.push(id);
    }
    db::table("site_names").insert(rows).await.unwrap();
    ids
}

/// So many names, one a week, so that only their number is a sign.
async fn give_slowly(account: Uuid, start: &str, how_many: u64) -> Vec<Uuid> {
    let times = (0..how_many).map(|week| now() - hours(week * 7 * 24));
    give(account, start, times).await
}

async fn found(account: Uuid) -> Vec<Sign> {
    signs::find().await.unwrap().remove(&account).unwrap_or_default()
}

async fn shows(account: Uuid) -> Vec<Kind> {
    found(account).await.iter().map(|sign| sign.kind).collect()
}

async fn open_review(account: Uuid) -> Option<Review> {
    let all = reviews::of(account).await.unwrap();
    assert!(all.iter().filter(|review| review.closed_at.is_none()).count() <= 1);
    all.into_iter().find(|review| review.closed_at.is_none())
}

async fn open_case(account: Uuid) -> Case {
    cases::open_of(account).await.unwrap().expect("there's an open warning")
}

async fn last_case(account: Uuid) -> Case {
    cases::of(account).await.unwrap().remove(0)
}

async fn last_complaint(account: Uuid) -> Complaint {
    complaints::of(account).await.unwrap().remove(0)
}

async fn outcomes(case: Uuid) -> Vec<(String, Option<String>)> {
    let names = cases::names_of(case).await.unwrap();
    names.into_iter().map(|name| (name.name, name.outcome)).collect()
}

async fn is_held(id: Uuid) -> bool {
    let name = db::table("site_names").filter(col("id").eq(id) & col("released_at").is_null());
    name.exists().await.unwrap()
}

/// Ann has 21 names and is on the list. Gives the IDs of her names, the newest first.
async fn listed(app: &Application) -> (Browser<'_>, Vec<Uuid>, Review) {
    let ann = sign_up(app, ANN).await;
    let account = account_of(ANN).await;
    let names = give_slowly(account, "shop", 21).await;
    app.tick(LOOK).await.unwrap();
    let review = open_review(account).await.expect("she is on the list");
    (ann, names, review)
}

async fn warn_about(cy: &mut Browser<'_>, review: &Review, names: &[Uuid]) -> TestResponse {
    let ids: Vec<_> = names.iter().map(ToString::to_string).collect();
    let mut form: Vec<_> = ids.iter().map(|id| ("names[]", id.as_str())).collect();
    form.push(("reason", WHY));
    cy.post(&format!("/staff/reviews/{}/warn", review.id), &form).await
}

/// `release` for these names and `keep` for the others.
async fn decide_with(
    cy: &mut Browser<'_>,
    case: Uuid,
    release: &[Uuid],
    keep: &[Uuid],
    more: &[(&str, &str)],
) -> TestResponse {
    let field = |id: &Uuid| format!("outcome[{id}]");
    let (release, keep): (Vec<_>, Vec<_>) = (release.iter().map(field).collect(), keep.iter().map(field).collect());
    let mut form: Vec<(&str, &str)> = vec![("reason", "Two of them are clearly for sale.")];
    form.extend(release.iter().map(|name| (name.as_str(), "release")));
    form.extend(keep.iter().map(|name| (name.as_str(), "keep")));
    form.extend(more);
    cy.post(&format!("/staff/cases/{case}/decide"), &form).await
}

/// What the button "Reviewed and fine" sends from this page, with a reason.
fn fine_form(page: &TestResponse, reason: &str) -> Vec<(String, String)> {
    let page = page.text();
    let hidden = page.split("<input type=\"hidden\" name=\"").skip(1);
    let mut form: Vec<_> = hidden
        .map(|field| {
            let (name, rest) = field.split_once("\" value=\"").unwrap();
            (name.to_owned(), rest.split('"').next().unwrap().to_owned())
        })
        .collect();
    form.push(("reason".to_owned(), reason.to_owned()));
    form
}

async fn send_fine(cy: &mut Browser<'_>, review: Uuid, form: &[(String, String)]) -> TestResponse {
    let form: Vec<_> = form.iter().map(|(name, value)| (&**name, &**value)).collect();
    cy.post(&format!("/staff/reviews/{review}/fine"), &form).await
}

/// Open the review, and say that all is well.
async fn find_fine(cy: &mut Browser<'_>, review: Uuid, reason: &str) -> TestResponse {
    let page = cy.get(&format!("/staff/reviews/{review}")).await;
    send_fine(cy, review, &fine_form(&page, reason)).await
}

async fn complain(cy: &mut Browser<'_>, name: &str) -> TestResponse {
    let form = [
        ("name", name),
        ("who", "Mr. Baker, baker@example.org"),
        ("text", "They say that they are my bakery."),
    ];
    cy.post("/staff/complaints", &form).await
}

async fn close(cy: &mut Browser<'_>, complaint: Uuid, decision: &str) -> TestResponse {
    let form = [("decision", decision), ("reason", "This name is somebody’s brand.")];
    cy.post(&format!("/staff/complaints/{complaint}/close"), &form).await
}

// The signs, just below and above.

#[laravel::test(app = create)]
async fn more_than_twenty_names_are_many(app: Application) -> laravel::Result<()> {
    let _http = honest();
    sign_up(&app, ANN).await;
    let account = account_of(ANN).await;
    give_slowly(account, "shop", 20).await;
    assert_eq!(found(account).await, []);
    let one_more = give_slowly(account, "more", 1).await[0];
    let many = |accounts| Sign {
        kind: Kind::Many,
        names: 21,
        accounts: Some(accounts),
        times: None,
    };
    assert_eq!(found(account).await, [many(1)]);

    // A name that is released keeps nobody from anything.
    db::table("site_names")
        .filter(col("id").eq(one_more))
        .update(values! { released_at: now() })
        .await?;
    assert_eq!(found(account).await, []);

    // One name in another account of hers, and they are together.
    let organization = uuid7();
    db::table("accounts")
        .insert(values! { id: organization, kind: "organization", name: "Org", created_at: now() })
        .await?;
    give_slowly(organization, "org", 1).await;
    let ann = id_of(ANN.email).await;
    let role = async |role: &str| {
        db::table("memberships")
            .filter(col("account_id").eq(organization))
            .delete()
            .await?;
        let member = values! { account_id: organization, person_id: ann, role: role, created_at: now() };
        db::table("memberships").insert(member).await
    };
    role("admin").await?;
    assert_eq!(found(account).await, []);
    role("owner").await?;
    assert_eq!(found(account).await, [many(2)]);
    assert_eq!(
        (signs::count(account).await?, signs::count(organization).await?),
        (21, 1)
    );
    // An account that has them all is on the list by itself, and only that one.
    give_slowly(organization, "orgs", 20).await;
    assert_eq!(found(organization).await, [many(1)]);
    assert_eq!(found(account).await, []);
    Ok(())
}

#[laravel::test(app = create)]
async fn more_than_ten_names_within_a_day_are_fast(app: Application) {
    let _http = honest();
    app.freeze_second();
    for (someone, last, is_fast) in [
        // Ten at once, and one exactly a day later.
        (ANN, hours(24), false),
        (BO, hours(24) - SECOND, true),
    ] {
        sign_up(&app, someone).await;
        let account = account_of(someone).await;
        let first = now() - hours(100);
        let times = (0..10).map(|_| first).chain([first + last]);
        give(account, &format!("fast-{}", someone.id), times).await;
        let fast = Sign {
            kind: Kind::Fast,
            names: 11,
            accounts: None,
            times: None,
        };
        let expected = if is_fast { vec![fast] } else { Vec::new() };
        assert_eq!(found(account).await, expected);
    }
}

#[laravel::test(app = create)]
async fn accounts_from_one_address_are_connected_for_a_week(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let people = [ANN, BO, CY];
    let mut accounts = Vec::new();
    for someone in people {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 7, 7, 7].into();
        browser.sign_up("google", someone).await;
        accounts.push(account_of(someone).await);
    }
    // No sign needs more than 7 of anyone.
    for (number, account) in accounts.iter().enumerate() {
        give(*account, &format!("many-{number}"), (0..7).map(|_| now())).await;
    }
    let connected = Sign {
        kind: Kind::Connected,
        names: 21,
        accounts: Some(3),
        times: None,
    };
    for account in &accounts {
        assert_eq!(found(*account).await, [connected]);
    }
    let made = signs::connected_to(accounts[0]).await?;
    assert_eq!(made.iter().map(|made| made.id).collect::<Vec<_>>(), accounts[1..]);

    let entry = |account: Uuid| {
        db::table("audit_log").filter(col("action").eq("account_created") & col("target_id").eq(account))
    };
    // Exactly a week after the first is too late.
    let first = now();
    entry(accounts[2])
        .update(values! { happened_at: first + hours(7 * 24) })
        .await?;
    assert_eq!(found(accounts[0]).await, []);
    entry(accounts[2])
        .update(values! { happened_at: first + hours(7 * 24) - SECOND })
        .await?;
    assert_eq!(found(accounts[0]).await, [connected]);
    // Another address, another person.
    entry(accounts[2]).update(values! { ip_address: "10.7.7.8" }).await?;
    assert_eq!(found(accounts[0]).await, []);
    entry(accounts[2]).update(values! { ip_address: "10.7.7.7" }).await?;
    // Twenty names together are few enough.
    let one = db::table("site_names").filter(col("name").eq("many-1-0"));
    one.update(values! { released_at: now() }).await?;
    assert_eq!(found(accounts[0]).await, []);
    one.update(values! { released_at: None::<Timestamp> }).await?;

    // An address counts for 30 days, whether or not the clean-up has been there.
    for account in &accounts {
        entry(*account).update(values! { happened_at: first }).await?;
    }
    app.travel(just_before(30));
    assert_eq!(found(accounts[0]).await, [connected]);
    app.travel(1.seconds());
    assert_eq!(found(accounts[0]).await, []);
    assert!(signs::connected_to(accounts[0]).await?.is_empty());
    Ok(())
}

#[laravel::test(app = create)]
async fn a_name_taken_back_three_times_is_a_sign(app: Application) -> laravel::Result<()> {
    let _http = honest();
    sign_up(&app, ANN).await;
    let account = account_of(ANN).await;
    let me = asker(ANN).await;
    let Reserved::Done(id) = site_names::reserve(me, account, &Name::parse("bakery").unwrap()).await? else {
        panic!("it was free");
    };
    for round in 1..=3 {
        assert_eq!(found(account).await, [], "round {round}");
        site_names::release(me, id).await?;
        site_names::take_back(me, id).await?;
    }
    let taken_back = Sign {
        kind: Kind::TakenBack,
        names: 1,
        accounts: None,
        times: Some(3),
    };
    assert_eq!(found(account).await, [taken_back]);
    site_names::release(me, id).await?;
    assert_eq!(found(account).await, []);
    Ok(())
}

// The list.

#[laravel::test(app = create)]
async fn the_job_only_changes_the_list(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let account = account_of(ANN).await;
    give_slowly(account, "shop", 21).await;
    let before = everything().await;
    app.tick(LOOK).await?;
    let mut after = everything().await;
    for table in ["name_reviews", "name_review_signs"] {
        assert_eq!(after[table].len(), 1, "{table}");
        after.insert(table.to_owned(), Vec::new());
    }
    assert_eq!(after, before);

    // The next day it brings the figures up to date, on the same line.
    give_slowly(account, "more", 2).await;
    app.travel(24.hours());
    app.tick(LOOK).await?;
    assert_eq!(count("name_reviews").await, 1);
    let review = open_review(account).await.unwrap();
    assert_eq!(reviews::signs_of(review.id).await?[0].sign.names, 23);

    // Nothing is different for her, and nobody tells her.
    let page = ann.get("/account").await;
    for never in ["review", "warning", "hoard"] {
        assert_never_says(&page, never);
    }
    ann.post("/account/names", &[("name", "one-more")])
        .await
        .assert_status(303);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_account_that_is_fine_comes_back_only_for_a_reason(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_ann, _, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    let staff_page = cy.get("/staff").await;
    assert_says(&staff_page, &format!("/staff/reviews/{}", review.id));
    assert_says(&staff_page, "21 names");
    let page = cy.get(&format!("/staff/reviews/{}", review.id)).await;
    page.assert_ok();
    for says in [
        "A sign is not proof",
        "21 names",
        "shop-0",
        "shop-20",
        ANN.email,
        "Reviewed and fine",
    ] {
        assert_says(&page, says);
    }
    assert_never_says(&page, "share an IP address");
    assert_eq!(logged("review_opened").await, 1);

    find_fine(&mut cy, review.id, "A chain with 21 shops.")
        .await
        .assert_redirect_to("/staff");
    assert_says(&cy.get("/staff").await, "off the list");
    let closed = reviews::find(review.id).await?.unwrap();
    assert_eq!(
        (closed.names_then, closed.reason.as_deref()),
        (Some(21), Some("A chain with 21 shops."))
    );
    assert_eq!(closed.closed_by, Some(id_of(CY.email).await));
    assert_eq!(logged("review_closed").await, 1);
    // Not twice.
    find_fine(&mut cy, review.id, "Again.").await;
    assert_eq!(logged("review_closed").await, 1);

    let is_listed = async || {
        app.tick(LOOK).await.unwrap();
        open_review(account).await
    };
    assert!(is_listed().await.is_none());
    give_slowly(account, "more", 20).await;
    assert!(is_listed().await.is_none(), "41 names are less than twice as many");
    give_slowly(account, "last", 1).await;
    let again = is_listed().await.expect("42 names are twice as many");
    let mut cy = at_work(&app, &key, 4).await;
    // The page has the earlier decision.
    assert_says(
        &cy.get(&format!("/staff/reviews/{}", again.id)).await,
        "A chain with 21 shops.",
    );
    find_fine(&mut cy, again.id, "Still fine.").await;
    assert!(is_listed().await.is_none());

    // Another kind of sign.
    db::table("site_names").delete().await?;
    give(account, "fast", (0..11).map(|_| now())).await;
    let fast = is_listed().await.expect("it's a new kind of sign");
    assert_eq!(shows(account).await, [Kind::Fast]);
    find_fine(&mut cy, fast.id, "Fine.").await;
    assert!(is_listed().await.is_none());
    Ok(())
}

/// Decision 50: that others use the same IP address is never the only reason.
#[laravel::test(app = create)]
async fn a_shared_address_is_never_reason_enough(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    for someone in [ANN, BO, DI] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 7, 7, 7].into();
        browser.sign_up("google", someone).await;
        give(
            account_of(someone).await,
            &format!("some-{}", someone.id),
            (0..7).map(|_| now()),
        )
        .await;
    }
    app.tick(LOOK).await?;
    assert_eq!(count("name_reviews").await, 3);
    let account = account_of(ANN).await;
    let ann = id_of(ANN.email).await;
    let review = open_review(account).await.unwrap();
    let mut cy = at_work(&app, &key, 3).await;
    let page = cy.get(&format!("/staff/reviews/{}", review.id)).await;
    for says in [
        "Many people can share an IP address.",
        "Offices, schools and mobile networks do.",
        &id_of(BO.email).await.to_string(),
    ] {
        assert_says(&page, says);
    }
    assert_never_says(&page, "10.7.7.7");

    let names: Vec<Uuid> = db::table("site_names")
        .filter(col("account_id").eq(account))
        .pluck("id")
        .await?;
    let form = cy.get(&format!("/staff/reviews/{}/warn", review.id)).await;
    assert_says(&form, "name=\"stands_alone\"");
    assert_says(&cy.get(&format!("/staff/people/{ann}")).await, "name=\"stands_alone\"");
    let before = everything().await;
    warn_about(&mut cy, &review, &names).await;
    assert_says(&cy.get("/staff").await, "Your reason must stand without it.");
    cy.block(ann).await;
    assert_says(&cy.get("/staff").await, "Your reason must stand without it.");
    assert_eq!(everything().await, before);

    // With a reason of its own it can be done, and the same is asked again before a name goes.
    let staff = asker(CY).await;
    let which = Which::These(names.clone());
    assert_eq!(
        cases::warn(staff, &review, &which, WHY, false).await?,
        Warned::NeedsOwnReason
    );
    let Warned::Done(id) = cases::warn(staff, &review, &which, WHY, true).await? else {
        panic!("it stands alone");
    };
    let case = cases::find(id).await?.unwrap();
    cases::note_email(staff, &case, cases::Email::Sent).await?;
    app.travel(14.days());
    let all = Decision::Each {
        release: names.clone(),
        keep: Vec::new(),
    };
    let decide = async |stands_alone| cases::decide(staff, &case, &all, false, WHY, stands_alone).await;
    assert_eq!(decide(false).await?, Decided::NeedsOwnReason);
    assert_eq!(decide(true).await?, Decided::Done(7));

    // Another sign, or a complaint, is something else to go by.
    let bo = id_of(BO.email).await;
    assert!(app::fair_names::only_shares_an_address(bo).await?);
    let added = complaints::add(staff, "some-2-0", "Someone", "It’s mine.").await?;
    assert!(matches!(added, complaints::Added::Done(_)));
    assert!(!app::fair_names::only_shares_an_address(bo).await?);
    let complaint = last_complaint(account_of(BO).await).await;
    complaints::close(staff, &complaint, complaints::Decision::Nothing, "It isn’t.").await?;
    assert!(app::fair_names::only_shares_an_address(bo).await?);
    assert_eq!(
        app::bans::block(staff, bo, WHY, false).await?,
        app::bans::Blocked::NeedsOwnReason
    );
    assert_eq!(app::bans::block(staff, bo, WHY, true).await?, app::bans::Blocked::Done);
    Ok(())
}

// From a warning to an appeal.

#[laravel::test(app = create)]
async fn a_warning_an_answer_a_decision_and_an_appeal(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    let (mut ann, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    let form = cy.get(&format!("/staff/reviews/{}/warn", review.id)).await;
    assert_says(&form, "All 21 names");
    warn_about(&mut cy, &review, &names[..3]).await;
    let case = open_case(account).await;
    let staff_page = format!("/staff/cases/{}", case.id);
    let hers = format!("/account/cases/{}", case.id);
    assert_eq!(logged("names_warned").await, 1);
    // It has left the list of reviews, and is among the warnings.
    let start = cy.get("/staff").await;
    assert_never_says(&start, &format!("/staff/reviews/{}", review.id));
    assert_says(&start, "Write the email");
    assert_says(&cy.get(&staff_page).await, ANN.email);
    assert_eq!(case.seen_at, None);

    // She sees it on every page, before the email too. Then the days haven't started.
    for path in [
        "/account",
        "/account/names",
        "/account/names/new",
        "/account/data",
        "/account/details",
    ] {
        let page = ann.get(path).await;
        page.assert_ok();
        for says in [
            RULE,
            "shop-0",
            "shop-1",
            "shop-2",
            WHY,
            "there’s no last day yet",
            "Send the answer",
        ] {
            assert_says(&page, says);
        }
    }
    assert_eq!(open_case(account).await.seen_at, Some(now()));
    let reserve = async |browser: &mut Browser<'_>, name: &str| {
        browser.post("/account/names", &[("name", name)]).await;
        let is_there = db::table("site_names").filter(col("name").eq(name)).exists().await;
        is_there.unwrap()
    };
    assert!(reserve(&mut ann, "before-it").await);

    app.travel(1.hours());
    let warned = now();
    let mut cy = at_work(&app, &key, 3).await;
    cy.post(&format!("{staff_page}/email"), &[("email", "sent")])
        .await
        .assert_redirect_to(&staff_page);
    assert_eq!(open_case(account).await.last_day(), Some(warned + hours(14 * 24)));
    let page = ann.get("/account/names/new").await;
    assert_says(&page, "You can’t reserve more names until");
    assert_never_says(&page, "action=\"/account/names\"");
    assert!(!reserve(&mut ann, "during-it").await);
    // The rest works as before.
    ann.go("google", "confirm", ANN).await;
    ann.post(&format!("/account/names/{}/release", names[20]), &[]).await;
    assert!(!is_held(names[20]).await);
    ann.post(&format!("/account/names/{}/take-back", names[20]), &[]).await;
    assert!(is_held(names[20]).await);

    // One second before the end, nothing can be released.
    app.travel(just_before(14));
    let mut cy = at_work(&app, &key, 4).await;
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    assert!(!reserve(&mut ann, "during-it").await);
    let before = everything().await;
    decide_with(&mut cy, case.id, &names[..2], &names[2..3], &[]).await;
    assert_says(&cy.get(&staff_page).await, "still has time to answer");
    assert_eq!(everything().await, before);
    app.travel(1.seconds());
    assert!(reserve(&mut ann, "after-it").await);

    // Her answer still counts, and nobody decides without having seen it.
    let page = ann.get("/account").await;
    assert_says(&page, "Your 14 days ended on");
    ann.post(&format!("{hers}/answer"), &[("text", "I build sites for shops.")])
        .await
        .assert_redirect_to(&hers);
    ann.post(&format!("{hers}/answer"), &[("text", "Another one.")]).await;
    assert_says(&ann.get(&hers).await, "You’ve answered already.");
    let before = everything().await;
    decide_with(&mut cy, case.id, &names[..2], &names[2..3], &[]).await;
    assert_says(
        &cy.get(&staff_page).await,
        "The owner has answered since you opened this page.",
    );
    let saw = [("saw_answer", "true")];
    // Every name, and each once.
    decide_with(&mut cy, case.id, &names[..2], &[], &saw).await;
    assert_says(&cy.get(&staff_page).await, "Decide about every name.");
    assert_eq!(everything().await, before);
    let page = cy.get(&staff_page).await;
    assert_says(&page, "I build sites for shops.");
    assert_never_says(&page, "checked");

    // She released one of them herself an hour ago. That one starts again too, and she can't take it back.
    ann.sign_in("google", ANN).await;
    ann.go("google", "confirm", ANN).await;
    ann.post(&format!("/account/names/{}/release", names[1]), &[]).await;
    app.travel(1.hours());
    let mut cy = at_work(&app, &key, 5).await;
    decide_with(&mut cy, case.id, &names[..2], &names[2..3], &saw)
        .await
        .assert_redirect_to(&staff_page);
    let decided = now();
    assert_eq!(
        outcomes(case.id).await,
        [("shop-0", "released"), ("shop-1", "released"), ("shop-2", "kept")]
            .map(|(name, outcome)| (name.to_owned(), Some(outcome.to_owned())))
    );
    assert_eq!(
        (
            logged("names_decided").await,
            logged("site_name_released_by_staff").await
        ),
        (1, 2)
    );
    let closed = reviews::find(review.id).await?.unwrap();
    assert_eq!((closed.closed_at, closed.reason), (Some(decided), None));

    // What she can do about it.
    let page = ann.get("/account").await;
    assert_never_says(&page, "Send the answer");
    assert_says(&page, &hers);
    assert_says(&page, "Released by us");
    for name in &names[..2] {
        ann.post(&format!("/account/names/{name}/take-back"), &[]).await;
        assert!(!is_held(*name).await);
        assert_says(
            &ann.get(&format!("/account/names/{name}")).await,
            "You can’t take it back yourself",
        );
    }
    assert!(!reserve(&mut ann, "shop-0").await || !is_held(names[0]).await);
    let page = ann.get(&hers).await;
    for says in [
        "Two of them are clearly for sale.",
        "I build sites for shops.",
        "Do you think this is wrong?",
    ] {
        assert_says(&page, says);
    }
    ann.post(&format!("{hers}/appeal"), &[("text", "They are for three customers.")])
        .await;
    ann.post(&format!("{hers}/appeal"), &[("text", "Again.")]).await;
    assert_says(&ann.get(&hers).await, "You’ve sent an appeal already.");
    assert_says(&cy.get("/staff").await, &staff_page);

    // Not the one who decided, while there's someone else.
    let no = [("reason", "We looked again.")];
    cy.post(&format!("{staff_page}/reject"), &no).await;
    assert_says(&cy.get(&staff_page).await, "another member of staff must answer");
    assert_eq!(logged("appeal_rejected").await, 0);

    // Someone else says yes, one second before the names are free.
    app.travel(just_before(7));
    let mut di = at_work(&app, &other_key, 6).await;
    di.post(
        &format!("{staff_page}/undo"),
        &[("name", "all"), ("reason", "She showed us.")],
    )
    .await
    .assert_redirect_to(&staff_page);
    assert_eq!(
        (logged("site_name_given_back").await, logged("appeal_granted").await),
        (2, 1)
    );
    for name in &names {
        assert!(is_held(*name).await);
    }
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    let page = ann.get(&hers).await;
    assert_says(&page, "You were right.");
    assert_says(&page, "She showed us.");
    ann.post(&format!("{hers}/appeal"), &[("text", "More.")]).await;
    assert_eq!(logged("appeal_written").await, 1);
    // Then they are hers in every way.
    ann.post(&format!("/account/names/{}/release", names[0]), &[]).await;
    ann.post(&format!("/account/names/{}/take-back", names[0]), &[]).await;
    assert!(is_held(names[0]).await);
    Ok(())
}

#[laravel::test(app = create)]
async fn after_seven_days_a_released_name_is_free(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut bo = sign_up(&app, BO).await;
    let mut cy = at_work(&app, &key, 3).await;
    warn_about(&mut cy, &review, &names[..2]).await;
    let case = open_case(account).await;
    cy.post(&format!("/staff/cases/{}/email", case.id), &[("email", "sent")])
        .await;
    app.travel(14.days());
    let mut cy = at_work(&app, &key, 4).await;
    decide_with(&mut cy, case.id, &names[..2], &[], &[]).await;
    assert!(!is_held(names[0]).await && !is_held(names[1]).await);

    app.travel(just_before(7));
    bo.sign_in("google", BO).await;
    bo.post("/account/names", &[("name", "shop-0")]).await;
    let holder = async |name: &str| {
        let held = db::table("site_names").filter(col("name").eq(name) & col("released_at").is_null());
        held.value::<Uuid>("account_id").await.unwrap()
    };
    assert_eq!(holder("shop-0").await, None);
    app.travel(1.seconds());
    bo.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(holder("shop-0").await, Some(account_of(BO).await));

    // Then nobody can undo it, and a yes to the appeal gives back nothing that is someone else's.
    let staff = asker(CY).await;
    let case = cases::find(case.id).await?.unwrap();
    assert_eq!(cases::undo(staff, &case, None, "Sorry.").await?, Undone::Over);
    cases::appeal(asker(ANN).await, case.id, "They are mine.").await?;
    let undone = cases::undo(staff, &case, None, "You were right, but it’s too late.").await?;
    assert_eq!(undone, Undone::Done { back: 0, free: 2 });
    assert_eq!(logged("appeal_granted").await, 1);
    assert_eq!(holder("shop-0").await, Some(account_of(BO).await));
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    let page = ann.get(&format!("/account/cases/{}", case.id)).await;
    assert_says(&page, "You were right, but it’s too late.");
    assert_says(&page, "Released, and free for everyone now");
    // She can have the other one again, as anyone can.
    ann.post("/account/names", &[("name", "shop-1")]).await;
    assert_eq!(holder("shop-1").await, Some(account));
    Ok(())
}

/// Ann has 3 names less since a moment ago. Gives the case, and the IDs of the names.
async fn released(app: &Application, key: &Device) -> (Uuid, Vec<Uuid>) {
    let (_, names, review) = listed(app).await;
    let mut cy = at_work(app, key, 3).await;
    warn_about(&mut cy, &review, &names[..3]).await;
    let case = open_case(account_of(ANN).await).await.id;
    cy.post(&format!("/staff/cases/{case}/email"), &[("email", "sent")])
        .await;
    app.travel(14.days());
    let mut cy = at_work(app, key, 4).await;
    decide_with(&mut cy, case, &names[..3], &[], &[]).await;
    assert_eq!(logged("site_name_released_by_staff").await, 3);
    (case, names[..3].to_vec())
}

async fn holder(name: &str) -> Option<Uuid> {
    let held = db::table("site_names").filter(col("name").eq(name) & col("released_at").is_null());
    held.value::<Uuid>("account_id").await.unwrap()
}

/// Decision 51: a released name is free after 7 days, or when the appeal is answered with no, whichever is later.
#[laravel::test(app = create)]
async fn a_released_name_waits_for_the_answer_to_an_appeal(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    let mut bo = sign_up(&app, BO).await;
    let (case, names) = released(&app, &key).await;
    let hers = format!("/account/cases/{case}");
    let staff_page = format!("/staff/cases/{case}");

    // At the last moment.
    app.travel(just_before(7));
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    assert_says(&ann.get(&hers).await, "nobody else can have it until we’ve answered");
    ann.post(&format!("{hers}/appeal"), &[("text", "They are mine.")]).await;
    // The 14 days for the answer are over too, and nobody has answered.
    app.travel(100.days());
    let refused = async |bo: &mut Browser<'_>| {
        bo.sign_in("google", BO).await;
        site_names::clean_up().await.unwrap();
        let taken = bo.post("/account/names/check", &[("name", "shop-0")]).await;
        assert_says(&taken, "shop-0 is taken.");
        assert_says(
            &bo.post("/account/names", &[("name", "shop-0")]).await,
            "shop-0 is taken.",
        );
        assert_eq!(holder("shop-0").await, None);
        let mine = site_names::ideas("shop 0").await.unwrap();
        assert!(mine.iter().all(|idea| idea.as_str() != "shop-0"), "{mine:?}");
        assert_eq!(count("site_names").await, 21);
    };
    refused(&mut bo).await;
    // Everyone who can see it reads what it waits for.
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    for page in ["/account/names", &format!("/account/names/{}", names[0]), &hers] {
        assert_says(&ann.get(page).await, "until we’ve answered your appeal");
    }
    assert_says(&ann.get("/account").await, "You appealed, and we haven’t answered yet.");
    let before = everything().await;
    ann.post(&format!("/account/names/{}/take-back", names[0]), &[]).await;
    ann.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(everything().await, before);
    assert!(!people::is_empty(id_of(ANN.email).await).await?);
    let mut di = at_work(&app, &other_key, 6).await;
    let start = di.get("/staff").await;
    assert_says(&start, "Late: due");
    assert_says(&start, "Nobody can have them until it’s answered");
    assert_says(&di.get(&staff_page).await, "waits for the answer to the appeal");
    let person = di.get(&format!("/staff/people/{}", id_of(ANN.email).await)).await;
    assert_says(&person, "waits for the answer to the appeal");

    // One comes back, and the others still wait.
    let one = names[0].to_string();
    di.post(
        &format!("{staff_page}/undo"),
        &[("name", &one), ("reason", "This one.")],
    )
    .await;
    assert_eq!(holder("shop-0").await, Some(account_of(ANN).await));
    bo.post("/account/names", &[("name", "shop-1")]).await;
    assert_eq!(holder("shop-1").await, None);
    // Hers in every way: what she releases herself is free after 7 days.
    ann.go("google", "confirm", ANN).await;
    ann.post(&format!("/account/names/{one}/release"), &[]).await;
    di.post(&format!("{staff_page}/reject"), &[("reason", "The others stay.")])
        .await;
    assert_eq!(logged("appeal_rejected").await, 1);
    // The 7 days are over long ago.
    bo.post("/account/names", &[("name", "shop-1")]).await;
    assert_eq!(holder("shop-1").await, Some(account_of(BO).await));
    assert_eq!(count("site_names").await, 21);
    site_names::clean_up().await?;
    assert_eq!(count("site_names").await, 20);
    assert_says(&ann.get(&hers).await, "free for everyone now");
    app.travel(7.days());
    bo.sign_in("google", BO).await;
    bo.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(holder("shop-0").await, Some(account_of(BO).await));
    Ok(())
}

/// The answer never makes the 7 days shorter, and an appeal that comes after them brings nothing back.
#[laravel::test(app = create)]
async fn an_appeal_changes_neither_end_of_the_seven_days(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    let mut bo = sign_up(&app, BO).await;
    let (case, _) = released(&app, &key).await;
    let (cy, di) = (asker(CY).await, asker(DI).await);
    cases::appeal(asker(ANN).await, case, "They are mine.").await?;
    let the_case = cases::find(case).await?.unwrap();
    assert_eq!(cases::reject(di, &the_case, "No.").await?, cases::Rejected::Done);
    app.travel(just_before(7));
    bo.sign_in("google", BO).await;
    bo.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(holder("shop-0").await, None);
    app.travel(1.seconds());
    bo.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(holder("shop-0").await, Some(account_of(BO).await));

    // A decision after a complaint, and she writes when the 7 days are over. Nobody has the name yet.
    let mut worker = at_work(&app, &other_key, 7).await;
    complain(&mut worker, "shop-5").await;
    let account = account_of(ANN).await;
    close(&mut worker, last_complaint(account).await.id, "release").await;
    let late = last_case(account).await;
    app.travel(7.days());
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    let hers = format!("/account/cases/{}", late.id);
    assert_says(&ann.get(&hers).await, "can’t come back");
    ann.post(&format!("{hers}/appeal"), &[("text", "It’s mine.")]).await;
    let page = ann.get(&hers).await;
    assert_says(&page, "You sent it on");
    assert_says(&page, "can’t come back");
    bo.sign_in("google", BO).await;
    bo.post("/account/names", &[("name", "shop-5")]).await;
    assert_eq!(holder("shop-5").await, Some(account_of(BO).await));
    let late = cases::find(late.id).await?.unwrap();
    assert_eq!(
        cases::undo(cy, &late, None, "Too late.").await?,
        Undone::Done { back: 0, free: 1 }
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn a_deleted_account_ends_the_wait_for_an_appeal(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let key = appoint(&app, CY).await;
    let mut bo = sign_up(&app, BO).await;
    let (case, _) = released(&app, &key).await;
    cases::appeal(asker(ANN).await, case, "They are mine.").await?;
    app.travel(8.days());
    people::delete(id_of(ANN.email).await).await?;
    bo.sign_in("google", BO).await;
    bo.post("/account/names", &[("name", "shop-0")]).await;
    assert_eq!(holder("shop-0").await, Some(account_of(BO).await));
    Ok(())
}

/// Decision 51: nobody loses a name who can't know about it.
#[laravel::test(app = create)]
async fn without_an_email_the_days_start_when_the_owner_sees_the_notice(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let case = open_case(account).await;
    let failed = format!("/staff/cases/{}/email", case.id);
    cy.post(&failed, &[("email", "maybe")]).await;
    assert_eq!(open_case(account).await.email_failed_at, None);
    cy.post(&failed, &[("email", "failed")]).await;
    assert_eq!(open_case(account).await.starts_at, None);

    app.travel(40.days());
    let mut cy = at_work(&app, &key, 4).await;
    decide_with(&mut cy, case.id, &names[..1], &[], &[]).await;
    assert!(is_held(names[0]).await, "she hasn't seen anything");
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.get("/account").await;
    assert_eq!(open_case(account).await.starts_at, Some(now()));
    // Looking again doesn't move it.
    let seen = now();
    app.travel(3.days());
    ann.sign_in("google", ANN).await;
    ann.get("/account").await;
    assert_eq!(open_case(account).await.starts_at, Some(seen));

    // Another warning, where the email comes back only after a while.
    let staff = asker(CY).await;
    let kept = cases::decide(staff, &case, &Decision::KeepAll, false, "Fine.", false).await?;
    assert_eq!(kept, Decided::Done(0));
    give_slowly(account, "more", 21).await;
    app.tick(LOOK).await?;
    let review = open_review(account).await.unwrap();
    let mut cy = at_work(&app, &key, 5).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let case = open_case(account).await;
    cases::note_email(staff, &case, cases::Email::Sent).await?;
    app.travel(10.days());
    cases::note_email(staff, &case, cases::Email::Failed).await?;
    assert_eq!(open_case(account).await.starts_at, None, "she hasn't seen anything");
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.get("/account").await;
    let started = open_case(account).await.starts_at;
    assert_eq!(started, Some(now()));
    // They reached her after all. Her days are the same.
    app.travel(1.days());
    cases::note_email(staff, &case, cases::Email::Sent).await?;
    cases::note_email(staff, &case, cases::Email::Failed).await?;
    assert_eq!(open_case(account).await.starts_at, started);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_warning_has_only_names_that_staff_saw(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    sign_up(&app, BO).await;
    let others = give_slowly(account_of(BO).await, "bakery", 1).await;
    let mut cy = at_work(&app, &key, 3).await;
    let before = everything().await;
    // None, one of somebody else, and one that isn't there.
    for these in [&[][..], &others, &[uuid7()]] {
        warn_about(&mut cy, &review, these).await;
        assert_says(&cy.get("/staff").await, "Choose at least one name");
        assert_eq!(everything().await, before);
    }
    let staff = asker(CY).await;
    let too_many = Which::These((0..501).map(|_| uuid7()).collect());
    assert_eq!(
        cases::warn(staff, &review, &too_many, WHY, false).await?,
        Warned::TooManyNames
    );

    // "All" means all that the page had.
    let newest = *names.iter().max().unwrap();
    let later = give_slowly(account, "later", 1).await[0];
    let form = [("all", newest.to_string()), ("reason", WHY.to_owned())];
    let form: Vec<_> = form.iter().map(|(name, value)| (*name, value.as_str())).collect();
    cy.post(&format!("/staff/reviews/{}/warn", review.id), &form).await;
    let case = open_case(account).await;
    let warned: Vec<_> = cases::names_of(case.id)
        .await?
        .iter()
        .map(|name| name.site_name_id)
        .collect();
    assert_eq!(warned.len(), 21);
    assert!(!warned.contains(&later));

    // One at a time, and the review waits for what is decided.
    warn_about(&mut cy, &review, &names).await;
    find_fine(&mut cy, review.id, "Fine.").await;
    assert_eq!(count("name_cases").await, 1);
    assert!(open_review(account).await.is_some());
    // A name that the owner has given up by then isn't decided about.
    for id in &names[..2] {
        site_names::release(asker(ANN).await, *id).await?;
    }
    cases::note_email(staff, &case, cases::Email::Sent).await?;
    app.travel(14.days());
    app.tick("site-names:clean-up").await?;
    let each = Decision::Each {
        release: vec![names[0], names[2]],
        keep: names
            .iter()
            .copied()
            .filter(|id| ![names[0], names[2]].contains(id))
            .collect(),
    };
    assert_eq!(
        cases::decide(staff, &case, &each, false, WHY, false).await?,
        Decided::Done(1)
    );
    let decided = cases::names_of(case.id).await?;
    let gone: Vec<_> = decided
        .iter()
        .filter(|name| name.is(Outcome::Gone))
        .map(|name| &*name.name)
        .collect();
    assert_eq!(gone, ["shop-0", "shop-1"]);
    Ok(())
}

// Complaints.

#[laravel::test(app = create)]
async fn a_complaint_is_closed_with_one_of_four_decisions(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let mut ann = sign_up(&app, ANN).await;
    let account = account_of(ANN).await;
    let names = give_slowly(account, "bakery", 4).await;
    let mut cy = at_work(&app, &key, 3).await;
    complain(&mut cy, "nobody-has-it").await.assert_ok();
    assert_eq!(count("name_complaints").await, 0);

    let mut complaint = async |name: &str| {
        let answer = complain(&mut cy, name).await;
        let complaint = last_complaint(account).await;
        answer.assert_redirect_to(format!("/staff/complaints/{}", complaint.id));
        complaint
    };
    let (nothing, warned) = (complaint(" Bakery-0 ").await, complaint("bakery-1").await);
    let (frozen, released) = (complaint("bakery-2").await, complaint("bakery-3").await);
    assert_eq!(nothing.name, "bakery-0");
    assert_eq!(logged("complaint_added").await, 4);
    // It counts as a sign: it's on the staff page. And she knows nothing of it.
    let page = cy.get("/staff").await;
    assert_says(&page, &format!("/staff/complaints/{}", nothing.id));
    let page = cy.get(&format!("/staff/complaints/{}", nothing.id)).await;
    for says in [
        "Mr. Baker, baker@example.org",
        "They say that they are my bakery.",
        ANN.email,
    ] {
        assert_says(&page, says);
    }
    ann.get("/account").await;
    let before = ann.get("/account").await.text();

    cy.post(
        &format!("/staff/complaints/{}/close", nothing.id),
        &[("decision", "reassign"), ("reason", "x")],
    )
    .await;
    assert!(complaints::find(nothing.id).await?.unwrap().closed_at.is_none());
    close(&mut cy, nothing.id, "nothing").await;
    let closed = complaints::find(nothing.id).await?.unwrap();
    assert_eq!((closed.outcome.as_deref(), closed.case_id), (Some("nothing"), None));
    assert_eq!(ann.get("/account").await.text(), before);

    // Frozen: hers, but nobody can move it.
    close(&mut cy, frozen.id, "freeze").await;
    assert!(is_held(names[2]).await);
    let page = ann.get(&format!("/account/names/{}", names[2])).await;
    assert_says(&page, "We’ve frozen this name.");
    assert_never_says(&page, "/release");
    ann.post(&format!("/account/names/{}/release", names[2]), &[]).await;
    assert!(is_held(names[2]).await);
    assert_eq!(logged("site_name_frozen").await, 1);
    // Not frozen twice, whatever the next complaint says.
    complain(&mut cy, "bakery-2").await;
    let again = last_complaint(account).await;
    close(&mut cy, again.id, "freeze").await;
    assert!(complaints::find(again.id).await?.unwrap().closed_at.is_none());

    close(&mut cy, released.id, "release").await;
    assert!(!is_held(names[3]).await);
    ann.post(&format!("/account/names/{}/take-back", names[3]), &[]).await;
    assert!(!is_held(names[3]).await);

    close(&mut cy, warned.id, "warn").await;
    let case = open_case(account).await;
    assert_eq!(case.complaint_id, Some(warned.id));
    let page = ann.get("/account").await;
    assert_says(&page, "Somebody complained about a name that you have.");
    assert_never_says(&page, RULE);
    // Never who it was, or in what words.
    for path in ["/account".to_owned(), format!("/account/cases/{}", case.id)] {
        let page = ann.get(&path).await;
        for never in ["Baker, ", "baker@", "They say that"] {
            assert_never_says(&page, never);
        }
    }
    // One warning at a time.
    complain(&mut cy, "bakery-0").await;
    let second = last_complaint(account).await;
    close(&mut cy, second.id, "warn").await;
    assert!(complaints::find(second.id).await?.unwrap().closed_at.is_none());

    // Undoing a freeze, by the case that it was in.
    let case = complaints::find(frozen.id).await?.unwrap().case_id.unwrap();
    let undo = [("name", names[2].to_string()), ("reason", "It was wrong.".to_owned())];
    let undo: Vec<_> = undo.iter().map(|(name, value)| (*name, value.as_str())).collect();
    cy.post(&format!("/staff/cases/{case}/undo"), &undo).await;
    assert_never_says(&ann.get(&format!("/account/names/{}", names[2])).await, "We’ve frozen");
    assert_eq!(logged("site_name_unfrozen").await, 1);
    Ok(())
}

// Who may do what.

/// Real addresses, unlike in `staff.rs`: a difference would show that there is such a review, case or complaint.
#[laravel::test(app = create)]
async fn nobody_but_staff_can_tell_that_there_is_anything(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (mut ann, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    complain(&mut cy, "shop-3").await;
    let case = open_case(account).await.id;
    let complaint = last_complaint(account).await.id;
    let review = review.id;
    let mut paths = vec!["/staff/complaints".to_owned(), "/staff/complaints/new".to_owned()];
    paths.push(format!("/staff/reviews/{review}"));
    paths.extend(["fine", "warn"].map(|what| format!("/staff/reviews/{review}/{what}")));
    paths.push(format!("/staff/complaints/{complaint}"));
    paths.push(format!("/staff/complaints/{complaint}/close"));
    paths.push(format!("/staff/cases/{case}"));
    let on_a_case = ["email", "decide", "keep-all", "undo", "reject"];
    paths.extend(on_a_case.map(|what| format!("/staff/cases/{case}/{what}")));

    let form = [
        ("reason", "x"),
        ("decision", "release"),
        ("email", "sent"),
        ("name", "all"),
        ("who", "x"),
        ("text", "x"),
        ("stands_alone", "true"),
    ];
    let nothing = async |browser: &mut Browser<'_>, who: &str| {
        let before = everything().await;
        for path in &paths {
            for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
                let answer = browser.with(method, path, &form).await;
                let other = browser.with(method, "/staff/nothing", &form).await;
                assert_eq!(answer.status(), 404, "{who}: {method} {path}");
                assert_eq!(answer.text(), other.text(), "{who}: {method} {path}");
            }
        }
        assert_eq!(everything().await, before, "{who}");
    };
    // She has seen her notice by now.
    ann.get("/account").await;
    nothing(&mut Browser::new(&app), "a stranger").await;
    nothing(&mut ann, "an ordinary person").await;
    cy.block(id_of(ANN.email).await).await;
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/account/blocked");
    nothing(&mut ann, "a blocked person").await;
    let me = id_of(CY.email).await;
    app.command(&format!("staff:remove {me} --by Test"))
        .await
        .assert_successful();
    nothing(&mut cy, "someone who was staff").await;
    Ok(())
}

#[laravel::test(app = create)]
async fn nobody_reads_or_answers_the_warning_of_someone_else(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (mut ann, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let case = open_case(account).await.id;
    let hers = format!("/account/cases/{case}");
    let mut bo = sign_up(&app, BO).await;
    let bo_id = id_of(BO.email).await;
    let before = everything().await;
    // Also staff, who see it on their own pages.
    for browser in [&mut bo, &mut cy] {
        browser.get(&hers).await.assert_status(404);
        for what in ["answer", "appeal"] {
            let answer = browser.post(&format!("{hers}/{what}"), &[("text", "x")]).await;
            answer.assert_status(404);
        }
        assert_never_says(&browser.get("/account").await, "shop-0");
    }
    let mut stranger = Browser::new(&app);
    stranger.get(&hers).await.assert_redirect_to("/sign-in");
    stranger
        .post(&format!("{hers}/answer"), &[("text", "x")])
        .await
        .assert_redirect_to("/sign-in");
    assert_eq!(everything().await, before);

    // In an account of several people, only an owner or an admin answers.
    for (role, status) in [("viewer", 404), ("developer", 404), ("admin", 200)] {
        db::table("memberships")
            .filter(col("person_id").eq(bo_id) & col("account_id").eq(account))
            .delete()
            .await?;
        db::table("memberships")
            .insert(values! { account_id: account, person_id: bo_id, role: role, created_at: now() })
            .await?;
        bo.get(&hers).await.assert_status(status);
    }

    // Another site can't answer for her.
    let forged = app
        .post(format!("{hers}/answer"))
        .form([("text", "I admit it.")])
        .header("cookie", ann.cookie.as_deref().unwrap())
        .header("sec-fetch-site", "cross-site")
        .header("origin", "https://example.com")
        .await;
    assert!(forged.status().is_client_error());

    // She can while she's blocked too. It goes on during a block.
    cy.block(id_of(ANN.email).await).await;
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/account/blocked");
    let page = ann.get("/account/blocked").await;
    assert_says(&page, "Send the answer");
    ann.get(&hers).await.assert_ok();
    for (empty, says) in [
        ("", "Please write an answer."),
        ("\u{200b} \n", "Please write an answer."),
    ] {
        ann.post(&format!("{hers}/answer"), &[("text", empty)]).await;
        assert_says(&ann.get(&hers).await, says);
    }
    ann.post(&format!("{hers}/answer"), &[("text", &"x".repeat(5001))])
        .await;
    assert_says(&ann.get(&hers).await, "That’s too long.");
    assert_eq!(open_case(account).await.answer, None);
    ann.post(&format!("{hers}/answer"), &[("text", "It’s for my shops.")])
        .await;
    assert_eq!(open_case(account).await.answer.as_deref(), Some("It’s for my shops."));
    Ok(())
}

/// Staff have accounts too. They don't see what is about them, and decide nothing.
#[laravel::test(app = create)]
async fn staff_have_no_say_about_their_own_names(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    let account = account_of(CY).await;
    let names = give_slowly(account, "mine", 21).await;
    app.tick(LOOK).await?;
    let review = open_review(account).await.unwrap();
    let mut cy = at_work(&app, &key, 3).await;
    let mut di = at_work(&app, &other_key, 4).await;
    let refused = async |cy: &mut Browser<'_>, path: String| {
        let before = everything().await;
        let form = [
            ("reason", "All is well."),
            ("decision", "nothing"),
            ("email", "sent"),
            ("name", "all"),
            ("all", &*names[20].to_string()),
        ];
        cy.post(&path, &form).await.assert_redirect_to("/staff");
        assert_eq!(everything().await, before, "{path}");
    };
    let sees = async |cy: &mut Browser<'_>, path: String| {
        assert_never_says(&cy.get("/staff").await, &path);
        cy.get(&path).await.assert_redirect_to("/staff");
        assert_says(&cy.get("/staff").await, "an account of your own");
    };
    sees(&mut cy, format!("/staff/reviews/{}", review.id)).await;
    cy.get(&format!("/staff/reviews/{}/warn", review.id))
        .await
        .assert_redirect_to("/staff");
    refused(&mut cy, format!("/staff/reviews/{}/fine", review.id)).await;
    refused(&mut cy, format!("/staff/reviews/{}/warn", review.id)).await;
    let before = everything().await;
    complain(&mut cy, "mine-3").await.assert_redirect_to("/staff");
    assert_eq!(everything().await, before);

    assert_says(&di.get("/staff").await, &format!("/staff/reviews/{}", review.id));
    warn_about(&mut di, &review, &names[..2]).await;
    let case = open_case(account).await;
    let page = format!("/staff/cases/{}", case.id);
    sees(&mut cy, page.clone()).await;
    for what in ["email", "decide", "keep-all", "undo", "reject"] {
        refused(&mut cy, format!("{page}/{what}")).await;
    }
    complain(&mut di, "mine-3").await;
    let complaint = last_complaint(account).await.id;
    sees(&mut cy, format!("/staff/complaints/{complaint}")).await;
    refused(&mut cy, format!("/staff/complaints/{complaint}/close")).await;

    // The only other one is the one it's about, so she who decided looks at the appeal again.
    close(&mut di, complaint, "release").await;
    let case = complaints::find(complaint).await?.unwrap().case_id.unwrap();
    cy.post(&format!("/account/cases/{case}/appeal"), &[("text", "It’s mine.")])
        .await;
    assert_never_says(&cy.get("/staff").await, &format!("/staff/cases/{case}"));
    refused(&mut cy, format!("/staff/cases/{case}/undo")).await;
    di.post(&format!("/staff/cases/{case}/reject"), &[("reason", "It isn’t.")])
        .await;
    assert_eq!(logged("appeal_rejected").await, 1);
    let page = cy.get(&format!("/account/cases/{case}")).await;
    assert_says(&page, "It isn’t.");
    assert_says(&page, "because nobody else could");
    Ok(())
}

#[laravel::test(app = create)]
async fn no_decision_about_names_without_a_fresh_check_and_a_reason(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    sign_up(&app, BO).await;
    give_slowly(account_of(BO).await, "bakery", 21).await;
    app.tick(LOOK).await?;
    let staff = asker(CY).await;
    let which = Which::These(names[..1].to_vec());
    let Warned::Done(case) = cases::warn(staff, &review, &which, WHY, false).await? else {
        panic!("she has names");
    };
    let mut cy = at_work(&app, &key, 3).await;
    complain(&mut cy, "shop-3").await;
    let complaint = last_complaint(account).await.id;
    let bos = open_review(account_of(BO).await).await.unwrap().id;
    let (review, case) = (format!("/staff/reviews/{bos}"), format!("/staff/cases/{case}"));
    let complaint = format!("/staff/complaints/{complaint}");
    let warn = format!("{review}/warn");
    let decisions = [
        (format!("{review}/fine"), &review),
        (warn.clone(), &warn),
        (format!("{case}/decide"), &case),
        (format!("{case}/keep-all"), &case),
        (format!("{case}/undo"), &case),
        (format!("{case}/reject"), &case),
        (format!("{complaint}/close"), &complaint),
    ];
    let before = everything().await;
    for (path, back) in &decisions {
        for reason in ["", " \r\n\t ", "\u{200b}\u{202e}", &*"x".repeat(2001)] {
            let form = [("reason", reason), ("decision", "release"), ("name", "all")];
            cy.post(path, &form).await.assert_redirect_to(back);
            assert_eq!(everything().await, before, "{path} with {reason:?}");
        }
    }
    app.travel(10.minutes());
    for (path, back) in &decisions {
        let form = [("reason", "x"), ("decision", "release"), ("name", "all")];
        let to = format!("/account/confirm?next={back}");
        cy.post(path, &form).await.assert_redirect_to(&to);
        assert_eq!(everything().await, before, "{path}");
    }
    // What starts the 14 days takes the check too, but no reason.
    cy.post(&format!("{case}/email"), &[("email", "sent")])
        .await
        .assert_redirect_to(format!("/account/confirm?next={case}"));
    assert_eq!(everything().await, before);
    // The pages have no form to fill in for nothing.
    for page in [&review, &case, &complaint] {
        assert_never_says(&cy.get(page).await, "<textarea");
    }
    cy.get(&warn)
        .await
        .assert_redirect_to(format!("/account/confirm?next={warn}"));
    Ok(())
}

#[laravel::test(app = create)]
async fn no_script_runs_on_the_pages_about_names(app: Application) -> laravel::Result<()> {
    const SCRIPT: &str = "</textarea><script>alert(1)</script><img src=x onerror=alert(1)>\"'>";
    let _http = honest();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    let (mut ann, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    ann.post("/account/details/name", &[("name", SCRIPT)]).await;
    let mut cy = at_work(&app, &key, 3).await;
    // What was typed comes back in the form when something is missing.
    let form = [("name", SCRIPT), ("who", SCRIPT), ("text", SCRIPT)];
    let mut pages = vec![cy.post("/staff/complaints", &form).await];
    let form = [("name", "shop-3"), ("who", SCRIPT), ("text", SCRIPT)];
    cy.post("/staff/complaints", &form).await;
    let complaint = last_complaint(account).await.id;
    pages.push(cy.get(&format!("/staff/complaints/{complaint}")).await);

    let ids: Vec<_> = names[..1].iter().map(ToString::to_string).collect();
    cy.post(
        &format!("/staff/reviews/{}/warn", review.id),
        &[("names[]", &ids[0]), ("reason", SCRIPT)],
    )
    .await;
    let case = open_case(account).await;
    let (hers, page) = (
        format!("/account/cases/{}", case.id),
        format!("/staff/cases/{}", case.id),
    );
    pages.push(ann.get("/account").await);
    pages.push(ann.get(&hers).await);
    ann.post(&format!("{hers}/answer"), &[("text", SCRIPT)]).await;
    pages.push(ann.get(&hers).await);
    pages.push(cy.get(&page).await);
    let staff = asker(CY).await;
    cases::note_email(staff, &case, cases::Email::Sent).await?;
    app.travel(14.days());
    let mut cy = at_work(&app, &key, 4).await;
    let outcome = format!("outcome[{}]", ids[0]);
    let form = [(&*outcome, "release"), ("saw_answer", "true"), ("reason", SCRIPT)];
    cy.post(&format!("{page}/decide"), &form).await;
    ann.sign_in("google", ANN).await;
    ann.post(&format!("{hers}/appeal"), &[("text", SCRIPT)]).await;
    pages.push(cy.get(&page).await);
    let mut di = at_work(&app, &other_key, 5).await;
    di.post(&format!("{page}/reject"), &[("reason", SCRIPT)]).await;
    di.post(&format!("{page}/undo"), &[("name", "all"), ("reason", SCRIPT)])
        .await;
    di.post(
        &format!("/staff/complaints/{complaint}/close"),
        &[("decision", "nothing"), ("reason", SCRIPT)],
    )
    .await;
    let case = cases::find(case.id).await?.unwrap();
    assert!(case.appeal_answer.is_some());
    pages.push(ann.get(&hers).await);
    pages.push(ann.get("/account").await);
    for path in [
        "/staff".to_owned(),
        page,
        format!("/staff/complaints/{complaint}"),
        format!("/staff/reviews/{}", review.id),
        format!("/staff/people/{}", id_of(ANN.email).await),
    ] {
        pages.push(di.get(&path).await);
    }
    for page in pages {
        page.assert_ok();
        assert_never_says(&page, "<script>alert");
        assert_never_says(&page, "<img src=x");
    }
    Ok(())
}

// What stays, and for how long.

#[laravel::test(app = create)]
async fn the_file_has_what_led_to_something_and_not_who_complained(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (mut ann, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let download = async |ann: &mut Browser<'_>| -> (String, Value) {
        let text = ann.post("/account/data", &[]).await.text();
        let file = serde_json::from_str(&text).unwrap();
        (text, file)
    };
    // On the list, and later found to be fine: nothing came of it, so she isn't told.
    let (_, file) = download(&mut ann).await;
    assert_eq!(file["site_name_reviews"], serde_json::json!([]));

    let mut cy = at_work(&app, &key, 3).await;
    complain(&mut cy, "shop-3").await;
    close(&mut cy, last_complaint(account).await.id, "freeze").await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let case = open_case(account).await.id;
    ann.post(
        &format!("/account/cases/{case}/answer"),
        &[("text", "It’s for my shops.")],
    )
    .await;
    let (text, file) = download(&mut ann).await;
    assert_eq!(file["site_name_reviews"][0]["signs"][0]["sign"], "many");
    assert_eq!(file["site_name_reviews"][0]["signs"][0]["names"], 21);
    let warnings = file["site_name_warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 2);
    assert_eq!(
        (
            &warnings[0]["somebody_complained"],
            &warnings[0]["names"][0]["decision"]
        ),
        (&true.into(), &"frozen".into())
    );
    assert_eq!(
        (&warnings[1]["why_we_warned_you"], &warnings[1]["your_answer"]),
        (&WHY.into(), &"It’s for my shops.".into())
    );
    let did: Vec<_> = file["what_our_staff_did"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["what_happened"])
        .collect();
    assert_eq!(did, ["names_decided", "names_warned"]);
    let staff = id_of(CY.email).await.to_string();
    for never in ["Baker, ", "baker@", "They say", &staff, "complaint_id"] {
        assert!(!text.contains(never), "{never}");
    }

    // A review that led to a block is in it, also when the names are fine.
    sign_up(&app, BO).await;
    let account = account_of(BO).await;
    give_slowly(account, "bakery", 21).await;
    app.tick(LOOK).await?;
    let review = open_review(account).await.unwrap();
    cy.block(id_of(BO.email).await).await;
    find_fine(&mut cy, review.id, "The names are fine.").await;
    let mut bo = Browser::new(&app);
    bo.go("google", "sign-in", BO)
        .await
        .assert_redirect_to("/account/blocked");
    let (_, file) = download(&mut bo).await;
    assert_eq!(file["site_name_reviews"][0]["block_id"], file["blocks"][0]["id"]);
    assert_eq!(file["site_name_reviews"][0]["why_it_was_closed"], "The names are fine.");
    Ok(())
}

#[laravel::test(app = create)]
async fn a_deleted_account_leaves_only_complaints_without_whose_name_it_was(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let mut cy = at_work(&app, &key, 3).await;
    complain(&mut cy, "shop-3").await;
    close(&mut cy, last_complaint(account_of(ANN).await).await.id, "freeze").await;
    complain(&mut cy, "shop-4").await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let (ann, account) = (id_of(ANN.email).await, account_of(ANN).await);
    // With a warning, or an appeal that waits, it isn't empty.
    db::table("site_names").delete().await?;
    assert!(!people::is_empty(ann).await?);
    let staff = asker(CY).await;
    let frozen = last_case_with_complaint(account).await;
    cases::decide(
        staff,
        &open_case(account).await,
        &Decision::KeepAll,
        false,
        "Fine.",
        false,
    )
    .await?;
    assert!(people::is_empty(ann).await?);
    cases::appeal(asker(ANN).await, frozen, "It’s mine.").await?;
    assert!(!people::is_empty(ann).await?);

    people::delete(ann).await?;
    for table in ["name_reviews", "name_review_signs", "name_cases", "name_case_names"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
    let left: Vec<Uuid> = db::table("name_complaints").pluck("id").await?;
    assert_eq!(left.len(), 2);
    for id in &left {
        let complaint = complaints::find(*id).await?.unwrap();
        assert_eq!(
            (complaint.account_id, complaint.site_name_id, complaint.case_id),
            (None, None, None)
        );
    }
    // One is still open, and can only be closed.
    let open: Uuid = db::table("name_complaints")
        .filter(col("closed_at").is_null())
        .value("id")
        .await?
        .unwrap();
    let page = cy.get(&format!("/staff/complaints/{open}")).await;
    assert_says(&page, "That account was deleted.");
    assert_never_says(&page, "value=\"release\"");
    close(&mut cy, open, "release").await;
    assert!(complaints::find(open).await?.unwrap().closed_at.is_none());
    close(&mut cy, open, "nothing").await;
    assert!(complaints::find(open).await?.unwrap().closed_at.is_some());
    Ok(())
}

async fn last_case_with_complaint(account: Uuid) -> Uuid {
    let cases = cases::of(account).await.unwrap();
    cases.iter().find(|case| case.complaint_id.is_some()).unwrap().id
}

#[laravel::test(app = create)]
async fn all_of_it_is_kept_for_a_year_after_the_last_decision(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let staff = asker(CY).await;
    let mut cy = at_work(&app, &key, 3).await;
    for (name, decision) in [("shop-3", "freeze"), ("shop-4", "release"), ("shop-5", "nothing")] {
        complain(&mut cy, name).await;
        close(&mut cy, last_complaint(account).await.id, decision).await;
    }
    let ids: Vec<Uuid> = cases::of(account).await?.iter().map(|case| case.id).collect();
    let (released, frozen) = (ids[0], ids[1]);
    warn_about(&mut cy, &review, &names[..1]).await;
    let warned = open_case(account).await;
    app.travel(1.days());
    cases::decide(staff, &warned, &Decision::KeepAll, false, "Fine.", false).await?;

    let year = 365.days();
    let left = async || {
        app.tick(CLEAN_UP).await.unwrap();
        let mut left: Vec<Uuid> = cases::of(account).await.unwrap().iter().map(|case| case.id).collect();
        left.sort();
        (left, count("name_reviews").await, count("name_complaints").await)
    };
    app.travel(just_before(364));
    assert_eq!(left().await, (vec![frozen, released, warned.id], 1, 3));
    app.travel(1.seconds());
    // A freeze lasts, and so does what is known about it. The complaints were closed a year ago.
    assert_eq!(left().await, (vec![frozen, warned.id], 1, 0));
    app.travel(1.days());
    assert_eq!(left().await, (vec![frozen], 0, 0));
    assert_eq!(
        (count("name_review_signs").await, count("name_case_names").await),
        (0, 1)
    );

    app.travel(year);
    cases::appeal(asker(ANN).await, frozen, "It’s mine.").await?;
    let case = cases::find(frozen).await?.unwrap();
    assert_eq!(
        cases::undo(staff, &case, Some(names[3]), "Yes.").await?,
        Undone::Done { back: 1, free: 0 }
    );
    // The appeal still waits, so it stays.
    app.travel(year);
    assert_eq!(left().await.0, [frozen]);
    let case = cases::find(frozen).await?.unwrap();
    assert_eq!(
        cases::reject(staff, &case, "It’s undone already.").await?,
        cases::Rejected::Done
    );
    app.travel(year);
    app.travel(-1.seconds());
    assert_eq!(left().await.0, [frozen]);
    app.travel(1.seconds());
    assert!(left().await.0.is_empty());
    Ok(())
}

#[laravel::test(app = create)]
async fn everything_that_staff_do_is_logged_with_the_account(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    cy.get(&format!("/staff/reviews/{}", review.id)).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    let case = last_case(account).await.id;
    cy.get(&format!("/staff/cases/{case}")).await;
    cy.post(&format!("/staff/cases/{case}/email"), &[("email", "failed")])
        .await;
    cy.post(&format!("/staff/cases/{case}/keep-all"), &[("reason", "Fine.")])
        .await;
    complain(&mut cy, "shop-3").await;
    let complaint = last_complaint(account).await.id;
    cy.get(&format!("/staff/complaints/{complaint}")).await;
    close(&mut cy, complaint, "nothing").await;
    let actions: Vec<String> = db::table("audit_log")
        .filter(col("person_id").eq(id_of(CY.email).await) & col("target_id").eq(account))
        .order_by(col("id"))
        .pluck("action")
        .await?;
    assert_eq!(
        actions,
        [
            "review_opened",
            "names_warned",
            "case_opened",
            "warning_email_failed",
            "names_decided",
            "complaint_added",
            "complaint_opened",
            "complaint_closed",
        ]
    );
    // The page about the person has it all.
    let page = cy.get(&format!("/staff/people/{}", id_of(ANN.email).await)).await;
    for path in [
        format!("/staff/reviews/{}", review.id),
        format!("/staff/cases/{case}"),
        format!("/staff/complaints/{complaint}"),
    ] {
        assert_says(&page, &path);
    }
    Ok(())
}

/// An account can have several people. Staff who belong to it see nothing about it, by whatever way they come.
#[laravel::test(app = create)]
async fn staff_see_nothing_about_an_account_that_they_share(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (key, other_key) = (appoint(&app, CY).await, appoint(&app, DI).await);
    sign_up(&app, ANN).await;
    let (ann, cy_id) = (id_of(ANN.email).await, id_of(CY.email).await);
    let shared = uuid7();
    db::table("accounts")
        .insert(values! { id: shared, kind: "organization", name: "Bakers", created_at: now() })
        .await?;
    for (person, role) in [(ann, "owner"), (cy_id, "member")] {
        db::table("memberships")
            .insert(values! { account_id: shared, person_id: person, role: role, created_at: now() })
            .await?;
    }
    let names = give_slowly(shared, "ours", 21).await;
    give_slowly(account_of(ANN).await, "hers", 1).await;
    app.tick(LOOK).await?;
    let review = open_review(shared).await.unwrap();
    let mut di = at_work(&app, &other_key, 4).await;
    warn_about(&mut di, &review, &names[..1]).await;
    complain(&mut di, "ours-3").await;
    let person = format!("/staff/people/{ann}");
    let paths = [
        format!("/staff/reviews/{}", review.id),
        format!("/staff/cases/{}", open_case(shared).await.id),
        format!("/staff/complaints/{}", last_complaint(shared).await.id),
    ];
    // Someone else sees it all.
    let page = di.get(&person).await;
    for path in &paths {
        assert_says(&page, path);
    }
    assert_says(&page, "ours-1");

    let mut cy = at_work(&app, &key, 3).await;
    let page = cy.get(&person).await;
    assert_says(&page, "hers-0");
    for path in &paths {
        assert_never_says(&page, path);
        cy.get(path).await.assert_redirect_to("/staff");
    }
    assert_never_says(&page, "ours-1");
    Ok(())
}

/// The accounts from one address are on each other's pages. Staff don't see their own among them.
#[laravel::test(app = create)]
async fn staff_do_not_find_their_own_account_among_connected_ones(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    for someone in [ANN, BO] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 9, 0, u8::try_from(CY.id).unwrap()].into();
        browser.sign_up("google", someone).await;
    }
    for someone in [ANN, BO, CY] {
        let start = format!("some-{}", someone.id);
        give(account_of(someone).await, &start, (0..7).map(|_| now())).await;
    }
    app.tick(LOOK).await?;
    let review = open_review(account_of(ANN).await).await.unwrap();
    let mut cy = at_work(&app, &key, 3).await;
    let page = cy.get(&format!("/staff/reviews/{}", review.id)).await;
    assert_says(&page, &account_of(BO).await.to_string());
    assert_never_says(&page, &account_of(CY).await.to_string());
    assert_never_says(&page, &id_of(CY.email).await.to_string());
    Ok(())
}

/// Whoever has several accounts hides nothing by giving the names to an organization (Decision 50).
#[laravel::test(app = create)]
async fn names_of_organizations_count_for_connected_accounts(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut accounts = Vec::new();
    for someone in [ANN, BO, CY] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 7, 7, 7].into();
        browser.sign_up("google", someone).await;
        accounts.push((id_of(someone.email).await, account_of(someone).await));
    }
    let organize = async |owners: &[(Uuid, &str)], start: &str, how_many: usize| {
        let id = uuid7();
        db::table("accounts")
            .insert(values! { id: id, kind: "organization", name: "We", created_at: now() })
            .await
            .unwrap();
        for (person, role) in owners {
            db::table("memberships")
                .insert(values! { account_id: id, person_id: *person, role: *role, created_at: now() })
                .await
                .unwrap();
        }
        give(id, start, (0..how_many).map(|_| now())).await;
        id
    };
    let [(ann, first), (bo, second), (cy, third)] = accounts[..] else {
        unreachable!()
    };
    // Twenty in one that Ann and Bo own together are twenty, not forty. Who is only an admin doesn't count.
    organize(&[(ann, "owner"), (bo, "owner"), (cy, "admin")], "shared", 10).await;
    give(first, "own", (0..5).map(|_| now())).await;
    give(third, "his", (0..5).map(|_| now())).await;
    for account in [first, second, third] {
        assert!(!shows(account).await.contains(&Kind::Connected));
    }
    organize(&[(bo, "owner")], "one-more", 1).await;
    let connected = Sign {
        kind: Kind::Connected,
        names: 21,
        accounts: Some(3),
        times: None,
    };
    for account in [first, second, third] {
        assert!(found(account).await.contains(&connected), "{:?}", found(account).await);
    }
    // Staff see how many each of them has.
    let made = signs::connected_to(first).await?;
    let made: Vec<_> = made.iter().map(|made| (made.id, made.names)).collect();
    assert_eq!(made, [(second, 11), (third, 5)]);
    Ok(())
}

/// "Reviewed and fine" is about what staff saw, not about what came after they opened the page.
#[laravel::test(app = create)]
async fn a_review_is_fine_only_for_what_staff_saw(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, _, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    let path = format!("/staff/reviews/{}", review.id);
    let form = fine_form(&cy.get(&path).await, "A chain with 21 shops.");
    // The job finds another kind of sign before the button is pressed.
    give(account, "fast", (0..11).map(|_| now())).await;
    app.tick(LOOK).await?;
    send_fine(&mut cy, review.id, &form).await.assert_redirect_to(&path);
    let page = cy.get(&path).await;
    assert_says(&page, "something new");
    assert!(open_review(account).await.is_some());

    // More names of the same kind don't stop it, but it says how many were there when staff looked.
    let form = fine_form(&page, "A chain with 21 shops.");
    give_slowly(account, "more", 40).await;
    send_fine(&mut cy, review.id, &form).await.assert_redirect_to("/staff");
    assert_eq!(reviews::find(review.id).await?.unwrap().names_then, Some(32));
    app.tick(LOOK).await?;
    assert!(open_review(account).await.is_some(), "72 names are more than twice 32");
    Ok(())
}

/// "All" is every name that the page showed, also if the account has got so many more that they don't fit.
#[laravel::test(app = create)]
async fn a_warning_about_all_names_leaves_none_out(app: Application) -> laravel::Result<()> {
    let _http = honest();
    appoint(&app, CY).await;
    sign_up(&app, ANN).await;
    let account = account_of(ANN).await;
    let names = give(account, "shop", (0..500).map(|_| now())).await;
    app.tick(LOOK).await?;
    let review = open_review(account).await.unwrap();
    give(account, "more", (0..10).map(|_| now())).await;
    let which = Which::AllUpTo(*names.iter().max().unwrap());
    let Warned::Done(case) = cases::warn(asker(CY).await, &review, &which, WHY, false).await? else {
        panic!("500 names fit");
    };
    assert_eq!(cases::names_of(case).await?.len(), 500);
    Ok(())
}

/// A sign that staff found to be fine long ago is nothing to go by now.
#[laravel::test(app = create)]
async fn an_old_sign_that_was_fine_is_no_reason_beside_a_shared_address(app: Application) -> laravel::Result<()> {
    let _http = honest();
    appoint(&app, CY).await;
    let staff = asker(CY).await;
    let saw = |kind| reviews::Saw {
        kinds: vec![kind],
        names: 100,
    };
    for someone in [ANN, BO, DI] {
        let mut browser = Browser::new(&app);
        browser.ip = [10, 7, 7, 7].into();
        browser.sign_up("google", someone).await;
    }
    let account = account_of(ANN).await;
    give(account, "fast", (0..11).map(|_| now())).await;
    app.tick(LOOK).await?;
    let review = open_review(account).await.unwrap();
    assert_eq!(shows(account).await, [Kind::Fast]);
    reviews::fine(staff, &review, &saw(Kind::Fast), "Eleven shops.").await?;
    db::table("site_names")
        .filter(col("account_id").eq(account))
        .delete()
        .await?;
    for someone in [ANN, BO, DI] {
        let start = format!("some-{}", someone.id);
        give(account_of(someone).await, &start, (0..7).map(|_| now())).await;
    }
    app.tick(LOOK).await?;
    assert_eq!(shows(account).await, [Kind::Connected]);
    let ann = id_of(ANN.email).await;
    assert!(app::fair_names::only_shares_an_address(ann).await?);
    // Closed as fine too, there's still nothing else.
    let review = open_review(account).await.unwrap();
    reviews::fine(staff, &review, &saw(Kind::Connected), "Neighbours.").await?;
    assert_eq!(
        app::bans::block(staff, ann, WHY, false).await?,
        app::bans::Blocked::NeedsOwnReason
    );
    Ok(())
}

/// The file is no way around the pages: what we warned an account about is for those who can answer.
#[laravel::test(app = create)]
async fn the_file_of_a_member_has_no_warnings_of_the_account(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, names, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    warn_about(&mut cy, &review, &names[..1]).await;
    cases::answer(asker(ANN).await, open_case(account).await.id, "It’s a secret.").await?;
    let mut bo = sign_up(&app, BO).await;
    let bo_id = id_of(BO.email).await;
    db::table("memberships")
        .insert(values! { account_id: account, person_id: bo_id, role: "member", created_at: now() })
        .await?;
    for (role, sees) in [("member", false), ("billing", false), ("admin", true), ("owner", true)] {
        let his = db::table("memberships").filter(col("person_id").eq(bo_id) & col("account_id").eq(account));
        his.update(values! { role: role }).await?;
        let file: Value = serde_json::from_str(&bo.post("/account/data", &[]).await.text()).unwrap();
        assert_eq!(file["site_names"].as_array().unwrap().len(), 21, "{role}");
        for part in ["site_name_reviews", "site_name_warnings", "what_our_staff_did"] {
            assert_eq!(!file[part].as_array().unwrap().is_empty(), sees, "{role}: {part}");
        }
    }
    Ok(())
}

#[laravel::test(app = create)]
async fn a_warning_about_a_complaint_leaves_the_review_open(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let key = appoint(&app, CY).await;
    let (_, _, review) = listed(&app).await;
    let account = account_of(ANN).await;
    let mut cy = at_work(&app, &key, 3).await;
    complain(&mut cy, "shop-3").await;
    close(&mut cy, last_complaint(account).await.id, "warn").await;
    let page = cy.get(&format!("/staff/reviews/{}", review.id)).await;
    assert_says(&page, "This review can be closed after that is decided.");
    assert_never_says(&page, "closes this review too");
    let case = open_case(account).await.id;
    let form = [("reason", "It’s fine.")];
    cy.post(&format!("/staff/cases/{case}/keep-all"), &form).await;
    assert!(open_review(account).await.is_some());
    assert_says(&cy.get("/staff").await, &format!("/staff/reviews/{}", review.id));
    Ok(())
}

/// More than a database takes as values of one query.
#[laravel::test(app = create)]
async fn very_many_old_reviews_and_decisions_are_forgotten_too(app: Application) -> laravel::Result<()> {
    let long_ago = now() - 2 * app::fair_names::KEPT_FOR;
    for _ in 0..33 {
        let reviews =
            (0..1000).map(|_| values! { id: uuid7(), account_id: uuid7(), listed_at: long_ago, closed_at: long_ago });
        db::table("name_reviews").insert(reviews.collect::<Vec<_>>()).await?;
        let cases = (0..1000).map(|_| values! { id: uuid7(), account_id: uuid7(), decided_at: long_ago });
        db::table("name_cases").insert(cases.collect::<Vec<_>>()).await?;
    }
    app.tick(CLEAN_UP).await?;
    assert_eq!((count("name_reviews").await, count("name_cases").await), (0, 0));
    Ok(())
}
