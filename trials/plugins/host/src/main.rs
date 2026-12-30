//! The trials for docs/decisions/0018-plugins.md. See README.md for how to run them and what they showed.
#![allow(unsafe_code, clippy::cast_precision_loss)]

mod alone;
mod calls;
mod child;
mod costs;
mod engine;
mod memory;
mod parent;
mod refusals;
mod wire;
mod wrong;

use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let trial = arguments.first().map(String::as_str).unwrap_or_default();
    if trial == child::ARGUMENT {
        return Ok(child::run()?);
    }
    if trial == "nothing" {
        return Ok(());
    }
    let folder = PathBuf::from(std::env::var("MADE").unwrap_or_else(|_| "made".into()));
    let small = std::fs::read(folder.join("small.wasm"))?;
    let large = std::fs::read(folder.join("large.wasm"))?;
    if trial == "server-that-ends" {
        return wrong::server_that_ends(&small);
    }
    println!(
        "## {trial}, {} {}, load {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        load()
    );
    match trial {
        "calls" => calls::run(&small)?,
        "check" => calls::check(&small)?,
        "start" => costs::start(&small, &large)?,
        "memory" => costs::memory(&small, &large)?,
        "compile" => costs::compile(&large)?,
        "refusals" => refusals::run(&small)?,
        "limits" => wrong::run(&small)?,
        "answers" => calls::answers(&small, &folder)?,
        _ => return Err("calls, check, start, memory, compile, refusals, limits or answers".into()),
    }
    println!("\nLoad at the end: {}", load());
    Ok(())
}

/// How busy the computer was in the last minute, and how many processors it has.
fn load() -> String {
    let mut load = [0.0; 1];
    // SAFETY: it fills in one number.
    unsafe { libc::getloadavg(load.as_mut_ptr(), 1) };
    let processors = std::thread::available_parallelism().map_or(0, usize::from);
    format!("{:.1} on {processors} processors", load[0])
}

/// The walls that this system has.
fn walls() -> Vec<String> {
    let names: &[&str] = if cfg!(target_os = "linux") {
        &["landlock", "limits", "seccomp"]
    } else {
        &["limits", "sandbox"]
    };
    names.iter().map(|&name| name.to_owned()).collect()
}
