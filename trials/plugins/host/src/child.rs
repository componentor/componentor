//! The program that a plugin runs in. The server starts itself again as this.

use std::io::{self, Read, Write as _};
use std::time::{Duration, Instant};

use serde_json::value::RawValue;
use wasmtime::{Error, Module};

use crate::engine::{Clock, LONGEST, Runner, check, engine};
use crate::wire::{FromPlugin, Memory, Start, ToPlugin, read, write};
use crate::{alone, memory};

pub const ARGUMENT: &str = "plugin-program";

#[allow(clippy::cast_possible_truncation)] // Microseconds.
fn since(begun: Instant) -> u64 {
    begun.elapsed().as_micros() as u64
}

fn text(bytes: &[u8]) -> wasmtime::Result<&RawValue> {
    serde_json::from_slice(bytes).map_err(|error| Error::msg(format!("not JSON: {error}")))
}

pub fn run() -> io::Result<()> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let mut room = Vec::new();
    let start: Start = serde_json::from_slice(read(&mut input, &mut room, LONGEST)?)?;
    let gauge = memory::Gauge::new();
    // SAFETY: it only sets a flag. While memory is measured, the numbers must be readable.
    #[cfg(target_os = "linux")]
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
    let step = |name: &str, begun: Instant, input: &mut io::StdinLock, output: &mut io::StdoutLock| -> io::Result<()> {
        if start.in_steps {
            let took = since(begun);
            let memory: Memory = gauge.read();
            write(
                output,
                &FromPlugin::Step {
                    name: name.to_owned(),
                    took,
                    memory,
                },
            )?;
            let mut room = Vec::new();
            read(input, &mut room, LONGEST)?;
        }
        Ok(())
    };
    step("started, no engine yet", Instant::now(), &mut input, &mut output)?;

    // Our own code, before anything of the plugin's is here. The clock is a thread, and the walls refuse new threads.
    // Landlock is for each thread, so it comes before the clock. The other walls are for the whole program.
    let begun = Instant::now();
    let engine = engine(&start.engine).map_err(io::Error::other)?;
    let (first, rest): (Vec<_>, Vec<_>) = start.walls.iter().cloned().partition(|wall| wall == "landlock");
    let mut walls = alone::shut_in(&first, start.refusing_kills);
    let clock = start.engine.own_time.map(|_| Clock::start(&engine)).transpose()?;
    if let Some(most) = start.memory {
        walls.push(("memory".to_owned(), format!("{:?}", alone::memory(most))));
    }
    walls.extend(alone::shut_in(&rest, start.refusing_kills));
    step("engine and walls", begun, &mut input, &mut output)?;
    if let Some(attempts) = &start.attempts {
        write(&mut output, &FromPlugin::Walls(walls))?;
        write(&mut output, &FromPlugin::Attempted(alone::attempt(attempts)))?;
    }
    if let Some(taken_over) = &start.taken_over {
        return play(taken_over, &mut input, &mut output);
    }

    let mut wasm = Vec::new();
    input.by_ref().take(start.bytes).read_to_end(&mut wasm)?;
    let begun = Instant::now();
    let module = if start.is_compiled {
        // SAFETY: a program like this one made it from the same plugin. If the plugin had taken that one over, it could
        // be anything, and it still only gets what this program has: nothing.
        unsafe { Module::deserialize(&engine, &wasm) }
    } else {
        check(&wasm, start.engine.function).and_then(|()| Module::from_binary(&engine, &wasm))
    };
    let took = since(begun);
    let module = match module {
        Ok(module) => module,
        Err(error) => return write(&mut output, &FromPlugin::Failed(format!("{error:?}"))),
    };
    drop(wasm);
    let compiled = if start.give_compiled {
        module.serialize().map_err(io::Error::other)?
    } else {
        Vec::new()
    };
    let runner = Runner::new(&engine, module, &start.engine, clock).map_err(io::Error::other)?;
    #[cfg(target_os = "linux")]
    if start.no_new_code {
        alone::no_new_code(start.refusing_kills).map_err(io::Error::other)?;
    }
    step("plugin ready", begun, &mut input, &mut output)?;
    if start.in_steps {
        memory::give_back();
        step("plugin ready, free memory given back", begun, &mut input, &mut output)?;
    }
    write(
        &mut output,
        &FromPlugin::Ready {
            took,
            bytes: compiled.len() as u64,
        },
    )?;
    output.write_all(&compiled)?;
    output.flush()?;
    drop(compiled);

    let mut calls = 0;
    loop {
        // The server is gone, or wants this program to end.
        let Ok(message) = read(&mut input, &mut room, 64 * LONGEST) else {
            return Ok(());
        };
        let request = match serde_json::from_slice(message)? {
            ToPlugin::Call { function, input } => serde_json::to_vec(&Request { function, input })?,
            ToPlugin::Go => {
                step(&format!("after {calls} calls"), Instant::now(), &mut input, &mut output)?;
                continue;
            }
            ToPlugin::Answer(_) => return Err(io::ErrorKind::InvalidData.into()),
        };
        calls += 1;
        let mut answer_room = Vec::new();
        let answer = runner.call(&request, |question| {
            write(&mut output, &FromPlugin::Ask(text(question)?))?;
            match serde_json::from_slice(read(&mut input, &mut answer_room, 64 * LONGEST)?)
                .map_err(|error| Error::msg(error.to_string()))?
            {
                ToPlugin::Answer(answer) => Ok(answer.get().as_bytes().to_vec()),
                _ => Err(Error::msg("not an answer")),
            }
        });
        match answer
            .as_deref()
            .map_err(|error| format!("{error:?}"))
            .and_then(|answer| text(answer).map_err(|error| error.to_string()))
        {
            Ok(answer) => write(&mut output, &FromPlugin::Done(answer))?,
            Err(error) => write(&mut output, &FromPlugin::Failed(error))?,
        }
    }
}

