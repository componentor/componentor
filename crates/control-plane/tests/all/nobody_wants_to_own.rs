//! Every owner of an organization is blocked: who is asked to be one, who can be, and its end when nobody wants to
//! (record 0003, step 9).

use crate::support::authenticator::Device;
use crate::support::mailbox::{self, Mail, Mailbox};
use crate::support::organizations::{asker, code_in, page_of, role_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, REASON, id_of, protected_long_ago, staff};
use crate::support::stand_in::SETTINGS;
use app::organizations::ending::{self, Started};
use app::organizations::invitations::{self, Accepted, Leads, Made};
use app::organizations::members;
use app::organizations::ownership::{self, Answered, Asked};
use app::roles::Role;
use app::{bans, organizations};
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

const EVE: Someone = Someone {
    id: 21,
    name: "Eve",
    email: "eve@example.com",
    verified: true,
};
const FAY: Someone = Someone {
    id: 22,
    name: "Fay",
    email: "fay@example.com",
    verified: true,
};

/// In seconds.
const DAY: i64 = 24 * 60 * 60;

/// What staff send when they say that they looked for appeals by email.
const LOOKED: [(&str, &str); 1] = [("has_looked", "true")];

/// What we store about it. Nothing of this stays when the organization has an owner again, or is gone.
const REMEMBERED: [&str; 2] = ["owner_searches", "owner_refusals"];

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action));
    entries.count().await.unwrap()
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

async fn assert_nothing_remembered() {
    for table in REMEMBERED {
        assert_eq!(count(table).await, 0, "{table}");
    }
}

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

/// Days go by, and the app runs all the time.
async fn days(app: &Application, days: i64) {
    later(app, days * DAY).await;
}

async fn later(app: &Application, seconds: i64) {
    app.travel(seconds.seconds());
    db::table("last_runs")
        .update(values! { ran_at: laravel::now().timestamp() })
        .await
        .unwrap();
}

/// Sign in again, after the session has ended or a check is too old.
async fn again(browser: &mut Browser<'_>, someone: Someone) {
    browser.cookie = None;
    browser.go("google", "sign-in", someone).await;
}

/// Ann's organization, with these others. Cy is staff and has blocked Ann.
struct Bakers<'a> {
    id: Uuid,
    ann: Browser<'a>,
    others: Vec<Browser<'a>>,
    cy: Browser<'a>,
}

async fn bakers<'a>(app: &'a Application, others: &[(Someone, &str)]) -> Bakers<'a> {
    app.freeze_second();
    app::unused::note_that_it_runs().await.unwrap();
    let mut ann = sign_up(app, ANN).await;
    let id = ann.organize("Bakers").await;
    ann.reserve_for(id, "bakery").await;
    let mut browsers = Vec::new();
    for (someone, role) in others {
        let mut browser = sign_up(app, *someone).await;
        browser.join(&code_in(&ann.invite(id, role).await)).await;
        browsers.push(browser);
    }
    let mut cy = staff(app, CY).await;
    cy.block(id_of(ANN.email).await).await;
    Bakers {
        id,
        ann,
        others: browsers,
        cy,
    }
}

async fn ask(organization: Uuid) -> Asked {
    ownership::ask(asker(CY).await, organization, true).await.unwrap()
}

async fn answer(organization: Uuid, someone: Someone, agrees: bool) -> Answered {
    ownership::answer(asker(someone).await, organization, agrees)
        .await
        .unwrap()
}

async fn start(organization: Uuid) -> Started {
    ending::start(asker(CY).await, organization, true).await.unwrap()
}

/// These are everyone, and the first of them is the only admin or there is none. They say no, and the end starts.
async fn nobody_wants_to(organization: Uuid, others: &[Someone]) {
    assert_eq!(ask(organization).await, Asked::Done);
    for someone in others {
        assert_eq!(answer(organization, *someone, false).await, Answered::Declined);
        look().await;
    }
    assert_eq!(start(organization).await, Started::Done);
}

async fn look() {
    organizations::clean_up().await.unwrap();
}

/// The day on which it's deleted, if that is decided.
async fn ends_at() -> Option<Timestamp> {
    let day: Option<Option<Timestamp>> = db::table("owner_searches").value("ends_at").await.unwrap();
    day.flatten()
}

async fn appeal(someone: Someone) {
    let done = bans::appeal(asker(someone).await, "It wasn't me").await.unwrap();
    assert_eq!(done, bans::Appealed::Done);
}

async fn reject_by(staff: Someone, someone: Someone) {
    let ban = bans::of(id_of(someone.email).await).await.unwrap().unwrap();
    let rejected = bans::reject(asker(staff).await, &ban, "It stays").await.unwrap();
    assert_eq!(rejected, bans::Rejected::Done);
}

/// Someone who belongs to it becomes staff, with the passkey that this takes.
async fn is_staff_too(browser: &mut Browser<'_>, someone: Someone) {
    browser.add_passkey(&mut Device::new(), "Key").await;
    protected_long_ago(id_of(someone.email).await).await;
    let person = id_of(someone.email).await;
    db::table("staff")
        .insert(values! { id: person, person_id: person, added_by: "Test", added_at: laravel::now().timestamp() })
        .await
        .unwrap();
}

async fn block(someone: Someone) {
    let person = id_of(someone.email).await;
    let blocked = bans::block(asker(CY).await, person, REASON, true).await.unwrap();
    assert_eq!(blocked, bans::Blocked::Done);
}

