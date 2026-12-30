//! Plugins that break down, never end, take everything and lie. The server must live through all of them.

use std::error::Error;
use std::io;
use std::time::{Duration, Instant};

use serde_json::json;
use serde_json::value::to_raw_value;

use crate::costs::{branches, code, line};
use crate::parent::{Plugin, VISITOR};
use crate::walls;
use crate::wire::Start;

const LONG: Duration = Duration::from_secs(20);

fn usual() -> Start {
    Start {
        walls: walls(),
        no_new_code: true,
        memory: Some(400 << 20),
        ..Start::default()
    }
}

/// So that no table has a page of text in it.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/");
    if line.chars().count() > 150 {
        line.chars().take(150).collect::<String>() + "…"
    } else {
        line
    }
}

pub fn run(small: &[u8]) -> Result<(), Box<dyn Error>> {
    println!("| The plugin | What the server heard | After | Program | Answers the next call |");
    println!("| --- | --- | --- | --- | --- |");
    let quiet = |stop: bool| {
        let mut start = usual();
        if stop {
            start.engine.own_time = None;
        }
        start
    };
    for (name, function, start) in [
        ("never ends", "loop", quiet(false)),
        ("never ends, and the clock inside is off", "loop", quiet(true)),
        ("takes all memory", "memory", quiet(false)),
        ("calls itself without end", "recursion", quiet(false)),
        ("panics", "panic", quiet(false)),
        ("asks without end", "ask-forever", quiet(false)),
        ("asks with 10 MB", "ask-large", quiet(false)),
        ("answers with 10 MB", "answer-large", quiet(false)),
        (
            "answers with a place outside its memory",
            "answer-outside",
            quiet(false),
        ),
        ("answers with nothing", "answer-null", quiet(false)),
        ("answers with half a JSON", "answer-no-json", quiet(false)),
        ("answers with 900,000 brackets", "answer-deep", quiet(false)),
        ("answers with another shape", "answer-other-shape", quiet(false)),
    ] {
        let (plugin, ..) = Plugin::start(&start, small, LONG)?;
        call(name, function, plugin)?;
    }
    for name in [
        "echo",
        "says nothing",
        "never reads",
        "says that 4 GB come",
        "writes half an answer",
        "writes no JSON",
        "writes JSON of 900,000 brackets",
        "asks without end",
        "answers twice",
        "ends",
        "breaks down",
        "takes 4 GB",
    ] {
        let start = Start {
            taken_over: Some(name.to_owned()),
            ..usual()
        };
        let (plugin, ..) = Plugin::start(&start, &[], LONG)?;
        plugin.watch_memory(400 << 20);
        call(&format!("**taken over:** {name}"), "title", plugin)?;
    }

    println!("\n| The plugin's file | What the server heard | After | Program | Most memory |");
    println!("| --- | --- | --- | --- | --- |");
    let mut stopped = usual();
    stopped.engine.function = 200_000;
    let words = b"(module)";
    for (name, file, start) in [
        ("no wasm at all", b"MZ\x90 this is not a plugin".to_vec(), usual()),
        ("the first half of a plugin", small[..small.len() / 2].to_vec(), usual()),
        ("text instead of code", words.to_vec(), usual()),
        (
            "a function of 7 MB, no limit on functions",
            code(1, 7_000_000, branches),
            usual(),
        ),
        (
            "a function of 7 MB, limit of 200 kB",
            code(1, 7_000_000, branches),
            stopped.clone(),
        ),
        (
            "a function of 8 MB, more than the engine's own limit",
            code(1, 8_000_000, line),
            usual(),
        ),
        ("a plugin without memory and `reserve`", code(1, 100, line), usual()),
    ] {
        let begun = Instant::now();
        // As in Decision 7, while a person waits for an installation.
        let mut plugin = Plugin::begin(&start, &file, Duration::from_secs(10))?;
        plugin.watch_memory(400 << 20);
        let heard = match plugin.wait_until_ready() {
            Ok(_) => match plugin.call("title", &to_raw_value(&json!({}))?, VISITOR, |_| json!(null)) {
                Ok(answer) => format!("ready, and then: {answer:?}"),
                Err(error) => error.to_string(),
            },
            Err(error) => error.to_string(),
        };
        let took = begun.elapsed();
        let ended = plugin.end(true)?;
        println!(
            "| {name} | {} | {} ms | {} | {:.0} MB |",
            short(&heard),
            took.as_millis(),
            ended.how,
            ended.most_memory as f64 / 1e6
        );
    }
    afterwards(small)
}

