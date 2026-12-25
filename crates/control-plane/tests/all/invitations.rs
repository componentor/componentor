//! Invitation links (record 0003, Decision 14): what they show, that they work once, and everything that ends them.

use crate::support::organizations::{code_in, page_of, role_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, id_of, staff};
use crate::support::stand_in::SETTINGS;
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::time::ToSpan;

const OVER: &str = "/invitation?say=over";
const OPENED: &str = "/invitation/opened";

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

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

async fn open(browser: &mut Browser<'_>, code: &str) -> TestResponse {
    browser.post("/invitation", &[("code", code)]).await
}

/// Someone at a computer that nobody has used before.
fn stranger(app: &Application, number: u8) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 1, 0, number].into();
    browser
}

#[laravel::test(app = create)]
async fn a_link_shows_what_it_is_for_and_works_once(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, mut bo, mut cy) = (
        sign_up(&app, ANN).await,
        sign_up(&app, BO).await,
        sign_up(&app, CY).await,
    );
    let id = ann.organize("Bakers").await;
    let made = ann.invite(id, "admin").await;
    made.assert_header("cache-control", "no-store");
    let code = code_in(&made);
    assert_eq!(code.len(), 43);
    assert_eq!(logged("user_invited").await, 2);

    // The database couldn't give the code away, and no later page has it.
    let rows = format!(
        "{:?}",
        componentor_migrations::testing::rows(&db::default_connection()?).await
    );
    assert!(!rows.contains(&code));
    let hash: String = db::table("invitations").value("code_hash").await?.unwrap();
    assert_eq!(hash.len(), 64);
    assert_never_says(&ann.get(&page_of(id)).await, &code);
    // Nor is the hash worth anything.
    open(&mut bo, &hash).await.assert_redirect_to(OVER);

    // Opening it, however often, uses nothing up. People paste the whole link where there are no scripts.
    let link = format!(" http://localhost/invitation#{code}\n");
    open(&mut cy, &link).await.assert_redirect_to(OPENED);
    open(&mut bo, &link).await.assert_redirect_to(OPENED);
    let page = bo.get(OPENED).await;
    for text in [
        "You’re invited",
        "Bakers",
        "Admin",
        "Can reserve and release site names",
        BO.email,
    ] {
        assert_says(&page, text);
    }
    // It says nothing about who belongs to the organization.
    assert_never_says(&page, ANN.email);
    bo.accept().await.assert_redirect_to(page_of(id));
    assert_eq!(role_of(id_of(BO.email).await, id).await.as_deref(), Some("admin"));

    // Cy has it open still, and is too late.
    cy.get(OPENED).await.assert_redirect_to(OVER);
    cy.post("/invitation/accept", &[])
        .await
        .assert_redirect_to("/invitation");
    open(&mut cy, &code).await.assert_redirect_to(OVER);
    assert_says(&cy.get(OVER).await, "This link doesn’t work");
    // Ann sees who came.
    assert_says(&ann.get(&page_of(id)).await, "Used by Bo");
    assert_eq!(
        (count("memberships").await, logged("invitation_accepted").await),
        (5, 2)
    );
    app::organizations::clean_up().await?;
    assert_eq!(count("invitations").await, 1);
    app.travel(7.days());
    app::organizations::clean_up().await?;
    assert_eq!(count("invitations").await, 0);
    Ok(())
}