async fn lift(someone: Someone) {
    let ban = bans::of(id_of(someone.email).await).await.unwrap().unwrap();
    let lifted = bans::lift(asker(CY).await, &ban, "A mistake").await.unwrap();
    assert_eq!(lifted, bans::Lifted::Done);
}

async fn is_there(organization: Uuid) -> bool {
    organizations::for_staff(organization).await.unwrap().is_some()
}

#[laravel::test(app = create)]
async fn all_admins_are_asked_at_once_and_then_all_the_others(app: Application) {
    let _http = honest();
    let Bakers { id, .. } = bakers(&app, &[(BO, "admin"), (DI, "admin"), (EVE, "member"), (FAY, "billing")]).await;
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    assert_eq!(answer(id, BO, true).await, Answered::Over);
    assert_eq!(ask(id).await, Asked::Done);
    assert_eq!(ask(id).await, Asked::Already);
    // Bo says no, and that is it for now.
    assert_eq!(answer(id, EVE, true).await, Answered::Over);
    assert_eq!(answer(id, BO, false).await, Answered::Declined);
    for agrees in [true, false] {
        assert_eq!(answer(id, BO, agrees).await, Answered::Over);
    }
    // Di lets the time run out, to the second.
    later(&app, 14 * DAY - 1).await;
    look().await;
    assert_eq!(answer(id, EVE, true).await, Answered::Over);
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    later(&app, 1).await;
    assert_eq!(answer(id, DI, true).await, Answered::Over);
    // The others weren't asked yet, so the end can't begin.
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    look().await;

    // Both of them now, whatever their role, and for as long.
    assert_eq!(answer(id, DI, true).await, Answered::Over);
    assert_eq!(answer(id, EVE, false).await, Answered::Declined);
    later(&app, 14 * DAY - 1).await;
    look().await;
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    // Yes, and nothing of it is remembered.
    assert_eq!(answer(id, FAY, true).await, Answered::Accepted);
    assert_eq!(role_of(id_of(FAY.email).await, id).await.as_deref(), Some("owner"));
    assert_eq!(role_of(id_of(ANN.email).await, id).await.as_deref(), Some("owner"));
    assert_nothing_remembered().await;
    assert_eq!(ask(id).await, Asked::NotNeeded);
    assert_eq!(start(id).await, Started::NotNeeded);
}

/// Without admins the others come first, and it goes on as soon as nobody is left who could answer.
#[laravel::test(app = create)]
async fn nobody_waits_for_those_who_cannot_answer(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member"), (FAY, "member")]).await;
    let id = all.id;
    ask(id).await;
    block(BO).await;
    look().await;
    assert_eq!(answer(id, EVE, false).await, Answered::Declined);
    // Fay leaves instead of answering.
    all.others[2].leave_it(id).await;
    assert_eq!(start(id).await, Started::Done);

    // From the beginning, with nobody but Eve to ask.
    assert_eq!(ownership::stop(asker(CY).await, id).await.unwrap(), Some(true));
    assert_nothing_remembered().await;
    assert_eq!(ask(id).await, Asked::Done);
    // Bo is back, but the admins had their turn.
    lift(BO).await;
    assert_eq!(answer(id, BO, true).await, Answered::Over);
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    block(BO).await;
    block(EVE).await;

    // With everyone blocked there is nobody to wait for, and Ann would still be stuck.
    let list = all.cy.get("/staff").await;
    assert_says(&list, &format!("/staff/organizations/{id}"));
    assert_eq!(start(id).await, Started::Done);
    let mut eve = all.others.remove(1);
    again(&mut eve, EVE).await;
    let page = eve.get("/account/blocked").await;
    assert_says(&page, "Bakers will be deleted on");
    assert_never_says(&page, "keeps you from deleting your account");
    // The pages stop her before this. It would change nothing for Ann, and leave one more owner who can't act.
    for agrees in [true, false] {
        assert_eq!(
            answer(id, EVE, agrees).await,
            Answered::Refused(organizations::Refused::NotTheirs)
        );
    }
    assert_eq!(role_of(id_of(EVE.email).await, id).await.as_deref(), Some("member"));
    assert!(ends_at().await.is_some());
    // She belonged to it all the time.
    lift(EVE).await;
    assert_eq!(answer(id, EVE, true).await, Answered::Accepted);
    assert_nothing_remembered().await;
}

/// Someone who only wants to make it take longer invites new people all the time. It's over after 14, 14 and 30 days.
#[laravel::test(app = create)]
async fn new_members_make_nothing_take_longer(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member")]).await;
    let id = all.id;
    let mut newcomers = Vec::new();
    for number in 30..34 {
        let newcomer = Someone {
            id: number,
            name: "New",
            email: [
                "one@example.com",
                "two@example.com",
                "three@example.com",
                "four@example.com",
            ][usize::try_from(number - 30).unwrap()],
            verified: true,
        };
        newcomers.push((sign_up(&app, newcomer).await, newcomer));
    }
    ask(id).await;
    for (count, (browser, newcomer)) in newcomers.iter_mut().enumerate() {
        // The first ones in the very second in which we begin to ask, or run out of time.
        if count > 0 {
            days(&app, 7).await;
            look().await;
        }
        again(&mut all.others[0], BO).await;
        again(browser, *newcomer).await;
        let role = if count % 2 == 0 { "admin" } else { "member" };
        browser.join(&code_in(&all.others[0].invite(id, role).await)).await;
        assert_eq!(answer(id, *newcomer, true).await, Answered::CannotBe, "{count}");
        // They aren't asked anywhere either.
        assert_never_says(&browser.get("/account").await, "Do you want to be the owner");
        assert_never_says(&browser.get("/account/organizations").await, "Asks you");
        browser
            .get(&format!("{}/ownership", page_of(id)))
            .await
            .assert_redirect_to(page_of(id));
    }
    // Day 21. Nobody has answered, and Bo can't either now.
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    days(&app, 7).await;
    assert_eq!(start(id).await, Started::Done);
    for (_, newcomer) in &newcomers {
        assert_eq!(answer(id, *newcomer, true).await, Answered::CannotBe);
    }
    days(&app, 30).await;
    look().await;
    assert!(!is_there(id).await);
}