fn call(name: &str, function: &str, mut plugin: Plugin) -> Result<(), Box<dyn Error>> {
    // Large, so that a program that doesn't read fills the pipe.
    let input = to_raw_value(&json!({ "title": "x".repeat(200_000), "id": 1 }))?;
    let begun = Instant::now();
    let answer = plugin.call(function, &input, VISITOR, crate::calls::site);
    let took = begun.elapsed();
    let heard = match &answer {
        Ok(Ok(value)) => format!("an answer: {value}"),
        Ok(Err(why)) => format!("the call failed: {why}"),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => "the program ended".to_owned(),
        Err(error) => error.to_string(),
    };
    // After a broken conversation, the server never uses the program again.
    let next = if answer.is_ok() {
        match plugin.call(
            "title",
            &to_raw_value(&json!({ "title": "next..." }))?,
            VISITOR,
            crate::calls::site,
        ) {
            Ok(Ok(value)) if value == json!({ "title": "next…" }) => "yes, right".to_owned(),
            Ok(Ok(value)) => format!("wrong: {}", short(&value.to_string())),
            Ok(Err(why)) => short(&why),
            Err(error) => error.to_string(),
        }
    } else {
        "needs a new program".to_owned()
    };
    let ended = plugin.end(answer.is_ok())?;
    println!(
        "| {name} | {} | {} ms | {} | {next} |",
        short(&heard),
        took.as_millis(),
        ended.how
    );
    Ok(())
}

/// Clean copies, starting again after a loop, and a server that ends first.
fn afterwards(small: &[u8]) -> Result<(), Box<dyn Error>> {
    let nothing = to_raw_value(&json!({}))?;
    let (mut plugin, _, cached) = Plugin::start(
        &Start {
            give_compiled: true,
            ..usual()
        },
        small,
        LONG,
    )?;
    let counts: Vec<_> = (0..3)
        .map(|_| plugin.call("remember", &nothing, VISITOR, |_| json!(null)))
        .collect();
    println!("\n- Three calls that count in the plugin's memory: {counts:?}");
    plugin.end(true)?;

    let start = Start {
        is_compiled: true,
        ..usual()
    };
    let (mut plugin, ..) = Plugin::start(&start, &cached, LONG)?;
    let _ = plugin.call("loop", &nothing, VISITOR, |_| json!(null));
    let begun = Instant::now();
    // As if the clock inside had failed.
    drop(plugin);
    let (mut plugin, ..) = Plugin::start(&start, &cached, LONG)?;
    let works = plugin.call("remember", &nothing, VISITOR, |_| json!(null))?;
    println!(
        "- A new program after an endless loop answers {works:?} after {} ms.",
        begun.elapsed().as_millis()
    );

    let server = std::process::Command::new(std::env::current_exe()?)
        .arg("server-that-ends")
        .output()?;
    let number: i32 = String::from_utf8(server.stdout)?.trim().parse()?;
    std::thread::sleep(Duration::from_millis(500));
    // SAFETY: with 0, it only asks whether there is such a program.
    let lives = unsafe { libc::kill(number, 0) } == 0;
    println!(
        "- The server is killed while a plugin is in an endless loop. Half a second later, its program still runs: {lives}"
    );

    #[cfg(target_os = "linux")]
    {
        let start = Start {
            refusing_kills: true,
            taken_over: Some("breaks down".to_owned()),
            ..usual()
        };
        let (mut plugin, ..) = Plugin::start(&start, &[], LONG)?;
        let _ = plugin.call("title", &nothing, VISITOR, |_| json!(null));
        println!(
            "- With a filter that ends the program instead of giving an error, a refused question gives: {}",
            plugin.end(false)?.how
        );
        let (mut plugin, ..) = Plugin::start(
            &Start {
                refusing_kills: true,
                ..usual()
            },
            small,
            LONG,
        )?;
        println!(
            "- A plugin behind that filter: {:?}",
            plugin.call("remember", &nothing, VISITOR, |_| json!(null))?
        );
    }
    Ok(())
}

/// A server that is killed while its plugin works. Says which program the plugin has.
pub fn server_that_ends(small: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut start = usual();
    start.engine.own_time = Some(60_000);
    let (mut plugin, ..) = Plugin::start(&start, small, LONG)?;
    println!("{}", plugin.number());
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(100));
        // SAFETY: it ends this program at once, as when memory runs out.
        unsafe { libc::kill(libc::getpid(), libc::SIGKILL) }
    });
    let times = crate::parent::Times { own: LONG, all: LONG };
    let _ = plugin.call("loop", &to_raw_value(&json!({}))?, times, |_| json!(null));
    Ok(())
}
