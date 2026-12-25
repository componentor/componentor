//! Dates and times as text, in the one form that is stored.

/// A date such as `2026-12-22`, if it's one that exists.
pub(super) fn date(text: &str) -> Option<String> {
    parse_date(text.trim()).map(|_| text.trim().to_owned())
}

/// A date and time in UTC, such as `2026-12-22T09:30:00Z`. Accepts any offset, and leaves out parts of
/// a second. A time without an offset is refused, because it could mean any time zone.
pub(super) fn date_time(text: &str) -> Option<String> {
    let text = text.trim();
    let (date, rest) = (text.get(..10)?, text.get(10..)?);
    let days = parse_date(date)?;
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let start = rest.find(['Z', 'z', '+', '-'])?;
    let (time, offset) = (rest.get(..start)?, rest.get(start..)?);

    let time = match time.split_once('.') {
        Some((time, parts)) if time.len() == 8 && !parts.is_empty() && digits(parts) => time,
        Some(_) => return None,
        None => time,
    };
    let seconds = clock(time.get(..5)?)? * 60
        + match time.get(5..)? {
            "" => 0,
            seconds => two(seconds.strip_prefix(':')?, 60)?,
        };
    let minutes = match offset {
        "Z" | "z" => 0,
        _ => {
            let ahead = clock(offset.get(1..)?)?;
            if offset.starts_with('-') { -ahead } else { ahead }
        }
    };
    let at = days * 86_400 + seconds - minutes * 60;
    let (year, month, day) = civil(at.div_euclid(86_400));
    if !(0..=9999).contains(&year) {
        return None;
    }
    let seconds = at.rem_euclid(86_400);
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    ))
}

fn digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Two digits that make a number below `limit`.
fn two(text: &str, limit: i64) -> Option<i64> {
    if text.len() != 2 || !digits(text) {
        return None;
    }
    text.parse().ok().filter(|number| *number < limit)
}

/// The minutes of `hh:mm`.
fn clock(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    Some(two(hours, 24)? * 60 + two(minutes, 60)?)
}

/// The days since 1970 of `yyyy-mm-dd`.
fn parse_date(text: &str) -> Option<i64> {
    if text.len() != 10 || !text.is_ascii() || text.as_bytes()[4] != b'-' || text.as_bytes()[7] != b'-' {
        return None;
    }
    let year = &text[..4];
    if !digits(year) {
        return None;
    }
    let (year, month, day) = (year.parse().ok()?, two(&text[5..7], 13)?, two(&text[8..], 32)?);
    let days = days(year, month, day);
    // A date that doesn't exist, such as 30 February, comes back as another.
    (month > 0 && day > 0 && civil(days) == (year, month, day)).then_some(days)
}

/// Howard Hinnant's `days_from_civil`: the days since 1970-01-01, in years that start in March.
const fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The way back: year, month and day.
const fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days - era * 146_097;
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + (month <= 2) as i64, month, day)
}

#[cfg(test)]
mod tests {
    use super::{civil, date, date_time, days};

    #[test]
    fn dates_that_exist_are_kept() {
        for good in ["2026-12-22", "2024-02-29", "2000-02-29", "0000-01-01", "9999-12-31"] {
            assert_eq!(date(good).as_deref(), Some(good));
        }
        for bad in [
            "",
            "2026",
            "2026-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "2026-4-3",
            "22.12.2026",
            "+026-12-22",
            "2026-12-22T10:00:00Z",
            "æøå-12-22",
            "2026/12/22",
        ] {
            assert_eq!(date(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn times_become_utc() {
        for (given, stored) in [
            ("2026-12-22T10:00:00Z", "2026-12-22T10:00:00Z"),
            ("2026-12-22 10:00+01:00", "2026-12-22T09:00:00Z"),
            ("2026-12-31T23:30:15.123-01:00", "2027-01-01T00:30:15Z"),
            ("2024-03-01T00:10:00+00:30", "2024-02-29T23:40:00Z"),
        ] {
            assert_eq!(date_time(given).as_deref(), Some(stored), "{given}");
            assert_eq!(date_time(stored).as_deref(), Some(stored), "it's stable");
        }
        for bad in [
            "2026-12-22",
            "2026-12-22T10:00:00",
            "2026-12-22T24:00:00Z",
            "2026-12-22T10:60:00Z",
            "2026-12-22T10:00:60Z",
            "2026-12-22T10Z",
            "2026-12-22T10:00:00.Z",
            "2026-12-22T10:00:00+1",
            "0000-01-01T00:00:00+01:00",
            "9999-12-31T23:59:59-01:00",
            "2026-12-22T10:00:00Zæ",
            "2026-12-22Tæ:00:00Z",
            "2026-12-22T10:00:00+25:00",
        ] {
            assert_eq!(date_time(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn every_day_of_eight_centuries_goes_both_ways() {
        assert_eq!(days(1970, 1, 1), 0);
        let mut last = civil(days(1600, 1, 1) - 1);
        for day in days(1600, 1, 1)..days(2400, 1, 1) {
            let (year, month, date) = civil(day);
            assert_eq!(days(year, month, date), day);
            assert!((year, month, date) > last);
            last = (year, month, date);
        }
    }
}
