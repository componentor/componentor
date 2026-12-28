//! What a site tells componentor.com once a day, and when it tells nothing (record 0008, Decision 17).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::contact::{self, Office, Report, VERSION, Web};
use async_trait::async_trait;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_migrations::Release;
use laravel::db::{self, col, values};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

use super::backup::{Site, is_another_database, tar};
use super::support::*;

const PAGE: &str = "/dashboard/settings/version";
const SETUP: &str = "/dashboard/setup/site";
const ON: [(&str, &str); 1] = [("contact", "on")];

/// Somebody who counts, and remembers what they heard.
#[derive(Default)]
struct Counter {
    heard: Mutex<Vec<Report>>,
    newest: Option<&'static str>,
}

impl Counter {
    const fn with(newest: &'static str) -> Self {
        Self {
            heard: Mutex::new(Vec::new()),
            newest: Some(newest),
        }
    }

    fn numbers(&self) -> Vec<String> {
        let heard = self.heard.lock().unwrap();
        heard.iter().map(|report| report.number.clone()).collect()
    }
}

#[async_trait]
impl Office for Counter {
    async fn call(&self, report: &Report) -> Option<Release> {
        self.heard.lock().unwrap().push(report.clone());
        self.newest.map(|newest| newest.parse().unwrap())
    }
}

async fn set_up<'a>(app: &'a Application, more: &[(&str, &str)]) -> Browser<'a> {
    let mut ann = Browser::new(app).await;
    ann.open_setup().await;
    let form = [&site(ANN)[..], more].concat();
    ann.make_passkey("/dashboard/setup/passkey", SETUP, &form)
        .await
        .assert_redirect_to("/dashboard/profile/codes");
    ann
}

async fn is_on() -> bool {
    contact::state().await.unwrap().allowed
}

#[laravel::test]
async fn nothing_is_sent_before_someone_has_set_up_the_site_and_seen_the_choice(app: Application) {
    let counter = Counter::default();
    app.travel(3.days());
    contact::call(&counter).await.unwrap();
    assert_eq!(count("contact").await, 0);

    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    let page = ann.get(SETUP).await;
    page.assert_see("Share basic usage data")
        .assert_see("https://componentor.com/guide/install#what-your-site-tells-us");
    let html = page.text();
    let switch = html.split("name=\"contact\"").nth(1).unwrap();
    assert!(switch.split('>').next().unwrap().ends_with(" checked"));
    // Someone who turned it off and got something else wrong doesn't find it on again.
    let wrong = ann.post(SETUP, &[("title", ""), ("name", "Ann")]).await.text();
    let switch = wrong.split("name=\"contact\"").nth(1).unwrap();
    assert!(!switch.split('>').next().unwrap().contains("checked"));
    contact::call(&counter).await.unwrap();
    assert!(counter.numbers().is_empty());

    set_up(&app, &ON).await;
    assert!(is_on().await);
    app.travel(1.hour());
    contact::call(&counter).await.unwrap();
    assert_eq!(counter.numbers().len(), 1);
}

#[laravel::test]
async fn whoever_turns_it_off_during_setup_is_never_counted(app: Application) {
    set_up(&app, &[]).await;
    let counter = Counter::default();
    app.travel(3.days());
    contact::call(&counter).await.unwrap();
    assert!(!is_on().await);
    assert!(counter.numbers().is_empty());
    assert_eq!(
        contact::state().await.unwrap().number,
        None,
        "not even a number is made"
    );
}

#[tokio::test]
async fn setting_up_with_a_command_says_so_and_can_leave_it_off() {
    if is_another_database() {
        return;
    }
    for (more, is_on) in [("", true), (" --no-contact", false)] {
        let site = Site::new();
        site.run("migrate").await.assert_successful();
        let done = site
            .run(&format!("setup --title Shop --name Ann --email ann@example.com{more}"))
            .await;
        done.assert_successful();
        let said = done.error_output();
        assert_eq!(said.contains("It shares basic usage data"), is_on, "{said}");
        let app = site.start();
        assert_eq!(app.scope(async || self::is_on().await).await, is_on);
    }
}

