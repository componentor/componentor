use std::fmt;
use std::str::FromStr;

/// A version of the program, such as `1.4.2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Release {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Release {
    /// Reads three numbers with dots between them. `None` for anything else.
    pub(crate) const fn read(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut numbers = [0_u32; 3];
        let (mut part, mut digits, mut index) = (0, 0, 0);
        while index < bytes.len() {
            match bytes[index] {
                digit @ b'0'..=b'9' if digits < 9 => {
                    numbers[part] = numbers[part] * 10 + (digit - b'0') as u32;
                    digits += 1;
                }
                b'.' if digits > 0 && part < 2 => {
                    part += 1;
                    digits = 0;
                }
                _ => return None,
            }
            index += 1;
        }
        if part != 2 || digits == 0 {
            return None;
        }
        Some(Self {
            major: numbers[0],
            minor: numbers[1],
            patch: numbers[2],
        })
    }

    /// For releases written in the code, where a mistake stops the build.
    pub(crate) const fn written(text: &str) -> Self {
        match Self::read(text) {
            Some(release) => release,
            None => panic!("a release is three numbers, such as \"1.4.0\""),
        }
    }

    /// Whether the two differ at most in their last number, so that going from one to the other is a patch.
    #[must_use]
    pub const fn is_same_minor(self, other: Self) -> bool {
        self.major == other.major && self.minor == other.minor
    }

    /// Whether it begins a minor or a major version: its last number is 0. Only these may change the database.
    #[must_use]
    pub const fn may_change_the_database(self) -> bool {
        self.patch == 0
    }

    /// The first two numbers, such as `1.4`.
    #[must_use]
    pub fn minor(self) -> String {
        format!("{}.{}", self.major, self.minor)
    }

    pub(crate) const fn is_before(self, other: Self) -> bool {
        if self.major != other.major {
            return self.major < other.major;
        }
        if self.minor != other.minor {
            return self.minor < other.minor;
        }
        self.patch < other.patch
    }

    /// The oldest release that still works after this one has changed the database, by the rule "add
    /// first, remove later": the minor release before it. Which minor came before a new major can't be
    /// known here, so there it's the major itself.
    pub(crate) const fn usable_from(self) -> Self {
        Self {
            major: self.major,
            minor: self.minor.saturating_sub(1),
            patch: 0,
        }
    }
}

impl fmt::Display for Release {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for Release {
    type Err = laravel::Error;

    fn from_str(text: &str) -> laravel::Result<Self> {
        Self::read(text).ok_or_else(|| {
            laravel::Error::msg(format!("`{text}` isn't a release. Write three numbers, such as 1.4.0."))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_three_numbers() {
        assert_eq!("1.40.2".parse::<Release>().unwrap().to_string(), "1.40.2");
        for wrong in [
            "",
            "1",
            "1.4",
            "1.4.",
            ".1.4",
            "1..4",
            "1.4.0.1",
            "1.4.0-beta",
            "v1.4.0",
            "1.4.9999999999",
        ] {
            assert!(wrong.parse::<Release>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn releases_are_in_number_order() {
        let ordered = ["0.1.0", "0.1.9", "0.1.10", "0.2.0", "0.10.0", "1.0.0"].map(Release::written);
        for (index, one) in ordered.iter().enumerate() {
            for (other_index, other) in ordered.iter().enumerate() {
                assert_eq!(one.is_before(*other), index < other_index);
                assert_eq!(one < other, index < other_index);
            }
        }
    }

    #[test]
    fn the_minor_release_before_can_still_be_used() {
        for (release, usable_from) in [
            ("1.5.0", "1.4.0"),
            ("1.5.3", "1.4.0"),
            ("2.0.0", "2.0.0"),
            ("0.1.0", "0.0.0"),
        ] {
            assert_eq!(Release::written(release).usable_from(), Release::written(usable_from));
        }
    }
}
