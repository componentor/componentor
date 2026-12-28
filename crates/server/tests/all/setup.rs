//! A new site belongs to whoever runs the server, and to nobody who finds it first (record 0001, Decision 77).

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use app::people::links::{self, Purpose};
use componentor_accounts::testing::copies::with_two_copies;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

use crate::support::*;

const ASK: &str = "/dashboard/setup/passkey";
const SITE: &str = "/dashboard/setup/site";

#[laravel::test]
async fn setting_up_makes_a_site_with_an_administrator_who_can_sign_in(app: Application) {
    let mut ann = ann(&app).await;
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    ann.get("/dashboard").await.assert_see("The Shop");
    ann.get("/dashboard/users").await.assert_see("Administrator");
    assert_eq!(
        (count("setup").await, count("passkeys").await, count("languages").await),
        (1, 1, 1)
    );
    assert_eq!((logged("site_set_up").await, logged("signed_in").await), (1, 1));
    assert_eq!(links_left(Purpose::Setup).await, 0);

    let mut later = ann.another();
    assert_eq!(later.who().await, None);
    later.sign_in().await;
    assert_eq!(later.who().await.as_deref(), Some("Ann Berg"));
}

/// Nothing about a request makes up for the link: not where it seems to come from, and not a guess.
#[laravel::test]
async fn a_stranger_who_comes_first_gets_nowhere(app: Application) {
    app.scope(async || app::people::setup::new_link().await).await.unwrap();
    for ip in ["127.0.0.1", "::1", "203.0.113.9"] {
        for (header, value) in [
            ("host", "localhost"),
            ("x-forwarded-for", "127.0.0.1"),
            ("x-real-ip", "127.0.0.1"),
            ("forwarded", "for=127.0.0.1;host=localhost"),
        ] {
            let mut stranger = Browser::new(&app).await;
            stranger.ip = ip.parse().unwrap();
            let request = app.get("/dashboard/setup").header(header, value);
            stranger
                .send(request)
                .await
                .assert_ok()
                .assert_see("This site isn’t ready yet")
                // The drawn logo, because the site has no name yet.
                .assert_see("role=\"img\" aria-label=\"Componentor\"")
                .assert_dont_see("<b>Componentor</b>")
                .assert_dont_see("<form");
            stranger.get(SITE).await.assert_dont_see("<form");
            let request = app.post(SITE).header(header, value).form(site(ANN));
            stranger.send(request).await.assert_dont_see("<form");
            let request = app.post(ASK).header(header, value).form(site(ANN));
            let answer = stranger.send(request).await;
            assert_eq!(answer.json()["go"], "/dashboard/setup");
        }
    }
    assert_eq!(
        (count("setup").await, count("users").await, count("people").await),
        (0, 0, 0)
    );
}

#[laravel::test]
async fn codes_can_not_be_guessed_without_end(app: Application) {
    app.freeze_second();
    let mut stranger = Browser::new(&app).await;
    for number in 0..20 {
        stranger
            .open(&format!("/dashboard/link#{number:064}"))
            .await
            .assert_redirect_to("/dashboard/link?say=link-over");
    }
    stranger
        .open(&format!("/dashboard/link#{:064}", 20))
        .await
        .assert_status(429)
        .assert_header("retry-after", "3600");
}

/// Behind a proxy that isn't trusted, a stranger and the owner seem to come from one address.
#[laravel::test]
async fn wrong_codes_from_a_stranger_do_not_stop_the_right_one(app: Application) {
    app.freeze_second();
    let link = app.scope(async || app::people::setup::new_link().await).await;
    let link = link.unwrap().unwrap();
    let mut stranger = Browser::new(&app).await;
    let mut wrong = async || {
        for number in 0..30 {
            stranger.open(&format!("/dashboard/link#{number:064}")).await;
        }
        let last = stranger.open("/dashboard/link#0").await;
        last.assert_status(429);
    };
    wrong().await;
    let mut owner = Browser::new(&app).await;
    // However often it's opened: chat programs open links too.
    for _ in 0..25 {
        owner.open(&link).await.assert_redirect_to("/dashboard/setup");
    }
    owner.get(SITE).await.assert_see("<form");

    let ann = ann(&app).await;
    let link = app.scope(async || {
        let ann: laravel::str::Uuid = laravel::db::table("people").value("id").await.unwrap().unwrap();
        let about = links::About {
            person: Some(ann),
            ..Default::default()
        };
        links::make(Purpose::SignIn, about).await.unwrap().1
    });
    let link = link.await;
    wrong().await;
    let mut later = ann.another();
    let page = later.open(&link).await;
    later.follow(&page).await;
}