#[derive(serde::Serialize)]
pub struct Request<'a> {
    pub function: &'a str,
    pub input: &'a RawValue,
}

/// What a program can do to the server when a plugin has full control of it.
fn play(taken_over: &str, input: &mut io::StdinLock, output: &mut io::StdoutLock) -> io::Result<()> {
    write(output, &FromPlugin::Ready { took: 0, bytes: 0 })?;
    let mut room = Vec::new();
    if taken_over != "never reads" {
        read(input, &mut room, 64 * LONGEST)?;
    }
    match taken_over {
        // Not harmful: what the pipe and the two programs take, without a plugin.
        "echo" => loop {
            if let ToPlugin::Call { input, .. } = serde_json::from_slice(&room)? {
                write(output, &FromPlugin::Done(input))?;
            }
            if read(input, &mut room, 64 * LONGEST).is_err() {
                return Ok(());
            }
        },
        "says that 4 GB come" => output.write_all(&[0xff; 4])?,
        "writes half an answer" => output.write_all(&[100, 0, 0, 0, b'{'])?,
        "writes no JSON" => output.write_all(b"\x03\0\0\0\xff\xfe\xfd")?,
        "writes JSON of 900,000 brackets" => {
            output.write_all(&900_009_u32.to_le_bytes())?;
            output.write_all(b"{\"Done\":")?;
            output.write_all(&vec![b'['; 900_001])?;
        }
        "asks without end" => loop {
            write(output, &FromPlugin::Ask(text(b"1").map_err(io::Error::other)?))?;
        },
        "answers twice" => {
            let answer = text(b"{\"title\":\"for somebody else\"}").map_err(io::Error::other)?;
            write(output, &FromPlugin::Done(answer))?;
            write(output, &FromPlugin::Done(answer))?;
        }
        "ends" => return Ok(()),
        "breaks down" => std::process::abort(),
        "takes 4 GB" => {
            output.flush()?;
            let mut all = Vec::new();
            for _ in 0..4096 {
                all.push(std::hint::black_box(vec![1_u8; 1 << 20]));
            }
        }
        // "says nothing", "never reads"
        _ => {}
    }
    output.flush()?;
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}
