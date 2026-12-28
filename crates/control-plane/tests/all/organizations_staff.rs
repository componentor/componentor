//! What staff can do about an organization (record 0003, Decision 52): stop it from reserving names, and ask an admin to
//! be an owner when every owner is blocked.

use crate::support::organizations::{code_in, page_of, role_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, id_of, staff};
use crate::support::stand_in::SETTINGS;
use laravel::Application;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::time::ToSpan;
use serde_json::Value;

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

fn staff_page(id: Uuid) -> String {
    format!("/staff/organizations/{id}")
}

/// Ann's organization with Bo as an admin.
async fn bakers<'a>(app: &'a Application) -> (Browser<'a>, Browser<'a>, Uuid) {
    let (mut ann, mut bo) = (sign_up(app, ANN).await, sign_up(app, BO).await);
    let id = ann.organize("Bakers").await;
    bo.join(&code_in(&ann.invite(id, "admin").await)).await;
    (ann, bo, id)
}

async fn stop(cy: &mut Browser<'_>, id: Uuid) {
    cy.post(&format!("{}/stop", staff_page(id)), &[("reason", "Hoarding")])
        .await
        .assert_redirect_to(staff_page(id));
}

async fn stop_id() -> Uuid {
    let last = db::table("reserving_stops").order_by(col("id").desc());
    last.value("id").await.unwrap().expect("it was stopped")
}

