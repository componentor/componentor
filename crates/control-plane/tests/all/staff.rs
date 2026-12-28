//! Attacks on the staff pages: becoming staff, finding out that the pages exist, and acting without a fresh check
//! or a reason (record 0003, Decisions 32 and 49).

use std::collections::BTreeMap;

use crate::support::authenticator::Device;
use crate::support::every_path;
use crate::support::providers::{ANN, BO, Browser, honest};
use crate::support::staff::{CY, DI, REASON, appoint, id_of, protected_long_ago, staff};
use crate::support::stand_in::SETTINGS;
use app::people;
use app::staff as members;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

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

/// Everything that a request could change, except for sessions and the counted tries.
async fn everything() -> BTreeMap<String, Vec<Vec<Option<String>>>> {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
    rows
}

/// All that a browser can tell two answers apart by, also the order of the headers.
fn seen(answer: &TestResponse) -> (u16, Vec<(String, String)>, String) {
    let headers = answer
        .headers()
        .iter()
        .map(|(name, value)| {
            // Another one for every request.
            let is_random = name == "x-request-id";
            let value = if is_random { "" } else { value.to_str().unwrap() };
            (name.to_string(), value.to_owned())
        })
        .collect();
    (answer.status().as_u16(), headers, answer.text())
}

const METHODS: [&str; 8] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "PROPFIND"];

/// The addresses of the staff pages, straight from the router, and some that aren't there.
fn staff_paths(app: &Application) -> Vec<String> {
    let mut paths: Vec<_> = every_path(app)
        .into_iter()
        .filter(|path| path.starts_with("/staff"))
        .map(|path| path.trim_end_matches('/').to_owned())
        .collect();
    assert!(paths.len() >= 6, "{paths:?}");
    paths.extend(["/staff/", "/staff/nothing", "/staff/people/not-an-id"].map(str::to_owned));
    paths
}

/// Whoever this browser is, they can't tell a staff page from an address without one.
async fn assert_sees_no_staff_pages(browser: &mut Browser<'_>, who: &str) {
    let before = everything().await;
    let cookie = browser.cookie.clone();
    for path in staff_paths(browser.app) {
        for method in METHODS {
            let form = [("reason", "x"), ("who", ANN.email)];
            let answer = browser.with(method, &path, &form).await;
            let nothing = browser.with(method, &format!("/nothing{path}"), &form).await;
            assert_eq!(seen(&answer), seen(&nothing), "{who}: {method} {path}");
            assert_eq!(answer.status(), 404, "{who}: {method} {path}");
        }
    }
    assert_eq!(everything().await, before, "{who} changed something");
    assert_eq!(browser.cookie, cookie, "{who} got another cookie");
}

async fn sees_the_staff_page(browser: &mut Browser<'_>) -> bool {
    let answer = browser.get("/staff").await;
    if answer.status() == 404 {
        return false;
    }
    answer.assert_ok().assert_see("Componentor staff");
    true
}

// Becoming staff.

