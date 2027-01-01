//! Days, out of milliseconds since 1970. The other way is [`crate::product::moment`].

use crate::words::Words;

pub const DAY: i64 = 24 * 3_600_000;

/// The year, the month from 1 and the day from 1, in the time of the world.
fn day_of(millis: i64) -> (i64, i64, i64) {
    let days = millis.div_euclid(DAY) + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    // The year begins in March here, so that the day that isn't always there is the last one.
    let march = (5 * of_year + 2) / 153;
    let of_month = of_year - (153 * march + 2) / 5 + 1;
    let month = (march + 2) % 12 + 1;
    (year + era * 400 + i64::from(month < 3), month, of_month)
}

/// `31 December 2026`.
pub fn date(millis: i64, language: &str) -> String {
    const EN: &str = "January February March April May June July August September October November December";
    const NB: &str = "januar februar mars april mai juni juli august september oktober november desember";
    let (year, month, day) = day_of(millis);
    let is_nb = Words::of(language).has_comma;
    let mut names = if is_nb { NB } else { EN }.split(' ');
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|place| names.nth(place))
        .unwrap_or_default();
    let point = if is_nb { "." } else { "" };
    format!("{day}{point} {name} {year}")
}

/// `2026-12-31`, as a field for a day has it.
pub fn day(millis: i64) -> String {
    let (year, month, day) = day_of(millis);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `2026-12-31T23:59:00Z`, as programs read it.
pub fn iso(millis: i64) -> String {
    let seconds = millis.rem_euclid(DAY) / 1_000;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        day(millis),
        seconds / 3_600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_as_people_and_programs_read_it() {
        for (text, en) in [
            ("1970-01-01T00:00:00Z", "1 January 1970"),
            ("2024-02-29T23:59:59Z", "29 February 2024"),
            ("2026-12-31T12:00:00Z", "31 December 2026"),
            ("2027-03-01T00:00:00Z", "1 March 2027"),
        ] {
            let at = crate::product::moment(text).unwrap();
            assert_eq!((date(at, "en"), iso(at)), (en.to_owned(), text.to_owned()));
        }
        assert_eq!((date(0, "nb"), day(0)), ("1. januar 1970".into(), "1970-01-01".into()));
    }
}
