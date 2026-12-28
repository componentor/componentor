//! Getting around a block, and the rules in record 0003, Decisions 29, 30, 32 and 52.

use std::collections::BTreeMap;

use crate::support::authenticator::{Device, RECOVERY, code};
use crate::support::every_path;
use crate::support::providers::{ANN, BO, Browser, Someone, honest};
use crate::support::staff::{CY, DI, REASON, id_of, protected_long_ago, staff};
use crate::support::stand_in::SETTINGS;
use app::bans;
use app::people;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::Value;

const PAGE: &str = "/account/blocked";
const DELETE: &str = "/account/delete";
const NEW_LOGIN: &str = "/sign-in/new-login";

/// What the page sends when it says that the account is deleted at once.
const AT_ONCE: &[(&str, &str)] = &[("at_once", "true")];

/// Ann's login at GitHub.
const WORK: Someone = Someone {
    id: 5,
    email: "work@example.com",
    ..ANN
};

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

async fn block_of(someone: Someone) -> Uuid {
    bans::of(id_of(someone.email).await).await.unwrap().unwrap().id
}

async fn everything() -> BTreeMap<String, Vec<Vec<Option<String>>>> {
    let mut rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    rows.remove("sessions");
    rows.remove("rate_limits");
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

/// Ann signed up and Cy blocked her. Ann has just signed in again.
async fn blocked(app: &Application) -> (Browser<'_>, Browser<'_>) {
    let mut ann = Browser::new(app);
    ann.sign_up("google", ANN).await;
    let mut cy = staff(app, CY).await;
    cy.block(id_of(ANN.email).await).await.assert_status(303);
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    (ann, cy)
}

// Getting around it.

#[laravel::test(app = create)]
async fn a_block_ends_every_session_and_every_sign_in_under_way(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK).await;
    let mut key = Device::new();
    ann.add_passkey(&mut key, "Key").await;
    ann.save_codes(RECOVERY).await;
    let (secret, codes) = ann.turn_on().await;
    app.travel(1.minutes());
    let mut other = Browser::new(&app);
    other.use_passkey(&key, "sign-in").await.assert_redirect_to("/account");
    // Halfway in, twice: the login is done, and the second step isn't.
    let mut halves = [Browser::new(&app), Browser::new(&app), Browser::new(&app)];
    for half in &mut halves {
        half.go("google", "sign-in", ANN)
            .await
            .assert_redirect_to("/sign-in/second-step");
    }
    let asked = halves[2].ask("second-step").await;
    // At the provider, for a login to connect.
    let trip = other.leave("github", "connect").await;

    let id = id_of(ANN.email).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id).await.assert_redirect_to(format!("/staff/people/{id}"));
    assert_eq!(logged("person_blocked").await, 1);
    let sessions = db::table("sessions").filter(col("person_id").eq(id)).count().await?;
    assert_eq!(sessions, 0);

    for browser in [&mut ann, &mut other] {
        browser.clone().get(PAGE).await.assert_redirect_to("/sign-in");
        assert_eq!(browser.who().await, None);
    }
    let answer = trip.answer(Someone { id: 6, ..ANN });
    other.arrive("github", &answer).await;
    let [app_code, recovery_code, passkey] = &mut halves;
    app_code.second_step(&code(&secret, 0)).await;
    recovery_code.second_step(&codes[0]).await;
    passkey.reply(&key.answer(&asked)).await;
    for half in &mut halves {
        half.get(PAGE).await.assert_redirect_to("/sign-in");
    }
    assert_eq!(count("identities").await, 3);

    // Each way in leads to the same page.
    for provider in ["google", "github"] {
        let mut again = Browser::new(&app);
        let as_her = if provider == "google" { ANN } else { WORK };
        again
            .go(provider, "sign-in", as_her)
            .await
            .assert_redirect_to("/sign-in/second-step");
        app.travel(1.minutes());
        again.second_step(&code(&secret, 0)).await.assert_redirect_to(PAGE);
        assert_says(&again.get(PAGE).await, REASON);
    }
    let mut again = Browser::new(&app);
    again.use_passkey(&key, "sign-in").await.assert_redirect_to(PAGE);
    // A page she wanted to go to doesn't open instead.
    let mut again = Browser::new(&app);
    let trip = again
        .leave_for("google", &[("for", "sign-in"), ("next", "/account/details")])
        .await;
    again.arrive("google", &trip.answer(ANN)).await;
    app.travel(1.minutes());
    again.second_step(&code(&secret, 0)).await.assert_redirect_to(PAGE);
    Ok(())
}