#[tokio::test]
async fn the_server_can_turn_it_off_for_good() {
    if is_another_database() {
        return;
    }
    let site = Site::new().with("COMPONENTOR_CONTACT", "off");
    site.run("migrate").await.assert_successful();
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.open_setup().await;
    ann.get(SETUP).await.assert_dont_see("name=\"contact\"");
    // Whoever sends it anyway hasn't been asked.
    let mut ann = set_up(&app, &ON).await;
    assert!(!app.scope(async || is_on().await).await);
    ann.get(PAGE)
        .await
        .assert_see("turned off for the whole server")
        .assert_dont_see("name=\"contact\"");
}

#[laravel::test]
async fn an_administrator_can_change_it_and_nobody_else(app: Application) {
    let mut ann = set_up(&app, &ON).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get(PAGE).await.assert_status(403);
    bo.post(PAGE, &[]).await.assert_status(403);
    Browser::new(&app)
        .await
        .post(PAGE, &[])
        .await
        .assert_redirect_to("/dashboard/sign-in");
    assert!(is_on().await);

    let page = ann.get(PAGE).await;
    page.assert_see(VERSION).assert_dont_see("This is all that’s shared");
    let counter = Counter::default();
    app.travel(1.hour());
    contact::call(&counter).await.unwrap();
    let number = counter.numbers().remove(0);
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see("This is all that’s shared")
        .assert_see(&number);

    ann.post(PAGE, &[]).await.assert_redirect_to(PAGE);
    ann.post(PAGE, &[]).await.assert_redirect_to(PAGE);
    assert!(!is_on().await);
    app.travel(3.days());
    contact::call(&counter).await.unwrap();
    assert_eq!(counter.numbers().len(), 1);

    // Off and on again is still the same site.
    ann.sign_in().await;
    ann.post(PAGE, &ON).await.assert_redirect_to(PAGE);
    app.travel(1.hour());
    contact::call(&counter).await.unwrap();
    assert_eq!(counter.numbers(), [number.clone(), number]);
    // Once each, however often it was sent.
    assert_eq!((logged("contact_off").await, logged("contact_on").await), (1, 1));
    ann.sign_in().await;
    ann.get("/dashboard/log")
        .await
        .assert_see("Stopped the site from being counted by componentor.com");
}

#[laravel::test]
async fn it_calls_once_a_day_at_its_own_time(app: Application) {
    app.freeze_second();
    set_up(&app, &ON).await;
    let counter = Counter::default();
    let call = async || contact::call(&counter).await.unwrap();
    app.travel(1.hour());
    for _ in 0..5 {
        call().await;
    }
    assert_eq!(counter.numbers().len(), 1);
    let next = async || {
        let at: Option<laravel::time::Timestamp> = db::table("contact").value("next_at").await.unwrap();
        at.unwrap()
    };
    let first = next().await;
    app.travel(22.hours());
    call().await;
    assert_eq!(counter.numbers().len(), 1);
    app.travel(2.hours());
    call().await;
    assert_eq!(counter.numbers().len(), 2);
    // A computer that was off for ten days calls once, and then at the same time of day as before.
    app.travel(240.hours());
    call().await;
    call().await;
    assert_eq!(counter.numbers().len(), 3);
    assert_eq!((next().await.as_second() - first.as_second()) % 86_400, 0);

    let heard = counter.heard.lock().unwrap().clone();
    for report in &heard {
        assert_eq!(report.version, VERSION);
        assert_eq!(report.number, heard[0].number);
        assert_eq!(report.number.len(), 32);
        assert!(report.number.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn of_several_copies_of_the_server_one_calls() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let counter = Counter::default();
        one.scope(async || contact::choose_first(true).await).await.unwrap();
        for round in 1..=10 {
            let due = laravel::time::Timestamp::from_second(1_000_000_000).unwrap();
            one.scope(async || db::table("contact").update(values! { next_at: due }).await)
                .await
                .unwrap();
            let call = async |app: &Application| app.scope(async || contact::call(&counter).await).await;
            let (first, second) = tokio::join!(call(one), call(two));
            first.unwrap();
            second.unwrap();
            assert_eq!(counter.numbers().len(), round);
        }
        let numbers = counter.numbers();
        assert!(numbers.iter().all(|number| *number == numbers[0]));
    })
    .await
    .unwrap();
}

