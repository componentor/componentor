//! Sites that we run for people (record 0011), with a stand-in for the program that makes them, and trying to get at
//! somebody else's.

use crate::support::hosting::{HOSTING, KEY, name_id, proof, report, seen, send, work};
use crate::support::organizations::{code_in, page_of};
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use app::session::hash;
use componentor_hosting_wire::{State, Wish, Wished};
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

fn create() -> Application {
    with(&HOSTING)
}

fn with(hosting: &[(&str, &str)]) -> Application {
    let app = app::testing::configure().with_envs(SETTINGS);
    app.with_envs(hosting.iter().copied()).create()
}

fn closed() -> Application {
    with(&[])
}

const LISTED: &str = "018f0000-0000-7000-8000-000000000001";

fn for_one() -> Application {
    with(&[("HOSTING_KEY", KEY), ("HOSTING_PEOPLE", LISTED)])
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

async fn sign_up(app: &Application, someone: Someone) -> Browser<'_> {
    let mut browser = Browser::new(app);
    browser.ip = [10, 0, 0, u8::try_from(someone.id).unwrap()].into();
    browser.sign_up("google", someone).await;
    browser
}

async fn logged(action: &str) -> u64 {
    let entries = db::table("audit_log").filter(col("action").eq(action)).count();
    entries.await.unwrap()
}

async fn sites() -> u64 {
    db::table("hosted_sites").count().await.unwrap()
}

/// The wish for the only site.
async fn wish(app: &Application) -> Wished {
    let mut all = report(app, Vec::new()).await;
    assert_eq!(all.len(), 1);
    all.remove(0)
}

const SECRET: &str = "what only the site knows";
const STATE: &str = "abcdefghijklmnopqrstuvwxyz";

fn asks(site: Uuid) -> String {
    format!("/account/sites/{site}/sign-in?challenge={}&state={STATE}", hash(SECRET))
}

/// The code in the address that a browser is sent back to.
fn code(answer: &TestResponse, site: &str) -> String {
    let to = answer.header("location").expect("it goes back to the site");
    let start = format!("https://{site}.componentor.app/dashboard/sign-in/componentor/back?code=");
    let rest = to.strip_prefix(&start).unwrap_or_else(|| panic!("it goes to {to}"));
    let (code, state) = rest.split_once("&state=").unwrap();
    assert_eq!(state, STATE);
    assert_eq!(code.len(), 43);
    code.to_owned()
}

async fn exchange(app: &Application, site: Uuid, code: &str, secret: &str) -> TestResponse {
    let body = json!({ "site": site, "code": code, "secret": secret });
    app.post("/hosting/sign-ins").body(body.to_string()).await
}

// Without hosting, and for those who aren't on the list, nothing is there.

#[laravel::test(app = closed)]
async fn without_a_key_there_is_no_hosting(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "bakery")]).await;
    let page = format!("/account/names/{}", name_id("bakery").await);
    let shown = ann.get(&page).await;
    assert_says(&shown, "It isn’t hosting yet.");
    shown.assert_dont_see("Make the site").assert_dont_see("hosting.js");
    let nowhere = app.get("/no-such-page").await.text();
    for path in ["/terms/hosting", "/terms/hosting/no"] {
        app.get(path).await.assert_status(404);
    }
    for path in ["/", "/terms", "/sitemap.xml"] {
        app.get(path).await.assert_dont_see("terms/hosting");
    }
    for path in ["/hosting.js", &format!("{page}/site/wait?knows=x"), &asks(uuid7())] {
        let answer = ann.get(path).await;
        answer.assert_status(404);
        assert_eq!(answer.text(), nowhere, "{path}");
    }
    for path in ["/hosting/wishes", "/hosting/sign-ins", &format!("{page}/site")] {
        ann.post(path, &[]).await.assert_status(404);
    }
}

#[laravel::test(app = for_one)]
async fn only_people_on_the_list_can_make_a_site(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "bakery")]).await;
    let page = format!("/account/names/{}", name_id("bakery").await);
    let (path, form) = (format!("{page}/site"), [("title", "Bakery")]);
    assert_says(&ann.get(&page).await, "It isn’t hosting yet.");
    ann.post(&path, &form).await.assert_redirect_to(&page);
    assert_says(&ann.get(&page).await, "Nothing has changed.");
    assert_eq!(sites().await, 0);

    // The same person with the ID that is on the list.
    let listed: Uuid = LISTED.parse()?;
    db::table("people").update(values! { id: listed }).await?;
    for table in ["identities", "memberships"] {
        db::table(table).update(values! { person_id: listed }).await?;
    }
    ann.sign_in("google", ANN).await;
    assert_says(&ann.get(&page).await, "Make the site");
    ann.post(&path, &form).await.assert_redirect_to(&page);
    assert_says(&ann.get(&page).await, "We’re getting it ready.");
    Ok(())
}

// The life of a site.