#[laravel::test(app = create)]
async fn only_someone_with_lasting_protection_can_be_staff(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let refused = async |person: Uuid, by: &str, says: &str| {
        let answer = app.command_args(["staff:add", &person.to_string(), "--by", by]).await;
        answer.assert_failed().assert_error_output_contains(says);
        assert_eq!(count("staff").await, 0);
    };
    refused(Uuid::from_u128(7), "Test", "No account has that ID.").await;

    let mut cy = Browser::new(&app);
    cy.sign_up("google", CY).await;
    let id = id_of(CY.email).await;
    refused(id, "Test", "must add a passkey or turn on two-factor sign-in first").await;
    let mut device = Device::new();
    cy.add_passkey(&mut device, "Key").await;
    refused(id, "Test", "a login can still undo it").await;
    protected_long_ago(id).await;
    for nobody in ["", " \u{200b} ", &"x".repeat(101)] {
        refused(id, nobody, "--by needs your name").await;
    }
    app.command(&format!("staff:add {id}")).await.assert_failed();
    app.command("staff:add cy@example.com --by Test").await.assert_failed();
    assert_eq!((count("staff").await, logged("staff_added").await), (0, 0));

    app.command(&format!("staff:add {id} --by 'The founder'"))
        .await
        .assert_successful()
        .assert_error_output_contains("Cy (cy@example.com) is staff now");
    assert_eq!((count("staff").await, logged("staff_added").await), (1, 1));
    app.command(&format!("staff:add {id} --by Test"))
        .await
        .assert_failed()
        .assert_error_output_contains("staff already");
    app.command("staff:list")
        .await
        .assert_successful()
        .assert_output_contains(&id.to_string())
        .assert_output_contains("The founder");

    app.command(&format!("staff:remove {id} --by Test"))
        .await
        .assert_successful();
    app.command(&format!("staff:remove {id} --by Test"))
        .await
        .assert_failed()
        .assert_error_output_contains("isn’t staff");
    assert_eq!(logged("staff_removed").await, 1);
    // Who was staff is known for a while.
    assert_eq!(count("staff").await, 1);
    assert!(!members::is_staff(id).await?);
    Ok(())
}

/// Whoever was in the account before isn't there when it can do more: not with a session from a login, not with one from
/// the passkey, and not with a sign-in that is halfway.
#[laravel::test(app = create)]
async fn becoming_staff_signs_the_person_out_everywhere(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut first = Browser::new(&app);
    first.sign_up("google", CY).await;
    let mut device = Device::new();
    first.add_passkey(&mut device, "Key").await;
    let id = id_of(CY.email).await;
    let mut second = Browser::new(&app);
    second
        .use_passkey(&device, "sign-in")
        .await
        .assert_redirect_to("/account");
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;

    // One that is refused changes nothing.
    app.command(&format!("staff:add {id} --by Test")).await.assert_failed();
    for browser in [&mut first, &mut second] {
        assert_eq!(browser.who().await.as_deref(), Some(CY.email));
    }

    protected_long_ago(id).await;
    let round = people::find(id).await?.unwrap().session_round;
    app.command(&format!("staff:add {id} --by Test"))
        .await
        .assert_successful()
        .assert_error_output_contains("signed out everywhere");
    assert_eq!(people::find(id).await?.unwrap().session_round, round + 1);
    let theirs = db::table("sessions").filter(col("person_id").eq(id)).count();
    assert_eq!(theirs.await?, 0);
    for browser in [&mut first, &mut second] {
        assert!(!sees_the_staff_page(browser).await);
        assert_eq!(browser.who().await, None);
    }
    // Nobody else is.
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    second
        .use_passkey(&device, "sign-in")
        .await
        .assert_redirect_to("/account");
    assert!(sees_the_staff_page(&mut second).await);
    // Asking again is refused, and signs nobody out.
    app.command(&format!("staff:add {id} --by Test")).await.assert_failed();
    assert!(sees_the_staff_page(&mut second).await);
    Ok(())
}

/// Every address there is, with every name that a form for this could have.
#[laravel::test(app = create)]
async fn no_page_makes_anyone_staff(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.add_passkey(&mut Device::new(), "Key").await;
    let id = id_of(ANN.email).await.to_string();
    let form = [
        "person",
        "person_id",
        "id",
        "who",
        "staff",
        "role",
        "added_by",
        "by",
        "reason",
    ];
    let mut form = form.map(|name| (name, id.as_str())).to_vec();
    form.extend([("is_staff", "true"), ("staff", "true"), ("role", "staff")]);
    for path in every_path(&app) {
        // These end the session, and prove nothing.
        if path.starts_with("/sign-out") || path == "/account/delete" {
            continue;
        }
        for method in ["POST", "PUT", "PATCH"] {
            ann.with(method, &path, &form).await;
        }
        assert_eq!(count("staff").await, 0, "{path}");
    }
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
}

