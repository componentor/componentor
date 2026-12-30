//! The email as a mail server gets it (RFC 5322, 2045 and 2047). Everything in it is ASCII, whatever language it's in.

use std::fmt::Write as _;
use std::time::SystemTime;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::{Address, Checked};

/// A line of a text has at most 76 characters, with the `=` that says that it goes on.
const LONGEST_LINE: usize = 75;
/// What fits in one encoded word of 75 characters, in bytes.
const LONGEST_WORD: usize = 45;

pub fn write(message: &Checked, domain: &str, now: SystemTime) -> String {
    // Nobody can have written this in a text: there, `=` only comes before two digits or the end of a line.
    let boundary = format!("=_{}", message.id);
    let mut email = String::with_capacity(message.text.len() * 2 + message.html.as_ref().map_or(0, String::len) * 2);
    let mut line = |name: &str, value: &str| {
        let _ = write!(email, "{name}: {value}\r\n");
    };
    // The same at each try, so that a program that reads email can see that it's the same one.
    line("Message-ID", &format!("<{}@{domain}>", message.id));
    line("Date", &date(now));
    line("From", &address(&message.from));
    line("To", &address(&message.to));
    if let Some(reply_to) = &message.reply_to {
        line("Reply-To", &address(reply_to));
    }
    line("Subject", &text(&message.subject));
    line("MIME-Version", "1.0");
    let part = |kind: &str, text: &str| {
        let text = quoted_printable(text);
        format!("Content-Type: {kind}; charset=\"utf-8\"\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n{text}")
    };
    let Some(html) = &message.html else {
        email.push_str(&part("text/plain", &message.text));
        return email;
    };
    line(
        "Content-Type",
        &format!("multipart/alternative;\r\n boundary=\"{boundary}\""),
    );
    // The best one comes last.
    for one in [part("text/plain", &message.text), part("text/html", html)] {
        let _ = write!(email, "\r\n--{boundary}\r\n{one}\r\n");
    }
    let _ = write!(email, "--{boundary}--\r\n");
    email
}

/// Its fields are checked: the address is ASCII, and the name has no line break.
fn address(address: &Address) -> String {
    let Some(name) = &address.name else {
        return format!("<{}>", address.email);
    };
    let name = if is_plain(name) {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        encoded(name)
    };
    format!("{name}\r\n <{}>", address.email)
}

fn text(text: &str) -> String {
    if is_plain(text) { text.to_owned() } else { encoded(text) }
}

/// It fits on one line as it is, and can't be read as something encoded.
fn is_plain(text: &str) -> bool {
    text.is_ascii() && text.len() <= 60 && !text.contains("=?")
}

fn encoded(text: &str) -> String {
    let mut words: Vec<String> = vec![String::new()];
    for letter in text.chars() {
        let last = words.len() - 1;
        if words[last].len() + letter.len_utf8() > LONGEST_WORD {
            words.push(letter.to_string());
        } else {
            words[last].push(letter);
        }
    }
    let words: Vec<_> = words
        .iter()
        .map(|word| format!("=?utf-8?B?{}?=", STANDARD.encode(word)))
        .collect();
    words.join("\r\n ")
}

fn quoted_printable(text: &str) -> String {
    let mut all = String::with_capacity(text.len() + text.len() / 4);
    // Every kind of line end becomes the right one.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    for (number, line) in text.split('\n').enumerate() {
        if number > 0 {
            all.push_str("\r\n");
        }
        let mut width = 0;
        let bytes = line.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            // A space at the end of a line could get lost on the way.
            let is_last = at + 1 == bytes.len();
            let is_plain = matches!(byte, b'!'..=b'<' | b'>'..=b'~') || (matches!(byte, b' ' | b'\t') && !is_last);
            let needs = if is_plain { 1 } else { 3 };
            if width + needs > LONGEST_LINE {
                all.push_str("=\r\n");
                width = 0;
            }
            width += needs;
            if is_plain {
                all.push(char::from(*byte));
            } else {
                let _ = write!(all, "={byte:02X}");
            }
        }
    }
    all
}

/// Such as `Mon, 28 Dec 2026 16:09:00 +0000`.
fn date(now: SystemTime) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // Years that begin in March have the day that comes and goes at their end.
    let since = days + 719_468;
    let (era, day) = (since / 146_097, since % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = (month + 2) % 12;
    let year = era * 400 + year + u64::from(month < 2);
    let name = |names: &[&'static str], at: u64| names.get(usize::try_from(at).unwrap_or(0)).copied().unwrap_or("Jan");
    format!(
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} +0000",
        name(&DAYS, days % 7),
        name(&MONTHS, month),
        time / 3600,
        time / 60 % 60,
        time % 60,
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_text_in_any_language_becomes_short_lines_of_ascii() {
        for (from, to) in [
            ("a = b\nc \r\nd", "a =3D b\r\nc=20\r\nd"),
            ("Blåbær\r.", "Bl=C3=A5b=C3=A6r\r\n."),
            ("", ""),
        ] {
            assert_eq!(quoted_printable(from), to);
        }
        for long in ["a".repeat(500), "例え ".repeat(100)] {
            let written = quoted_printable(&long);
            assert!(written.is_ascii() && written.lines().all(|line| line.len() <= 76));
            let mut bytes = Vec::new();
            let mut left = written.replace("=\r\n", "").into_bytes().into_iter();
            while let Some(byte) = left.next() {
                bytes.push(match byte {
                    b'=' => {
                        let digits: String = left.by_ref().take(2).map(char::from).collect();
                        u8::from_str_radix(&digits, 16).unwrap()
                    }
                    byte => byte,
                });
            }
            assert_eq!(String::from_utf8(bytes).unwrap(), long);
        }
    }

    #[test]
    fn headers_have_no_more_than_they_should() {
        assert_eq!(text("Hello, Ann"), "Hello, Ann");
        assert_eq!(text("Hør"), "=?utf-8?B?SMO4cg==?=");
        assert_eq!(text("=?utf-8?Q?x?="), "=?utf-8?B?PT91dGYtOD9RP3g/PQ==?=");
        let long = text(&"例".repeat(500));
        assert!(
            long.split("\r\n ")
                .all(|word| word.len() <= 75 && word.starts_with("=?utf-8?B?"))
        );
        let named = |name: &str| address(&Address::named("ann@example.org", name));
        assert_eq!(
            named(r#"Ann "the" B\"#),
            "\"Ann \\\"the\\\" B\\\\\"\r\n <ann@example.org>"
        );
        assert_eq!(named("Ånn"), "=?utf-8?B?w4Vubg==?=\r\n <ann@example.org>");
    }

    #[test]
    fn the_date_is_the_right_one() {
        for (seconds, expected) in [
            (0, "Thu, 01 Jan 1970 00:00:00 +0000"),
            (951_782_399, "Mon, 28 Feb 2000 23:59:59 +0000"),
            (951_782_400, "Tue, 29 Feb 2000 00:00:00 +0000"),
            (1_798_474_140, "Mon, 28 Dec 2026 16:09:00 +0000"),
            (4_107_542_400, "Mon, 01 Mar 2100 00:00:00 +0000"),
        ] {
            assert_eq!(date(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)), expected);
        }
    }
}