/// What the review tried: a leaked link of the lowest role, on the last day. It opens nothing, and doesn't say why.
#[laravel::test(app = create)]
async fn nobody_joins_during_the_30_days(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member")]).await;
    let id = all.id;
    let (mut fay, mut di) = (sign_up(&app, FAY).await, sign_up(&app, DI).await);
    let bo = &mut all.others[0];
    let leaked = code_in(&bo.invite(id, "member").await);
    let opened = code_in(&bo.invite(id, "billing").await);
    // Di has the page with the button in front of her.
    di.post("/invitation", &[("code", &opened)])
        .await
        .assert_redirect_to("/invitation/opened");
    let invitation: Uuid = db::table("invitations")
        .order_by(col("id").desc())
        .value("id")
        .await?
        .unwrap();
    nobody_wants_to(id, &[BO, EVE]).await;

    fay.post("/invitation", &[("code", &leaked)])
        .await
        .assert_redirect_to("/invitation?say=closed");
    di.post("/invitation/accept", &[("invitation", &invitation.to_string())])
        .await
        .assert_redirect_to("/invitation?say=closed");
    let page = fay.get("/invitation?say=closed").await;
    assert_says(&page, "Nobody can join this organization at the moment");
    for never in ["Bakers", "block", "deleted", "owner"] {
        assert_never_says(&page, never);
    }
    // One that works for nobody is no news about any organization.
    fay.post("/invitation", &[("code", "made-up")])
        .await
        .assert_redirect_to("/invitation?say=over");
    // Behind the lock too, and also for Bo, who has belonged to it all the time.
    let accepted = invitations::accept(asker(FAY).await, invitation).await?;
    assert_eq!(accepted, Accepted::Closed);
    assert_eq!(
        invitations::accept(asker(BO).await, invitation).await?,
        Accepted::Already(id)
    );
    assert_eq!(
        invitations::make(asker(BO).await, id, Role::Member).await?,
        Made::Closed
    );
    let bo = &mut all.others[0];
    let page = bo.get(&page_of(id)).await;
    assert_never_says(&page, "Make a link");
    assert_says(&page, "If the organization stays, it works until");
    let to = bo
        .post(&format!("{}/invitations", page_of(id)), &[("role", "member")])
        .await;
    assert_says(&bo.follow(&to).await, "No link was made");
    assert_eq!(members::list(id).await?.len(), 3);
    assert_eq!(
        answer(id, FAY, true).await,
        Answered::Refused(organizations::Refused::NotTheirs)
    );

    // It stays, and so do the links.
    assert_eq!(answer(id, EVE, true).await, Answered::Accepted);
    assert!(matches!(invitations::open(&leaked).await?, Leads::To(_)));
    fay.join(&leaked).await;
    assert_eq!(role_of(id_of(FAY.email).await, id).await.as_deref(), Some("member"));
    Ok(())
}

#[laravel::test(app = create)]
async fn someone_who_comes_back_is_new(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "admin"), (FAY, "member")]).await;
    let id = all.id;
    ask(id).await;
    assert_eq!(answer(id, EVE, false).await, Answered::Declined);
    let code = code_in(&all.others[0].invite(id, "admin").await);
    all.others[1].leave_it(id).await;
    assert_eq!(count("owner_refusals").await, 0);
    all.others[1].join(&code).await;
    assert_eq!(answer(id, EVE, true).await, Answered::CannotBe);
    // Nobody waits for her.
    assert_eq!(answer(id, BO, false).await, Answered::Declined);
    look().await;
    assert_eq!(answer(id, FAY, false).await, Answered::Declined);
    assert_eq!(start(id).await, Started::Done);
    assert_eq!(answer(id, EVE, true).await, Answered::CannotBe);
    // She reads the day, but not that she could keep it.
    let page = all.others[1].get(&page_of(id)).await;
    assert_says(&page, "This organization will be deleted on");
    assert_says(&page, "You aren’t one of them");
    assert_never_says(&page, "/ownership");
    assert_never_says(&all.others[1].get("/account").await, "it stays");
}

/// The end can't start while an owner's appeal waits, and nothing is deleted before the answer.
#[laravel::test(app = create)]
async fn an_appeal_is_answered_first(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "member")]).await;
    let (id, here) = (all.id, format!("/staff/organizations/{}", all.id));
    ask(id).await;
    answer(id, BO, false).await;
    appeal(ANN).await;
    assert_eq!(start(id).await, Started::AppealWaits);
    let page = all.cy.get(&here).await;
    assert_says(&page, "waits for our answer");
    assert_never_says(&page, "Delete it in 30 days");
    // The answer is no, long before there is a day.
    reject_by(CY, ANN).await;
    assert_eq!(ends_at().await, None);
    assert_eq!(start(id).await, Started::Done);
    let day = ends_at().await;
    assert_eq!(day, Some(laravel::now().timestamp() + (30 * 24).hours()));
}