#[laravel::test]
async fn a_setup_link_ends_after_a_day_with_the_next_one_and_when_the_site_is_set_up(app: Application) {
    app.freeze_second();
    let link = async || app::people::setup::new_link().await.unwrap().unwrap();
    let (first, second) = (link().await, link().await);
    assert_ne!(first, second);
    // Only a hash is stored.
    let code = first.rsplit('#').next().unwrap();
    assert_eq!(code.len(), 64);
    let stored: Vec<String> = laravel::db::table("links").pluck("code_hash").await.unwrap();
    assert!(!stored.iter().any(|hash| hash == code));

    // The first one ended when the second was made, also where it was opened before that.
    assert_eq!(links_left(Purpose::Setup).await, 1);
    let mut early = Browser::new(&app).await;
    let answer = early.open(&first).await;
    early
        .follow(&answer)
        .await
        .assert_see("That link doesn’t work any more");
    let mut slow = Browser::new(&app).await;
    slow.open(&second).await.assert_redirect_to("/dashboard/setup");
    slow.get(SITE).await.assert_see("<form");
    let third = link().await;
    slow.get(SITE).await.assert_dont_see("<form");
    slow.open(&third).await.assert_redirect_to("/dashboard/setup");
    slow.get(SITE).await.assert_see("<form");
    app.travel(24.hours());
    slow.get(SITE).await.assert_dont_see("<form");

    let link = link().await;
    ann(&app).await;
    assert!(app::people::setup::new_link().await.unwrap().is_none());
    let mut late = Browser::new(&app).await;
    late.open(&link).await;
    for page in ["/dashboard/setup", SITE] {
        late.get(page).await.assert_redirect_to("/dashboard/sign-in");
    }
}

/// What a server prints without a terminal is a log, such as that of a container. Whoever reads logs gets no link, and
/// is told how someone at the server gets one.
#[tokio::test]
async fn a_server_that_nobody_looks_at_prints_no_link() {
    let folder = tempfile::tempdir().unwrap();
    let database = folder.path().join("site.sqlite");
    let program = |arguments: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_componentor-server"));
        command
            .args(arguments)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .stdin(Stdio::null())
            .envs([
                ("APP_ENV", "production"),
                ("APP_KEY", "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
                ("APP_URL", "http://localhost"),
                ("LOG_CHANNEL", "stderr"),
                ("DB_CONNECTION", "default"),
                ("SERVER_HOST", "127.0.0.1"),
                ("SERVER_PORT", "0"),
            ])
            .env("DATABASE_URL", format!("sqlite://{}?mode=rwc", database.display()));
        command
    };
    assert!(
        run_program(&mut program(&["migrate", "--force"]))
            .await
            .status
            .success()
    );

    let log = database.with_extension("log");
    let mut serve = program(&["serve"]);
    serve.stdout(Stdio::null()).stderr(std::fs::File::create(&log).unwrap());
    let mut server = start_program(&mut serve).await;
    let since = Instant::now();
    let mut said = String::new();
    while !said.contains("isn't set up yet") && since.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
        said = std::fs::read_to_string(&log).unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));
    said = std::fs::read_to_string(&log).unwrap();
    server.kill().unwrap();
    server.wait().unwrap();
    let asked = run_program(&mut program(&["setup"])).await;

    assert!(said.contains("isn't set up yet"), "{said}");
    assert!(said.contains("componentor-server setup"), "{said}");
    assert!(!said.contains("/dashboard/link"), "{said}");
    // In one place, so that nothing can show the link before the words.
    let asked = String::from_utf8(asked.stdout).unwrap();
    assert!(asked.starts_with("Open this link within 24 hours"), "{asked}");
    assert!(asked.contains("http://localhost/dashboard/link#"), "{asked}");
}

