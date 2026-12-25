//! `componentor`, and its short form `com`: the command-line tool for working on Componentor.
//!
//! Each command has a module of its own. To add one, give it a variant in [`args::Command`], a
//! line in [`args::HELP`] and an arm in `run` below.
#![forbid(unsafe_code)]

mod args;
mod checkout;
mod dev;

use std::error::Error;
use std::process::ExitCode;

use args::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Run the command line this process was started with.
pub fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("componentor: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    match args::parse(std::env::args().skip(1))? {
        Command::Help => print!("{}", args::HELP),
        Command::Version => println!("componentor {}", env!("CARGO_PKG_VERSION")),
        Command::Dev { app, port } => dev::run(&checkout::current()?, app, port)?,
    }
    Ok(())
}