#[laravel::test(app = create)]
async fn after_an_appeal_there_are_at_least_seven_days(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "member")]).await;
    let id = all.id;
    nobody_wants_to(id, &[BO]).await;
    days(&app, 29).await;
    appeal(ANN).await;
    // Long after the day. The pages promise no day that isn't true.
    days(&app, 10).await;
    look().await;
    assert!(is_there(id).await);
    let in_a_week = || laravel::now().timestamp() + (7 * 24).hours();
    let shown = |day: Timestamp| day.strftime("%B %-d, %Y").to_string();
    let bo = &mut all.others[0];
    again(bo, BO).await;
    for path in [
        "/account".to_owned(),
        "/account/organizations".to_owned(),
        page_of(id),
        format!("{}/ownership", page_of(id)),
    ] {
        let page = bo.get(&path).await;
        assert_says(&page, "but not before");
        assert_says(&page, &shown(in_a_week()));
        assert_never_says(&page, "block");
        assert_never_says(&page, "appeal");
    }
    again(&mut all.ann, ANN).await;
    assert_says(
        &all.ann.get("/account/blocked").await,
        "First, we answer the appeal that waits",
    );

    days(&app, 1).await;
    reject_by(CY, ANN).await;
    assert_eq!(ends_at().await, Some(in_a_week()));
    let day = shown(in_a_week());
    let bo = &mut all.others[0];
    again(bo, BO).await;
    assert_says(&bo.get("/account").await, &day);
    later(&app, 7 * DAY - 1).await;
    look().await;
    assert!(is_there(id).await);
    later(&app, 1).await;
    look().await;
    assert!(!is_there(id).await);
}

/// With more than a week left, a no changes nothing. And yes ends it.
#[laravel::test(app = create)]
async fn an_early_appeal_leaves_the_day_as_it_is(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin")]).await;
    let id = all.id;
    // Eve owns it too, and is blocked as well.
    let mut eve = sign_up(&app, EVE).await;
    lift(ANN).await;
    again(&mut all.ann, ANN).await;
    eve.join(&code_in(&all.ann.invite(id, "owner").await)).await;
    block(ANN).await;
    block(EVE).await;
    nobody_wants_to(id, &[BO]).await;
    let day = ends_at().await;
    days(&app, 5).await;
    appeal(ANN).await;
    reject_by(CY, ANN).await;
    assert_eq!(ends_at().await, day);

    // Eve's appeal holds it back, and goes away with her account. There is a week left then too.
    days(&app, 24).await;
    appeal(EVE).await;
    days(&app, 5).await;
    look().await;
    let eve_id = id_of(EVE.email).await;
    db::table("people")
        .filter(col("id").eq(eve_id))
        .update(values! { delete_at: laravel::now().timestamp() })
        .await
        .unwrap();
    app::leaving::delete_due().await.unwrap();
    assert!(app::people::find(eve_id).await.unwrap().is_none());
    days(&app, 6).await;
    look().await;
    assert!(is_there(id).await);
    lift(ANN).await;
    assert_nothing_remembered().await;
    assert!(is_there(id).await);
}

/// Nobody blocks an owner and takes the organization over. Bo and Di are staff, and belong to it.
#[laravel::test(app = create)]
async fn staff_who_took_part_cannot_become_the_owner(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (DI, "admin"), (EVE, "member")]).await;
    let id = all.id;
    is_staff_too(&mut all.others[0], BO).await;
    is_staff_too(&mut all.others[1], DI).await;
    lift(ANN).await;
    let ann = id_of(ANN.email).await;
    let blocked = bans::block(asker(BO).await, ann, REASON, true).await.unwrap();
    assert_eq!(blocked, bans::Blocked::Done);
    // He can't begin it, and isn't asked. Di is, until she decides about Ann too.
    assert_eq!(
        ownership::ask(asker(BO).await, id, true).await.unwrap(),
        Asked::NotAllowed
    );
    assert_eq!(ask(id).await, Asked::Done);
    assert_eq!(answer(id, BO, true).await, Answered::CannotBe);
    appeal(ANN).await;
    reject_by(DI, ANN).await;
    assert_eq!(answer(id, DI, true).await, Answered::CannotBe);
    // Nobody waits for them.
    look().await;
    assert_eq!(answer(id, EVE, false).await, Answered::Declined);
    assert_eq!(start(id).await, Started::Done);
    for someone in [BO, DI] {
        assert_eq!(answer(id, someone, true).await, Answered::CannotBe);
    }
    assert_eq!(answer(id, EVE, true).await, Answered::Accepted);
}

/// Cy begins it, and joins. Fay leaves, starts the end, and would like to be back.
#[laravel::test(app = create)]
async fn staff_cannot_join_after_their_part_either(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (FAY, "member")]).await;
    let id = all.id;
    is_staff_too(&mut all.others[1], FAY).await;
    ask(id).await;
    let for_cy = code_in(&all.others[0].invite(id, "admin").await);
    all.cy.join(&for_cy).await;
    assert_eq!(answer(id, CY, true).await, Answered::CannotBe);
    // He belongs to it now, so he decides nothing.
    assert_eq!(ownership::stop(asker(CY).await, id).await.unwrap(), None);
    all.others[1].leave_it(id).await;
    answer(id, BO, false).await;
    look().await;
    assert_eq!(ending::start(asker(FAY).await, id, true).await.unwrap(), Started::Done);
    assert_eq!(answer(id, CY, true).await, Answered::CannotBe);
    assert_eq!(
        invitations::make(asker(BO).await, id, Role::Member).await.unwrap(),
        Made::Closed
    );
}