const CASE: &str = "/account/cases/01970000-0000-7000-8000-000000000001";

/// What a blocked person may do, and nothing else. A new route is refused without anyone thinking of it. Whoever
/// adds one here decides that a blocked person needs it.
const ALLOWED: [(&str, &str); 24] = [
    ("GET", PAGE),
    ("POST", "/account/blocked/appeal"),
    // The one in `every_path`, which isn't there. `fair_names.rs` has one that is.
    ("GET", CASE),
    ("POST", "/account/cases/01970000-0000-7000-8000-000000000001/answer"),
    ("POST", "/account/cases/01970000-0000-7000-8000-000000000001/appeal"),
    ("GET", "/account/notices"),
    ("POST", "/account/notices/01970000-0000-7000-8000-000000000001/close"),
    ("GET", "/account/data"),
    ("POST", "/account/data"),
    ("GET", DELETE),
    ("POST", DELETE),
    ("POST", "/account/keep"),
    ("GET", "/account/confirm"),
    ("POST", "/account/confirm"),
    ("GET", "/sign-in/undo"),
    ("POST", "/sign-in/undo"),
    ("POST", "/sign-in/passkey"),
    ("POST", "/sign-in/passkey/answer"),
    ("POST", "/sign-out"),
    ("POST", "/sign-out-everywhere"),
    // Without a purpose they do nothing. `a_blocked_person_goes_to_a_provider_only_for_a_fresh_check` has the rest.
    ("POST", "/auth/google"),
    ("GET", "/auth/google/callback"),
    ("POST", "/auth/github"),
    ("GET", "/auth/github/callback"),
];

/// Send every request there is as someone who is blocked. Each is refused, or gives what a stranger gets too.
async fn assert_everything_else_is_refused(app: &Application, blocked: &mut Browser<'_>) -> usize {
    let terms = app::legal::Edition::now(app.config()).version();
    let form = [
        ("for", "sign-in"),
        ("name", "New name"),
        ("email", "work@example.com"),
        ("terms", &terms),
        ("code", "123456"),
        ("reason", "x"),
        ("text", "x"),
        ("who", "x"),
        ("reply", "{}"),
        ("delete_empty", "true"),
        ("at_once", "true"),
    ];
    let before = everything().await;
    let mut refused = 0;
    let mut tried = 0_u32;
    for path in every_path(app) {
        for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
            for path in [path.clone(), format!("{path}/")] {
                let same = path.trim_end_matches('/');
                let as_get = if method == "HEAD" { "GET" } else { method };
                if ALLOWED.contains(&(as_get, same)) {
                    continue;
                }
                let answer = blocked.with(method, &path, &form).await;
                if answer.header("location") == Some(PAGE) {
                    answer.assert_status(303);
                    refused += 1;
                } else {
                    let mut stranger = Browser::new(app);
                    tried += 1;
                    stranger.ip = std::net::Ipv4Addr::from(0x0A00_0000 + tried).into();
                    let same_for_all = stranger.with(method, &path, &form).await;
                    assert_eq!(
                        (answer.status(), answer.text()),
                        (same_for_all.status(), same_for_all.text()),
                        "{method} {path}"
                    );
                    assert_eq!(answer.header("location"), None, "{method} {path}");
                    assert_eq!(answer.header("set-cookie"), None, "{method} {path} has a session");
                }
            }
        }
        assert_eq!(everything().await, before, "{path}");
    }
    refused
}