// Finding the pages.

#[laravel::test(app = create)]
async fn nobody_else_can_tell_that_there_are_staff_pages(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut stranger = Browser::new(&app);
    assert_sees_no_staff_pages(&mut stranger, "a stranger").await;
    assert_eq!(count("sessions").await, 0);

    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    assert_sees_no_staff_pages(&mut ann, "someone with a login").await;
    let mut key = Device::new();
    ann.add_passkey(&mut key, "Key").await;
    let mut ann = Browser::new(&app);
    ann.use_passkey(&key, "sign-in").await.assert_redirect_to("/account");
    assert_sees_no_staff_pages(&mut ann, "someone with a passkey").await;
    // An address that nobody may know of gives no cookie either.
    let before = ann.cookie.clone();
    for path in staff_paths(&app) {
        ann.get(&path).await.assert_status(404);
        ann.post(&path, &[]).await.assert_status(404);
    }
    assert_eq!(ann.cookie, before);
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));

    // Staff, but signed in with a login only. A fresh check with the passkey doesn't make up for that.
    let device = appoint(&app, CY).await;
    let mut cy = Browser::new(&app);
    cy.sign_in("google", CY).await;
    assert_sees_no_staff_pages(&mut cy, "staff with only a login").await;
    cy.get("/account").await.assert_dont_see("/staff");
    cy.use_passkey(&device, "confirm").await.assert_redirect_to("/account");
    assert_sees_no_staff_pages(&mut cy, "staff with a passkey after the sign-in").await;
    cy.use_passkey(&device, "sign-in").await.assert_redirect_to("/account");
    assert!(sees_the_staff_page(&mut cy).await);
    cy.get("/account").await.assert_see("href=\"/staff\"");
    ann.get("/account").await.assert_dont_see("/staff");

    // And from the moment they are taken off the list, they don't see it either.
    let id = id_of(CY.email).await;
    app.command(&format!("staff:remove {id} --by Test"))
        .await
        .assert_successful();
    cy.who().await;
    assert_sees_no_staff_pages(&mut cy, "someone who was staff").await;
    Ok(())
}

/// Other sites can't act through a browser of staff, nor find out that it is one.
#[laravel::test(app = create)]
async fn another_site_gets_nothing_from_a_browser_of_staff(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let ann = id_of(ANN.email).await;
    let cy = staff(&app, CY).await;
    for path in [format!("/staff/people/{ann}/block"), "/staff/find".to_owned()] {
        let forged = app
            .post(&path)
            .form([("reason", REASON), ("who", ANN.email)])
            .header("cookie", cy.cookie.as_deref().unwrap())
            .header("sec-fetch-site", "cross-site")
            .header("origin", "https://example.com")
            .await;
        assert!(forged.status().is_client_error(), "{path}: {}", forged.status());
    }
    assert_eq!((count("bans").await, logged("person_searched").await), (0, 0));
}

/// What stands for a session: the second step may have been taken away and set up again, by whoever has the login.
#[laravel::test(app = create)]
async fn staff_who_lose_their_protection_must_be_added_again(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    let id = id_of(CY.email).await;
    assert!(sees_the_staff_page(&mut cy).await);

    let passkey: Uuid = db::table("passkeys").value("id").await?.unwrap();
    cy.post(&format!("/account/passkeys/{passkey}/remove"), &[]).await;
    assert_eq!(count("passkeys").await, 0);
    assert!(!sees_the_staff_page(&mut cy).await);
    app.command("staff:list")
        .await
        .assert_output_contains("no passkey or second step any more");

    // A thief with the login adds their own, and waits until nobody can undo it.
    app.travel(1.hours());
    let mut thief = Browser::new(&app);
    thief.sign_in("google", CY).await;
    let mut device = Device::new();
    thief.add_passkey(&mut device, "Mine").await;
    app.travel(24.hours());
    for days in [0, 8] {
        app.travel((days * 24).hours());
        let mut thief = Browser::new(&app);
        thief
            .use_passkey(&device, "sign-in")
            .await
            .assert_redirect_to("/account");
        assert!(!sees_the_staff_page(&mut thief).await);
    }
    app.command("staff:list").await.assert_output_contains("set up again");

    // Someone on the server says that it's them.
    app.command(&format!("staff:add {id} --by Test"))
        .await
        .assert_successful();
    let mut cy = Browser::new(&app);
    cy.use_passkey(&device, "sign-in").await.assert_redirect_to("/account");
    assert!(sees_the_staff_page(&mut cy).await);
    assert_eq!(members::list().await?.len(), 1);
    Ok(())
}