/// The whole way through the pages: staff start it, everyone sees it, and Ann can go when it's gone.
#[laravel::test(app = create)]
async fn the_members_know_30_days_before_and_the_blocked_owner_can_go_after(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "member")]).await;
    let (id, here) = (all.id, format!("/staff/organizations/{}", all.id));
    let mut bo = all.others.pop().unwrap();
    let mut ann = all.ann;
    again(&mut ann, ANN).await;
    assert_says(
        &ann.get("/account/blocked").await,
        "We can ask its other members who wants to be the owner",
    );
    let page = ann.get("/account/delete").await;
    assert_says(&page, "we can ask the members who wants to be the owner");
    assert_never_says(&page, "will be deleted on");

    // The button is there only when nobody is left to ask.
    let page = all.cy.get(&here).await;
    assert_says(&page, "Ask its members");
    assert_never_says(&page, "Delete it in 30 days");
    all.cy
        .post(&format!("{here}/end"), &LOOKED)
        .await
        .assert_redirect_to(&here);
    assert_says(&all.cy.get("/staff").await, "Nobody has been asked yet");
    // They must have looked for appeals by email.
    assert_says(&page, "name=\"has_looked\" value=\"true\" required");
    let to = all.cy.post(&format!("{here}/owner"), &[]).await;
    assert_says(&all.cy.follow(&to).await, "Look for such an appeal first");
    assert_nothing_remembered().await;
    let to = all.cy.post(&format!("{here}/owner"), &LOOKED).await;
    // This app has no supplier of email.
    assert_says(&all.cy.follow(&to).await, "write to them yourself");
    assert_says(&all.cy.get(&here).await, "Asked to be the owner, no answer yet");
    assert_says(&all.cy.get("/staff").await, "Its members have until");
    let ownership = format!("{}/ownership", page_of(id));
    assert_says(
        &bo.get(&ownership).await,
        "You belong to it, so we ask you, and maybe others in it",
    );
    let to = bo.post(&ownership, &[("agrees", "false")]).await;
    assert_says(&bo.follow(&to).await, "Your role is the same as before");
    let page = all.cy.get(&here).await;
    assert_says(&page, "Said no to being the owner");
    assert_says(&page, "Delete it in 30 days");
    assert_says(&all.cy.get("/staff").await, "Nobody wants to be the owner");
    // In the file too, until it's decided.
    let file: Value = serde_json::from_str(&bo.post("/account/data", &[]).await.text())?;
    assert_eq!(file["organizations_that_need_an_owner"][0]["you_said_no"], true);
    assert_says(&page, "name=\"has_looked\" value=\"true\" required");
    let to = all.cy.post(&format!("{here}/end"), &[]).await;
    assert_says(&all.cy.follow(&to).await, "Look for such an appeal first");
    assert_eq!(ends_at().await, None);
    let to = all.cy.post(&format!("{here}/end"), &LOOKED).await;
    assert_says(&all.cy.follow(&to).await, "It will be deleted in 30 days");
    assert_eq!(logged("organization_end_started").await, 1);
    assert_says(&all.cy.get("/staff").await, "It will be deleted on");

    // Everyone in it knows the day, and nobody reads who was blocked.
    let day = (laravel::now() + (30 * 24).hours()).strftime("%B %-d, %Y").to_string();
    for path in [
        "/account".to_owned(),
        "/account/organizations".to_owned(),
        page_of(id),
        ownership.clone(),
    ] {
        let page = bo.get(&path).await;
        assert_says(&page, "deleted on");
        assert_says(&page, &day);
        assert_never_says(&page, "block");
    }
    let page = ann.get("/account/blocked").await;
    assert_says(&page, "Bakers will be deleted on");
    assert_says(&page, "keeps you from deleting your account");
    assert_says(&page, &day);
    let page = ann.get("/account/delete").await;
    assert_says(&page, "It will be deleted on");
    assert_says(&page, &day);
    ann.post("/account/delete", &[])
        .await
        .assert_redirect_to("/account/delete");
    // In both files too.
    for browser in [&mut ann, &mut bo] {
        let file: Value = serde_json::from_str(&browser.post("/account/data", &[]).await.text())?;
        let ends = file["organizations_that_need_an_owner"].as_array().unwrap();
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["organization_id"], id.to_string());
        assert!(ends[0]["will_be_deleted_at"].is_string());
        assert_eq!(ends[0]["you_said_no"], false);
        assert!(!file.to_string().contains(&id_of(CY.email).await.to_string()));
    }

    // Not a second too early.
    later(&app, 30 * DAY - 1).await;
    look().await;
    assert!(is_there(id).await);
    later(&app, 1).await;
    look().await;
    assert!(!is_there(id).await);
    assert_nothing_remembered().await;
    // The app did it, for the member of staff who began to ask.
    let entry = db::table("audit_log").filter(col("action").eq("organization_deleted") & col("target_id").eq(id));
    assert_eq!(entry.value::<Uuid>("person_id").await?, Some(id_of(CY.email).await));
    // The name is released as always, and nobody's.
    let released = db::table("site_names").filter(col("account_id").is_null() & col("released_at").is_not_null());
    assert_eq!(released.count().await?, 1);

    again(&mut bo, BO).await;
    bo.get(&page_of(id)).await.assert_status(404);
    for path in ["/account", "/account/organizations"] {
        assert_never_says(&bo.get(path).await, "Bakers");
    }
    again(&mut ann, ANN).await;
    assert_never_says(&ann.get("/account/blocked").await, "Your organizations");
    ann.post("/account/delete", &[]).await.assert_redirect_to("/account");
    app.travel((7 * 24).hours());
    app::leaving::delete_due().await?;
    assert!(app::people::find(id_of(BO.email).await).await?.is_some());
    let anns = db::table("people").filter(col("email").eq(ANN.email));
    assert_eq!(anns.count().await?, 0);
    Ok(())
}

