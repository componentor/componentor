//! Numbers, in the one way that every browser reads the same: digits, and at most one point. No `e`, no `+`, and nothing
//! that is too large to be meant.

use std::fmt::Write as _;

/// No drawing is larger than this, however it's written. Browsers begin to lose count long before.
const LARGEST: f64 = 1e9;

/// Read a number as SVG and CSS both know it: `-1`, `.5`, `1e3`. None when there is anything else in it.
pub fn read(text: &str) -> Option<f64> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let known = |char: char| char.is_ascii_digit() || matches!(char, '.' | 'e' | 'E' | '+' | '-');
    if !digits.starts_with(|char: char| char.is_ascii_digit() || char == '.') || !text.chars().all(known) {
        return None;
    }
    let number: f64 = text.parse().ok()?;
    number.is_finite().then(|| number.clamp(-LARGEST, LARGEST))
}

/// The number that a text begins with, and how long it is.
pub fn first(text: &[u8]) -> Option<(f64, usize)> {
    let digits = |from: usize| text[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    let mut end = usize::from(matches!(text.first(), Some(b'+' | b'-')));
    end += digits(end);
    if text.get(end) == Some(&b'.') {
        end += 1;
        end += digits(end);
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let power = digits(end + 1 + sign);
        if power > 0 {
            end += 1 + sign + power;
        }
    }
    let number = read(std::str::from_utf8(&text[..end]).ok()?)?;
    Some((number, end))
}

/// The numbers in a list, with spaces and at most one comma between them. `1-2.5.5` are three. None when anything else is
/// there.
pub fn list(text: &str) -> Option<Vec<f64>> {
    let mut rest = text.trim_matches(is_space);
    let mut numbers = Vec::new();
    while !rest.is_empty() {
        let (number, length) = first(rest.as_bytes())?;
        numbers.push(number);
        rest = rest[length..].trim_start_matches(is_space);
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start_matches(is_space);
            if rest.is_empty() {
                return None;
            }
        }
    }
    Some(numbers)
}

pub const fn is_space(char: char) -> bool {
    matches!(char, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// Browsers calculate with 32 bits, so more digits than those need say nothing. Reading what is written here gives the
/// same text again.
pub fn write(text: &mut String, number: f64) {
    #[allow(clippy::cast_possible_truncation)] // It's rounded on purpose.
    let number = number.clamp(-LARGEST, LARGEST) as f32;
    // A number so small would only be a long row of zeros.
    if number.is_nan() || number.abs() < 1e-9 {
        text.push('0');
        return;
    }
    let start = text.len();
    let _ = write!(text, "{number}");
    for (long, short) in [("0.", "."), ("-0.", "-.")] {
        if text[start..].starts_with(long) {
            text.replace_range(start..start + long.len(), short);
        }
    }
}

pub fn written(number: f64) -> String {
    let mut text = String::new();
    write(&mut text, number);
    text
}

/// Several, with a space between them where one is needed.
pub fn write_list(text: &mut String, numbers: &[f64]) {
    for (at, number) in numbers.iter().enumerate() {
        if at > 0 {
            text.push(' ');
        }
        write(text, *number);
    }
}

pub fn written_list(numbers: &[f64]) -> String {
    let mut text = String::new();
    write_list(&mut text, numbers);
    text
}

#[cfg(test)]
mod tests {
    use super::{list, read, written, written_list};

    #[test]
    fn a_number_is_written_in_one_way() {
        for (text, expected) in [
            ("1", "1"),
            ("+1.50", "1.5"),
            ("-0.25", "-.25"),
            (".5", ".5"),
            ("1e3", "1000"),
            ("1E-3", ".001"),
            ("1e-30", "0"),
            ("-0", "0"),
            ("1e99", "1000000000"),
            ("0.30000000000000004", ".3"),
        ] {
            let number = written(read(text).unwrap());
            assert_eq!(number, expected, "{text}");
            assert_eq!(written(read(&number).unwrap()), number);
        }
        for text in ["", "+", ".", "1px", "nan", "inf", "0x1", "1 2", "1e999x", "--1", "e5"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn a_list_is_read_as_a_whole_or_not_at_all() {
        assert_eq!(written_list(&list(" 1, 2\n3 -4-5.5.5 ").unwrap()), "1 2 3 -4 -5.5 .5");
        assert_eq!(list(" "), Some(vec![]));
        for text in ["1,,2", ",1", "1,", "1 x"] {
            assert_eq!(list(text), None, "{text}");
        }
    }
}