#[laravel::test(app = create)]
async fn a_site_is_made_stopped_started_deleted_and_brought_back(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "my-bakery")]).await;
    let page = format!("/account/names/{}", name_id("my-bakery").await);
    let choose = ann.get(&page).await;
    assert_says(&choose, "value=\"My bakery\"");
    choose.assert_dont_see("It isn’t hosting yet.");
    let form = [("title", "  Annas  bakeri "), ("language", "nb")];
    ann.post(&format!("{page}/site"), &form).await.assert_redirect_to(&page);

    let wished = wish(&app).await;
    assert_eq!(
        (wished.name.as_str(), wished.wish, wished.round),
        ("my-bakery", Wish::Runs, 1)
    );
    let shown = ann.get(&page).await;
    assert_says(&shown, "We’re getting it ready.");
    assert_says(&shown, &format!("data-follow=\"{page}/site/wait?knows=1-0-none\""));
    // The page asks for news at once, and only gets some when there is some.
    ann.get(&format!("{page}/site/wait?knows=older")).await.assert_ok();
    work(&app).await;
    ann.get(&format!("{page}/site/wait?knows=1-0-none")).await.assert_ok();
    let shown = ann.get(&page).await;
    assert_says(&shown, "href=\"https://my-bakery.componentor.app\"");
    assert_says(
        &shown,
        "https://my-bakery.componentor.app/dashboard/sign-in/componentor\">Open the site</a>",
    );
    shown.assert_dont_see("data-follow");
    // Pressing the button twice makes one site.
    ann.post(&format!("{page}/site"), &form).await.assert_redirect_to(&page);
    assert_eq!(sites().await, 1);

    for (does, wished, before, after) in [
        ("stop", Wish::Stopped, "We’re stopping it.", "Start it"),
        ("start", Wish::Runs, "We’re getting it ready.", "Stop it"),
        ("delete", Wish::Gone, "First we make a backup.", "Bring it back"),
        ("bring-back", Wish::Runs, "We’re getting it ready.", "Stop it"),
    ] {
        ann.post(&format!("{page}/site/{does}"), &[])
            .await
            .assert_redirect_to(&page);
        let round = wish(&app).await.round;
        assert_says(&ann.get(&page).await, before);
        // The same again changes nothing.
        ann.post(&format!("{page}/site/{does}"), &[])
            .await
            .assert_redirect_to(&page);
        let now = wish(&app).await;
        assert_eq!((now.wish, now.round), (wished, round), "{does}");
        work(&app).await;
        assert_says(&ann.get(&page).await, after);
    }
    for (action, times) in [
        ("site_made", 1),
        ("site_stopped", 1),
        ("site_started", 1),
        ("site_deleted", 1),
        ("site_brought_back", 1),
    ] {
        assert_eq!(logged(action).await, times, "{action}");
    }
    assert_says(&ann.get("/account").await, "A site was deleted");
}

#[laravel::test(app = create)]
async fn a_deleted_site_can_come_back_for_30_days(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    ann.post(&format!("{page}/site/delete"), &[]).await;
    work(&app).await;
    app.travel((30 * 24 * 3600 - 1).seconds());
    ann.sign_in("google", ANN).await;
    assert_says(&ann.get(&page).await, "Bring it back");
    app.travel(1.seconds());
    let shown = ann.get(&page).await;
    assert_says(&shown, "it’s too late to bring it back");
    shown.assert_dont_see("Bring it back");
    ann.post(&format!("{page}/site/bring-back"), &[]).await;
    let wished = wish(&app).await;
    assert_eq!(wished.wish, Wish::Gone);

    // An old answer erases nothing here, and neither does one about another site.
    let mut old = seen(&wished, State::Nothing);
    old.round -= 1;
    let mut other = seen(&wished, State::Nothing);
    other.id = uuid7();
    report(&app, vec![old, other]).await;
    assert_eq!(sites().await, 1);
    // When the program says that the backup is gone, a new site can have the name.
    report(&app, vec![seen(&wished, State::Nothing)]).await;
    assert_eq!(sites().await, 0);
    assert_says(&ann.get(&page).await, "Make the site");
}

#[laravel::test(app = create)]
async fn the_page_says_when_something_is_wrong(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    ann.post(&format!("{page}/site/stop"), &[]).await;
    app.travel(3.minutes());
    assert_says(&ann.get(&page).await, "It takes longer than usual.");
    let wished = wish(&app).await;
    for (state, says) in [
        (State::Failed, "Something went wrong with it, and it isn’t your fault."),
        (State::Stopped, "It’s stopped."),
    ] {
        report(&app, vec![seen(&wished, state)]).await;
        assert_says(&ann.get(&page).await, says);
    }
    ann.post(&format!("{page}/site/start"), &[]).await;
    let wished = wish(&app).await;
    // What it says about a wish that nobody has made yet counts for nothing.
    let mut early = seen(&wished, State::Runs);
    early.round += 1;
    report(&app, vec![early]).await;
    assert_says(&ann.get(&page).await, "We’re getting it ready.");
    report(&app, vec![seen(&wished, State::Full)]).await;
    assert_says(
        &ann.get(&page).await,
        "There’s no room for it on our servers right now.",
    );
}