/// While the end runs, whoever could be asked may become the owner, also after a no. It takes a fresh check, as always.
#[laravel::test(app = create)]
async fn a_member_from_before_can_still_keep_it(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member")]).await;
    let id = all.id;
    nobody_wants_to(id, &[BO, EVE]).await;
    // Nobody is asked now, and nobody has to say no.
    assert_eq!(ask(id).await, Asked::Already);
    assert_eq!(answer(id, EVE, false).await, Answered::Over);

    let ownership = format!("{}/ownership", page_of(id));
    app.travel(11.minutes());
    let confirm = format!("/account/confirm?next={ownership}");
    let eve = &mut all.others[1];
    eve.post(&ownership, &[("agrees", "true")])
        .await
        .assert_redirect_to(&confirm);
    eve.get(&ownership).await.assert_redirect_to(&confirm);
    again(eve, EVE).await;
    let page = eve.get(&ownership).await;
    assert_says(&page, "Yes, make me the owner");
    assert_never_says(&page, "No, thank you");
    eve.post(&ownership, &[("agrees", "true")])
        .await
        .assert_redirect_to(page_of(id));
    assert_eq!(role_of(id_of(EVE.email).await, id).await.as_deref(), Some("owner"));
    assert_eq!(
        (
            logged("organization_end_dropped").await,
            logged("ownership_accepted").await
        ),
        (1, 1)
    );
    assert_nothing_remembered().await;
    days(&app, 31).await;
    look().await;
    assert!(is_there(id).await);
    // The next one is too late.
    assert_eq!(answer(id, BO, true).await, Answered::Over);
}

/// A lifted block ends it in the same moment, and a new one doesn't bring the old day back.
#[laravel::test(app = create)]
async fn an_owner_who_is_back_stops_it_for_good(app: Application) {
    let _http = honest();
    let Bakers { id, .. } = bakers(&app, &[(BO, "admin")]).await;
    nobody_wants_to(id, &[BO]).await;
    // Someone else's block changes nothing.
    block(BO).await;
    lift(BO).await;
    assert!(ends_at().await.is_some());
    lift(ANN).await;
    assert_nothing_remembered().await;
    assert_eq!(logged("organization_end_dropped").await, 1);
    block(ANN).await;
    days(&app, 31).await;
    look().await;
    assert!(is_there(id).await);
    // From the beginning.
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
}