// What staff do.

#[laravel::test(app = create)]
async fn staff_find_a_person_and_every_look_is_logged(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", app_login("work@example.com")).await;
    ann.add_passkey(&mut Device::new(), "Private name").await;
    let id = id_of(ANN.email).await;
    let mut cy = staff(&app, CY).await;
    let page = format!("/staff/people/{id}");
    for (number, who) in [&id.to_string(), ANN.email, " Ann@Example.com ", "work@example.com"]
        .into_iter()
        .enumerate()
    {
        cy.post("/staff/find", &[("who", who)]).await.assert_redirect_to(&page);
        assert_eq!(logged("person_searched").await, number as u64 + 1);
    }
    for (number, nobody) in [
        "ann",
        "%@example.com",
        "ann@example.co",
        "",
        &Uuid::from_u128(1).to_string(),
    ]
    .into_iter()
    .enumerate()
    {
        cy.post("/staff/find", &[("who", nobody)])
            .await
            .assert_redirect_to("/staff");
        cy.get("/staff").await.assert_see("No account has that ID or address.");
        assert_eq!(logged("person_searched").await, number as u64 + 5);
    }
    assert_eq!(logged("person_opened").await, 0);

    let shown = cy.get(&page).await;
    shown.assert_ok().assert_header("cache-control", "no-store");
    for says in [
        "Ann",
        ANN.email,
        "work@example.com",
        "Google",
        "GitHub",
        &id.to_string(),
    ] {
        shown.assert_see(says);
    }
    // Neither where they are, nor what they call their things.
    for never in ["127.0.0.1", "Private name"] {
        shown.assert_dont_see(never);
    }
    let entry: (String, Uuid, Uuid) = db::table("audit_log")
        .filter(col("action").eq("person_opened"))
        .select(["action", "person_id", "target_id"])
        .first::<Opened>()
        .await?
        .map(|row| (row.action, row.person_id, row.target_id))
        .unwrap();
    assert_eq!(entry, ("person_opened".to_owned(), id_of(CY.email).await, id));

    // Two people with one address: nobody is guessed.
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let hers = db::table("identities").filter(col("person_id").eq(id_of(BO.email).await));
    hers.update(values! { email: "work@example.com" }).await?;
    let both = cy.post("/staff/find", &[("who", "work@example.com")]).await;
    both.assert_ok().assert_see(&id.to_string());
    both.assert_see(&id_of(BO.email).await.to_string());
    assert_eq!(logged("person_opened").await, 1);
    Ok(())
}

#[derive(db::FromRow)]
struct Opened {
    action: String,
    person_id: Uuid,
    target_id: Uuid,
}

const fn app_login(email: &'static str) -> crate::support::providers::Someone {
    crate::support::providers::Someone { id: 5, email, ..ANN }
}