#[laravel::test(app = create)]
async fn a_blocked_person_gets_nothing_else_from_any_route(app: Application) {
    let _http = honest();
    let (mut ann, mut cy) = blocked(&app).await;
    let refused = assert_everything_else_is_refused(&app, &mut ann).await;
    assert!(refused > 80, "only {refused} were refused, so the test proves little");
    // Her session was there all the time.
    assert_says(&ann.get(PAGE).await, REASON);

    // And the list above isn't longer than what is really let through.
    for (method, path) in ALLOWED {
        if path.starts_with("/sign-out") || path == DELETE && method == "POST" {
            continue;
        }
        let answer = ann.with(method, path, &[]).await;
        let to = answer.header("location").unwrap_or_default();
        if path.starts_with(CASE) || path.starts_with("/account/notices/") {
            answer.assert_status(404);
            continue;
        }
        assert!(answer.status() != 404 && answer.status() != 405, "{method} {path}");
        assert!(path.starts_with(PAGE) || to != PAGE, "{method} {path}: {to}");
    }
    cy.lift(block_of(ANN).await).await;
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
}

/// Someone who was blocked as staff doesn't get the staff pages either.
#[laravel::test(app = create)]
async fn nobody_is_blocked_and_staff(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    let id = id_of(CY.email).await;
    // The commands and pages never let this happen, so it's written here.
    db::table("bans")
        .insert(values! {
            id: laravel::str::uuid7(), person_id: id, reason: REASON, banned_by: id, banned_at: laravel::now().timestamp(),
        })
        .await?;
    cy.get("/staff").await.assert_status(404);
    cy.get("/account").await.assert_redirect_to(PAGE);
    Ok(())
}

fn with_a_new_route() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.middleware(app::http::middleware::with_session()).group(|route| {
                    route.get("/new", || async { "secret" });
                    route.post("/account/blocked/new", || async { "secret" });
                    route.get("/account/data/{id}", || async { "secret" });
                });
            });
        })
        .create()
}

#[laravel::test(app = with_a_new_route)]
async fn a_new_route_is_refused_too(app: Application) {
    let _http = honest();
    let (mut ann, mut cy) = blocked(&app).await;
    let new = [
        ("GET", "/new"),
        ("POST", "/account/blocked/new"),
        ("GET", "/account/data/1"),
    ];
    for (method, path) in new {
        ann.with(method, path, &[]).await.assert_redirect_to(PAGE);
    }
    cy.lift(block_of(ANN).await).await;
    for (method, path) in new {
        assert_eq!(ann.with(method, path, &[]).await.text(), "secret");
    }
}

#[laravel::test(app = create)]
async fn a_blocked_person_goes_to_a_provider_only_for_a_fresh_check(app: Application) {
    let _http = honest();
    let (mut ann, _) = blocked(&app).await;
    let before = everything().await;
    for provider in ["google", "github"] {
        for purpose in ["sign-in", "join", "connect"] {
            ann.post(&format!("/auth/{provider}"), &[("for", purpose)])
                .await
                .assert_redirect_to(PAGE);
        }
    }
    for purpose in ["sign-in", "join", "second-step", "add"] {
        assert_eq!(ann.ask(purpose).await["go"], PAGE, "{purpose}");
    }
    assert_eq!(everything().await, before);
    // Someone else's login confirms nothing, and doesn't change who she is.
    ann.go("google", "confirm", BO).await;
    assert_says(&ann.get(PAGE).await, "nothing was confirmed");
    ann.go("google", "confirm", ANN).await.assert_status(303);
    assert_says(&ann.get(PAGE).await, "We won’t ask again for the next 10 minutes");
}

// What stays possible.