#[laravel::test(app = create)]
async fn a_title_is_needed_and_the_rest_is_put_right(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "bakery")]).await;
    let page = format!("/account/names/{}", name_id("bakery").await);
    for (title, says) in [
        ("  ", "Please write a title"),
        (&"a".repeat(101), "That title is too long."),
    ] {
        ann.post(&format!("{page}/site"), &[("title", title)]).await;
        assert_says(&ann.get(&page).await, says);
        assert_eq!(sites().await, 0);
    }
    let form = [("title", "A\nb"), ("language", "../../x")];
    ann.post(&format!("{page}/site"), &form).await;
    let stored: (String, String) = db::table("hosted_sites")
        .select(["title", "language"])
        .first()
        .await?
        .unwrap();
    assert_eq!(stored, ("A b".to_owned(), "en".to_owned()));
    Ok(())
}

fn room_for_one() -> Application {
    with(&[
        ("HOSTING_KEY", KEY),
        ("HOSTING_PEOPLE", "*"),
        ("HOSTING_MOST_SITES", "1"),
        ("HOSTING_SITES_EACH", "5"),
    ])
}

#[laravel::test(app = room_for_one)]
async fn there_are_no_more_sites_than_the_setting_says(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let first = ann.makes("bakery").await;
    ann.post("/account/names", &[("name", "cafe")]).await;
    let page = format!("/account/names/{}", name_id("cafe").await);
    let form = [("title", "Cafe")];
    ann.post(&format!("{page}/site"), &form).await;
    let shown = ann.get(&page).await;
    assert_says(&shown, "There’s no room for another site at the moment.");
    // Without a form that would lead nowhere.
    assert_says(&shown, "There’s no room for more sites right now.");
    shown.assert_dont_see("What is the site called?");
    assert_eq!(sites().await, 1);
    // One that was deleted takes room until its backup is erased.
    ann.post(&format!("{first}/site/delete"), &[]).await;
    ann.post(&format!("{page}/site"), &form).await;
    assert_eq!(sites().await, 1);
    let gone = wish(&app).await;
    report(&app, vec![seen(&gone, State::Nothing)]).await;
    ann.post(&format!("{page}/site"), &form).await;
    assert_eq!(wish(&app).await.name, "cafe");
}

fn for_everyone() -> Application {
    with(&[
        ("HOSTING_KEY", KEY),
        ("HOSTING_PEOPLE", "*"),
        ("HOSTING_MOST_SITES", "100"),
    ])
}

#[laravel::test(app = for_everyone)]
async fn an_account_has_one_site_and_an_organization_is_no_way_around_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "cafe")]).await;
    let cafe = format!("/account/names/{}", name_id("cafe").await);
    assert_says(
        &ann.get("/account").await,
        &format!("href=\"{cafe}\">Make the site</a>"),
    );
    let bakery = ann.makes("bakery").await;
    let form = [("title", "Another")];
    let shown = ann.get(&cafe).await;
    assert_says(&shown, "You have a site already:");
    assert_says(&shown, &format!("href=\"{bakery}\">bakery</a>"));
    shown.assert_dont_see("What is the site called?");
    ann.post(&format!("{cafe}/site"), &form).await.assert_redirect_to(&cafe);
    assert_says(&ann.get(&cafe).await, "as many sites as an account can have");
    // Neither does an organization of hers get one.
    let bakers = ann.organize("Bakers").await;
    ann.reserve_for(bakers, "bakers").await.assert_status(303);
    let shared = format!("/account/names/{}", name_id("bakers").await);
    ann.post(&format!("{shared}/site"), &form).await;
    assert_eq!(sites().await, 1);
    // Somebody else there has none, and can make it.
    let mut bo = sign_up(&app, BO).await;
    let link = ann.invite(bakers, "admin").await;
    bo.join(&code_in(&link)).await;
    bo.post(&format!("{shared}/site"), &form).await;
    assert_eq!(sites().await, 2);

    // A deleted one makes room for another, and then it can't come back beside that one.
    ann.post(&format!("{bakery}/site/delete"), &[]).await;
    work(&app).await;
    ann.post(&format!("{cafe}/site"), &form).await;
    assert_eq!(sites().await, 3);
    ann.post(&format!("{bakery}/site/bring-back"), &[]).await;
    assert_says(&ann.get(&bakery).await, "as many sites as an account can have");
    ann.post(&format!("{cafe}/site/delete"), &[]).await;
    ann.post(&format!("{bakery}/site/bring-back"), &[]).await;
    work(&app).await;
    assert_says(&ann.get(&bakery).await, "It’s running");
    Ok(())
}

#[laravel::test(app = for_everyone)]
async fn whoever_deletes_many_waits_until_a_backup_is_erased(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    for name in ["one-site", "two-sites", "three-sites"] {
        let page = ann.makes(name).await;
        ann.post(&format!("{page}/site/delete"), &[]).await;
        work(&app).await;
    }
    ann.post("/account/names", &[("name", "four-sites")]).await;
    let page = format!("/account/names/{}", name_id("four-sites").await);
    assert_says(&ann.get(&page).await, "You’ve deleted several sites lately.");
    ann.post(&format!("{page}/site"), &[("title", "Four")]).await;
    assert_eq!(sites().await, 3);
}

