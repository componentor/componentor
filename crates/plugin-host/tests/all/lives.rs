//! How a plugin's program is replaced, ends and is paused.

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use componentor_plugin_host::health::{IN_A_ROW, Paused};
use componentor_plugin_host::{CannotStart, Failed, Settings, Site};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::support::{PATIENT, StandIn, host_with, is_running, plugin_file, start, start_on, until};

/// A new program takes over while calls come without a break, and none of them notices.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_is_replaced_after_so_many_calls_and_none_fails() {
    let (host, programs) = host_with(
        None,
        Settings {
            replaced_after_calls: 100,
            ..Settings::default()
        },
    );
    let (plugin, _) = start_on(&host).await;
    let first = plugin.program();
    let mut all = JoinSet::new();
    for _ in 0..8 {
        let plugin = plugin.clone();
        all.spawn(async move {
            for number in 0..500 {
                let answer = plugin.call_within(PATIENT, "ask", &json!(number)).await;
                assert_eq!(answer, Ok(json!({ "plugin": "test", "asked": number })));
            }
        });
    }
    while let Some(done) = all.join_next().await {
        done.unwrap();
    }
    let started = programs.runners.load(Ordering::Relaxed);
    assert!((3..=41).contains(&started), "{started}");
    until("the first one is gone", || !is_running(first)).await;
}

/// The old program finishes what it has.
#[tokio::test]
async fn it_is_replaced_after_some_time_beside_the_old_one() {
    let (host, _) = host_with(
        None,
        Settings {
            replaced_after: Duration::from_millis(300),
            ..Settings::default()
        },
    );
    let (plugin, site) = start_on(&host).await;
    let first = plugin.program();
    // One that nobody has called has nothing in it.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(plugin.program(), first);
    let slow = tokio::spawn({
        let plugin = plugin.clone();
        async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await }
    });
    until("another one has taken over", || plugin.program() != first).await;
    assert_eq!(plugin.call_within(PATIENT, "count", &json!(null)).await, Ok(json!(0)));
    assert!(is_running(first));
    site.gate.add_permits(1);
    assert!(slow.await.unwrap().is_ok());
    until("the first one is gone", || !is_running(first)).await;
}

/// It's as if it had broken down. The next call starts another.
#[tokio::test]
async fn a_program_that_ended_is_started_again() {
    let (plugin, site) = start().await;
    let first = plugin.program();
    let waiting = tokio::spawn({
        let plugin = plugin.clone();
        async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await }
    });
    until("it waits", || site.asked.load(Ordering::Relaxed) == 1).await;
    // SAFETY: it's a program of this test, which still runs.
    #[allow(unsafe_code)]
    unsafe {
        libc::kill(first.cast_signed(), libc::SIGKILL)
    };
    assert!(matches!(waiting.await.unwrap(), Err(Failed::Ended(_))));
    let mut all = JoinSet::new();
    for _ in 0..10 {
        let plugin = plugin.clone();
        all.spawn(async move { plugin.call_within(PATIENT, "count", &json!(null)).await });
    }
    while let Some(answer) = all.join_next().await {
        assert_eq!(answer.unwrap(), Ok(json!(0)));
    }
    assert_ne!(plugin.program(), first);
}

#[tokio::test]
async fn it_ends_when_nobody_needs_it() {
    let (plugin, _) = start().await;
    let program = plugin.program();
    assert!(is_running(program));
    drop(plugin);
    until("it's gone", || !is_running(program)).await;
}

#[tokio::test]
async fn one_that_keeps_failing_is_paused_until_somebody_lets_it_go_on() {
    let (plugin, _) = start().await;
    let program = plugin.program();
    for _ in 0..IN_A_ROW {
        assert_eq!(plugin.paused(), None);
        assert!(plugin.call_within(PATIENT, "panic", &json!(null)).await.is_err());
    }
    let why = Paused::InARow(IN_A_ROW);
    assert_eq!(plugin.paused(), Some(why));
    let answer = plugin.call_within(PATIENT, "count", &json!(null)).await;
    assert_eq!(answer, Err(Failed::Paused(why)));
    until("its program is gone", || !is_running(program)).await;
    plugin.resume();
    assert_eq!(plugin.call_within(PATIENT, "count", &json!(null)).await, Ok(json!(0)));
}

