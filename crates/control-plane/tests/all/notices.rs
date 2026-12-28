//! Notices to everyone: who can make one, who sees it, and how it goes away (record 0007, Decisions 10 and 11).

use crate::support::copies::with_two_copies;
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::staff::{id_of, protected_long_ago, staff};
use crate::support::stand_in::SETTINGS;
use laravel::db::{self, values};
use laravel::foundation::ApplicationBuilder;
use laravel::testing::TestCommand;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const LIST: &str = "/account/notices";
const ASKS: &str = "Show it to everyone?";

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.unwrap()
}

/// `notice:add` with these options.
fn add(app: &Application, options: &[&str]) -> TestCommand {
    app.command_args([&["notice:add", "--by", "The founder"], options].concat())
}

async fn tell(app: &Application, title: &str) {
    add(app, &["--title", title, "--text", "First line.\nSecond line."])
        .expects_confirmation(ASKS, true)
        .await
        .assert_successful();
}

/// The date this many days from now, in UTC.
fn in_days(days: i64) -> String {
    let then = laravel::now().timestamp() + (days * 24).hours();
    then.strftime("%Y-%m-%d").to_string()
}

async fn newest() -> String {
    let id: Option<laravel::str::Uuid> = db::table("notices")
        .order_by(db::col("id").desc())
        .value("id")
        .await
        .unwrap();
    format!("{LIST}/{}/close", id.unwrap())
}

#[laravel::test(app = create)]
async fn a_notice_stands_on_every_page_until_it_is_closed(app: Application) {
    let _http = honest();
    let (mut ann, mut bo) = (Browser::new(&app), Browser::new(&app));
    ann.sign_up("google", ANN).await;
    bo.sign_up("google", BO).await;
    ann.get("/account/details").await.assert_dont_see("Notices from us");
    ann.get(LIST).await.assert_ok().assert_see("There are none yet.");

    app.travel(1.minutes());
    add(
        &app,
        &[
            "--title",
            "We move",
            "--text",
            "First line.\nSecond line.",
            "--link",
            "/privacy",
        ],
    )
    .expects_confirmation(ASKS, true)
    .await
    .assert_successful()
    .assert_error_output_contains("at the top of every account page");
    for path in ["/account", "/account/delete", "/account/data", "/account/details", LIST] {
        let page = ann.get(path).await;
        page.assert_ok().assert_see("We move").assert_see("Second line.");
        page.assert_see("href=\"/privacy\"").assert_see("Close");
    }
    app.get("/").await.assert_dont_see("We move");
    Browser::new(&app).get("/sign-in").await.assert_dont_see("We move");

    let close = newest().await;
    for _ in 0..2 {
        ann.post(&close, &[]).await.assert_redirect_to("/account");
    }
    assert_eq!(count("closed_notices").await, 1);
    ann.get("/account").await.assert_see("The notice is closed.");
    ann.get("/account").await.assert_dont_see("We move");
    let after = ann.get("/account/details").await;
    after.assert_dont_see("We move").assert_see("Notices from us");
    ann.get(LIST).await.assert_see("We move").assert_dont_see("/close");
    // Bo closes his own.
    bo.get("/account").await.assert_see("We move");

    // Someone who comes later began with what applied by then.
    app.travel(1.minutes());
    let mut di = Browser::new(&app);
    di.sign_up("google", crate::support::staff::DI).await;
    di.get("/account").await.assert_dont_see("We move");
    di.get(LIST).await.assert_see("We move");
}

#[laravel::test(app = create)]
async fn closing_needs_an_account_and_a_notice(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    tell(&app, "We move").await;
    let close = newest().await;

    let mut nobody = Browser::new(&app);
    nobody.post(&close, &[]).await.assert_redirect_to("/sign-in");
    nobody.get(LIST).await.assert_redirect_to("/sign-in");
    ann.post(&format!("{LIST}/{}/close", laravel::str::Uuid::from_u128(5)), &[])
        .await
        .assert_not_found();
    ann.post(&format!("{LIST}/x/close"), &[]).await.assert_not_found();
    // Another site can't close it for her.
    let from_afar = app
        .post(&close)
        .header("cookie", ann.cookie.as_deref().unwrap())
        .header("sec-fetch-site", "cross-site")
        .await;
    assert!(from_afar.status().is_client_error(), "{}", from_afar.status());
    assert_eq!(count("closed_notices").await, 0);
}