fn two_a_day() -> Application {
    with(&[
        ("HOSTING_KEY", KEY),
        ("HOSTING_PEOPLE", "*"),
        ("HOSTING_MOST_SITES", "100"),
        ("HOSTING_NEW_A_DAY", "2"),
        ("HOSTING_SITES_EACH", "20"),
    ])
}

#[laravel::test(app = two_a_day)]
async fn there_are_only_so_many_new_sites_in_a_day(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    for name in ["one-site", "two-sites"] {
        ann.makes(name).await;
    }
    ann.post("/account/names", &[("name", "three-sites")]).await;
    let page = format!("/account/names/{}", name_id("three-sites").await);
    ann.post(&format!("{page}/site"), &[("title", "Three")]).await;
    assert_says(&ann.get(&page).await, "please try again in 24 hours.");
    assert_eq!(sites().await, 2);
    app.travel(24.hours());
    ann.sign_in("google", ANN).await;
    ann.post(&format!("{page}/site"), &[("title", "Three")]).await;
    assert_eq!(sites().await, 3);
}

#[laravel::test(app = create)]
async fn many_sites_from_one_network_have_to_wait(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    for number in 0..10 {
        let page = ann.makes(&format!("bakery-{number}")).await;
        ann.post(&format!("{page}/site/delete"), &[]).await;
        let gone = wish(&app).await;
        report(&app, vec![seen(&gone, State::Nothing)]).await;
        // Not the limits of a person.
        app.travel(2.hours());
        ann.sign_in("google", ANN).await;
    }
    ann.post("/account/names", &[("name", "eleven")]).await;
    let page = format!("/account/names/{}", name_id("eleven").await);
    let form = [("title", "Eleven")];
    ann.post(&format!("{page}/site"), &form).await;
    assert_says(
        &ann.get(&page).await,
        "Many sites have been made from your network today",
    );
    // Somewhere else, it works at once.
    ann.ip = [10, 9, 9, 9].into();
    ann.post(&format!("{page}/site"), &form).await;
    assert_eq!(wish(&app).await.name, "eleven");
}

#[laravel::test(app = for_everyone)]
async fn whoever_was_stopped_from_reserving_names_gets_no_new_site(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let bakers = ann.organize("Bakers").await;
    ann.reserve_for(bakers, "bakery").await.assert_status(303);
    let page = format!("/account/names/{}", name_id("bakery").await);
    let mut cy = staff(&app, CY).await;
    cy.post(
        &format!("/staff/organizations/{bakers}/stop"),
        &[("reason", "Hoarding")],
    )
    .await
    .assert_status(303);
    ann.post(&format!("{page}/site"), &[("title", "Bakery")]).await;
    assert_says(&ann.get(&page).await, "can’t get new sites at the moment");
    assert_eq!(sites().await, 0);
}

// What is said where.

#[laravel::test(app = for_everyone)]
async fn everybody_can_read_that_we_host_sites_when_everybody_can_have_one(app: Application) {
    let _http = honest();
    for (path, says) in [
        ("/", "A site that we run for you"),
        ("/llms.txt", "Making a site with that name"),
        ("/terms", "/terms/hosting\">the terms for that</a>"),
        ("/terms/no", "/terms/hosting/no\">vilkårene for det</a>"),
        ("/terms/hosting", "It’s free while we are in alpha."),
        ("/terms/hosting/no", "alfa"),
        ("/sitemap.xml", "https://componentor.com/terms/hosting/no<"),
    ] {
        let page = app.get(path).await;
        page.assert_ok();
        // The home page says it only once there's something to download.
        if path != "/" {
            assert_says(
                &page,
                &says.replace('’', if path.starts_with("/terms/hosting") { "'" } else { "’" }),
            );
        }
    }
    let mut ann = sign_up(&app, ANN).await;
    assert_says(
        &ann.get("/account").await,
        "Then you make the site, and we run it for you.",
    );
    let new = ann.get("/account/names/new").await;
    assert_says(&new, "Then you can make the site.");
    new.assert_dont_see("It isn’t hosting yet.");
    let page = ann.makes("bakery").await;
    let home = ann.get("/account").await;
    assert_says(&home, "Your sites");
    assert_says(&home, "It’s running");
    home.assert_dont_see("Make the site</a>");
    assert_says(
        &home,
        "https://bakery.componentor.app/dashboard/sign-in/componentor\">Open the site<",
    );
    assert_says(&home, &format!("href=\"{page}\""));
    assert_says(&ann.get("/account/details").await, "terms for sites that we host");
    let versions: Vec<String> = db::table("accepted_terms")
        .order_by(col("version"))
        .pluck("version")
        .await
        .unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1], "hosting-2026-12-31");
}

/// The 90 days of a name that nobody uses begin when hosting opens for good, and not with this.
#[laravel::test(app = for_everyone)]
async fn no_name_runs_out_because_of_the_alpha(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.post("/account/names", &[("name", "bakery")]).await;
    let page = format!("/account/names/{}", name_id("bakery").await);
    let shown = ann.get(&page).await;
    assert_says(&shown, "Your reservation doesn’t run out during the alpha");
    shown.assert_dont_see("runs out on");
}