/// Whoever tries links learns nothing from the answer: not whether there was one, nor why it's over.
#[laravel::test(app = create)]
async fn every_link_that_does_not_work_says_the_same(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let mut bo = sign_up(&app, BO).await;
    let id = ann.organize("Bakers").await;
    let code = code_in(&ann.invite(id, "admin").await);
    bo.join(&code).await;
    let bo_id = id_of(BO.email).await;
    let mut codes = vec![code, "x".repeat(43), "0".repeat(2000), String::new(), "%00".to_owned()];

    // Cancelled.
    codes.push(code_in(&ann.invite(id, "admin").await));
    let cancelled: Uuid = db::table("invitations")
        .filter(col("used_at").is_null())
        .value("id")
        .await?
        .unwrap();
    let cancel = format!("{}/invitations/{cancelled}/cancel", page_of(id));
    ann.post(&cancel, &[]).await;
    ann.post(&cancel, &[]).await;
    assert_says(&ann.get(&page_of(id)).await, "was over already");
    assert_eq!(logged("invitation_cancelled").await, 2);

    // From someone who can't invite any more, and could again after that.
    codes.push(code_in(&bo.invite(id, "admin").await));
    ann.give_role(id, bo_id, "member").await;
    ann.give_role(id, bo_id, "admin").await;
    // An owner who is an admin now can't have invited an owner.
    ann.give_role(id, bo_id, "owner").await;
    codes.push(code_in(&bo.invite(id, "owner").await));
    let still = code_in(&bo.invite(id, "member").await);
    ann.give_role(id, bo_id, "admin").await;
    // From someone who left.
    let mut cy = sign_up(&app, CY).await;
    cy.join(&still).await.assert_redirect_to(page_of(id));
    ann.give_role(id, id_of(CY.email).await, "admin").await;
    codes.push(code_in(&cy.invite(id, "member").await));
    cy.leave_it(id).await;
    // From someone whose account is gone.
    cy.join(&code_in(&ann.invite(id, "admin").await)).await;
    codes.push(code_in(&cy.invite(id, "member").await));
    app::people::delete(id_of(CY.email).await).await?;
    // Of an organization that is gone.
    let other = ann.organize("Smiths").await;
    codes.push(code_in(&ann.invite(other, "member").await));
    ann.post(&format!("{}/delete", page_of(other)), &[]).await;
    // Too old. The clock stands still, or a slow computer uses up the last second.
    app.freeze_second();
    let old = code_in(&ann.invite(id, "admin").await);
    app.travel((7 * 24 * 3600 - 1).seconds());
    open(&mut stranger(&app, 200), &old).await.assert_redirect_to(OPENED);
    app.travel(1.seconds());
    codes.push(old);

    for (number, code) in codes.iter().enumerate() {
        let mut someone = stranger(&app, u8::try_from(number)?);
        let answer = open(&mut someone, code).await;
        answer.assert_redirect_to(OVER);
        assert_eq!(someone.cookie, None, "{number} leaves a session");
    }
    Ok(())
}

/// A block ends what the person could let in, for as long as it lasts.
#[laravel::test(app = create)]
async fn a_blocked_person_invites_nobody(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let (first, second) = (
        code_in(&ann.invite(id, "admin").await),
        code_in(&ann.invite(id, "admin").await),
    );
    let mut bo = sign_up(&app, BO).await;
    let mut di = sign_up(&app, DI).await;
    // One is open already when it happens.
    open(&mut bo, &first).await.assert_redirect_to(OPENED);
    let page = bo.get(OPENED).await.text();
    let invitation = page.split("name=\"invitation\" value=\"").nth(1).unwrap();
    let invitation = invitation.split('"').next().unwrap().to_owned();
    let mut cy = staff(&app, CY).await;
    cy.block(id_of(ANN.email).await).await;
    bo.post("/invitation/accept", &[("invitation", &invitation)])
        .await
        .assert_redirect_to(OVER);
    open(&mut di, &second).await.assert_redirect_to(OVER);
    assert_eq!(role_of(id_of(BO.email).await, id).await, None);

    // It was a mistake.
    let block: Uuid = db::table("bans").value("id").await.unwrap().unwrap();
    cy.lift(block).await;
    di.join(&second).await.assert_redirect_to(page_of(id));

    // And someone who is blocked joins nothing.
    cy.block(id_of(BO.email).await).await;
    bo.cookie = None;
    bo.go("google", "sign-in", BO)
        .await
        .assert_redirect_to("/account/blocked");
    open(&mut bo, &first).await.assert_redirect_to("/account/blocked");
    bo.get("/invitation").await.assert_redirect_to("/account/blocked");
}

