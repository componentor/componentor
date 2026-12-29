//! Answers the questions of the builder outside a browser: one on each line, and one answer on each line. A test
//! compares them with those from a browser, byte for byte (record 0005, decision 15).

use std::io::{BufRead as _, Write as _};

use componentor_platform_browser::builder::Builder;

fn main() -> std::io::Result<()> {
    let mut builder = Builder::default();
    let mut answers = std::io::stdout().lock();
    for question in std::io::stdin().lock().lines() {
        writeln!(answers, "{}", builder.answer(question?.as_bytes()))?;
    }
    Ok(())
}