#[laravel::test(app = create)]
async fn new_terms_are_told_30_days_ahead(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let texts = ["--title", "New terms", "--text", "We added a part."];
    let refused = async |options: &[&str], says: &str| {
        let answer = add(&app, &[&texts, options].concat()).await;
        answer.assert_failed().assert_error_output_contains(says);
        assert_eq!(count("notices").await, 0, "{options:?}");
    };
    let (soon, later) = (in_days(30), in_days(31));
    let changes = ["--changes", "/terms#changes"];
    refused(
        &[&["--link", "/terms", "--applies", &soon], &changes[..]].concat(),
        "at least 30 whole days",
    )
    .await;
    refused(&[&["--applies", &later], &changes[..]].concat(), "need --link").await;
    refused(&["--link", "/terms", "--applies", &later], "--changes").await;
    refused(
        &["--link", "/terms", "--applies", "soon", "--changes", "/terms"],
        "soon",
    )
    .await;
    refused(&["--link", "http://example.com"], "A link must be").await;

    add(
        &app,
        &[&texts[..], &["--link", "/terms", "--applies", &later], &changes].concat(),
    )
    .expects_confirmation(ASKS, true)
    .await
    .assert_successful()
    .assert_output_contains("/terms#changes")
    .assert_output_contains("1 person will see it");
    let page = ann.get("/account").await;
    page.assert_see("The new terms apply from")
        .assert_see("href=\"/terms#changes\"")
        .assert_see("href=\"/account/delete\"");
    app.command("notice:list")
        .await
        .assert_successful()
        .assert_output_contains(&format!("New terms, new terms from {later}"));
}

#[laravel::test(app = create)]
async fn nothing_is_saved_without_a_yes(app: Application) {
    app.command("notice:list")
        .await
        .assert_successful()
        .assert_error_output_contains("none yet");
    let options = ["--title", "We move", "--text", "Words."];
    add(&app, &options)
        .expects_confirmation(ASKS, false)
        .await
        .assert_failed()
        .assert_output_contains("Words.")
        .assert_output_contains("0 people will see it")
        .assert_error_output_contains("Nothing was saved.");
    for (options, says) in [
        (["--title", " ", "--text", "Words."], "The title is empty."),
        (["--title", "We move", "--text", " \n "], "The text is empty."),
        (["--title", &"x".repeat(201), "--text", "Words."], "at most 200"),
        (["--title", "We move", "--text", &"x".repeat(5001)], "at most 5000"),
    ] {
        add(&app, &options)
            .await
            .assert_failed()
            .assert_error_output_contains(says);
    }
    app.command_args(["notice:add", "--title", "We move", "--text", "Words.", "--by", " "])
        .await
        .assert_failed()
        .assert_error_output_contains("--by needs your name");
    assert_eq!(count("notices").await, 0);
}

#[laravel::test(app = create)]
async fn a_notice_is_only_text(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let script = "<script>alert(1)</script>";
    add(&app, &["--title", script, "--text", script])
        .expects_confirmation(ASKS, true)
        .await
        .assert_successful();
    for path in ["/account", LIST] {
        let page = ann.get(path).await;
        page.assert_ok().assert_see("&lt;script&gt;alert(1)");
        page.assert_dont_see_html(script);
    }
}

#[laravel::test(app = create)]
async fn a_blocked_person_sees_notices_too(app: Application) {
    let _http = honest();
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let mut cy = staff(&app, crate::support::staff::CY).await;
    let person = id_of(BO.email).await;
    protected_long_ago(person).await;
    cy.block(person).await;
    tell(&app, "We move").await;
    let answer = bo.go("google", "sign-in", BO).await;
    bo.follow(&answer).await.assert_ok().assert_see("We move");
    bo.post(&newest().await, &[]).await.assert_status(303);
    let page = bo.get("/account/blocked").await;
    page.assert_ok().assert_see("Notices from us");
    page.assert_dont_see("Second line.");
    bo.get(LIST).await.assert_ok().assert_see("Second line.");
}

fn with_providers(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs(SETTINGS)
}

/// Nothing stays behind of whoever closes a notice while their account goes.
#[tokio::test(flavor = "multi_thread")]
async fn closing_while_the_account_goes_leaves_nothing() -> laravel::Result<()> {
    with_two_copies(with_providers, async |one, two| {
        let _http = one.scope(async || honest()).await;
        let mut ann = Browser::new(one);
        ann.sign_up("google", ANN).await;
        let (person, notice) = one
            .scope(async || {
                let notice = laravel::str::uuid7();
                let values = values! {
                    id: notice, title: "We move", text: "Words.", made_by: "Test", made_at: laravel::now().timestamp(),
                };
                db::table("notices").insert(values).await.unwrap();
                (id_of(ANN.email).await, notice)
            })
            .await;
        for round in 0..12 {
            let closes = async || app::notices::close(person, notice).await.unwrap();
            if round < 11 {
                assert_eq!(tokio::join!(one.scope(closes), two.scope(closes)), (true, true));
                assert_eq!(one.scope(async || count("closed_notices").await).await, 1);
                let again = async || db::table("closed_notices").delete().await.unwrap();
                one.scope(again).await;
            } else {
                let goes = async || {
                    let past = laravel::now().timestamp() - 1.hours();
                    db::table("people").update(values! { delete_at: past }).await.unwrap();
                    app::leaving::delete_due().await.unwrap();
                };
                tokio::join!(one.scope(goes), two.scope(closes));
                assert_eq!(one.scope(async || count("closed_notices").await).await, 0);
                assert_eq!(one.scope(async || count("people").await).await, 0);
            }
        }
    })
    .await
}