/// Both have the good link and a good passkey, on two copies of the server.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_who_finish_at_the_same_moment_one_gets_the_site() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let mut browsers = [Browser::new(one).await, Browser::new(two).await];
        let mut replies = Vec::new();
        let link = one.scope(async || app::people::setup::new_link().await).await;
        let link = link.unwrap().unwrap();
        for (browser, who) in browsers.iter_mut().zip([ANN, BO]) {
            browser.open(&link).await.assert_redirect_to("/dashboard/setup");
            let options = browser.ask(ASK, &site(who)).await;
            replies.push(browser.device.make(&options).to_string());
        }
        let [first, second] = &mut browsers;
        let forms = [
            [&site(ANN)[..], &[("reply", &replies[0])]].concat(),
            [&site(BO)[..], &[("reply", &replies[1])]].concat(),
        ];
        let (one_got, two_got) = tokio::join!(first.post(SITE, &forms[0]), second.post(SITE, &forms[1]));
        let done = [&one_got, &two_got].map(|answer| answer.header("location") == Some("/dashboard/profile/codes"));
        assert!(done[0] != done[1], "{done:?}");
        one.scope(async || {
            for table in ["setup", "users", "people", "passkeys", "user_roles", "languages"] {
                assert_eq!(count(table).await, 1, "{table}");
            }
            assert_eq!(count("roles").await, 5);
        })
        .await;
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn what_was_typed_is_kept_when_something_is_wrong(app: Application) {
    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    for (field, wrong, says) in [
        ("title", " ", "for the site"),
        ("name", "", "at most 100 letters"),
        ("email", "ann@", "That isn’t an email address."),
    ] {
        let form = site(ANN).map(|(name, value)| (name, if name == field { wrong } else { value }));
        let page = ann.post(SITE, &form).await;
        page.assert_status(422).assert_see(says);
        for (_, value) in form.iter().filter(|(name, _)| *name != field) {
            page.assert_see(&format!("value=\"{value}\""));
        }
        let answer = ann.ask(ASK, &form).await;
        assert!(answer["problem"].as_str().unwrap().contains(says), "{answer}");
    }
    // Without scripts, and with an answer that isn't one.
    ann.post(SITE, &site(ANN))
        .await
        .assert_status(422)
        .assert_see("Choose a password first.")
        .assert_see("data-way=\"password\"");
    for reply in ["x", "{}", "null"] {
        ann.ask(ASK, &site(ANN)).await;
        ann.post(SITE, &[&site(ANN)[..], &[("reply", reply)]].concat())
            .await
            .assert_status(422)
            .assert_see("couldn’t be made");
    }
    // A device that didn't check who holds it: the whole setup is undone.
    ann.device.checks_the_person = false;
    ann.make_passkey(ASK, SITE, &site(ANN)).await.assert_status(422);
    for table in ["setup", "users", "people", "roles", "languages", "options"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
    // And it can be run again.
    ann.device.checks_the_person = true;
    ann.make_passkey(ASK, SITE, &site(ANN))
        .await
        .assert_redirect_to("/dashboard/profile/codes");
}

#[laravel::test]
async fn the_language_is_suggested_chosen_and_then_kept(app: Application) {
    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    let request = app
        .get("/dashboard/setup")
        .header("accept-language", "nb-NO,nb;q=0.9,en;q=0.8");
    ann.send(request)
        .await
        .assert_see("<html lang=\"nb\"")
        .assert_see("Velkommen");
    ann.post("/dashboard/setup", &[("language", "xx")])
        .await
        .assert_redirect_to("/dashboard/setup");
    ann.post("/dashboard/setup", &[("language", "nb")])
        .await
        .assert_redirect_to(SITE);
    ann.get(SITE).await.assert_see("Navnet på nettstedet");
    ann.make_passkey(ASK, SITE, &site(ANN)).await;
    ann.get("/dashboard").await.assert_see("Oversikt");
    let tag: Option<String> = laravel::db::table("languages").value("tag").await.unwrap();
    assert_eq!(tag.as_deref(), Some("nb"));
}

fn on_plain_http() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "http://shop.example")
        .create()
}

/// Browsers refuse passkeys there. A password works, and so do links from the server.
#[laravel::test(app = on_plain_http)]
async fn where_passkeys_can_not_work_a_site_is_set_up_without_one(app: Application) {
    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    ann.get(SITE)
        .await
        .assert_see("Passkeys don’t work at this address")
        .assert_see("isn’t encrypted")
        .assert_see("Go on without a password")
        .assert_dont_see("data-passkey");
    // Nobody goes on without one by mistake.
    ann.post(SITE, &site(ANN))
        .await
        .assert_status(422)
        .assert_see("Choose a password first.");
    ann.post(SITE, &[&site(ANN)[..], &[("way", "none")]].concat())
        .await
        .assert_redirect_to("/dashboard");
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    assert_eq!((count("passkeys").await, count("passwords").await), (0, 0));
    ann.get("/dashboard")
        .await
        .assert_see("You can’t sign in by yourself yet")
        .assert_see("/dashboard/profile/password")
        .assert_dont_see("/dashboard/profile/passkeys/new");
}

#[laravel::test]
async fn a_site_can_be_set_up_without_a_browser(app: Application) {
    app.command("setup --title Shop --name Ann --email ann@")
        .await
        .assert_failed();
    app.command("setup --title Shop --name Ann --email ann@example.com --language nb")
        .await
        .assert_successful();
    assert_eq!((count("users").await, links_left(Purpose::SignIn).await), (1, 1));
    app.command("setup").await.assert_failed();
}