/// Even when all else says yes: this program was built to work on Componentor.
#[laravel::test]
async fn a_program_for_developers_never_calls(app: Application) {
    let counter = Arc::new(Counter::default());
    app.swap_as::<dyn Office>(counter.clone());
    set_up(&app, &ON).await;
    app.travel(3.days());
    contact::call_if_due(app.resolve::<dyn Office>().await).await.unwrap();
    assert!(counter.numbers().is_empty());
}

#[laravel::test]
async fn only_administrators_hear_of_a_newer_version(app: Application) {
    let mut ann = set_up(&app, &ON).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    app.travel(1.hour());
    ann.sign_in().await;
    bo.sign_in().await;
    contact::call(&Counter::with(VERSION)).await.unwrap();
    for page in ["/dashboard", PAGE] {
        ann.get(page).await.assert_ok().assert_dont_see(" is out");
    }
    app.travel(24.hours());
    contact::call(&Counter::with("90.1.2")).await.unwrap();
    ann.sign_in().await;
    bo.sign_in().await;
    for page in ["/dashboard", PAGE] {
        ann.get(page).await.assert_see("Componentor 90.1.2 is out");
    }
    bo.get("/dashboard").await.assert_ok().assert_dont_see("90.1.2");

    // The row could have been written by anybody who got into the database.
    for wrong in ["<b>9</b>", "99", "99.0.0-<script>"] {
        db::table("contact").update(values! { newest: wrong }).await.unwrap();
        ann.get("/dashboard").await.assert_ok().assert_dont_see(" is out");
    }
    // Nothing is heard any more, so an old answer isn't shown for years.
    db::table("contact").update(values! { newest: "90.1.2" }).await.unwrap();
    ann.post(PAGE, &[]).await;
    ann.get("/dashboard").await.assert_ok().assert_dont_see(" is out");
}

/// Somebody who turns it off while the call is on its way.
struct MeanwhileOff;

#[async_trait]
impl Office for MeanwhileOff {
    async fn call(&self, _report: &Report) -> Option<Release> {
        let row = db::table("contact").filter(col("allowed").eq(true));
        row.update(values! { allowed: false }).await.unwrap();
        "90.1.2".parse().ok()
    }
}

#[laravel::test]
async fn an_answer_that_comes_after_it_was_turned_off_is_left_out(app: Application) {
    set_up(&app, &ON).await;
    app.travel(1.hour());
    contact::call(&MeanwhileOff).await.unwrap();
    let newest: Option<String> = db::table("contact").value("newest").await.unwrap();
    assert_eq!(newest, None);
}

/// The number belongs to the place, so that nothing is counted twice, and no two sites as one.
#[tokio::test]
async fn a_restored_site_is_counted_as_the_place_it_is_in() {
    if is_another_database() {
        return;
    }
    let state = async |site: &Site| site.start().scope(async || contact::state().await).await.unwrap();
    let choose = async |site: &Site, allowed: bool, number: Option<&str>| {
        let row = async || {
            db::table("contact")
                .update(values! { allowed: allowed, number: number, newest: "90.1.2" })
                .await
        };
        site.start().scope(row).await.unwrap();
        site.closed().await;
    };
    let one = Site::filled().await;
    let folder = tempfile::tempdir().unwrap();
    let to = tar(&folder);
    choose(&one, true, Some("a")).await;
    one.run(&format!("backup {}", to.display())).await.assert_successful();
    let restore = format!("restore {} --force", to.display());

    // In the same place, whatever it was in the backup.
    for (allowed, number) in [(true, Some("a")), (true, Some("b")), (false, Some("a")), (false, None)] {
        choose(&one, allowed, number).await;
        one.run(&restore).await.assert_successful();
        let after = state(&one).await;
        assert_eq!((after.allowed, after.number.as_deref()), (allowed, number));
        one.closed().await;
    }
    // Nobody there was ever asked, or nobody can know what they said. The yes in the backup is somebody else's.
    let old = Site::filled().await;
    let ask_nobody = async || db::table("contact").delete().await;
    old.start().scope(ask_nobody).await.unwrap();
    old.closed().await;
    old.run(&restore).await.assert_successful();
    let after = state(&old).await;
    assert_eq!((after.allowed, after.number), (false, None));
    old.closed().await;
    std::fs::write(old.database(), "ruined").unwrap();
    old.run(&restore).await.assert_successful();
    let after = state(&old).await;
    assert_eq!((after.allowed, after.number), (false, None));
    old.closed().await;
    // Where there was nothing: as chosen, with a number of its own once it calls.
    let two = Site::new();
    two.run(&restore).await.assert_successful();
    let after = state(&two).await;
    assert_eq!((after.allowed, after.number), (true, None));
    let app = two.start();
    let counter = Counter::default();
    app.scope(async || {
        contact::call(&counter).await.unwrap();
        assert!(counter.numbers().is_empty(), "not at once");
        let newest: Option<String> = db::table("contact").value("newest").await.unwrap();
        assert_eq!(newest, None);
        app.travel(1.hour());
        contact::call(&counter).await.unwrap();
        assert_ne!(counter.numbers(), ["a"]);
        assert_eq!(counter.numbers().len(), 1);
    })
    .await;
}