#[laravel::test(app = create)]
async fn no_decision_without_a_fresh_check_and_a_reason(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let device = appoint(&app, CY).await;
    for someone in [ANN, BO] {
        Browser::new(&app).sign_up("google", someone).await;
    }
    let (ann, bo) = (id_of(ANN.email).await, id_of(BO.email).await);
    let mut cy = Browser::new(&app);
    cy.use_passkey(&device, "sign-in").await.assert_redirect_to("/account");
    cy.block(bo).await.assert_redirect_to(format!("/staff/people/{bo}"));
    let block = app::bans::of(bo).await?.unwrap().id;

    let decisions = [
        (format!("/staff/people/{ann}/block"), ann),
        (format!("/staff/blocks/{block}/lift"), bo),
        (format!("/staff/blocks/{block}/keep"), bo),
    ];
    let before = everything().await;
    for (path, person) in &decisions {
        let back = format!("/staff/people/{person}");
        for reason in [
            None,
            Some(""),
            Some(" \r\n\t "),
            Some("\u{200b}\u{202e}"),
            Some(&*"x".repeat(2001)),
        ] {
            let form: Vec<_> = reason.iter().map(|reason| ("reason", *reason)).collect();
            cy.post(path, &form).await.assert_redirect_to(&back);
            assert_eq!(everything().await, before, "{path} with {reason:?}");
        }
    }
    app.travel(10.minutes());
    for (path, person) in &decisions {
        let to = format!("/account/confirm?next=/staff/people/{person}");
        cy.post(path, &[("reason", REASON)]).await.assert_redirect_to(&to);
        // Signing in again with a login proves too little.
        cy.post("/auth/google", &[("for", "confirm"), ("next", "/staff")])
            .await
            .assert_redirect_to("/account/confirm?next=/staff");
        assert_eq!(everything().await, before, "{path}");
        // The page has no form to fill in for nothing.
        cy.get(&format!("/staff/people/{person}"))
            .await
            .assert_dont_see("<textarea");
        db::table("audit_log")
            .filter(col("action").eq("person_opened"))
            .delete()
            .await?;
    }
    // 2,000 letters are fine, also those that take more bytes.
    cy.use_passkey(&device, "confirm").await.assert_redirect_to("/account");
    cy.post(&decisions[0].0, &[("reason", &"å".repeat(2000))])
        .await
        .assert_redirect_to(format!("/staff/people/{ann}"));
    assert!(app::bans::is_blocked(ann).await?);
    Ok(())
}

#[laravel::test(app = create)]
async fn staff_have_no_power_over_themselves_or_each_other(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    appoint(&app, DI).await;
    let (me, di) = (id_of(CY.email).await, id_of(DI.email).await);
    cy.get(&format!("/staff/people/{me}"))
        .await
        .assert_redirect_to("/staff");
    cy.get("/staff").await.assert_see("your own account");
    cy.block(me).await.assert_redirect_to("/staff");
    let page = format!("/staff/people/{di}");
    cy.block(di).await.assert_redirect_to(&page);
    cy.get(&page)
        .await
        .assert_see("on the list of staff")
        .assert_dont_see("<textarea");
    assert_eq!((count("bans").await, logged("person_blocked").await), (0, 0));

    // Off the list it's an account like any other. And nobody who is blocked gets on it.
    app.command(&format!("staff:remove {di} --by Test"))
        .await
        .assert_successful();
    cy.block(di).await.assert_redirect_to(&page);
    assert!(app::bans::is_blocked(di).await?);
    app.command(&format!("staff:add {di} --by Test"))
        .await
        .assert_failed()
        .assert_error_output_contains("is blocked");
    Ok(())
}

