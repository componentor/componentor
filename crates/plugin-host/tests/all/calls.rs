//! What an honest plugin sees.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use componentor_plugin_host::health::IN_A_ROW;
use componentor_plugin_host::limits::{AT_ONCE, FOR_ANYBODY, LONGEST, Limits, Purpose};
use componentor_plugin_host::{Failed, Site, Why};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::support::{PATIENT, StandIn, start, until};

#[tokio::test]
async fn it_answers() {
    let (plugin, _) = start().await;
    for purpose in [Purpose::Visitor, Purpose::Saving, Purpose::Background] {
        let answer = plugin.call(purpose, "title", &json!("A walk...")).await;
        assert_eq!(answer, Ok(json!("A walk…")), "{purpose:?}");
    }
    let titles: Vec<_> = (0..50).map(|number| format!("{number}...")).collect();
    let better: Vec<_> = (0..50).map(|number| format!("{number}…")).collect();
    let answer = plugin.call_within(PATIENT, "titles", &json!(titles)).await;
    assert_eq!(answer, Ok(json!(better)));
}

#[tokio::test]
async fn it_asks_the_site_which_knows_who_asks() {
    let (plugin, site) = start().await;
    let ask = async |question: Value| plugin.call_within(PATIENT, "ask", &question).await;
    let answer = ask(json!({ "get": 7, "plugin": "another" })).await;
    let expected = json!({ "plugin": "test", "asked": { "get": 7, "plugin": "another" } });
    assert_eq!(answer, Ok(expected));
    assert_eq!(ask(json!("no")).await, Err(Failed::Said("you may not".to_owned())));
    let too_long = Failed::Said("the answer is too long".to_owned());
    assert_eq!(ask(json!("long")).await, Err(too_long));
    assert_eq!(site.asked.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn every_call_starts_afresh() {
    let (plugin, _) = start().await;
    for _ in 0..5 {
        assert_eq!(plugin.call_within(PATIENT, "count", &json!(null)).await, Ok(json!(0)));
    }
}

#[tokio::test]
async fn it_can_say_no_and_so_can_the_interface() {
    let (plugin, _) = start().await;
    let said = async |function: &str, input: Value| match plugin.call_within(PATIENT, function, &input).await {
        Err(Failed::Said(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(said("say no", json!("not today")).await, "not today");
    assert_eq!(
        said("something", json!(null)).await,
        "the plugin has no function `something`"
    );
    assert!(said("title", json!(7)).await.contains("invalid type"));
}

#[tokio::test]
async fn a_long_text_goes_through_and_a_longer_one_doesnt() {
    let (plugin, _) = start().await;
    let length = LONGEST - 100;
    let answer = plugin.call_within(PATIENT, "length", &json!("x".repeat(length))).await;
    assert_eq!(answer, Ok(json!(length)));
    let answer = plugin.call_within(PATIENT, "answer long", &json!(length)).await;
    assert_eq!(answer.unwrap().as_str().map(str::len), Some(length));
    let answer = plugin.call_within(PATIENT, "length", &json!("x".repeat(LONGEST))).await;
    assert_eq!(answer, Err(Failed::TooLong));
}

/// One that waits doesn't hold up the others, and each has its own copy of the plugin.
#[tokio::test]
async fn many_calls_at_once() {
    let (plugin, site) = start().await;
    let mut waiting = JoinSet::new();
    for _ in 1..AT_ONCE {
        let plugin = plugin.clone();
        waiting.spawn(async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await });
    }
    until("all of them wait", || {
        site.asked.load(Ordering::Relaxed) as usize == AT_ONCE - 1
    })
    .await;
    for number in 0..200 {
        let answer = plugin
            .call_within(PATIENT, "title", &json!(format!("{number}...")))
            .await;
        assert_eq!(answer, Ok(json!(format!("{number}…"))));
    }
    // With all threads taken, a call waits for its turn, and not for longer than it may.
    let last = plugin.clone();
    waiting.spawn(async move { last.call_within(PATIENT, "ask", &json!("wait")).await });
    until("the last one waits", || {
        site.asked.load(Ordering::Relaxed) as usize == AT_ONCE
    })
    .await;
    let short = Limits {
        all: Duration::from_millis(100),
        ..PATIENT
    };
    assert_eq!(
        plugin.call_within(short, "count", &json!(null)).await,
        Err(Failed::Busy)
    );
    let in_turn = tokio::spawn({
        let plugin = plugin.clone();
        async move { plugin.call_within(PATIENT, "count", &json!(null)).await }
    });
    site.gate.add_permits(AT_ONCE);
    assert_eq!(in_turn.await.unwrap(), Ok(json!(0)));
    while let Some(answer) = waiting.join_next().await {
        assert_eq!(answer.unwrap(), Ok(json!({ "plugin": "test", "asked": "wait" })));
    }
}

/// The same site for a call that anybody on the internet has set off, or where something else has held the plugin up.
struct Other {
    site: Arc<StandIn>,
    is_anybodys: bool,
    held_up: Duration,
}

#[async_trait]
impl Site for Other {
    async fn answer(&self, plugin: &str, question: Value) -> Result<Value, String> {
        self.site.answer(plugin, question).await
    }

    fn counts(&self) -> bool {
        !self.is_anybodys
    }

    fn has_held_up(&self) -> Duration {
        self.held_up
    }
}

/// Strangers can fill the line in front of a plugin. That may not make it look broken, or pausing it would be easy.
#[tokio::test]
async fn waiting_in_line_isnt_the_plugins_fault() {
    let (plugin, site) = start().await;
    let limits = Limits {
        all: Duration::from_secs(4),
        ..PATIENT
    };
    let mut answers = Vec::new();
    for round in 1..=2 {
        let mut all = JoinSet::new();
        for _ in 0..AT_ONCE {
            let plugin = plugin.clone();
            all.spawn(async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await });
        }
        until("all threads are taken", || {
            site.asked.load(Ordering::Relaxed) as usize == AT_ONCE * round + 10 * (round - 1)
        })
        .await;
        // These take three seconds, and have waited for almost two of their four when it's their turn.
        let mut late = JoinSet::new();
        for _ in 0..10 {
            let plugin = plugin.clone();
            late.spawn(async move { plugin.call_within(limits, "ask", &json!("slow")).await });
        }
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        site.gate.add_permits(AT_ONCE);
        while let Some(answer) = all.join_next().await {
            answer.unwrap().unwrap();
        }
        site.gate.forget_permits(AT_ONCE);
        while let Some(answer) = late.join_next().await {
            answers.push(answer.unwrap());
        }
    }
    assert_eq!(plugin.paused(), None, "{answers:?}");
    assert!(answers.iter().all(Result::is_ok), "{answers:?}");
}

/// Whoever publishes gets an answer from the plugin that checks it, however many strangers there are.
#[tokio::test]
async fn strangers_never_take_all_threads() {
    let (plugin, site) = start().await;
    let mut strangers = JoinSet::new();
    for _ in 0..AT_ONCE * 3 {
        let (plugin, site) = (plugin.clone(), Arc::clone(&site));
        strangers.spawn(async move {
            let site = Other {
                site,
                is_anybodys: true,
                held_up: Duration::ZERO,
            };
            plugin.call_for(&site, PATIENT, "ask", &json!("wait")).await
        });
    }
    until("strangers have what they can get", || {
        site.asked.load(Ordering::Relaxed) as usize >= FOR_ANYBODY
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let limits = Limits {
        all: Duration::from_secs(5),
        ..PATIENT
    };
    let answer = plugin.call_within(limits, "count", &json!(null)).await;
    assert_eq!(answer, Ok(json!(0)));
    strangers.shutdown().await;
}

/// What others do with the database isn't its fault either, and taking long by itself is.
#[tokio::test]
async fn one_that_was_held_up_isnt_paused() {
    let (plugin, site) = start().await;
    let all = Duration::from_millis(100);
    let limits = Limits { all, ..PATIENT };
    for held_up in [all, Duration::ZERO] {
        for _ in 0..IN_A_ROW {
            let site = Other {
                site: Arc::clone(&site),
                is_anybodys: false,
                held_up,
            };
            let answer = plugin.call_for(&site, limits, "ask", &json!("wait")).await;
            assert_eq!(answer, Err(Failed::Plugin(Why::AllTime)));
        }
        assert_eq!(plugin.paused().is_some(), held_up.is_zero(), "{held_up:?}");
    }
}

/// Each answer must come back to the call that it belongs to.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_answer_comes_to_the_wrong_call() {
    let (plugin, _) = start().await;
    let mut all = JoinSet::new();
    for number in 0..1_000 {
        let plugin = plugin.clone();
        all.spawn(async move {
            let answer = plugin.call_within(PATIENT, "ask", &json!(number)).await;
            assert_eq!(answer, Ok(json!({ "plugin": "test", "asked": number })));
        });
    }
    while let Some(done) = all.join_next().await {
        done.unwrap();
    }
}

/// The plugin's own time is what it uses of the processor. So one that waits doesn't use any.
#[tokio::test]
async fn waiting_isnt_its_own_time() {
    let (plugin, site) = start().await;
    let limits = Limits {
        own: Duration::from_millis(100),
        ..PATIENT
    };
    let wait = json!("wait");
    let answer = plugin.call_within(limits, "ask", &wait);
    let open = async {
        tokio::time::sleep(Duration::from_millis(600)).await;
        site.gate.add_permits(1);
    };
    let (answer, ()) = tokio::join!(answer, open);
    assert_eq!(answer, Ok(json!({ "plugin": "test", "asked": "wait" })));
}

/// A visitor who leaves doesn't take a thread from the others.
#[tokio::test]
async fn a_call_that_nobody_waits_for_is_stopped() {
    let (plugin, site) = start().await;
    for round in 1..=3 {
        let mut left = JoinSet::new();
        for _ in 0..AT_ONCE {
            let plugin = plugin.clone();
            left.spawn(async move { plugin.call_within(PATIENT, "ask", &json!("wait")).await });
        }
        let all = AT_ONCE * round;
        until("all of them wait", || {
            site.asked.load(Ordering::Relaxed) as usize == all
        })
        .await;
        left.shutdown().await;
    }
    let since = Instant::now();
    let answer = plugin.call_within(PATIENT, "count", &json!(null)).await;
    assert_eq!(answer, Ok(json!(0)));
    assert!(since.elapsed() < PATIENT.all / 2, "{:?}", since.elapsed());
}

/// What a call costs. Not a test: the numbers are for people. `cargo test ... -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "it measures, and says nothing about right or wrong"]
async fn how_long_a_call_takes() {
    let (plugin, _) = start().await;
    let titles: Vec<_> = (0..50)
        .map(|number| format!("{number}: a walk in the woods, and home again..."))
        .collect();
    for (function, input) in [
        ("title", json!("A walk...")),
        ("titles", json!(titles)),
        ("ask", json!(7)),
    ] {
        for pause in [0, 5] {
            let mut times = Vec::new();
            for _ in 0..if pause == 0 { 9_000 } else { 400 } {
                tokio::time::sleep(Duration::from_millis(pause)).await;
                let begun = Instant::now();
                plugin.call_within(PATIENT, function, &input).await.unwrap();
                times.push(begun.elapsed());
            }
            times.sort_unstable();
            let at = |part: usize| times[times.len() * part / 100];
            println!("{function}, {pause} ms between: median {:?}, p99 {:?}", at(50), at(99));
        }
    }
    // Linux writes it in a file, and `ps` knows it everywhere else.
    let program = plugin.program();
    let said = std::fs::read_to_string(format!("/proc/{program}/status")).unwrap_or_else(|_| {
        let ps = std::process::Command::new("ps")
            .args(["-o", "rss", "-p", &program.to_string()])
            .output();
        String::from_utf8(ps.unwrap().stdout).unwrap()
    });
    let lines = said
        .lines()
        .filter(|line| !line.contains(':') || line.to_lowercase().contains("rss"));
    println!("memory in kB: {}", lines.collect::<Vec<_>>().join(" "));
}