#[laravel::test(app = create)]
async fn a_blocked_person_reads_why_and_gets_their_data(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, mut cy) = blocked(&app).await;
    let page = ann.get(PAGE).await;
    page.assert_ok().assert_header("cache-control", "no-store");
    for says in [
        REASON,
        "href=\"/account/data\"",
        "href=\"/account/delete\"",
        "Send the appeal",
    ] {
        assert_says(&page, says);
    }
    page.assert_dont_see(CY.name).assert_dont_see(CY.email);
    ann.appeal("It wasn’t me.\r\n\r\n\r\nIt was my cat.")
        .await
        .assert_redirect_to(PAGE);

    // Her fresh check runs out, and she can do a new one.
    app.travel(10.minutes());
    ann.get("/account/data")
        .await
        .assert_redirect_to("/account/confirm?next=/account/data");
    let trip = ann
        .leave_for("google", &[("for", "confirm"), ("next", "/account/data")])
        .await;
    ann.arrive("google", &trip.answer(ANN))
        .await
        .assert_redirect_to("/account/data");
    ann.get("/account/data").await.assert_ok();
    let file = ann.post("/account/data", &[]).await;
    file.assert_ok();
    let file: Value = serde_json::from_str(&file.text()).unwrap();
    let block = &file["blocks"][0];
    assert_eq!(block["reason"], REASON);
    assert_eq!(block["your_appeal"], "It wasn’t me.\n\nIt was my cat.");
    assert!(block["blocked_at"].is_string() && block["appealed_at"].is_string());
    let did: Vec<_> = file["what_our_staff_did"].as_array().unwrap().iter().collect();
    assert_eq!(did.len(), 1);
    assert_eq!(did[0]["what_happened"], "person_blocked");
    // Which of us it was isn't hers to know.
    let who = id_of(CY.email).await.to_string();
    assert!(!file.to_string().contains(&who));
    cy.get("/staff").await.assert_ok();
}

/// The browser in the safety period: a thief adds a passkey, does harm and gets the account blocked. The owner must
/// still get at the data.
#[laravel::test(app = create)]
async fn the_owner_can_undo_what_a_thief_set_up_during_a_block(app: Application) {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    app.travel(1.minutes());
    let mut thief = Browser::new(&app);
    thief.sign_in("google", ANN).await;
    thief.add_passkey(&mut Device::new(), "Mine").await;
    let mut cy = staff(&app, CY).await;
    cy.block(id_of(ANN.email).await).await.assert_status(303);
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    ann.get(DELETE)
        .await
        .assert_redirect_to("/account/confirm?next=/account/delete");
    ann.get("/sign-in/undo").await.assert_ok();
    ann.post("/sign-in/undo", &[]).await.assert_status(303);
    assert_eq!(count("passkeys").await, 1, "only Cy’s");
    assert_says(&ann.get(PAGE).await, "It’s undone");
    ann.get(DELETE).await.assert_ok();
    // The block is still there.
    ann.get("/account").await.assert_redirect_to(PAGE);
}

// Lifting it.

#[laravel::test(app = create)]
async fn lifting_a_block_opens_the_account_at_once(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (mut ann, mut cy) = blocked(&app).await;
    let (id, block) = (id_of(ANN.email).await, block_of(ANN).await);
    ann.appeal("It wasn’t me.").await;
    cy.lift(block).await.assert_redirect_to(format!("/staff/people/{id}"));
    assert_eq!((logged("block_lifted").await, logged("appeal_granted").await), (1, 1));
    assert_eq!(ann.who().await.as_deref(), Some(ANN.email));
    ann.get(PAGE).await.assert_redirect_to("/account");
    ann.appeal("Again.").await.assert_redirect_to("/account");
    assert_says(&ann.get("/account").await, "It was a mistake.");
    assert!(bans::waiting().await?.is_empty());
    let before = everything().await;
    // It's over, whatever an old page says.
    for answer in [cy.lift(block).await, cy.keep_blocked(block).await] {
        answer.assert_redirect_to("/staff");
    }
    assert_eq!(everything().await, before);

    app.travel((30 * 24).hours());
    let mut ann = Browser::new(&app);
    ann.sign_in("google", ANN).await;
    ann.get("/account").await.assert_dont_see("It was a mistake.");

    // Blocked again, with a new reason and a new appeal.
    let mut cy = Browser::new(&app);
    cy.go("google", "sign-in", CY).await;
    let staff = app::people::Asker {
        by: app::audit::By {
            person: id_of(CY.email).await,
            ip: [127, 0, 0, 1].into(),
        },
        round: people::find(id_of(CY.email).await).await?.unwrap().session_round,
    };
    assert_eq!(
        bans::block(staff, id, "Another reason.", false).await?,
        bans::Blocked::Done
    );
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    let page = ann.get(PAGE).await;
    assert_says(&page, "Another reason.");
    page.assert_dont_see(REASON);
    ann.appeal("Not this time.").await.assert_redirect_to(PAGE);
    assert_eq!((bans::all_of(id).await?.len(), bans::waiting().await?.len()), (2, 1));
    Ok(())
}