#[laravel::test(app = for_one)]
async fn while_only_some_can_have_a_site_the_public_pages_say_nothing(app: Application) {
    let _http = honest();
    for path in ["/", "/download", "/terms", "/terms/no", "/sitemap.xml", "/llms.txt"] {
        let page = app.get(path).await;
        page.assert_ok()
            .assert_dont_see("/terms/hosting")
            .assert_dont_see("we run for you")
            .assert_dont_see("Making a site");
    }
    // Those who can have one must be able to read the terms.
    app.get("/terms/hosting").await.assert_ok();
}

// Who may do what.

#[laravel::test(app = create)]
async fn a_strangers_site_is_like_one_that_does_not_exist(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    let mut bo = sign_up(&app, BO).await;
    for path in ["", "/site/delete", "/site/wait?knows=x"] {
        bo.get(&format!("{page}{path}")).await.assert_status(404);
    }
    for path in ["", "/start", "/stop", "/delete", "/bring-back"] {
        bo.post(&format!("{page}/site{path}"), &[("title", "Mine")])
            .await
            .assert_status(404);
    }
    let mut nobody = Browser::new(&app);
    for path in ["/stop", "/delete"] {
        nobody
            .post(&format!("{page}/site{path}"), &[])
            .await
            .assert_redirect_to("/sign-in");
    }
    assert_eq!(wish(&app).await.round, 1);
    // Signing in: the same page for hers and for one that isn't there.
    bo.get("/account").await;
    let site = wish(&app).await.id;
    let hers = bo.get(&asks(site)).await;
    hers.assert_status(404);
    assert_says(&hers, "You can’t open that site from here");
    assert_eq!(hers.text(), bo.get(&asks(uuid7())).await.text());
    assert_eq!(logged("site_opened").await, 0);
}