/// Decision 45: it takes two-factor sign-in to invite, where the organization asks for it, and the invitation says so.
#[laravel::test(app = create)]
async fn an_invitation_says_that_two_factor_is_needed(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let mut bo = sign_up(&app, BO).await;
    bo.join(&code_in(&ann.invite(id, "admin").await)).await;
    let from_bo = code_in(&bo.invite(id, "member").await);
    let code = code_in(&ann.invite(id, "member").await);
    let mut di = sign_up(&app, DI).await;
    open(&mut di, &code).await;
    assert_never_says(&di.get(OPENED).await, "two-factor");
    ann.turn_on().await;
    ann.demand_two_factor(id, true).await;
    open(&mut stranger(&app, 1), &from_bo).await.assert_redirect_to(OVER);

    assert_says(&di.get(OPENED).await, "Its members need two-factor sign-in");
    let mut new = stranger(&app, 2);
    open(&mut new, &code).await;
    assert_says(&new.get(OPENED).await, "Its members need two-factor sign-in");
    di.accept().await.assert_redirect_to(page_of(id));
    assert_eq!(role_of(id_of(DI.email).await, id).await.as_deref(), Some("member"));
    assert_says(
        &di.get(&page_of(id)).await,
        "This organization needs two-factor sign-in",
    );
    di.turn_on().await;
    assert_says(&di.get(&page_of(id)).await, "Your role: <b>Member</b>");
}

/// A link never changes a role, up or down, and a member doesn't use it up by looking.
#[laravel::test(app = create)]
async fn a_member_gets_nothing_from_a_link(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let mut bo = sign_up(&app, BO).await;
    bo.join(&code_in(&ann.invite(id, "member").await)).await;
    let code = code_in(&ann.invite(id, "owner").await);
    let ids: Vec<Uuid> = db::table("invitations")
        .filter(col("used_at").is_null())
        .pluck("id")
        .await
        .unwrap();
    for browser in [&mut bo, &mut ann] {
        open(browser, &code).await;
        assert_says(&browser.get(OPENED).await, "You’re a member already");
        let form = [("invitation", ids[0].to_string())];
        let form = form.each_ref().map(|(name, value)| (*name, value.as_str()));
        browser
            .post("/invitation/accept", &form)
            .await
            .assert_redirect_to(page_of(id));
        assert_says(&browser.get(&page_of(id)).await, "Nothing has changed");
    }
    assert_eq!(role_of(id_of(BO.email).await, id).await.as_deref(), Some("member"));
    assert_eq!(role_of(id_of(ANN.email).await, id).await.as_deref(), Some("owner"));
    let mut cy = sign_up(&app, CY).await;
    cy.join(&code).await;
    assert_eq!(role_of(id_of(CY.email).await, id).await.as_deref(), Some("owner"));
}

/// The one who opens it may not have an account, or may be signed in to another one.
#[laravel::test(app = create)]
async fn a_link_leads_through_signing_in(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let (first, second) = (
        code_in(&ann.invite(id, "member").await),
        code_in(&ann.invite(id, "member").await),
    );

    // Someone new.
    let mut bo = stranger(&app, 1);
    open(&mut bo, &first).await.assert_redirect_to(OPENED);
    let page = bo.get(OPENED).await;
    assert_says(&page, "Bakers");
    assert_says(&page, "/sign-in?next=/invitation/opened");
    assert_never_says(&page, "/invitation/accept");
    // Nobody joins without an account.
    bo.post("/invitation/accept", &[])
        .await
        .assert_redirect_to("/sign-in?next=/invitation/opened");
    assert_says(
        &bo.get("/sign-in?next=/invitation/opened").await,
        "value=\"/invitation/opened\"",
    );
    bo.go("google", "sign-in", BO)
        .await
        .assert_redirect_to("/sign-in/new-login");
    bo.create().await.assert_redirect_to(OPENED);
    // Signing in alone doesn't join.
    assert_eq!(role_of(id_of(BO.email).await, id).await, None);
    bo.accept().await.assert_redirect_to(page_of(id));

    // Someone at a browser where another person is signed in: the page says which account it would be.
    let mut shared = sign_up(&app, CY).await;
    open(&mut shared, &second).await;
    assert_says(&shared.get(OPENED).await, CY.email);
    shared.post("/sign-out", &[]).await;
    // What Cy had opened is gone with Cy.
    shared.get(OPENED).await.assert_redirect_to("/invitation");
    open(&mut shared, &second).await;
    let trip = shared
        .leave_for("google", &[("for", "sign-in"), ("next", OPENED)])
        .await;
    let answer = trip.answer(BO);
    shared.arrive("google", &answer).await.assert_redirect_to(OPENED);
    assert_says(&shared.get(OPENED).await, "You’re a member already");
}