// Appeals.

#[laravel::test(app = create)]
async fn another_member_of_staff_answers_an_appeal_if_there_is_one(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (mut ann, mut cy) = blocked(&app).await;
    let (id, block) = (id_of(ANN.email).await, block_of(ANN).await);
    assert_says(
        &ann.get(PAGE).await,
        "the person who blocked your account looks at it again",
    );
    let mut di = staff(&app, DI).await;
    assert_says(
        &ann.get(PAGE).await,
        "Someone other than the person who blocked your account decides",
    );

    // Before there is one, there's nothing to answer.
    di.keep_blocked(block).await;
    assert_eq!(logged("appeal_rejected").await, 0);
    for nothing in ["", " \n ", "\u{200b}", &*"x".repeat(5001)] {
        ann.appeal(nothing).await.assert_redirect_to(PAGE);
        assert_eq!(logged("appeal_written").await, 0);
    }
    ann.appeal("It wasn’t me.").await.assert_redirect_to(PAGE);
    assert_eq!(logged("appeal_written").await, 1);
    ann.appeal("One more thing.").await.assert_redirect_to(PAGE);
    assert_says(&ann.get(PAGE).await, "You’ve sent an appeal already");

    // Both see the last day.
    let due = laravel::now().timestamp() + std::time::Duration::from_hours(14 * 24);
    let due = due.strftime("%B %-d, %Y at %H:%M").to_string();
    for page in [
        ann.get(PAGE).await,
        cy.get("/staff").await,
        di.get(&format!("/staff/people/{id}")).await,
    ] {
        assert_says(&page, &due);
        page.assert_dont_see("One more thing.");
    }
    di.get("/staff")
        .await
        .assert_see(&id.to_string())
        .assert_dont_see(ANN.email);

    let page = cy.get(&format!("/staff/people/{id}")).await;
    assert_says(&page, "another member of staff must answer");
    page.assert_dont_see("/keep\"");
    let before = everything().await;
    cy.keep_blocked(block)
        .await
        .assert_redirect_to(format!("/staff/people/{id}"));
    assert_eq!(everything().await, before);

    di.keep_blocked(block)
        .await
        .assert_redirect_to(format!("/staff/people/{id}"));
    assert_eq!(logged("appeal_rejected").await, 1);
    let page = ann.get(PAGE).await;
    assert_says(&page, "We looked again.");
    assert_says(&page, "Someone other than the person who blocked your account answered");
    ann.get("/account").await.assert_redirect_to(PAGE);
    // Decided once.
    di.post(&format!("/staff/blocks/{block}/keep"), &[("reason", "Something else")])
        .await;
    assert_says(&ann.get(PAGE).await, "We looked again.");
    di.get("/staff").await.assert_dont_see(&id.to_string());

    // It can still be lifted, also by the one who blocked her. The answer from before stays what it was.
    cy.lift(block).await;
    assert_eq!((logged("appeal_granted").await, logged("block_lifted").await), (0, 1));
    Ok(())
}