/// A server that gives one answer to whoever comes, and what it was asked.
async fn answering(answer: &'static str) -> (Web, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web = Web::at(
        format!("http://{}/installations", listener.local_addr().unwrap()),
        Duration::from_secs(60),
    );
    let asked = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut asked = Vec::new();
        while !asked.ends_with(b"}") {
            let read = stream.read_buf(&mut asked).await.unwrap();
            assert!(read > 0, "{}", String::from_utf8_lossy(&asked));
        }
        // It may stop listening before the end.
        let _ = stream.write_all(answer.as_bytes()).await;
        let _ = stream.shutdown().await;
        String::from_utf8(asked).unwrap()
    });
    (web, asked)
}

fn report() -> Report {
    Report {
        number: "0123456789abcdef0123456789abcdef".into(),
        version: "0.1.0".into(),
    }
}

#[laravel::test]
async fn exactly_two_values_leave_the_server(_app: Application) {
    let (web, asked) = answering("HTTP/1.1 200 OK\r\ncontent-length: 18\r\n\r\n{\"newest\":\"1.2.3\"}").await;
    let newest = web.call(&report()).await;
    assert_eq!(newest.map(|newest| newest.to_string()).as_deref(), Some("1.2.3"));
    let asked = asked.await.unwrap();
    let (head, body) = asked.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        body,
        r#"{"number":"0123456789abcdef0123456789abcdef","version":"0.1.0"}"#
    );
    let mut head = head.lines();
    assert_eq!(head.next(), Some("POST /installations HTTP/1.1"));
    let mut headers: Vec<_> = head
        .map(|line| line.split_once(": ").unwrap())
        .map(|(name, value)| (name.to_ascii_lowercase(), value))
        .filter(|(name, _)| name != "host" && name != "content-length")
        .collect();
    headers.sort();
    let expected = [
        ("accept", "application/json"),
        ("content-type", "application/json"),
        ("user-agent", "Componentor"),
    ];
    assert_eq!(headers, expected.map(|(name, value)| (name.to_owned(), value)));
}

#[laravel::test]
async fn a_strange_answer_is_no_answer(_app: Application) {
    const LONG: &str = concat!(
        "HTTP/1.1 200 OK\r\n\r\n{\"newest\":\"1.2.3\"}",
        "                                                                                                    ",
        "                                                                                                    ",
    );
    for answer in [
        "HTTP/1.1 404 Not Found\r\ncontent-length: 18\r\n\r\n{\"newest\":\"1.2.3\"}",
        "HTTP/1.1 204 No Content\r\n\r\n",
        "HTTP/1.1 302 Found\r\nlocation: https://componentor.com/\r\ncontent-length: 18\r\n\r\n{\"newest\":\"1.2.3\"}",
        "HTTP/1.1 200 OK\r\ncontent-length: 20\r\n\r\n<h1>Good morning</h1>",
        "HTTP/1.1 200 OK\r\ncontent-length: 900\r\n\r\n{\"newest\":\"1.2.3\"}",
        "nonsense",
        "",
        LONG,
    ] {
        let (web, asked) = answering(answer).await;
        assert_eq!(web.call(&report()).await, None, "{answer}");
        asked.await.unwrap();
    }
}

#[laravel::test]
async fn nobody_waits_for_a_server_that_never_answers(_app: Application) {
    // It takes the connection, and that's all.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let web = Web::at(address.clone(), Duration::from_millis(50));
    assert_eq!(web.call(&report()).await, None);
    drop(listener);
    assert_eq!(Web::at(address, Duration::from_secs(60)).call(&report()).await, None);
}
