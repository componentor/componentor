//! What staff and visitors do about sites that we run (record 0011, Decisions 15 and 21): the list, a report, and what the
//! owner hears.

use crate::support::hosting::{HOSTING, name_id, report, seen, work};
use crate::support::mailbox::{self, Mail, Mailbox};
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::staff::{CY, staff};
use crate::support::stand_in::SETTINGS;
use componentor_hosting_wire::{About, State, Wish};
use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

fn create() -> Application {
    let app = app::testing::prepare(mailbox::configure(&Mailbox::default()));
    app.with_envs(SETTINGS)
        .with_env("EMAIL_SUPPLIER", "mailbox")
        .with_envs(HOSTING)
        .create()
}

fn closed() -> Application {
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

/// Ann with a site that runs.
async fn ann(app: &Application) -> (Browser<'_>, String) {
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    let page = ann.makes("bakery").await;
    (ann, page)
}

async fn mails_about(what: &str) -> Vec<Mail> {
    let mails = Mailbox::here().await.open().await;
    mails.into_iter().filter(|mail| mail.subject.contains(what)).collect()
}

async fn complaint() -> Uuid {
    let last = db::table("name_complaints")
        .order_by(col("added_at").desc())
        .value("id");
    last.await.unwrap().expect("there's a complaint")
}

const BAD: (&str, &str) = ("text", "It asks for the password of my bank.");

#[laravel::test(app = closed)]
async fn without_hosting_there_is_no_list_and_no_report(app: Application) {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    cy.get("/staff").await.assert_dont_see("/staff/sites");
    cy.get("/staff/sites").await.assert_status(404);
    app.get("/report").await.assert_status(404);
}

#[laravel::test(app = create)]
async fn staff_see_every_site_and_nobody_else_does(app: Application) {
    let _http = honest();
    let (mut ann, _) = ann(&app).await;
    ann.makes("florist").await;
    ann.get("/staff/sites").await.assert_status(404);
    app.get("/staff/sites").await.assert_dont_see("bakery");
    let mut cy = staff(&app, CY).await;
    assert_says(&cy.get("/staff").await, "/staff/sites");
    let page = cy.get("/staff/sites").await;
    for says in ["There are 2 sites", "https://bakery.componentor.app", "Not copied yet."] {
        assert_says(&page, says);
    }

    let wished = report(&app, Vec::new()).await;
    let bakery = wished.iter().find(|site| site.name == "bakery").unwrap();
    let mut now = seen(bakery, State::Runs);
    now.about = Some(About {
        version: Some("0.8.0".to_owned()),
        copied_at: Some(1_790_000_000),
        copy_bytes: Some(12_300_000),
    });
    report(&app, vec![now.clone()]).await;
    let page = cy.get("/staff/sites?name=BAKE").await;
    for says in ["Version 0.8.0.", "Copied ", "13 MB"] {
        assert_says(&page, says);
    }
    page.assert_dont_see("florist");
    // What doesn't fit is left out, and stops nothing.
    now.about = Some(About {
        version: Some("9".repeat(65)),
        copied_at: Some(i64::MAX),
        copy_bytes: Some(u64::MAX),
    });
    report(&app, vec![now]).await;
    assert_says(&cy.get("/staff/sites").await, "Not copied yet.");
}

#[laravel::test(app = create)]
async fn anybody_can_report_a_site_and_staff_can_stop_it(app: Application) {
    let _http = honest();
    let (mut ann, page) = ann(&app).await;
    let mut cy = staff(&app, CY).await;
    Mailbox::here().await.open().await;

    let mut visitor = Browser::new(&app);
    assert_says(&visitor.get("/report?site=bakery").await, "value=\"bakery\"");
    let form = [("site", "https://Bakery.componentor.app/about"), BAD];
    let sent = visitor.post("/report", &form).await;
    sent.assert_redirect_to("/report?say=thanks");
    assert_says(
        &visitor.follow(&sent).await,
        "A person at Componentor reads what you wrote",
    );
    // Only staff hear of it, and not the owner.
    let mails = Mailbox::here().await.open().await;
    let who: Vec<_> = mails.iter().map(|mail| mail.to.as_str()).collect();
    assert_eq!(who, [CY.email]);
    assert_eq!(mails[0].subject, "Somebody has reported the site bakery");
    assert!(!mails[0].text.contains("password of my bank"));

    let path = format!("/staff/complaints/{}", complaint().await);
    let shown = cy.get(&path).await;
    for says in [
        BAD.1,
        "with the form for reports",
        "They didn’t say.",
        "We run a site with this name",
    ] {
        assert_says(&shown, says);
    }
    let why = "It takes passwords from people.";
    cy.post(&format!("{path}/close"), &[("decision", "freeze"), ("reason", why)])
        .await;
    assert_eq!(report(&app, Vec::new()).await[0].wish, Wish::Stopped);
    assert_says(&cy.get("/staff/sites").await, "Stopped by us");

    // The owner hears why, and where to appeal.
    let mails = mails_about("We’ve stopped the site bakery").await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ANN.email);
    assert!(mails[0].text.contains(why) && mails[0].text.contains("/account/cases/"));
    let shown = ann.get(&page).await;
    assert_says(&shown, "See why, and what you can do");
    let case = shown.text().split("href=\"/account/cases/").nth(1).unwrap()[..36].to_owned();
    assert_says(&ann.get(&format!("/account/cases/{case}")).await, why);
}

#[laravel::test(app = create)]
async fn a_report_needs_a_site_that_we_run_and_words(app: Application) {
    let _http = honest();
    let (mut ann, _) = ann(&app).await;
    ann.post("/account/names", &[("name", "only-a-name")]).await;
    let mut visitor = Browser::new(&app);
    for (site, text, says) in [
        ("", "Bad", "Please write the address of the site"),
        ("bakery", " ", "Please tell us what is wrong"),
        ("nobody-has-this", "Bad", "We don’t host a site with that address."),
        ("only-a-name", "Bad", "We don’t host a site with that address."),
    ] {
        let again = visitor.post("/report", &[("site", site), ("text", text)]).await;
        assert_says(&again, says);
        assert_says(&again, &format!("value=\"{site}\""));
    }
    assert_eq!(db::table("name_complaints").count().await.unwrap(), 0);
}

#[laravel::test(app = create)]
async fn one_address_can_send_twenty_reports_in_a_day(app: Application) {
    let _http = honest();
    ann(&app).await;
    let mut visitor = Browser::new(&app);
    visitor.ip = [10, 7, 7, 7].into();
    for _ in 0..21 {
        visitor.post("/report", &[("site", "bakery"), BAD]).await;
    }
    assert_eq!(db::table("name_complaints").count().await.unwrap(), 20);
}

#[laravel::test(app = create)]
async fn a_deleted_site_is_told_to_everyone_who_may_change_it(app: Application) {
    let _http = honest();
    let (mut ann, page) = ann(&app).await;
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    Mailbox::here().await.open().await;
    ann.post(&format!("{page}/site/delete"), &[]).await;
    work(&app).await;
    let mails = mails_about("The site bakery is deleted").await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ANN.email);
    let id = name_id("bakery").await;
    assert!(mails[0].text.contains(&format!("/account/names/{id}")));
    // Brought back before the email went out: there's nothing left to say.
    ann.post(&format!("{page}/site/bring-back"), &[]).await;
    work(&app).await;
    ann.post(&format!("{page}/site/delete"), &[]).await;
    work(&app).await;
    ann.post(&format!("{page}/site/bring-back"), &[]).await;
    assert_eq!(mails_about("is deleted").await.len(), 0);
}