#[laravel::test(app = create)]
async fn the_only_member_of_staff_looks_again_and_says_so(app: Application) {
    let _http = honest();
    app.freeze_second();
    let (mut ann, mut cy) = blocked(&app).await;
    let (id, block) = (id_of(ANN.email).await, block_of(ANN).await);
    ann.appeal("It wasn’t me.").await;
    // Someone who isn't staff any more, or whose place on the list is worth nothing, doesn't count.
    staff(&app, DI).await;
    let di = id_of(DI.email).await;
    db::table("passkeys")
        .filter(col("person_id").eq(di))
        .delete()
        .await
        .unwrap();

    app.travel((14 * 24).hours());
    app.travel(1.seconds());
    let device = {
        let mut browser = Browser::new(&app);
        browser.sign_in("google", CY).await;
        let mut device = Device::new();
        db::table("passkeys")
            .filter(col("person_id").eq(id_of(CY.email).await))
            .delete()
            .await
            .unwrap();
        browser.add_passkey(&mut device, "Key").await;
        protected_long_ago(id_of(CY.email).await).await;
        device
    };
    cy.use_passkey(&device, "sign-in").await.assert_redirect_to("/account");
    assert_says(&cy.get("/staff").await, "Late: due");
    assert_says(
        &cy.get(&format!("/staff/people/{id}")).await,
        "Look at it again with fresh eyes",
    );
    cy.keep_blocked(block).await;
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    let page = ann.get(PAGE).await;
    assert_says(&page, "We looked again.");
    assert_says(&page, "The person who blocked your account also answered");
}

// Coming back.

/// Delete the account of someone who is signed in and blocked, 7 days after asking.
async fn leave(app: &Application, browser: &mut Browser<'_>) {
    browser.post(DELETE, &[]).await.assert_status(303);
    app.travel((7 * 24).hours());
    app.tick("accounts:delete-due").await.unwrap();
}

#[laravel::test(app = create)]
async fn the_logins_of_someone_blocked_open_no_new_account_for_a_year(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.connect("github", WORK)
        .await
        .assert_redirect_to("/account/security");
    let id = id_of(ANN.email).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id).await;
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    assert_says(&ann.get(DELETE).await, "your logins can’t open a new account here");
    assert_eq!(count("blocked_logins").await, 0);
    leave(&app, &mut ann).await;
    assert_eq!(count("blocked_logins").await, 2);
    // Nothing in it says whose they were.
    let kept = format!("{:?}", everything().await["blocked_logins"]);
    for never in [&id.to_string(), "google", "github", "\"1\"", "\"5\""] {
        assert!(!kept.contains(never), "{never} in {kept}");
    }

    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    let mut tried = 0;
    // From now on until a second before the year is over.
    for wait in [0, 365 * 24 * 3600 - 1] {
        app.travel(wait.seconds());
        app.tick("bans:clean-up").await?;
        for (provider, someone) in [
            ("google", ANN),
            ("github", WORK),
            // Another name and address don't help.
            (
                "google",
                Someone {
                    email: "new@example.com",
                    name: "New",
                    ..ANN
                },
            ),
        ] {
            let mut again = Browser::new(&app);
            // Each has a limit of its own, which isn't what stops them here.
            tried += 1;
            again.ip = [10, 1, 0, tried].into();
            bo.ip = again.ip;
            again
                .go(provider, "sign-in", someone)
                .await
                .assert_redirect_to(NEW_LOGIN);
            let page = again.get(NEW_LOGIN).await;
            assert_says(&page, "This login is blocked");
            page.assert_dont_see("Create an account");
            again.create().await.assert_redirect_to(NEW_LOGIN);
            assert_eq!(again.who().await, None);
            // Nor through another account.
            bo.go("google", "sign-in", BO).await.assert_redirect_to("/account");
            bo.connect(provider, someone).await.assert_redirect_to(NEW_LOGIN);
            assert_says(&bo.get(NEW_LOGIN).await, "This login is blocked");
            for form in [&[][..], &[("delete_empty", "true")]] {
                bo.post("/account/logins", form).await.assert_redirect_to(NEW_LOGIN);
            }
        }
        assert_eq!((count("people").await, count("identities").await), (2, 2));
    }
    // Other people with the same number at another provider aren't blocked.
    let mut other = Browser::new(&app);
    other
        .sign_up(
            "github",
            Someone {
                id: ANN.id,
                email: "other@example.com",
                ..BO
            },
        )
        .await;

    app.travel(1.seconds());
    let mut again = Browser::new(&app);
    again.sign_up("google", ANN).await;
    app.tick("bans:clean-up").await?;
    assert_eq!((count("blocked_logins").await, count("bans").await), (0, 0));
    Ok(())
}

