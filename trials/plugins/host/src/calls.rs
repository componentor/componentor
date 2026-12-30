//! How long one call takes, there and back.

use std::error::Error;
use std::hint::black_box;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use wasmtime::Module;

use crate::child::{ARGUMENT, Request};
use crate::engine::{Clock, Runner, engine};
use crate::parent::{Plugin, VISITOR};
use crate::walls;
use crate::wire::{FromPlugin, Settings, Start, ToPlugin, frame};

const LONG: Duration = Duration::from_secs(60);

type Payload = (&'static str, &'static str, Box<RawValue>);

fn payloads() -> Result<Vec<Payload>, serde_json::Error> {
    let entries: Vec<_> = (1..=50)
        .map(|id| json!({ "id": id, "title": format!("{id}: how we went to the mountains, and came home again...") }))
        .collect();
    Ok(vec![
        (
            "one title",
            "title",
            to_raw_value(&json!({ "title": "A walk in the woods..." }))?,
        ),
        ("50 titles", "titles", to_raw_value(&json!({ "entries": entries }))?),
        ("one title, asks once", "ask", to_raw_value(&json!({ "id": 7 }))?),
    ])
}

/// What the site answers. The same in every place where a plugin runs.
pub fn site(question: &Value) -> Value {
    json!({ "id": question["id"], "title": "A walk in the woods...", "status": "published" })
}

pub fn run(small: &[u8]) -> Result<(), Box<dyn Error>> {
    println!("| What | Payload | Median | p99 | p99.9 | Longest | Calls |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    let usual = Settings::default();
    let start = Start {
        walls: walls(),
        no_new_code: true,
        engine: usual.clone(),
        ..Start::default()
    };
    for (name, function, input) in payloads()? {
        println!("| | sent: {} bytes | | | | | |", input.get().len());
        in_process(name, function, &input, small, &usual)?;
        let mut echo = start.clone();
        echo.taken_over = Some("echo".to_owned());
        if function != "ask" {
            separate(
                "only the pipe, no plugin",
                name,
                function,
                &input,
                &echo,
                &[],
                Duration::ZERO,
            )?;
        }
        separate("own program", name, function, &input, &start, small, Duration::ZERO)?;
        separate(
            "own program, 5 ms between calls",
            name,
            function,
            &input,
            &start,
            small,
            Duration::from_millis(5),
        )?;
        with_tokio(name, function, &input, &start, small)?;
        if function == "title" {
            let without = Start {
                engine: usual.clone(),
                ..Start::default()
            };
            separate(
                "own program, no walls",
                name,
                function,
                &input,
                &without,
                small,
                Duration::ZERO,
            )?;
            let mut other = start.clone();
            other.engine.own_time = None;
            separate(
                "own program, no clock inside",
                name,
                function,
                &input,
                &other,
                small,
                Duration::ZERO,
            )?;
            if cfg!(target_os = "linux") {
                other = without;
                other.engine.copy_on_write = true;
                separate(
                    "own program, no walls, copy on write",
                    name,
                    function,
                    &input,
                    &other,
                    small,
                    Duration::ZERO,
                )?;
            }
            if cfg!(feature = "pool") {
                other = start.clone();
                other.engine.pool = true;
                separate(
                    "own program, memory set aside",
                    name,
                    function,
                    &input,
                    &other,
                    small,
                    Duration::ZERO,
                )?;
            }
        }
    }
    Ok(())
}

/// Call for up to five seconds.
fn measure(
    what: &str,
    payload: &str,
    mut call: impl FnMut() -> Result<Duration, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let begun = Instant::now();
    let mut times = Vec::with_capacity(20_000);
    while begun.elapsed() < Duration::from_millis(2_500) && times.len() < 21_000 {
        times.push(call()?);
    }
    show(what, payload, times);
    Ok(())
}

fn show(what: &str, payload: &str, mut times: Vec<Duration>) {
    // The first ones warm everything up.
    times.drain(..times.len() / 20);
    times.sort_unstable();
    let at = |part: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // An index.
        let index = (times.len() as f64 * part) as usize;
        format!("{:.3} ms", times[index.min(times.len() - 1)].as_secs_f64() * 1000.0)
    };
    println!(
        "| {what} | {payload} | {} | {} | {} | {} | {} |",
        at(0.5),
        at(0.99),
        at(0.999),
        at(1.0),
        times.len()
    );
}

fn in_process(
    name: &str,
    function: &str,
    input: &RawValue,
    wasm: &[u8],
    settings: &Settings,
) -> Result<(), Box<dyn Error>> {
    let engine = engine(settings)?;
    let clock = Clock::start(&engine)?;
    let runner = Runner::new(&engine, Module::from_binary(&engine, wasm)?, settings, Some(clock))?;
    measure("inside the server", name, || {
        let begun = Instant::now();
        let request = serde_json::to_vec(&Request { function, input })?;
        let answer = runner.call(&request, |question| {
            let question = serde_json::from_slice(question).unwrap_or_default();
            Ok(serde_json::to_vec(&site(&question)).unwrap_or_default())
        })?;
        black_box(serde_json::from_slice::<Value>(&answer)?);
        Ok(begun.elapsed())
    })
}

