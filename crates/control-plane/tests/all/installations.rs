//! Counting installations of Componentor (record 0008, Decision 17).

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::support::providers::{ANN, Browser, honest};
use crate::support::staff::{CY, staff};
use crate::support::stand_in::SETTINGS;
use app::installations::{self, CALLS, LONGEST, NEW, Numbers};
use app::rate_limits;
use componentor_accounts::testing::tries;
use laravel::db::{self, col, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const ADDRESS: &str = "/installations";

/// The policy says how they are counted, since a day that has been.
const WORDS: (&str, &str) = ("COUNTING_WORDS_FROM", "2026-12-24");

fn closed() -> Application {
    app::testing::configure().with_envs(SETTINGS).create()
}

fn open() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_envs([WORDS, ("INSTALLATIONS_OPEN", "true"), ("NEWEST_VERSION", "0.2.0")])
        .create()
}

fn open_without_a_version() -> Application {
    app::testing::configure()
        .with_envs(SETTINGS)
        .with_envs([WORDS, ("INSTALLATIONS_OPEN", "true")])
        .create()
}

/// The middle of a day, so that what comes a little later is on the same one.
fn noon(app: &Application) {
    app.travel_to(laravel::time::Timestamp::from_second(1_800_014_400).unwrap());
}

const HOME: [u8; 4] = [192, 0, 2, 1];