#[laravel::test(app = create)]
async fn a_stopped_organization_keeps_its_names_and_gets_no_more(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, mut bo, id) = bakers(&app).await;
    ann.reserve_for(id, "bakery").await;
    let mut cy = staff(&app, CY).await;
    // Found by its ID, and every look is logged.
    cy.post("/staff/find", &[("who", &id.to_string())])
        .await
        .assert_redirect_to(staff_page(id));
    let page = cy.get(&staff_page(id)).await;
    for text in ["Bakers", "bakery", ANN.email, BO.email] {
        assert_says(&page, text);
    }
    assert_eq!(logged("organization_opened").await, 1);
    let person = cy.get(&format!("/staff/people/{}", id_of(BO.email).await)).await;
    assert_says(&person, &staff_page(id));

    cy.post(&format!("{}/stop", staff_page(id)), &[("reason", " ")]).await;
    assert_eq!(count("reserving_stops").await, 0);
    stop(&mut cy, id).await;
    stop(&mut cy, id).await;
    assert_eq!(
        (count("reserving_stops").await, logged("reserving_stopped").await),
        (1, 1)
    );

    for browser in [&mut ann, &mut bo] {
        let to = browser.reserve_for(id, "cakes").await;
        let page = browser.follow(&to).await;
        assert_says(&page, "Bakers can’t reserve more names");
        // Their own accounts can.
        assert_says(&page, "Reserve</button>");
        assert_never_says(&page, &format!("name=\"account\" value=\"{id}\""));
    }
    assert_eq!(count("site_names").await, 1);
    // They can still release one and take it back.
    let name: Uuid = db::table("site_names").value("id").await?.unwrap();
    bo.post(&format!("/account/names/{name}/release"), &[]).await;
    bo.post(&format!("/account/names/{name}/take-back"), &[]).await;
    assert_eq!(logged("site_name_taken_back").await, 1);

    // They read why, and nobody reads who.
    let page = bo.get(&format!("{}/stop", page_of(id))).await;
    assert_says(&page, "Hoarding");
    assert_never_says(&page, "Cy");
    let file = ann.post("/account/data", &[]).await.text();
    let data: Value = serde_json::from_str(&file)?;
    assert_eq!(data["stopped_from_reserving_names"][0]["reason"], "Hoarding");
    assert!(!file.contains(&id_of(CY.email).await.to_string()));

    cy.post(
        &format!("/staff/stops/{}/lift", stop_id().await),
        &[("reason", "All is well")],
    )
    .await
    .assert_redirect_to(staff_page(id));
    bo.reserve_for(id, "cakes").await;
    assert_eq!(count("site_names").await, 2);
    assert_says(&bo.get(&format!("{}/stop", page_of(id))).await, "All is well");
    // For a year.
    app.travel((365 * 24 - 1).hours());
    app::organizations::clean_up().await?;
    assert_eq!(count("reserving_stops").await, 1);
    app.travel(1.hour());
    app::organizations::clean_up().await?;
    assert_eq!(count("reserving_stops").await, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn one_appeal_and_someone_else_answers(app: Application) {
    let _http = honest();
    let (mut ann, mut bo, id) = bakers(&app).await;
    let (mut cy, mut di) = (staff(&app, CY).await, staff(&app, DI).await);
    let appeal = format!("{}/stop/appeal", page_of(id));
    ann.post(&appeal, &[("text", "Why?")]).await;
    stop(&mut cy, id).await;
    ann.post(&appeal, &[("text", "")]).await;
    assert_eq!(logged("appeal_written").await, 0);
    bo.post(&appeal, &[("text", "We bake")]).await;
    ann.post(&appeal, &[("text", "Another")]).await;
    assert_eq!(logged("appeal_written").await, 1);
    assert_says(&ann.get(&format!("{}/stop", page_of(id))).await, "We bake");

    assert_says(&cy.get("/staff").await, "can’t reserve names");
    let keep = format!("/staff/stops/{}/keep", stop_id().await);
    cy.post(&keep, &[("reason", "Still")]).await;
    assert_eq!(logged("appeal_rejected").await, 0);
    di.post(&keep, &[("reason", "We looked again")])
        .await
        .assert_redirect_to(staff_page(id));
    di.post(&keep, &[("reason", "And again")]).await;
    assert_eq!(logged("appeal_rejected").await, 1);
    let page = ann.get(&format!("{}/stop", page_of(id))).await;
    assert_says(&page, "We looked again");
    assert_says(&page, "Someone other than the person");
    ann.reserve_for(id, "cakes").await;
    assert_eq!(count("site_names").await, 0);
    assert_never_says(&di.get("/staff").await, &staff_page(id));
}

/// Someone on the staff has no power in an organization of their own, and members have none over staff's decision.
#[laravel::test(app = create)]
async fn staff_decide_nothing_about_their_own_organization(app: Application) {
    let _http = honest();
    let (mut ann, _, id) = bakers(&app).await;
    let mut cy = staff(&app, CY).await;
    cy.join(&code_in(&ann.invite(id, "member").await)).await;
    cy.get(&staff_page(id)).await.assert_redirect_to("/staff");
    let bo = id_of(BO.email).await.to_string();
    for end in ["stop", "owner"] {
        cy.post(&format!("{}/{end}", staff_page(id)), &[("reason", "x")]).await;
    }
    assert_eq!((count("reserving_stops").await, count("owner_searches").await), (0, 0));
    assert_never_says(&cy.get(&format!("/staff/people/{bo}")).await, &staff_page(id));

    // Another member of staff stops it, and Cy can't undo that.
    let mut di = staff(&app, DI).await;
    stop(&mut di, id).await;
    cy.post(
        &format!("/staff/stops/{}/lift", stop_id().await),
        &[("reason", "Friends")],
    )
    .await;
    assert_eq!(logged("reserving_allowed").await, 0);
    // A personal account isn't stopped like this. The oldest is Ann's: Di would be sent away from her own.
    let personal: Uuid = db::table("accounts")
        .filter(col("kind").eq("personal"))
        .order_by(col("id"))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    di.get(&staff_page(personal)).await.assert_status(404);
    di.post(&format!("{}/stop", staff_page(personal)), &[("reason", "x")])
        .await;
    assert_eq!(count("reserving_stops").await, 1);
    // Members are like everyone else.
    ann.get(&staff_page(id)).await.assert_status(404);
    ann.post(&format!("/staff/stops/{}/lift", stop_id().await), &[("reason", "x")])
        .await
        .assert_status(404);
}

/// Staff say that they looked for appeals by email.
const LOOKED: [(&str, &str); 1] = [("has_looked", "true")];

#[laravel::test(app = create)]
async fn an_admin_becomes_an_owner_only_if_every_owner_is_blocked_and_they_agree(
    app: Application,
) -> laravel::Result<()> {
    let _http = honest();
    let (_, mut bo, id) = bakers(&app).await;
    let (ann_id, bo_id) = (id_of(ANN.email).await, id_of(BO.email).await);
    let mut cy = staff(&app, CY).await;
    let owner = format!("{}/owner", staff_page(id));
    // Ann can act.
    cy.post(&owner, &LOOKED).await;
    assert_never_says(&cy.get("/staff").await, &staff_page(id));
    assert_eq!(count("owner_searches").await, 0);
    cy.block(ann_id).await;
    assert_says(&cy.get("/staff").await, &staff_page(id));
    let page = cy.get(&staff_page(id)).await;
    assert_says(&page, "No owner can act");
    cy.post(&owner, &LOOKED).await.assert_redirect_to(staff_page(id));

    // Nothing has changed until he says so, and he may say no.
    assert_eq!(role_of(bo_id, id).await.as_deref(), Some("admin"));
    assert_says(&bo.get("/account").await, "Do you want to be the owner of");
    assert_says(&bo.get("/account/organizations").await, "Asks you to be the owner");
    let answer = format!("{}/ownership", page_of(id));
    let page = bo.get(&answer).await;
    assert_says(&page, "Be the owner?");
    // The page doesn't say what became of Ann.
    assert_never_says(&page, "block");
    bo.post(&answer, &[("agrees", "false")]).await;
    bo.post(&answer, &[("agrees", "true")]).await;
    assert_eq!(role_of(bo_id, id).await.as_deref(), Some("admin"));
    assert_eq!(logged("ownership_declined").await, 1);

    // Asked again, taken back, and too late.
    let stop = format!("{owner}/stop");
    cy.post(&stop, &[]).await;
    cy.post(&owner, &LOOKED).await;
    cy.post(&stop, &[]).await;
    bo.post(&answer, &[("agrees", "true")]).await;
    cy.post(&owner, &LOOKED).await;
    app.travel(14.days());
    bo.go("google", "sign-in", BO).await;
    bo.post(&answer, &[("agrees", "true")]).await;
    assert_eq!(role_of(bo_id, id).await.as_deref(), Some("admin"));

    // Yes. Ann is an owner still, and Bo can change that.
    let mut di = staff(&app, DI).await;
    di.post(&stop, &[]).await;
    di.post(&owner, &LOOKED).await;
    bo.post(&answer, &[("agrees", "true")])
        .await
        .assert_redirect_to(page_of(id));
    assert_eq!(role_of(bo_id, id).await.as_deref(), Some("owner"));
    assert_eq!(role_of(ann_id, id).await.as_deref(), Some("owner"));
    assert_eq!(
        (count("owner_searches").await, logged("ownership_accepted").await),
        (0, 1)
    );
    bo.give_role(id, ann_id, "member").await;
    assert_eq!(role_of(ann_id, id).await.as_deref(), Some("member"));
    Ok(())
}

/// The owner is back before the admin answers.
#[laravel::test(app = create)]
async fn an_offer_is_over_when_an_owner_can_act_again(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (_, mut bo, id) = bakers(&app).await;
    let bo_id = id_of(BO.email).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id_of(ANN.email).await).await;
    cy.post(&format!("{}/owner", staff_page(id)), &LOOKED).await;
    db::table("bans")
        .update(values! { lifted_at: laravel::now().timestamp(), lift_reason: "x" })
        .await?;
    bo.post(&format!("{}/ownership", page_of(id)), &[("agrees", "true")])
        .await;
    assert_eq!(role_of(bo_id, id).await.as_deref(), Some("admin"));
    assert_eq!(logged("ownership_accepted").await, 0);
    Ok(())
}

/// Decision 44: these are decisions, so a stolen session of staff isn't enough.
#[laravel::test(app = create)]
async fn staff_need_a_fresh_check_too(app: Application) {
    let _http = honest();
    let (_, _, id) = bakers(&app).await;
    let mut cy = staff(&app, CY).await;
    app.travel(11.minutes());
    for end in ["stop", "owner"] {
        cy.post(&format!("{}/{end}", staff_page(id)), &[("reason", "x")])
            .await
            .assert_redirect_to(format!("/account/confirm?next={}", staff_page(id)));
    }
    assert_eq!(count("reserving_stops").await, 0);
}