/// When only blocked owners are left, nobody is held back, and the block may still be lifted. So it stays.
#[laravel::test(app = create)]
async fn it_stays_when_nobody_else_belongs_to_it(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member")]).await;
    let id = all.id;
    nobody_wants_to(id, &[BO, EVE]).await;
    let eve = id_of(EVE.email).await;
    all.others[0].take_out(id, eve).await;
    assert!(ends_at().await.is_some());
    all.others[0].leave_it(id).await;
    assert_nothing_remembered().await;
    assert_eq!(start(id).await, Started::NotNeeded);
    assert_never_says(&all.cy.get("/staff").await, &format!("/staff/organizations/{id}"));

    // The same when the last one deletes the account.
    lift(ANN).await;
    let mut ann = all.ann;
    again(&mut ann, ANN).await;
    all.others[1].join(&code_in(&ann.invite(id, "member").await)).await;
    block(ANN).await;
    nobody_wants_to(id, &[EVE]).await;
    db::table("people")
        .filter(col("id").eq(eve))
        .update(values! { delete_at: laravel::now().timestamp() })
        .await
        .unwrap();
    app::leaving::delete_due().await.unwrap();
    days(&app, 31).await;
    look().await;
    assert!(is_there(id).await);
    assert_nothing_remembered().await;
    assert_eq!(members::list(id).await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn staff_can_change_their_mind(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin")]).await;
    let (id, here) = (all.id, format!("/staff/organizations/{}", all.id));
    ask(id).await;
    assert_eq!(ownership::stop(asker(CY).await, id).await.unwrap(), Some(true));
    assert_eq!(answer(id, BO, true).await, Answered::Over);
    assert_eq!(logged("ownership_offer_taken_back").await, 1);
    nobody_wants_to(id, &[BO]).await;
    days(&app, 20).await;
    // The day stays, however often somebody presses.
    let day = ends_at().await;
    assert_eq!(start(id).await, Started::Already);
    assert_eq!(ends_at().await, day);
    assert_eq!(ownership::stop(asker(CY).await, id).await.unwrap(), Some(true));
    assert_eq!(ownership::stop(asker(CY).await, id).await.unwrap(), Some(false));
    assert_eq!(logged("organization_end_called_off").await, 1);
    assert_nothing_remembered().await;
    days(&app, 20).await;
    look().await;
    assert!(is_there(id).await);
    // Everything from the beginning, and the 30 days are whole.
    assert_eq!(start(id).await, Started::SomeoneIsLeft);
    nobody_wants_to(id, &[BO]).await;
    days(&app, 29).await;
    look().await;
    assert!(is_there(id).await);
    // The button too.
    let mut di = staff(&app, DI).await;
    assert_says(&di.get(&here).await, "Don’t delete it");
    di.post(&format!("{here}/owner/stop"), &[])
        .await
        .assert_redirect_to(&here);
    assert_nothing_remembered().await;
    all.cy.cookie = None;
}

/// The database is from yesterday, and may know nothing of an owner since then. Or nobody could open the pages.
#[laravel::test(app = create)]
async fn a_pause_starts_the_30_days_again(app: Application) {
    let _http = honest();
    let Bakers { id, .. } = bakers(&app, &[(BO, "admin")]).await;
    nobody_wants_to(id, &[BO]).await;
    days(&app, 29).await;
    app.travel(25.hours());
    look().await;
    assert!(is_there(id).await);
    days(&app, 29).await;
    look().await;
    assert!(is_there(id).await);
    days(&app, 1).await;
    look().await;
    assert!(!is_there(id).await);
}

/// Only staff, never about an organization of their own, and with a fresh check.
#[laravel::test(app = create)]
async fn who_may_start_and_stop_it(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "member")]).await;
    let (id, here) = (all.id, format!("/staff/organizations/{}", all.id));
    let mut bo = all.others.pop().unwrap();
    ask(id).await;
    answer(id, BO, false).await;
    for end in ["end", "owner", "owner/stop"] {
        bo.post(&format!("{here}/{end}"), &[]).await.assert_status(404);
    }
    let bo_asks = asker(BO).await;
    assert_eq!(ending::start(bo_asks, id, true).await.unwrap(), Started::NotAllowed);
    assert_eq!(ownership::ask(bo_asks, id, true).await.unwrap(), Asked::NotAllowed);
    assert_eq!(ownership::stop(bo_asks, id).await.unwrap(), None);

    // Bo is staff now, and belongs to it.
    is_staff_too(&mut bo, BO).await;
    assert!(app::staff::is_staff(id_of(BO.email).await).await.unwrap());
    assert_eq!(
        ending::start(asker(BO).await, id, true).await.unwrap(),
        Started::NotAllowed
    );
    // Not for a personal account.
    let personal = app::people::personal_account_id(id_of(BO.email).await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(start(personal).await, Started::NotAllowed);

    app.travel(11.minutes());
    for end in ["end", "owner", "owner/stop"] {
        all.cy
            .post(&format!("{here}/{end}"), &[])
            .await
            .assert_redirect_to(format!("/account/confirm?next={here}"));
    }
    assert_eq!(ends_at().await, None);
    assert_eq!(start(id).await, Started::Done);
}

/// Someone without the two-factor sign-in that the organization needs can't open it, but must know.
#[laravel::test(app = create)]
async fn a_member_who_cannot_open_it_sees_the_question_and_the_day(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "member")]).await;
    let id = all.id;
    db::table("accounts")
        .filter(col("id").eq(id))
        .update(values! { two_factor_since: laravel::now().timestamp() })
        .await
        .unwrap();
    let bo = &mut all.others[0];
    ask(id).await;
    assert_says(&bo.get("/account").await, "Do you want to be the owner of Bakers?");
    assert_says(&bo.get("/account/organizations").await, "Asks you to be the owner");
    let page = bo.get(&page_of(id)).await;
    assert_says(&page, "This organization needs two-factor sign-in");
    assert_says(&page, "Do you want to be the owner?");
    assert_eq!(
        answer(id, BO, true).await,
        Answered::Refused(organizations::Refused::NotTheirs)
    );
    days(&app, 14).await;
    assert_eq!(start(id).await, Started::Done);
    again(bo, BO).await;
    assert_says(&bo.get("/account").await, "Bakers will be deleted on");
    let page = bo.get(&page_of(id)).await;
    assert_says(&page, "This organization will be deleted on");
    assert_never_says(&page, "Do you want to be the owner?");
    bo.turn_on().await;
    assert_eq!(answer(id, BO, true).await, Answered::Accepted);
}

// Emails.

#[track_caller]
fn assert_says_no_more_than_needed(mail: &Mail, organization: Uuid) {
    // The styles in the HTML have words of their own.
    let html = mail.html.split("</head>").nth(1).unwrap().replace("inline-block", "");
    for part in [&mail.text, &html, &mail.subject] {
        for never in [
            "Bakers",
            "Ann",
            "Bo ",
            "Cy",
            "Eve",
            "@example.com",
            "10.0.0.",
            "127.0.0.1",
            "<img",
            "block",
            "appeal",
        ] {
            assert!(!part.contains(never), "{never} is in it:\n{part}");
        }
    }
    let page = format!("{}{}", laravel::config().app.url, page_of(organization));
    assert!(mail.text.contains(&page), "{}", mail.text);
    // Nothing happens by opening a link in it.
    assert!(!mail.html.contains("/ownership"));
}