fn body(number: u64, version: &str) -> String {
    format!(r#"{{"number":"{number:032x}","version":"{version}"}}"#)
}

async fn send(app: &Application, ip: impl Into<IpAddr>, body: impl Into<String>) -> TestResponse {
    let request = app.post(ADDRESS).header("content-type", "application/json");
    request.body(body.into()).with_ip(ip.into()).await
}

async fn call(app: &Application, number: u64, version: &str) -> u16 {
    // Each from an address of its own.
    let ip = std::net::Ipv4Addr::from(0x0A00_0000 + u32::try_from(number).unwrap());
    send(app, ip, body(number, version)).await.status().as_u16()
}

async fn numbers() -> Numbers {
    installations::numbers().await.unwrap()
}

fn days(numbers: &Numbers) -> Vec<(i64, i64)> {
    numbers.days.iter().map(|day| (day.heard, day.first_heard)).collect()
}

/// What tells two answers apart, without what is another one for every request.
fn seen(answer: &TestResponse) -> (u16, Vec<String>, String) {
    let headers = answer.headers().iter().filter(|(name, _)| *name != "x-request-id");
    let headers = headers.map(|(name, value)| format!("{name}: {}", value.to_str().unwrap()));
    (answer.status().as_u16(), headers.collect(), answer.text())
}

#[laravel::test(app = closed)]
async fn while_it_is_closed_the_address_is_like_any_other_that_is_not_there(app: Application) {
    assert_closed(&app).await;
}

/// Whatever the other setting says, nobody is counted before the policy tells about it.
#[laravel::test(app = closed)]
async fn it_stays_closed_until_the_policy_says_how_they_are_counted(app: Application) {
    drop(app);
    for day in [None, Some("2026-01-05"), Some("2999-01-01")] {
        let app = app::testing::configure()
            .with_envs(SETTINGS)
            .with_envs([("INSTALLATIONS_OPEN", "true")])
            .with_envs(day.map(|day| ("COUNTING_WORDS_FROM", day)));
        assert_closed(&app.create()).await;
    }
}

async fn assert_closed(app: &Application) {
    let answer = send(app, HOME, body(1, "0.1.0")).await;
    answer.assert_status(404);
    let nowhere = app.post("/installationz").header("content-type", "application/json");
    let nowhere = nowhere.body(body(1, "0.1.0")).with_ip(IpAddr::from(HOME)).await;
    assert_eq!(seen(&answer), seen(&nowhere));
    assert_eq!(app.get(ADDRESS).await.status(), 404);
    let counted = app.scope(async || db::table("installations").count().await.unwrap());
    assert_eq!(counted.await, 0);
}

#[laravel::test(app = open)]
async fn a_call_is_counted_and_hears_the_newest_version(app: Application) {
    noon(&app);
    let answer = send(&app, HOME, body(1, "0.1.0")).await;
    answer.assert_ok();
    // The program at the other end takes this and nothing else.
    assert_eq!(answer.text(), r#"{"newest":"0.2.0"}"#);
    assert!(answer.header("set-cookie").is_none());
    let numbers = numbers().await;
    assert_eq!((numbers.week, numbers.month, numbers.known, numbers.ever), (1, 1, 1, 1));
    assert_eq!(days(&numbers), [(1, 1)]);
    assert_eq!(db::table("sessions").count().await.unwrap(), 0);
}

#[laravel::test(app = open_without_a_version)]
async fn without_a_newest_version_it_says_nothing(app: Application) {
    let answer = send(&app, HOME, body(1, "0.1.0")).await;
    answer.assert_status(204);
    assert_eq!(answer.text(), "");
    assert_eq!(numbers().await.week, 1);
}

#[laravel::test(app = open)]
async fn anything_else_is_refused_and_leaves_nothing(app: Application) {
    for wrong in [
        String::new(),
        "{}".into(),
        body(1, "0.1"),
        body(1, "0.1.0-beta"),
        body(1, "<b>").replace('b', "script"),
        body(1, "0.1.0").replace("00", ""),
        body(1, "0.1.0").replace('}', r#","site":"https://a.example"}"#),
    ] {
        assert_eq!(send(&app, HOME, wrong.as_str()).await.status(), 400, "{wrong}");
    }
    let long = format!("{}{}", body(1, "0.1.0"), " ".repeat(LONGEST));
    let refused = send(&app, HOME, long).await.status().as_u16();
    assert!([400, 413].contains(&refused), "{refused}");
    for table in ["installations", "installation_days"] {
        assert_eq!(db::table(table).count().await.unwrap(), 0, "{table}");
    }
}

#[laravel::test(app = open)]
async fn each_counts_once_a_day_with_its_last_version(app: Application) {
    noon(&app);
    for number in 1..=3 {
        call(&app, number, "0.1.0").await;
    }
    app.travel(1.hour());
    call(&app, 1, "0.1.0").await;
    call(&app, 1, "0.2.0").await;
    let first = numbers().await;
    assert_eq!(days(&first), [(3, 3)]);
    let versions: Vec<_> = first
        .versions
        .iter()
        .map(|one| (one.version.as_str(), one.count))
        .collect();
    assert_eq!(versions, [("0.1.0", 2), ("0.2.0", 1)]);

    app.travel(24.hours());
    call(&app, 1, "0.2.0").await;
    call(&app, 4, "0.2.0").await;
    let second = numbers().await;
    assert_eq!(days(&second), [(2, 1), (3, 3)]);
    assert_eq!((second.week, second.known, second.ever), (4, 4, 4));

    // Those that are gone are in fewer and fewer of the numbers.
    app.travel((7 * 24).hours());
    call(&app, 1, "0.2.0").await;
    let later = numbers().await;
    assert_eq!((later.week, later.month, later.known), (1, 4, 4));
}

#[laravel::test(app = open)]
async fn a_number_goes_ninety_days_after_its_last_call_and_the_totals_stay(app: Application) {
    noon(&app);
    call(&app, 1, "0.1.0").await;
    call(&app, 2, "0.1.0").await;
    app.travel(24.hours());
    call(&app, 2, "0.1.0").await;
    app.travel((88 * 24).hours());
    installations::clean_up().await.unwrap();
    assert_eq!(numbers().await.known, 2);
    app.travel(24.hours());
    installations::clean_up().await.unwrap();
    let left: Vec<String> = db::table("installations").pluck("number").await.unwrap();
    assert_eq!(left, [format!("{:032x}", 2)]);
    app.travel(24.hours());
    installations::clean_up().await.unwrap();
    let after = numbers().await;
    assert_eq!((after.known, after.ever), (0, 2));
    assert_eq!(days(&after), [(1, 0), (2, 2)]);
}

#[laravel::test(app = open)]
async fn one_address_can_not_make_up_many_and_is_not_stored(app: Application) {
    app.freeze_second();
    let new = NEW.tries;
    for number in 1..=new {
        assert_eq!(send(&app, HOME, body(number, "0.1.0")).await.status(), 200);
    }
    // One more isn't counted, and still hears about the newest version.
    let more = send(&app, HOME, body(new + 1, "0.1.0")).await;
    more.assert_ok();
    assert_eq!(more.text(), r#"{"newest":"0.2.0"}"#);
    assert_eq!(numbers().await.known, new);
    // Those that we know are still heard, and so are others.
    assert_eq!(send(&app, HOME, body(1, "0.1.0")).await.status(), 200);
    assert_eq!(send(&app, [192, 0, 2, 2], body(new + 2, "0.1.0")).await.status(), 200);
    assert_eq!(numbers().await.known, new + 1);
    // Until there are too many calls altogether.
    let ip = std::net::IpAddr::from(HOME);
    tries::have_been(CALLS, ip, CALLS.tries - (new + 3)).await.unwrap();
    assert_eq!(rate_limits::is_reached(CALLS, ip).await.unwrap(), None);
    assert_eq!(send(&app, HOME, body(1, "0.1.0")).await.status(), 200);
    let more = send(&app, HOME, body(1, "0.3.0")).await;
    assert_eq!(more.text(), r#"{"newest":"0.2.0"}"#);
    assert_eq!(numbers().await.versions.len(), 1, "it wasn't counted");

    let rows = componentor_migrations::testing::rows(&db::default_connection().unwrap()).await;
    let everything = format!("{rows:?}");
    for trace in ["192.0.2", "c0000201", "C0000201", "0:0:0:0:0:ffff"] {
        assert!(!everything.contains(trace), "{trace}");
    }
    // And even the hashes are gone after a day.
    app.travel(25.hours());
    rate_limits::clean_up().await.unwrap();
    assert_eq!(db::table("rate_limits").count().await.unwrap(), 0);
}

#[laravel::test(app = open)]
async fn together_they_can_not_fill_the_disk(app: Application) {
    noon(&app);
    call(&app, 1, "0.1.0").await;
    let today = db::table("installation_days").filter(col("heard").eq(1));
    today
        .update(values! { first_heard: installations::MOST_NEW_IN_A_DAY })
        .await
        .unwrap();
    for number in [2, 3] {
        assert_eq!(call(&app, number, "0.1.0").await, 200);
    }
    assert_eq!(numbers().await.known, 1);
    assert_eq!(call(&app, 1, "0.1.0").await, 200);
    app.travel(24.hours());
    assert_eq!(call(&app, 2, "0.1.0").await, 200);
    assert_eq!(numbers().await.known, 2);
}

/// Otherwise the way to keep sites from hearing about security updates would be to call until the database gives up.
#[laravel::test(app = open)]
async fn a_flood_costs_the_database_nothing(app: Application) {
    noon(&app);
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    db::listen(move |_| {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    let flood = async |ip: [u8; 4]| {
        for number in 0..7 {
            send(&app, ip, body(number, "0.1.0")).await.assert_ok();
        }
        tries::have_been(CALLS, std::net::IpAddr::from(ip), CALLS.tries - 7)
            .await
            .unwrap();
        send(&app, ip, body(0, "0.1.0")).await.assert_ok();
        let before = asked.load(Ordering::Relaxed);
        for number in 0..20 {
            let answer = send(&app, ip, body(1_000 + number, "0.1.0")).await;
            assert_eq!(answer.text(), r#"{"newest":"0.2.0"}"#);
        }
        (before, asked.load(Ordering::Relaxed))
    };
    let (before, after) = flood(HOME).await;
    assert!(before > 0, "the test hears about them");
    assert_eq!(after, before);
    // An hour later it counts again.
    app.travel(61.minutes());
    send(&app, HOME, body(99, "0.1.0")).await.assert_ok();
    assert_eq!(numbers().await.known, 8);
}

#[laravel::test(app = open)]
async fn only_staff_see_the_numbers(app: Application) {
    let _http = honest();
    call(&app, 1, "0.1.0").await;
    let mut ann = Browser::new(&app);
    ann.sign_up("google", ANN).await;
    ann.get("/staff/installations").await.assert_status(404);
    app.get("/staff/installations").await.assert_status(404);
    let mut cy = staff(&app, CY).await;
    cy.get("/staff").await.assert_see("/staff/installations");
    cy.get("/staff/installations")
        .await
        .assert_ok()
        .assert_see("Called in the last 7 days")
        .assert_see("0.1.0")
        .assert_see("The newest is 0.2.0.")
        .assert_dont_see(&format!("{:032x}", 1));
}

#[laravel::test(app = closed)]
async fn staff_are_told_that_it_is_closed(app: Application) {
    let _http = honest();
    let mut cy = staff(&app, CY).await;
    cy.get("/staff/installations")
        .await
        .assert_ok()
        .assert_see("Nobody can call yet.");
}