// Together with deleting the account.

#[laravel::test(app = create)]
async fn a_block_while_the_account_waits_to_be_deleted(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    app.travel((3 * 24).hours());
    let id = id_of(ANN.email).await;
    let mut cy = staff(&app, CY).await;
    assert_says(&cy.get(&format!("/staff/people/{id}")).await, "Will be deleted");
    cy.block(id).await;
    // It goes on, and she can still change her mind.
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    assert_says(&ann.get(PAGE).await, "Until then you can still keep it");
    ann.clone().post("/account/keep", &[]).await.assert_status(303);
    assert_eq!(app::leaving::waits(id).await?, None);
    assert!(bans::is_blocked(id).await?);

    let mut ann = Browser::new(&app);
    ann.go("google", "sign-in", ANN).await.assert_redirect_to(PAGE);
    ann.appeal("Please look again.").await;
    ann.post(DELETE, &[]).await.assert_redirect_to("/account");
    ann.get("/account").await.assert_redirect_to(PAGE);
    app.travel((7 * 24).hours());
    app.tick("accounts:delete-due").await?;
    assert_eq!((count("people").await, count("blocked_logins").await), (1, 1));
    // The appeal has nobody left to answer to.
    assert!(bans::waiting().await?.is_empty());
    let kept = bans::all_of(id).await?;
    assert_eq!((kept.len(), kept[0].reason.as_str()), (1, REASON));
    Ok(())
}

/// Lifted before the account goes: then the logins are free.
#[laravel::test(app = create)]
async fn someone_whose_block_was_lifted_can_come_back(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, mut cy) = blocked(&app).await;
    ann.post(DELETE, &[]).await.assert_status(303);
    cy.lift(block_of(ANN).await).await;
    app.travel((7 * 24).hours());
    app.tick("accounts:delete-due").await?;
    assert_eq!((count("people").await, count("blocked_logins").await), (1, 0));
    Browser::new(&app).sign_up("google", ANN).await;
    Ok(())
}

#[laravel::test(app = create)]
async fn someone_with_a_lasting_passkey_can_leave_at_once(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    let mut key = Device::new();
    ann.add_passkey(&mut key, "Key").await;
    let id = id_of(ANN.email).await;
    protected_long_ago(id).await;
    let mut cy = staff(&app, CY).await;
    cy.block(id).await;
    let mut ann = Browser::new(&app);
    ann.use_passkey(&key, "sign-in").await.assert_redirect_to(PAGE);
    ann.get(DELETE).await.assert_ok();
    let gone = ann.post(DELETE, AT_ONCE).await;
    gone.assert_ok();
    assert_says(&gone, "For the next 12 months they can’t open a new account either");
    assert_eq!((count("people").await, count("blocked_logins").await), (1, 1));
    // The passkey went with the account.
    let mut again = Browser::new(&app);
    again.use_passkey(&key, "sign-in").await.assert_redirect_to("/sign-in");
    again.go("google", "sign-in", ANN).await.assert_redirect_to(NEW_LOGIN);
    assert_says(&again.get(NEW_LOGIN).await, "This login is blocked");
    // Staff see nothing of her any more.
    cy.get(&format!("/staff/people/{id}"))
        .await
        .assert_redirect_to("/staff");
    Ok(())
}

