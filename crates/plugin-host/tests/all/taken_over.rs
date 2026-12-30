//! Programs that a plugin has taken over completely, clock and all. `tests/program/liar.rs` has what they do.

use std::time::{Duration, Instant};

use componentor_plugin_host::limits::Limits;
use componentor_plugin_host::{CannotStart, Failed, Settings};
use serde_json::{Value, json};

use crate::support::{PATIENT, host_with, is_running, start_on, until};

const SHORT: Limits = Limits {
    own: Duration::from_millis(100),
    ..PATIENT
};

/// One call to such a program, how it went, and whether the program is gone.
async fn told(lie: &'static str, limits: Limits) -> Result<Value, Failed> {
    let (host, _) = host_with(Some(lie), Settings::default());
    let (plugin, _) = start_on(&host).await;
    let program = plugin.program();
    let since = Instant::now();
    let answer = plugin.call_within(limits, "title", &json!("...")).await;
    assert!(
        since.elapsed() < Duration::from_secs(20),
        "{lie}: {:?}",
        since.elapsed()
    );
    drop(plugin);
    until("the program is gone", || !is_running(program)).await;
    answer
}

#[tokio::test]
async fn one_that_tells_the_truth_is_believed() {
    assert_eq!(told("nothing", PATIENT).await, Ok(json!("right")));
}

#[tokio::test]
async fn one_that_breaks_the_rules_is_ended() {
    for (lie, why) in [
        ("says that 4 GB come", "4294967295 bytes come"),
        ("writes no JSON", "can't be read"),
        ("writes 900,000 brackets", "recursion limit"),
        ("answers for another call", "a call that isn't there"),
        ("asks twice at once", "it asked when it may not"),
        ("asks without end", "it asked when it may not"),
        ("says that it's ready again", "a call that isn't there"),
        ("ends", "ended"),
        ("breaks down", "ended"),
        ("takes 4 GB", "too much memory"),
    ] {
        let failed = told(lie, PATIENT).await.unwrap_err().to_string();
        assert!(failed.contains(why), "{lie}: {failed}");
    }
}

#[tokio::test]
async fn one_that_never_answers_is_ended_in_time() {
    let limits = Limits {
        all: Duration::from_millis(300),
        ..PATIENT
    };
    for lie in ["says nothing", "never reads", "writes half an answer"] {
        let failed = told(lie, limits).await.unwrap_err();
        assert!(
            matches!(&failed, Failed::Plugin(_) | Failed::Ended(_)),
            "{lie}: {failed:?}"
        );
    }
}

/// The server's own clock: much earlier than the time with waiting would be over.
#[tokio::test]
async fn one_that_never_stops_working_is_ended_by_the_other_clock() {
    let failed = told("never stops working", SHORT).await.unwrap_err();
    assert_eq!(failed, Failed::Ended("it used too much of the processor".into()));
}

/// Nobody waits for it, but it would keep the computer busy.
#[tokio::test]
async fn one_that_works_on_without_a_call_is_ended() {
    let (host, _) = host_with(Some("works on after its answer"), Settings::default());
    let (plugin, _) = start_on(&host).await;
    let program = plugin.program();
    let answer = plugin.call_within(PATIENT, "title", &json!("...")).await;
    assert_eq!(answer, Ok(json!("right")));
    until("the program is gone", || !is_running(program)).await;
}

/// The number of the call shows it. The next call goes to a new program.
#[tokio::test]
async fn a_second_answer_is_never_taken_for_the_next_call() {
    let (host, _) = host_with(Some("answers twice"), Settings::default());
    let (plugin, _) = start_on(&host).await;
    for _ in 0..5 {
        let program = plugin.program();
        let answer = plugin.call_within(PATIENT, "title", &json!("...")).await;
        // The first answer is as good as any. The second ends the program, now and then before the first is read.
        assert!(matches!(&answer, Ok(value) if *value == json!(1)) || matches!(answer, Err(Failed::Ended(_))));
        until("the program is gone", || !is_running(program)).await;
    }
}

/// The site reads the question itself, and says that it isn't one.
#[tokio::test]
async fn a_question_that_isnt_json_gets_an_error() {
    let answer = told("asks what isn't JSON", PATIENT).await.unwrap();
    assert!(answer["error"].as_str().unwrap().contains("can't be read"), "{answer}");
}

/// What it says goes in the log. That isn't a way to fill the disk.
#[tokio::test]
async fn it_cant_fill_the_log() {
    assert_eq!(told("fills the log", PATIENT).await, Ok(json!("right")));
}

#[tokio::test]
async fn one_that_doesnt_start_right_is_an_error() {
    for (lie, why) in [
        ("says something else than its walls", "it said Done"),
        ("says that it isn't of this version", "isn't version 1.2.3 any more"),
    ] {
        let (host, _) = host_with(Some(lie), Settings::default());
        // So that the honest one is compiled.
        start_on(&host_with(None, Settings::default()).0).await;
        let started = host
            .start(
                "test",
                crate::support::plugin_file(),
                std::sync::Arc::new(crate::support::StandIn::default()),
            )
            .await;
        match started {
            Err(CannotStart::System(said)) => assert!(said.contains(why), "{lie}: {said}"),
            other => panic!("{lie}: {other:?}"),
        }
    }
}