#[laravel::test(app = create)]
async fn in_an_organization_admins_run_the_site_and_only_its_maker_opens_it(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let mut bo = sign_up(&app, BO).await;
    let smiths = ann.organize("Smiths").await;
    ann.post(
        "/account/names",
        &[("name", "bakery"), ("account", &smiths.to_string())],
    )
    .await;
    let page = format!("/account/names/{}", name_id("bakery").await);
    ann.post(&format!("{page}/site"), &[("title", "Bakery")]).await;
    work(&app).await;
    let link = ann.invite(smiths, "member").await;
    bo.join(&code_in(&link)).await;

    let site = wish(&app).await.id;
    let shown = bo.get(&page).await;
    assert_says(&shown, "It’s running");
    shown.assert_dont_see("Stop it").assert_dont_see("Open the site</a>");
    bo.post(&format!("{page}/site/stop"), &[])
        .await
        .assert_redirect_to(&page);
    assert_says(
        &bo.get(&page).await,
        "Only an owner or an admin of the account can do that.",
    );
    assert_eq!(wish(&app).await.wish, Wish::Runs);

    ann.give_role(smiths, id_of(BO.email).await, "admin").await;
    bo.get(&page)
        .await
        .assert_see("Stop it")
        .assert_dont_see("Open the site</a>");
    bo.get(&asks(site)).await.assert_status(404);
    bo.post(&format!("{page}/site/stop"), &[]).await;
    assert_eq!(wish(&app).await.wish, Wish::Stopped);
    // It's gone with the organization, and nobody can bring it back.
    ann.post(&format!("{}/delete", page_of(smiths)), &[]).await;
    assert_eq!(wish(&app).await.wish, Wish::Gone);
    ann.post(&format!("{page}/site/bring-back"), &[])
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn deleting_takes_a_fresh_check(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    app.travel(10.minutes());
    let delete = format!("{page}/site/delete");
    let confirm = format!("/account/confirm?next={delete}");
    ann.get(&delete).await.assert_redirect_to(&confirm);
    ann.post(&delete, &[]).await.assert_redirect_to(&confirm);
    assert_eq!(wish(&app).await.wish, Wish::Runs);
    ann.go("google", "confirm", ANN).await;
    assert_says(&ann.get(&delete).await, "For 30 days, you can bring the site back");
}

// The name of a site.

#[laravel::test(app = create)]
async fn a_name_with_a_site_stays_and_is_kept_for_a_year_after_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    ann.get(&page).await.assert_dont_see("Release this name");
    ann.get(&format!("{page}/release")).await.assert_redirect_to(&page);
    ann.post(&format!("{page}/release"), &[]).await;
    assert_says(&ann.get(&page).await, "Delete the site first.");
    assert_eq!(logged("site_name_released").await, 0);

    ann.post(&format!("{page}/site/delete"), &[]).await;
    assert_says(
        &ann.get(&format!("{page}/release")).await,
        "For a year, nobody else can reserve it",
    );
    ann.post(&format!("{page}/release"), &[]).await;
    assert_eq!(logged("site_name_released").await, 1);
    // Without the name, the site can't come back.
    ann.post(&format!("{page}/site/bring-back"), &[]).await;
    assert_eq!(wish(&app).await.wish, Wish::Gone);

    let mut bo = sign_up(&app, BO).await;
    for days in [8, 356] {
        app.travel(days.days());
        app::site_names::clean_up().await?;
        bo.sign_in("google", BO).await;
        let taken = bo.post("/account/names", &[("name", "bakery")]).await;
        assert_says(&taken, "bakery is taken.");
    }
    app.travel(1.days());
    app::site_names::clean_up().await?;
    assert_eq!(db::table("site_names").count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_frozen_name_stops_the_site_until_staff_undo_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    let site = wish(&app).await;
    let freeze = async |case: Option<Uuid>| {
        let update = db::table("site_names").update(values! { frozen_in: case });
        update.await.unwrap();
    };
    freeze(Some(uuid7())).await;
    assert_eq!(wish(&app).await.wish, Wish::Stopped);
    assert_says(&ann.get(&page).await, "We’ve stopped it,");
    ann.get(&asks(site.id)).await.assert_status(404);
    // Stopping it herself is allowed, and starting it again isn't.
    ann.post(&format!("{page}/site/stop"), &[]).await;
    ann.post(&format!("{page}/site/start"), &[]).await;
    freeze(None).await;
    assert_eq!(wish(&app).await.wish, Wish::Stopped);
    ann.post(&format!("{page}/site/start"), &[]).await;
    assert_eq!(wish(&app).await.wish, Wish::Runs);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_deleted_account_takes_its_sites_with_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    let site = wish(&app).await.id;
    let back = ann.get(&asks(site)).await;
    app::people::delete(id_of(ANN.email).await).await?;
    let wished = wish(&app).await;
    assert_eq!((wished.wish, wished.round), (Wish::Gone, 2));
    let rows = componentor_migrations::testing::rows(&db::default_connection()?).await;
    assert!(!format!("{:?}", rows["hosted_sites"]).contains("Bakery"));
    assert_eq!(db::table("site_sign_ins").count().await?, 0);
    exchange(&app, site, &code(&back, "bakery"), SECRET)
        .await
        .assert_status(404);
    Ok(())
}

// Signing in to a site from here.

#[laravel::test(app = create)]
async fn the_maker_goes_on_to_the_site_signed_in(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    let site = wish(&app).await.id;
    let since = laravel::now().timestamp().as_second();
    app.travel(1.minutes());
    let back = ann.get(&asks(site)).await;
    back.assert_status(303).assert_header("cache-control", "no-store");
    let first = code(&back, "bakery");
    // Only its hash is stored.
    let rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    assert!(!format!("{rows:?}").contains(&first));

    let answer = exchange(&app, site, &first, SECRET).await;
    answer.assert_ok().assert_header("cache-control", "no-store");
    assert_eq!(answer.header("set-cookie"), None);
    let who: Value = serde_json::from_str(&answer.text()).unwrap();
    let expected = json!({
        "person": id_of(ANN.email).await, "name": ANN.name, "email": ANN.email, "title": "Bakery", "language": "nb",
        "proved_at": since,
    });
    assert_eq!(who, expected);
    // It works once.
    exchange(&app, site, &first, SECRET).await.assert_status(404);
    assert_eq!(logged("site_opened").await, 1);

    // Later, the site doesn't hear that she has just proved who she is, unless it asks for that.
    app.travel(10.minutes());
    let back = ann.get(&asks(site)).await;
    let answer = exchange(&app, site, &code(&back, "bakery"), SECRET).await;
    let who: Value = serde_json::from_str(&answer.text()).unwrap();
    assert_eq!(who["proved_at"], Value::Null);
    let fresh = format!("{}&fresh=true", asks(site));
    let confirm = ann.get(&fresh).await;
    let page = ann.follow(&confirm).await;
    let next = fresh.replace('&', "&amp;");
    assert_says(&page, &format!("name=\"next\" value=\"{next}\""));
    let trip = ann.leave_for("google", &[("for", "confirm"), ("next", &fresh)]).await;
    let answer = trip.answer(ANN);
    ann.arrive("google", &answer).await.assert_redirect_to(&fresh);
    code(&ann.get(&fresh).await, "bakery");
}

#[laravel::test(app = create)]
async fn whoever_is_not_signed_in_does_that_first(app: Application) {
    let _http = honest();
    sign_up(&app, ANN).await.makes("bakery").await;
    let asks = asks(wish(&app).await.id);
    let mut later = Browser::new(&app);
    let first = later.get(&asks).await;
    let page = later.follow(&first).await;
    assert_says(
        &page,
        &format!("name=\"next\" value=\"{}\"", asks.replace('&', "&amp;")),
    );
    let trip = later.leave_for("google", &[("for", "sign-in"), ("next", &asks)]).await;
    let answer = trip.answer(ANN);
    later.arrive("google", &answer).await.assert_redirect_to(&asks);
    code(&later.get(&asks).await, "bakery");
}

#[laravel::test(app = create)]
async fn a_code_works_for_one_site_one_server_and_one_minute(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let cafe = ann.makes("cafe").await;
    let other = wish(&app).await.id;
    ann.makes("bakery").await;
    let site = report(&app, Vec::new())
        .await
        .into_iter()
        .find(|one| one.id != other)
        .unwrap()
        .id;
    let new = async |ann: &mut Browser<'_>| code(&ann.get(&asks(site)).await, "bakery");
    let first = new(&mut ann).await;
    exchange(&app, other, &first, SECRET).await.assert_status(404);
    // Trying it wrong has used it up.
    exchange(&app, site, &first, SECRET).await.assert_status(404);
    let second = new(&mut ann).await;
    exchange(&app, site, &second, "another secret").await.assert_status(404);
    exchange(&app, site, &second, SECRET).await.assert_status(404);
    let late = new(&mut ann).await;
    app.travel(60.seconds());
    exchange(&app, site, &late, SECRET).await.assert_status(404);
    app::hosting::sign_ins::clean_up().await.unwrap();
    assert_eq!(db::table("site_sign_ins").count().await.unwrap(), 0);

    // What isn't as our own sites send it goes nowhere.
    let good = asks(site);
    for bad in [
        good.replace(&hash(SECRET), "short"),
        good.replace(STATE, "short"),
        good.replace(STATE, "abcdefghijklmnopqrst%0d%0auvwx"),
        good.replace(STATE, "abcdefghijklmnopqrstuvwx%26code%3dx"),
    ] {
        ann.get(&bad).await.assert_status(404);
    }
    for body in ["", "{}", r#"{"site":"x","code":"y","secret":"z"}"#] {
        app.post("/hosting/sign-ins").body(body).await.assert_status(400);
    }
    // A stopped site opens for nobody.
    ann.post(&format!("{cafe}/site/stop"), &[]).await;
    ann.get(&asks(other)).await.assert_status(404);
}

#[laravel::test(app = create)]
async fn somebody_who_was_just_blocked_does_not_get_in(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    let site = wish(&app).await.id;
    let back = ann.get(&asks(site)).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id_of(ANN.email).await).await;
    exchange(&app, site, &code(&back, "bakery"), SECRET)
        .await
        .assert_status(404);
}