/// A blocked account has nothing in it but one login. Connecting that login to another account must not be a way
/// to lose the block.
#[laravel::test(app = create)]
async fn a_blocked_account_is_never_empty(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (_, mut cy) = blocked(&app).await;
    let id = id_of(ANN.email).await;
    assert!(!people::is_empty(id).await?);
    let mut bo = Browser::new(&app);
    bo.sign_up("google", BO).await;
    bo.connect("google", ANN).await.assert_redirect_to(NEW_LOGIN);
    assert_says(&bo.get(NEW_LOGIN).await, "This login belongs to another account");
    bo.post("/account/logins", &[("delete_empty", "true")])
        .await
        .assert_redirect_to(NEW_LOGIN);
    assert!(bans::is_blocked(id).await?);
    cy.lift(block_of(ANN).await).await;
    assert!(people::is_empty(id).await?);
    Ok(())
}

// How long it's kept.

#[laravel::test(app = create)]
async fn a_block_is_kept_while_it_lasts_and_a_year_after(app: Application) -> laravel::Result<()> {
    let _http = honest();
    app.freeze_second();
    let (_, mut cy) = blocked(&app).await;
    Browser::new(&app).sign_up("google", BO).await;
    cy.block(id_of(BO.email).await).await;
    cy.lift(block_of(BO).await).await;
    app.travel((365 * 24 * 3600 - 1).seconds());
    app.tick("bans:clean-up").await?;
    assert_eq!(count("bans").await, 2);
    app.travel(1.seconds());
    app.tick("bans:clean-up").await?;
    assert_eq!(count("bans").await, 1);
    // One that lasts is kept for as long as it does.
    app.travel((3 * 365 * 24).hours());
    app.tick("bans:clean-up").await?;
    assert!(bans::is_blocked(id_of(ANN.email).await).await?);
    Ok(())
}

/// Staff who were removed, or signed out, a moment before they press the button.
#[laravel::test(app = create)]
async fn a_decision_needs_someone_who_is_staff_at_that_moment(app: Application) -> laravel::Result<()> {
    let _http = honest();
    let (mut ann, _) = blocked(&app).await;
    ann.appeal("It wasn’t me.").await;
    staff(&app, DI).await;
    let (cy, ann) = (id_of(CY.email).await, id_of(ANN.email).await);
    Browser::new(&app).sign_up("google", BO).await;
    let bo = id_of(BO.email).await;
    let ban = bans::of(ann).await?.unwrap();
    let asker = |person: Uuid, round: i64| people::Asker {
        by: app::audit::By {
            person,
            ip: [127, 0, 0, 1].into(),
        },
        round,
    };
    let before = everything().await;
    let round = people::find(cy).await?.unwrap().session_round;
    let theirs = people::find(bo).await?.unwrap().session_round;
    // Signed out, not staff, and the blocked person.
    for asker in [
        asker(cy, round + 1),
        asker(cy, round - 1),
        asker(bo, theirs),
        asker(ann, 1),
    ] {
        let other = if asker.by.person == bo { cy } else { bo };
        assert_eq!(
            bans::block(asker, other, REASON, false).await?,
            bans::Blocked::NotAllowed
        );
        assert_eq!(bans::lift(asker, &ban, "x").await?, bans::Lifted::NotAllowed);
        assert_eq!(bans::reject(asker, &ban, "x").await?, bans::Rejected::NotAllowed);
    }
    // Nor anyone for their own account.
    assert_eq!(
        bans::block(asker(cy, round), cy, REASON, false).await?,
        bans::Blocked::NotAllowed
    );
    assert_eq!(everything().await, before);
    app.command(&format!("staff:remove {cy} --by Test"))
        .await
        .assert_successful();
    assert_eq!(
        bans::block(asker(cy, round), bo, REASON, false).await?,
        bans::Blocked::NotAllowed
    );
    assert_eq!(bans::lift(asker(cy, round), &ban, "x").await?, bans::Lifted::NotAllowed);
    assert!(bans::is_blocked(ann).await?);
    Ok(())
}