fn separate(
    what: &str,
    name: &str,
    function: &str,
    input: &RawValue,
    start: &Start,
    wasm: &[u8],
    pause: Duration,
) -> Result<(), Box<dyn Error>> {
    let (mut plugin, ..) = Plugin::start(start, wasm, LONG)?;
    measure(what, name, || {
        std::thread::sleep(pause);
        let begun = Instant::now();
        black_box(plugin.call(function, input, VISITOR, site)??);
        Ok(begun.elapsed())
    })
}

/// The server is asynchronous, so there a call also wakes a task.
fn with_tokio(name: &str, function: &str, input: &RawValue, start: &Start, wasm: &[u8]) -> Result<(), Box<dyn Error>> {
    async fn read(from: &mut (impl tokio::io::AsyncRead + Unpin), room: &mut Vec<u8>) -> std::io::Result<()> {
        let length = from.read_u32_le().await?;
        room.resize(length as usize, 0);
        from.read_exact(room).await.map(|_| ())
    }
    let mut child = tokio::process::Command::new(std::env::current_exe()?);
    child
        .arg(ARGUMENT)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    let mut first = frame(&Start {
        bytes: wasm.len() as u64,
        ..start.clone()
    })?;
    first.extend(wasm);
    let (function, input) = (function.to_owned(), input.to_owned());
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let times = runtime.block_on(async move {
        let work = async move {
            let mut child = child.spawn()?;
            let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            };
            let (mut from, mut room) = (BufReader::new(from), Vec::new());
            to.write_all(&first).await?;
            read(&mut from, &mut room).await?;
            let (all, mut times) = (Instant::now(), Vec::new());
            while all.elapsed() < Duration::from_millis(2_500) && times.len() < 21_000 {
                let begun = Instant::now();
                let mut message = frame(&ToPlugin::Call {
                    function: &function,
                    input: &input,
                })?;
                loop {
                    to.write_all(&message).await?;
                    tokio::time::timeout(VISITOR.own, read(&mut from, &mut room)).await??;
                    match serde_json::from_slice(&room)? {
                        FromPlugin::Ask(question) => {
                            let value = to_raw_value(&site(&serde_json::from_str(question.get())?))?;
                            message = frame(&ToPlugin::Answer(&value))?;
                        }
                        FromPlugin::Done(value) => {
                            black_box(serde_json::from_str::<Value>(value.get())?);
                            break;
                        }
                        other => return Err(std::io::Error::other(format!("{other:?}"))),
                    }
                }
                times.push(begun.elapsed());
            }
            drop(to);
            child.wait().await?;
            Ok(times)
        };
        tokio::spawn(work).await.map_err(std::io::Error::other)?
    })?;
    show("own program, asynchronous server", name, times);
    Ok(())
}

/// The numbers above are small enough to doubt. So: half a million calls, each with another title, each answer looked at,
/// and the time of all together, to compare with a clock outside (`time ./run.sh check`).
pub fn check(small: &[u8]) -> Result<(), Box<dyn Error>> {
    let start = Start {
        walls: walls(),
        no_new_code: true,
        ..Start::default()
    };
    let (mut plugin, ..) = Plugin::start(&start, small, LONG)?;
    println!(
        "The server is program {}, and the plugin's is {}.",
        std::process::id(),
        plugin.number()
    );
    let begun = Instant::now();
    for number in 0..500_000 {
        let input = to_raw_value(&json!({ "title": format!("{number}...") }))?;
        let answer = plugin.call("title", &input, VISITOR, site)??;
        if answer["title"] != format!("{number}…") {
            return Err(format!("{number}: {answer}").into());
        }
    }
    let took = begun.elapsed();
    println!(
        "500,000 calls, all answers right, in {took:?}: {:?} for each",
        took / 500_000
    );
    Ok(())
}

/// What the plugin answers here, for the trial in browsers to compare with.
pub fn answers(small: &[u8], folder: &Path) -> Result<(), Box<dyn Error>> {
    let (mut plugin, ..) = Plugin::start(
        &Start {
            walls: walls(),
            ..Start::default()
        },
        small,
        LONG,
    )?;
    let mut all = Vec::new();
    for (_, function, input) in payloads()? {
        let answer = plugin.call(function, &input, VISITOR, site)??;
        all.push(json!({ "function": function, "input": input, "answer": answer }));
    }
    let question = json!({ "id": 7 });
    std::fs::write(
        folder.join("answers.json"),
        json!({ "calls": all, "site": site(&question) }).to_string(),
    )?;
    println!("answers.json is written");
    Ok(())
}
