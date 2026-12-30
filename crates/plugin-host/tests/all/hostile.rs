//! Plugins that never end, take everything and break the interface. Each one costs its own call, and nothing else.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Limits;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::support::{PATIENT, start, until};

/// Why the call failed. The same program must go on, and answer right.
async fn why(limits: Limits, function: &str, input: Value) -> String {
    let (plugin, site) = start().await;
    let program = plugin.program();
    // Another call waits in the same program meanwhile, and notices nothing.
    let other = tokio::spawn({
        let plugin = plugin.clone();
        async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await }
    });
    until("the other one waits", || site.asked.load(Ordering::Relaxed) == 1).await;
    let failed = plugin.call_within(limits, function, &input).await.unwrap_err();
    site.gate.add_permits(1);
    assert!(other.await.unwrap().is_ok(), "{function}: {failed:?}");
    let next = plugin.call_within(PATIENT, "title", &json!("next...")).await;
    assert_eq!(next, Ok(json!("next…")), "{function}: {failed:?}");
    assert_eq!(plugin.program(), program, "{function}: {failed:?}");
    failed.to_string()
}

const SHORT: Limits = Limits {
    own: Duration::from_millis(100),
    ..PATIENT
};

#[tokio::test]
async fn one_that_never_ends() {
    let since = Instant::now();
    let too_much = "the plugin used too much of the processor";
    assert_eq!(why(SHORT, "loop", json!(null)).await, too_much);
    assert_eq!(why(SHORT, "ask and loop", json!(null)).await, too_much);
    assert!(since.elapsed() < PATIENT.all / 2, "{:?}", since.elapsed());
}

#[tokio::test]
async fn one_that_waits_for_too_long() {
    let limits = Limits {
        all: Duration::from_millis(200),
        ..PATIENT
    };
    assert_eq!(why(limits, "ask", json!("wait")).await, "the plugin took too long");
    // With a clock that shows more than the processor's.
    assert_eq!(why(limits, "loop", json!(null)).await, "the plugin took too long");
}

#[tokio::test]
async fn one_that_takes_all_memory() {
    let too_much = "the plugin wanted too much memory";
    assert_eq!(why(PATIENT, "take everything", json!(null)).await, too_much);
    assert_eq!(why(PATIENT, "take", json!(64)).await, too_much);
}

/// Each call stays within its own limit. Together they would take more than the program may.
#[tokio::test]
async fn many_that_take_much_memory_together() {
    let (plugin, site) = start().await;
    let limits = Limits {
        memory: 256 << 20,
        ..PATIENT
    };
    let mut all = JoinSet::new();
    for _ in 0..6 {
        let plugin = plugin.clone();
        all.spawn(async move { plugin.call_within(limits, "take and ask", &json!(150)).await });
    }
    // Two or three get it, and the others are refused.
    let (mut well, mut refused) = (0, 0);
    let opened = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        site.gate.add_permits(6);
    });
    while let Some(answer) = all.join_next().await {
        match answer.unwrap() {
            Ok(taken) => {
                assert_eq!(taken, json!(150 << 20));
                well += 1;
            }
            Err(failed) => {
                assert_eq!(failed.to_string(), "the plugin wanted too much memory");
                refused += 1;
            }
        }
    }
    opened.await.unwrap();
    assert!(
        well >= 2 && refused >= 1,
        "{well} went well, and {refused} were refused"
    );
    // It has been given back.
    let answer = plugin.call_within(limits, "take", &json!(200)).await;
    assert_eq!(answer, Ok(json!(200 << 20)));
}

#[tokio::test]
async fn one_that_breaks_down() {
    let recursion = why(PATIENT, "recursion", json!(null)).await;
    assert!(recursion.contains("call stack exhausted"), "{recursion}");
    let panics = why(PATIENT, "panic", json!(null)).await;
    assert!(panics.contains("unreachable"), "{panics}");
}

#[tokio::test]
async fn one_that_writes_or_asks_too_much() {
    let too_much = "the plugin wrote too much";
    assert_eq!(why(PATIENT, "answer long", json!(10_000_000)).await, too_much);
    assert_eq!(why(PATIENT, "ask long", json!(10_000_000)).await, too_much);
    let often = PATIENT.questions;
    assert_eq!(
        why(PATIENT, "ask often", json!(often + 1)).await,
        "the plugin asked too often"
    );
    let (plugin, _) = start().await;
    assert!(plugin.call_within(PATIENT, "ask often", &json!(often)).await.is_ok());
}

/// A plugin that keeps every thread busy doesn't slow another one down so much that it fails.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_doesnt_end_the_calls_of_another() {
    let (bad, _) = start().await;
    let (good, _) = start().await;
    let mut all = JoinSet::new();
    for _ in 0..16 {
        let bad = bad.clone();
        all.spawn(async move { bad.call_within(SHORT, "loop", &json!(null)).await });
    }
    while !all.is_empty() {
        let answer = good.call_within(SHORT, "title", &json!("good...")).await;
        assert_eq!(answer, Ok(json!("good…")));
        while let Some(ended) = all.try_join_next() {
            assert!(matches!(ended.unwrap(), Err(Failed::Plugin(_))));
        }
    }
}
