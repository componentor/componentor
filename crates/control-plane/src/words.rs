//! Longer texts that people write to each other here: a reason, an answer and an appeal.

use crate::sign_in::many_lines;

/// The most characters in a reason or an answer from staff.
pub const LONGEST_REASON: usize = 2000;

/// The most characters in what someone writes to explain, or in an appeal.
pub const LONGEST_APPEAL: usize = 5000;

/// Why a text can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unusable {
    /// There's nothing in it that can be seen.
    Empty,
    TooLong,
}

/// A text as we store it: without characters that can't be seen, and with its lines.
pub fn words(text: &str, most: usize) -> Result<String, Unusable> {
    let text = many_lines(text);
    if text.is_empty() {
        return Err(Unusable::Empty);
    }
    if text.chars().count() > most {
        return Err(Unusable::TooLong);
    }
    Ok(text)
}