/// What the page showed is what someone joins, also if another window has opened another link since.
#[laravel::test(app = create)]
async fn nobody_joins_something_else_than_the_page_showed(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let (bakers, smiths) = (ann.organize("Bakers").await, ann.organize("Smiths").await);
    let (one, two) = (
        code_in(&ann.invite(bakers, "member").await),
        code_in(&ann.invite(smiths, "member").await),
    );
    let mut bo = sign_up(&app, BO).await;
    open(&mut bo, &one).await;
    let page = bo.get(OPENED).await.text();
    let shown = page.split("name=\"invitation\" value=\"").nth(1).unwrap();
    let shown = shown.split('"').next().unwrap().to_owned();
    open(&mut bo, &two).await;
    for form in [&[("invitation", shown.as_str())][..], &[], &[("invitation", "x")]] {
        bo.post("/invitation/accept", form).await;
    }
    assert_eq!(count("memberships").await, 4);
    assert_says(&bo.get(OPENED).await, "Smiths");
    bo.accept().await.assert_redirect_to(page_of(smiths));

    // "Not now" leaves the link as it was.
    open(&mut bo, &one).await;
    bo.post("/invitation/forget", &[]).await.assert_redirect_to("/account");
    bo.get(OPENED).await.assert_redirect_to("/invitation");
    bo.join(&one).await.assert_redirect_to(page_of(bakers));
}

/// Decision 31: guessing gets nobody far, and a right link counts too.
#[laravel::test(app = create)]
async fn twenty_links_an_hour_from_one_address(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let code = code_in(&ann.invite(id, "member").await);
    let mut guesser = stranger(&app, 1);
    for number in 0..19 {
        open(&mut guesser, &format!("{number:043}"))
            .await
            .assert_redirect_to(OVER);
    }
    open(&mut guesser, &code).await.assert_redirect_to(OPENED);
    // Another browser at the same address, without a cookie.
    let mut again = stranger(&app, 1);
    open(&mut again, &code).await.assert_status(429);
    assert_eq!(again.cookie, None);
    open(&mut stranger(&app, 2), &code).await.assert_redirect_to(OPENED);
    app.travel(1.hour());
    open(&mut again, &code).await.assert_redirect_to(OPENED);
}

/// A role that this version doesn't know, or one that someone wrote into the database, lets nobody in.
#[laravel::test(app = create)]
async fn a_role_that_nobody_knows_is_worth_nothing(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let code = code_in(&ann.invite(id, "member").await);
    db::table("invitations").update(values! { role: "god" }).await.unwrap();
    open(&mut stranger(&app, 1), &code).await.assert_redirect_to(OVER);
}

/// Someone opens a link and signs in with a login that they haven't connected yet. Connecting it is a detour, and the
/// invitation is where they were going.
#[laravel::test(app = create)]
async fn an_invitation_waits_while_someone_connects_a_login(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let id = ann.organize("Bakers").await;
    let code = code_in(&ann.invite(id, "member").await);
    sign_up(&app, BO).await;
    let other = Someone { id: 77, ..BO };

    let mut bo = stranger(&app, 1);
    open(&mut bo, &code).await;
    bo.go("github", "sign-in", other)
        .await
        .assert_redirect_to("/sign-in/new-login");
    bo.go("google", "join", BO)
        .await
        .assert_redirect_to("/sign-in/new-login");
    bo.post("/account/logins", &[]).await.assert_redirect_to(OPENED);
    assert_says(&bo.get(OPENED).await, "GitHub is connected");
    bo.accept().await.assert_redirect_to(page_of(id));

    // The same for whoever decides not to connect it, and with a login that is connected already.
    let code = code_in(&ann.invite(id, "member").await);
    let mut again = stranger(&app, 2);
    open(&mut again, &code).await;
    again.go("google", "sign-in", BO).await.assert_redirect_to(OPENED);
    let mut cy = stranger(&app, 3);
    open(&mut cy, &code).await;
    cy.go("github", "sign-in", Someone { id: 78, ..ANN }).await;
    cy.go("google", "join", ANN)
        .await
        .assert_redirect_to("/sign-in/new-login");
    cy.post("/sign-in/new-login/forget", &[])
        .await
        .assert_redirect_to(OPENED);
    // Without an invitation, all is as before.
    let mut without = stranger(&app, 4);
    without.go("google", "sign-in", BO).await.assert_redirect_to("/account");
}