// The program that makes sites.

#[laravel::test(app = create)]
async fn only_the_program_with_the_key_hears_the_wishes(app: Application) {
    let nowhere = app.post("/no-such-page").await.text();
    let body = r#"{"sites":[]}"#;
    let other = KEY.replace("00", "ff");
    let good = proof(&app, KEY, body).await;
    for (proof, body) in [
        ("", body),
        ("x", body),
        (proof(&app, &other, body).await.as_str(), body),
        (good.as_str(), r#"{"sites":[] }"#),
    ] {
        let answer = send(&app, proof, body).await;
        answer.assert_status(404);
        assert_eq!(answer.text(), nowhere);
    }
    send(&app, good.as_str(), body).await.assert_ok();
    app.travel(2.minutes());
    send(&app, good.as_str(), body).await.assert_status(404);
    let nonsense = r#"{"sites":[],"image":"x"}"#;
    send(&app, proof(&app, KEY, nonsense).await.as_str(), nonsense)
        .await
        .assert_status(400);
}

fn with_a_new_key() -> Application {
    let new = "f0e0d0c0b0a090807060504030201000f1e1d1c1b1a191817161514131211101";
    with(&[("HOSTING_KEY", new), ("HOSTING_KEY_BEFORE", KEY)])
}

#[laravel::test(app = with_a_new_key)]
async fn the_key_before_still_works_while_it_is_being_changed(app: Application) {
    // It proves its answers with the key that it was asked with, which `report` checks.
    assert_eq!(report(&app, Vec::new()).await, []);
}

/// Staff took the name away, and nobody appealed. When the year is over and the name is free, the site must not come back.
#[laravel::test(app = create)]
async fn a_site_that_staff_took_down_never_comes_back(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    // What `by_staff::release` writes.
    db::table("site_names")
        .update(values! { released_at: laravel::now().timestamp(), released_in: uuid7() })
        .await?;
    let anns = wish(&app).await;
    assert_eq!(anns.wish, Wish::Stopped);
    app.travel(364.days());
    app::site_names::clean_up().await?;
    assert_eq!(wish(&app).await.wish, Wish::Stopped);
    app.travel(2.days());

    // Bo is faster than the clean-up, which has nothing to do then.
    let mut bo = sign_up(&app, BO).await;
    bo.post("/account/names", &[("name", "bakery")])
        .await
        .assert_status(303);
    assert_eq!(wish(&app).await.wish, Wish::Gone);
    app::site_names::clean_up().await?;
    let bos = name_id("bakery").await;
    bo.post(
        &format!("/account/names/{bos}/site"),
        &[("title", "Bo"), ("language", "en")],
    )
    .await;
    let all = report(&app, Vec::new()).await;
    let running: Vec<_> = all.iter().filter(|one| one.wish == Wish::Runs).collect();
    assert_eq!(running.len(), 1, "{all:?}");
    assert_eq!(running[0].name, "bakery");
    assert_ne!(running[0].id, anns.id);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_site_goes_when_the_clean_up_forgets_its_name(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    let before = laravel::now().timestamp() - (366 * 24).hours();
    db::table("site_names")
        .update(values! { released_at: before, released_in: uuid7() })
        .await?;
    app::site_names::clean_up().await?;
    let gone = wish(&app).await;
    assert_eq!((gone.wish, gone.round), (Wish::Gone, 2));
    // Whatever else took the name's row, the site doesn't run without it.
    db::table("hosted_sites").update(values! { wish: "runs" }).await?;
    assert_eq!(wish(&app).await.wish, Wish::Stopped);
    Ok(())
}

/// Much later, 31 days after the email about it was accepted, if anybody got one.
async fn look_after(app: &Application, days: i64) {
    app.travel((days * 24).hours());
    let now = laravel::now().timestamp();
    db::table("last_runs").update(values! { ran_at: now }).await.unwrap();
    db::table("people")
        .update(values! { told_unused_at: now - (31 * 24).hours() })
        .await
        .unwrap();
    app::unused::look().await.unwrap();
}

async fn people() -> u64 {
    db::table("people").count().await.unwrap()
}

/// Somebody whose site runs, and who signs in on the site itself, never comes to componentor.com.
#[laravel::test(app = create)]
async fn an_account_is_used_while_its_site_runs_and_for_24_months_after(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let page = ann.makes("bakery").await;
    app::unused::note_that_it_runs().await?;
    look_after(&app, 800).await;
    assert_eq!((people().await, wish(&app).await.wish), (1, Wish::Runs));
    // What was said before doesn't count any more.
    let told = db::table("people").filter(col("told_unused_at").is_not_null()).count();
    assert_eq!(told.await?, 0);
    ann.sign_in("google", ANN).await;
    ann.post(&format!("{page}/site/stop"), &[]).await;
    // Longer ago than she stopped it.
    db::table("people")
        .update(values! { last_signed_in_at: laravel::now().timestamp() - (900 * 24).hours() })
        .await?;
    look_after(&app, 730).await;
    assert_eq!(people().await, 1);
    look_after(&app, 2).await;
    assert_eq!((people().await, wish(&app).await.wish), (0, Wish::Gone));
    Ok(())
}

/// Bo made the site, and Ann has the organization that it belongs to.
#[laravel::test(app = create)]
async fn a_site_counts_only_for_those_who_still_have_a_right_to_it(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = sign_up(&app, ANN).await;
    let bakers = ann.organize("Bakers").await;
    ann.reserve_for(bakers, "bakery").await.assert_status(303);
    let page = format!("/account/names/{}", name_id("bakery").await);
    ann.post(&format!("{page}/site"), &[("title", "Bakery")]).await;
    sign_up(&app, BO).await;
    db::table("hosted_sites")
        .update(values! { made_by: id_of(BO.email).await })
        .await?;
    app::unused::note_that_it_runs().await?;
    look_after(&app, 800).await;
    let left: Vec<String> = db::table("people").pluck("email").await?;
    assert_eq!(left, [ANN.email]);
    assert_eq!(wish(&app).await.wish, Wish::Runs);
    Ok(())
}

#[laravel::test(app = create)]
async fn whoever_deletes_an_account_reads_which_sites_go(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    let line = "the site <b>bakery.componentor.app</b>, with everything on it";
    ann.get("/account/delete").await.assert_dont_see("the site ");
    let page = ann.makes("bakery").await;
    assert_says(&ann.get("/account/delete").await, line);
    ann.post(&format!("{page}/site/delete"), &[]).await;
    ann.get("/account/delete").await.assert_dont_see("the site ");

    ann.post("/account/organizations", &[("name", "Bakers")]).await;
    let organization: Uuid = db::table("accounts")
        .filter(col("name").eq("Bakers"))
        .value("id")
        .await
        .unwrap()
        .unwrap();
    let name = [("name", "bakers"), ("account", &organization.to_string())];
    ann.post("/account/names", &name).await.assert_status(303);
    let page = format!("/account/names/{}", name_id("bakers").await);
    ann.post(&format!("{page}/site"), &[("title", "Bakers")]).await;
    let line = "The site <b>bakers.componentor.app</b>, with everything on it";
    let about = ann.get(&format!("/account/organizations/{organization}/delete")).await;
    assert_says(&about, line);
}

/// Many people sign in to many sites from one address, so nobody's wrong codes may hinder a good one.
#[laravel::test(app = create)]
async fn a_flood_of_wrong_codes_is_stopped(app: Application) {
    let _http = honest();
    let mut ann = sign_up(&app, ANN).await;
    ann.makes("bakery").await;
    let site = wish(&app).await.id;
    app.freeze_second();
    let good = code(&ann.get(&asks(site)).await, "bakery");
    let burnt = code(&ann.get(&asks(site)).await, "bakery");
    let counted = async || db::table("rate_limits").count().await.unwrap();
    let before = counted().await;
    exchange(&app, site, &burnt, "of nobody").await.assert_status(404);
    exchange(&app, site, &good, SECRET).await.assert_ok();
    assert_eq!(counted().await, before);
    for _ in 0..300 {
        exchange(&app, site, "no such code", SECRET).await.assert_status(404);
    }
    // A good one still works.
    let good = code(&ann.get(&asks(site)).await, "bakery");
    exchange(&app, site, &good, SECRET).await.assert_ok();
    let refused = exchange(&app, site, "no such code", SECRET).await;
    refused.assert_status(429);
    assert!(refused.header("retry-after").is_some());
    app.travel(61.seconds());
    exchange(&app, site, "no such code", SECRET).await.assert_status(404);
}