/// What the site gives wrong isn't the plugin's fault.
#[tokio::test]
async fn what_isnt_its_fault_doesnt_pause_it() {
    let (plugin, _) = start().await;
    let long = json!("x".repeat(2_000_000));
    for _ in 0..IN_A_ROW + 5 {
        assert_eq!(plugin.call_within(PATIENT, "length", &long).await, Err(Failed::TooLong));
    }
    assert_eq!(plugin.paused(), None);
}

/// This test starts itself as a server, and kills it while its plugin is in an endless loop.
#[test]
fn it_ends_when_the_server_is_gone() {
    let mut server = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "lives::a_server_to_kill", "--ignored", "--nocapture"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let said = BufReader::new(server.stdout.take().unwrap());
    let program = said
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.split("its program is ").nth(1)?.trim().parse().ok());
    let program: u32 = program.unwrap();
    assert!(is_running(program));
    std::thread::sleep(Duration::from_millis(200));
    // At once, with no chance to end anything.
    server.kill().unwrap();
    server.wait().unwrap();
    for _ in 0..1_000 {
        if !is_running(program) || is_nobodys(program) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("ten seconds later, it still runs");
}

/// In a container without an `init`, nobody hears that a program without a server has ended. It's gone all the same.
fn is_nobodys(program: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{program}/stat")).is_ok_and(|stat| stat.contains(") Z "))
}

#[tokio::test]
#[ignore = "only for `it_ends_when_the_server_is_gone`"]
async fn a_server_to_kill() {
    let (plugin, _) = start().await;
    println!("\nits program is {}", plugin.program());
    let _ = plugin.call_within(PATIENT, "loop", &json!(null)).await;
}

#[tokio::test]
async fn one_that_was_replaced_finishes_what_it_has_and_starts_nothing_more() {
    let (host, programs) = host_with(None, Settings::default());
    let (plugin, site) = start_on(&host).await;
    let program = plugin.program();
    let slow = tokio::spawn({
        let plugin = plugin.clone();
        async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await }
    });
    until("it asks", || site.asked.load(Ordering::Relaxed) == 1).await;
    plugin.end();
    let late = plugin.call_within(PATIENT, "ask", &json!("now")).await;
    assert!(matches!(late, Err(Failed::CannotStart(_))), "{late:?}");
    assert!(is_running(program));
    site.gate.add_permits(1);
    assert!(slow.await.unwrap().is_ok());
    until("its program is gone", || !is_running(program)).await;
    assert_eq!(programs.runners.load(Ordering::Relaxed), 1);
    assert_eq!(plugin.paused(), None);
}

/// Who answers can be another one for each call.
#[tokio::test]
async fn each_call_has_a_site_of_its_own() {
    struct Says(&'static str);
    #[async_trait::async_trait]
    impl Site for Says {
        async fn answer(&self, _: &str, _: Value) -> Result<Value, String> {
            Ok(json!(self.0))
        }
    }
    let (plugin, site) = start().await;
    let ask = |says| {
        let plugin = plugin.clone();
        async move { plugin.call_for(&Says(says), PATIENT, "ask", &json!("who?")).await }
    };
    let (one, two) = tokio::join!(ask("one"), ask("two"));
    assert_eq!((one, two), (Ok(json!("one")), Ok(json!("two"))));
    assert_eq!(site.asked.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_file_that_is_not_the_one_that_was_checked_is_not_started() {
    let (host, programs) = host_with(None, Settings::default());
    start_on(&host).await;
    let before = programs.runners.load(Ordering::Relaxed);
    let site = Arc::new(StandIn::default());
    let started = host.start_exactly("test", plugin_file(), [7; 32], site).await;
    assert_eq!(started.unwrap_err(), CannotStart::Changed);
    assert_eq!(programs.runners.load(Ordering::Relaxed), before);
}