/// Every route under `/staff` is on this list, with what it does. One that signs in as someone, or takes away their
/// second step, would have to be added here.
#[laravel::test(app = create)]
async fn staff_pages_do_only_what_the_record_allows(app: Application) {
    let mut paths: Vec<_> = app
        .routes()
        .iter()
        .map(|route| route.uri.trim_matches('/').to_owned())
        .filter(|uri| uri.starts_with("staff"))
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "staff",
            "staff/blocks/{id}/keep",
            "staff/blocks/{id}/lift",
            "staff/cases/{id}",
            "staff/cases/{id}/decide",
            "staff/cases/{id}/email",
            "staff/cases/{id}/keep-all",
            "staff/cases/{id}/reject",
            "staff/cases/{id}/undo",
            "staff/complaints",
            "staff/complaints/new",
            "staff/complaints/{id}",
            "staff/complaints/{id}/close",
            "staff/find",
            // Only numbers, and it changes nothing.
            "staff/installations",
            "staff/organizations/{id}",
            "staff/organizations/{id}/end",
            "staff/organizations/{id}/owner",
            "staff/organizations/{id}/owner/stop",
            "staff/organizations/{id}/stop",
            "staff/people/{id}",
            "staff/people/{id}/block",
            "staff/reviews/{id}",
            "staff/reviews/{id}/fine",
            "staff/reviews/{id}/warn",
            "staff/reviews/{id}/warn",
            "staff/stops/{id}/keep",
            "staff/stops/{id}/lift",
        ]
    );
}

#[laravel::test(app = create)]
async fn no_script_runs_on_the_staff_pages(app: Application) -> laravel::Result<()> {
    let _http = honest();
    const SCRIPT: &str = "<script>alert(1)</script><img src=x onerror=alert(1)>\"'>";
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.post("/account/details/name", &[("name", SCRIPT)]).await;
    let id = id_of(ANN.email).await;
    db::table("identities")
        .update(values! { email: "\"><script>alert(2)</script>@example.com" })
        .await?;
    let mut cy = staff(&app, CY).await;
    cy.post(&format!("/staff/people/{id}/block"), &[("reason", SCRIPT)])
        .await;
    let mut ann = Browser::new(&app);
    ann.go("google", "sign-in", ANN)
        .await
        .assert_redirect_to("/account/blocked");
    ann.appeal(&format!("{SCRIPT}\nThe second line\u{202e}")).await;
    let pages = [
        cy.get(&format!("/staff/people/{id}")).await,
        cy.get("/staff").await,
        ann.get("/account/blocked").await,
    ];
    for page in &pages {
        page.assert_ok();
        let html = page.text();
        let has_menu = usize::from(html.contains("<nav class=\"side\""));
        assert_eq!(html.matches("<script").count(), 1 + has_menu, "{html}");
        assert!(!html.contains("<img") && !html.contains('\u{202e}'), "{html}");
        let policy = page.header("content-security-policy").unwrap();
        assert!(policy.starts_with("default-src 'self';"), "{policy}");
    }
    assert!(pages[0].text().contains("&lt;script&gt;"));
    assert!(pages[0].text().contains("The second line"));
    let id_of_the_block = app::bans::of(id).await?.unwrap().id;
    cy.post(&format!("/staff/blocks/{id_of_the_block}/lift"), &[("reason", SCRIPT)])
        .await;
    let html = ann.get("/account").await.text();
    assert_eq!(html.matches("<script").count(), 2, "{html}");
    Ok(())
}

#[laravel::test(app = create)]
async fn who_was_staff_is_forgotten_after_a_year(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    for someone in [CY, DI] {
        appoint(&app, someone).await;
    }
    let id = id_of(CY.email).await;
    app.command(&format!("staff:remove {id} --by Test"))
        .await
        .assert_successful();
    app.travel((365 * 24 * 3600 - 1).seconds());
    app.tick("staff:clean-up").await?;
    assert_eq!(count("staff").await, 2);
    app.travel(1.seconds());
    app.tick("staff:clean-up").await?;
    // The one who is still staff stays.
    assert_eq!(count("staff").await, 1);
    assert_eq!(members::list().await?[0].person_id, id_of(DI.email).await);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_account_of_staff_is_never_empty(app: Application) -> laravel::Result<()> {
    let _http = honest();
    appoint(&app, CY).await;
    let id = id_of(CY.email).await;
    db::table("passkeys").delete().await?;
    assert!(!people::is_empty(id).await?);
    app.command(&format!("staff:remove {id} --by Test"))
        .await
        .assert_successful();
    assert!(people::is_empty(id).await?);
    Ok(())
}