/// The version before this one runs for a while after a bad release. It keeps up what it knows, but shows nobody the day.
#[laravel::test(app = create)]
async fn days_on_which_an_older_version_ran_do_not_count(app: Application) {
    let _http = honest();
    let Bakers { id, .. } = bakers(&app, &[(BO, "member")]).await;
    nobody_wants_to(id, &[BO]).await;
    app.travel((31 * DAY).seconds());
    db::table("last_runs")
        .filter(col("name").eq("unused"))
        .update(values! { ran_at: laravel::now().timestamp() })
        .await
        .unwrap();
    look().await;
    assert_eq!(ends_at().await, Some(laravel::now().timestamp() + (30 * DAY).seconds()));
    days(&app, 30).await;
    look().await;
    assert_eq!(role_of(id_of(BO.email).await, id).await, None);
    assert_nothing_remembered().await;
}

/// The version before this one deletes an organization, and doesn't know of the search.
#[laravel::test(app = create)]
async fn a_search_does_not_outlive_an_organization_that_an_older_version_deleted(app: Application) {
    let _http = honest();
    let Bakers { id, .. } = bakers(&app, &[(BO, "member"), (EVE, "member")]).await;
    assert_eq!(ask(id).await, Asked::Done);
    assert_eq!(answer(id, BO, false).await, Answered::Declined);
    for (table, column) in [("memberships", "account_id"), ("accounts", "id")] {
        db::table(table).filter(col(column).eq(id)).delete().await.unwrap();
    }
    look().await;
    assert_nothing_remembered().await;
}

/// Whom the version before this one asked is still there for it, until the person or the organization is deleted.
#[laravel::test(app = create)]
async fn deleting_takes_the_offers_of_the_older_version_along(app: Application) {
    let _http = honest();
    let mut all = bakers(&app, &[(BO, "admin"), (EVE, "member")]).await;
    let bo = id_of(BO.email).await;
    let now = laravel::now().timestamp();
    let offer = async |person: Uuid| {
        db::table("ownership_offers")
            .insert(values! {
                account_id: all.id, person_id: person, offered_by: person, offered_at: now, expires_at: now + (14 * DAY).seconds(),
            })
            .await
            .unwrap();
    };
    offer(bo).await;
    assert_eq!(ask(all.id).await, Asked::Done);
    look().await;
    assert_eq!(count("ownership_offers").await, 1);
    app::people::delete(bo).await.unwrap();
    assert_eq!(count("ownership_offers").await, 0);

    offer(id_of(EVE.email).await).await;
    lift(ANN).await;
    again(&mut all.ann, ANN).await;
    all.ann.post(&format!("{}/delete", page_of(all.id)), &[]).await;
    assert_eq!(role_of(id_of(ANN.email).await, all.id).await, None);
    assert_eq!(count("ownership_offers").await, 0);
}

fn who_got(mails: &[Mail]) -> Vec<&str> {
    mails.iter().map(|mail| mail.to.as_str()).collect()
}

/// Those who are asked get one when they are, and everyone who can act gets one about the end.
#[laravel::test(app = mailbox::create)]
async fn those_it_concerns_get_an_email(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let mut all = bakers(&app, &[(BO, "admin"), (DI, "admin"), (EVE, "member")]).await;
    let id = all.id;
    let mut fay = sign_up(&app, FAY).await;
    mailbox.open().await;
    let to = all.cy.post(&format!("/staff/organizations/{id}/owner"), &LOOKED).await;
    assert_says(&all.cy.follow(&to).await, "We email them too");
    // Only the admins, and Eve joins nothing by being told too early.
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [BO.email, DI.email]);
    let until = (laravel::now() + (14 * 24).hours())
        .strftime("%B %-d, %Y at %H:%M UTC")
        .to_string();
    for mail in &mails {
        assert_eq!(mail.subject, "Do you want to be the owner of an organization?");
        assert!(
            mail.text.contains(&format!("You have until {until} to answer.")),
            "{}",
            mail.text
        );
        assert_says_no_more_than_needed(mail, id);
    }
    look().await;
    assert_eq!(mailbox.open().await.len(), 0);

    fay.join(&code_in(&all.others[0].invite(id, "member").await)).await;
    days(&app, 14).await;
    look().await;
    look().await;
    // Fay came later, so nobody asks her.
    assert_eq!(who_got(&mailbox.open().await), [EVE.email]);
    days(&app, 14).await;
    block(DI).await;
    assert_eq!(start(id).await, Started::Done);
    let mails = mailbox.open().await;
    assert_eq!(who_got(&mails), [BO.email, EVE.email, FAY.email]);
    let day = (laravel::now() + (30 * 24).hours()).strftime("%B %-d, %Y").to_string();
    for mail in &mails {
        assert_eq!(
            mail.subject,
            format!("An organization you belong to will be deleted on {day}")
        );
        assert_says_no_more_than_needed(mail, id);
        let can = mail.to != FAY.email;
        assert_eq!(mail.text.contains("To keep it, become its owner before then."), can);
        assert_eq!(mail.text.contains("You aren’t one of them"), !can);
    }
}

/// It's written when it's sent, so what is over by then isn't told.
#[laravel::test(app = mailbox::create)]
async fn an_email_about_something_that_is_over_is_not_sent(app: Application) {
    let _http = honest();
    let mailbox = Mailbox::here().await;
    let Bakers { id, .. } = bakers(&app, &[(BO, "member"), (EVE, "member")]).await;
    mailbox.open().await;
    ask(id).await;
    assert_eq!(answer(id, BO, false).await, Answered::Declined);
    assert_eq!(who_got(&mailbox.open().await), [EVE.email]);
    days(&app, 14).await;
    assert_eq!(start(id).await, Started::Done);
    assert_eq!(count("emails").await, 4);
    lift(ANN).await;
    assert_eq!(mailbox.open().await.len(), 0);
}
