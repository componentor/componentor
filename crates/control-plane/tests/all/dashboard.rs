//! The account pages as a dashboard: the menu, a page for each purpose, and what the first one says (record 0003,
//! "The account pages are a dashboard").

use crate::support::authenticator::{Device, RECOVERY};
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::staff::{CY, id_of, staff};
use crate::support::stand_in::SETTINGS;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const OVERVIEW: &str = "/account";
const SECURITY: &str = "/account/security";
const PLACES: [&str; 5] = [
    OVERVIEW,
    "/account/names",
    "/account/organizations",
    SECURITY,
    "/account/details",
];

fn create() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

/// The links of the menu beside the page, and the one that is marked as this place.
fn menu(page: &TestResponse) -> (Vec<String>, Option<String>) {
    let text = page.text();
    let Some(menu) = text.split("<nav class=\"side\"").nth(1) else {
        return (Vec::new(), None);
    };
    let menu = menu.split("side-person").next().unwrap();
    let links: Vec<_> = menu.split("<li><a href=\"").skip(1).collect();
    let link = |rest: &&str| rest.split('"').next().unwrap().to_owned();
    let here = links
        .iter()
        .find(|rest| rest.split('>').next().unwrap().contains("aria-current=\"page\""));
    (links.iter().map(link).collect(), here.map(link))
}

#[track_caller]
fn assert_says(page: &TestResponse, text: &str) {
    assert!(
        page.text().contains(text),
        "the page doesn't say {text:?}:\n{}",
        page.text()
    );
}

#[laravel::test(app = create)]
async fn every_page_has_the_menu_with_its_own_place_marked(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    for (path, here) in [
        (OVERVIEW, OVERVIEW),
        ("/account/names", "/account/names"),
        ("/account/names/new", "/account/names"),
        ("/account/organizations", "/account/organizations"),
        ("/account/organizations/new", "/account/organizations"),
        (SECURITY, SECURITY),
        ("/account/passkeys/new", SECURITY),
        ("/account/two-factor/app", SECURITY),
        ("/account/confirm?next=/account/passkeys/new", SECURITY),
        ("/account/details", "/account/details"),
        ("/account/data", "/account/details"),
        ("/account/delete", "/account/details"),
        ("/account/notices", "/account/details"),
    ] {
        let page = ann.get(path).await;
        page.assert_ok();
        let (links, marked) = menu(&page);
        assert_eq!(links, PLACES, "{path}");
        assert_eq!(marked.as_deref(), Some(here), "{path}");
        assert_eq!(page.text().matches("<h1").count(), 1, "{path}");
        assert_says(&page, "action=\"/sign-out\"");
    }
}

#[laravel::test(app = create)]
async fn only_staff_have_the_places_of_staff(app: Application) {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    for path in [OVERVIEW, "/staff", "/staff/installations"] {
        let page = cy.get(path).await;
        page.assert_ok();
        let (links, here) = menu(&page);
        assert_eq!(links[..5], PLACES);
        assert_eq!(links[5..], ["/staff", "/staff/installations"]);
        assert_eq!(here.as_deref(), Some(path));
    }
}

/// Pages with one thing to do, and the only one that someone who is blocked may see.
#[laravel::test(app = create)]
async fn pages_with_one_thing_to_do_have_no_menu(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.go("google", "sign-in", ANN).await;
    for path in ["/sign-in", "/sign-in/new-login", "/terms", "/privacy/no", "/invitation"] {
        assert_eq!(menu(&ann.get(path).await), (Vec::new(), None), "{path}");
    }
    ann.create().await;
    ann.add_passkey(&mut Device::new(), "Phone").await;
    ann.turn_on().await;
    let mut half = Browser::new(&app);
    half.go("google", "sign-in", ANN).await;
    assert_eq!(menu(&half.get("/sign-in/second-step").await).0.len(), 0);

    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id_of(BO.email).await).await;
    bo.go("google", "sign-in", BO).await;
    let page = bo.get("/account/blocked").await;
    assert_says(&page, "Your account is blocked");
    assert_eq!(menu(&page).0.len(), 0);
}

#[laravel::test(app = create)]
async fn someone_new_sees_one_next_step(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let page = ann.get(OVERVIEW).await;
    assert_says(&page, "Hello, Ann");
    assert_eq!(page.text().matches("href=\"/account/names/new\"").count(), 1);
    assert_says(&page, "You have one way in.");
    page.assert_dont_see("id=\"names\"").assert_dont_see("id=\"changes\"");

    // A name takes the place of that step, and is on the page from then on.
    ann.post("/account/names", &[("name", "bakery")]).await;
    let page = ann.get(OVERVIEW).await;
    assert_says(&page, "<span>bakery</span>");
    page.assert_dont_see("It costs nothing.");
    let organizations = ann.get("/account/organizations").await;
    assert_says(&organizations, "No organizations yet");
}

#[laravel::test(app = create)]
async fn the_first_page_says_what_needs_someone_and_then_stops(app: Application) {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.post("/account/names", &[("name", "bakery")]).await;
    ann.connect("github", BO).await;
    let page = ann.get(OVERVIEW).await;
    assert_says(&page, "Changed in the last 7 days");
    assert_says(&page, "GitHub was connected");
    // Two ways in are enough not to say anything about it.
    page.assert_dont_see("You have one way in.");

    ann.add_passkey(&mut Device::new(), "Phone").await;
    let page = ann.get(OVERVIEW).await;
    assert_says(&page, "You have no recovery codes.");
    assert_says(&page, "Your account has new protection.");
    ann.save_codes(RECOVERY).await;
    ann.get(OVERVIEW).await.assert_dont_see("You have no recovery codes.");

    // After a week it's no news here, but the page about signing in still has it.
    app.travel(8.days());
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    let page = ann.get(OVERVIEW).await;
    page.assert_dont_see("Changed in the last 7 days")
        .assert_dont_see("Your account has new protection.");
    assert_says(&ann.get(SECURITY).await, "GitHub was connected");
}

/// People have these in emails and bookmarks, from when all of it was on one page.
#[laravel::test(app = create)]
async fn every_address_from_before_still_opens(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    for path in [OVERVIEW, "/account/details", "/account/delete", "/account/names"] {
        ann.get(path).await.assert_redirect_to("/sign-in");
    }
    ann.sign_up("google", ANN).await;
    for path in [
        OVERVIEW,
        "/account/names",
        "/account/names/new",
        "/account/organizations/new",
        "/account/details",
        "/account/data",
        "/account/delete",
        "/account/notices",
        "/account/confirm",
        "/account/passkeys/new",
        "/account/two-factor/app",
    ] {
        ann.get(path).await.assert_ok();
    }
}

/// While a new version of the app takes over, a page of one can get its files from the other.
#[laravel::test(app = create)]
async fn a_file_of_another_version_is_never_kept(app: Application) {
    let html = app.get("/sign-in").await.text();
    let ours = html.split("href=\"/account-pages.css?v=").nth(1).unwrap();
    let ours = format!("/account-pages.css?v={}", ours.split('"').next().unwrap());
    app.get(&ours)
        .await
        .assert_ok()
        .assert_header("cache-control", "public, max-age=31536000, immutable");
    app.get("/account-pages.css?v=0123456789abcdef")
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store");
}
