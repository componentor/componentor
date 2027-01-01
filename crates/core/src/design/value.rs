//! The values that styles are made of: colors, lengths and the names of tokens.
//!
//! Each is read into its parts and written again from them, so nothing that someone wrote ever gets into the CSS as it
//! was. There's no way to write a function, an address or a variable.

use std::fmt;

/// The units that a length can have, and the most of each, which is far more than anyone needs.
const UNITS: [(&str, f64); 9] = [
    ("px", 5_000.0),
    ("rem", 300.0),
    ("em", 100.0),
    ("%", 1_000.0),
    ("vw", 1_000.0),
    ("vh", 1_000.0),
    ("svh", 1_000.0),
    ("dvh", 1_000.0),
    ("ch", 1_000.0),
];
/// The most characters in the name of a token.
const MAX_NAME: usize = 30;

/// A number with a unit, such as `1.5rem`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    number: f64,
    unit: &'static str,
}

impl Length {
    /// Read one. `0` needs no unit.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        if text == "0" {
            return Some(Self {
                number: 0.0,
                unit: "px",
            });
        }
        let end = text.find(|letter: char| !(letter.is_ascii_digit() || matches!(letter, '.' | '-')))?;
        let (number, unit) = text.split_at(end);
        let (unit, most) = UNITS.into_iter().find(|(one, _)| *one == unit)?;
        let digits = number.strip_prefix('-').unwrap_or(number);
        let is_number = digits.len() <= 12
            && digits.starts_with(|first: char| first.is_ascii_digit() || first == '.')
            && digits.ends_with(|last: char| last.is_ascii_digit());
        let number = is_number.then(|| number.parse::<f64>().ok())??;
        (number.abs() <= most).then(|| Self {
            number: rounded(number),
            unit,
        })
    }

    /// Whether it's less than nothing.
    #[must_use]
    pub fn is_negative(self) -> bool {
        self.number < 0.0
    }

    /// The number, when it's in `rem`.
    pub(super) fn in_rem(self) -> Option<f64> {
        (self.unit == "rem").then_some(self.number)
    }

    /// How many pixels it is, when that doesn't depend on anything around it.
    pub(super) fn in_pixels(self) -> Option<f64> {
        match self.unit {
            "px" => Some(self.number),
            "rem" => Some(self.number * 16.0),
            _ => None,
        }
    }
}

impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.number == 0.0 {
            f.write_str("0")
        } else {
            write!(f, "{}{}", Number(self.number), self.unit)
        }
    }
}

/// A number as in CSS: at most four decimals, and no zero before the point.
pub(crate) struct Number(pub f64);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = rounded(self.0).to_string();
        match text.strip_prefix("-0.") {
            Some(rest) => write!(f, "-.{rest}"),
            None => match text.strip_prefix("0.") {
                Some(rest) => write!(f, ".{rest}"),
                None => f.write_str(&text),
            },
        }
    }
}

/// `number` with at most four decimals. Never minus zero.
pub(crate) fn rounded(number: f64) -> f64 {
    (number * 10_000.0).round() / 10_000.0 + 0.0
}

/// A color of red, green, blue and how much of it covers what is behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color([u8; 4]);

impl Color {
    /// Read one, such as `#0b7`, `#00bb77` or `#00bb7780`.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        let digits: Vec<u8> = digits
            .chars()
            .map(|one| one.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
            .collect::<Option<_>>()?;
        let two = |high: u8, low: u8| high * 16 + low;
        Some(Self(match digits[..] {
            [r, g, b] => [two(r, r), two(g, g), two(b, b), 255],
            [r, g, b, a] => [two(r, r), two(g, g), two(b, b), two(a, a)],
            [r, r2, g, g2, b, b2] => [two(r, r2), two(g, g2), two(b, b2), 255],
            [r, r2, g, g2, b, b2, a, a2] => [two(r, r2), two(g, g2), two(b, b2), two(a, a2)],
            _ => return None,
        }))
    }

    pub(crate) const BLACK: Self = Self([0, 0, 0, 255]);
    pub(crate) const WHITE: Self = Self([255, 255, 255, 255]);

    /// Whether nothing behind it shines through.
    pub(crate) const fn is_opaque(self) -> bool {
        self.0[3] == 255
    }

    /// For the order from dark to light.
    pub(crate) fn lightness(self) -> u32 {
        let [r, g, b, _] = self.0.map(u32::from);
        2_126 * r + 7_152 * g + 722 * b
    }

    /// This color with `part` of another over it, which can be seen through itself. None when this one is seen through.
    pub(crate) fn with_over(self, other: Self, part: f64) -> Option<Self> {
        let Self([r, g, b, a]) = other;
        self.under(Self([r, g, b, 255]), part * f64::from(a) / 255.0)
    }

    /// This color with `part` of another over it, from 0 to 1. None when something behind one of them shines through.
    pub(crate) fn under(self, other: Self, part: f64) -> Option<Self> {
        let (Self([_, _, _, 255]), Self([_, _, _, 255])) = (self, other) else {
            return None;
        };
        let mut mixed = self.0;
        for (one, over) in mixed.iter_mut().zip(other.0).take(3) {
            let sum = f64::from(*one).mul_add(1.0 - part, f64::from(over) * part);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "it's between the two"
            )]
            let byte = sum.round().clamp(0.0, 255.0) as u8;
            *one = byte;
        }
        Some(Self(mixed))
    }

    /// How much two colors differ, from 1 to 21 (WCAG 2.2). None when something behind one of them shines through.
    pub(crate) fn contrast(self, other: Self) -> Option<f64> {
        let light = |Self([r, g, b, a]): Self| {
            let part = |one: u8| {
                let one = f64::from(one) / 255.0;
                if one <= 0.04045 {
                    one / 12.92
                } else {
                    ((one + 0.055) / 1.055).powf(2.4)
                }
            };
            let sum = part(r).mul_add(0.2126, part(g).mul_add(0.7152, part(b) * 0.0722));
            (a == 255).then_some(sum + 0.05)
        };
        let (one, other) = (light(self)?, light(other)?);
        Some(one.max(other) / one.min(other))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        if a == 255 { Ok(()) } else { write!(f, "{a:02x}") }
    }
}

/// The group and the name in `space.8`. `None` for something that can't be the name of a token.
pub(crate) fn token(text: &str) -> Option<(&str, &str)> {
    let (group, name) = text.split_once('.')?;
    let is_group = !group.is_empty() && group.bytes().all(|byte| byte.is_ascii_lowercase());
    (is_group && is_name(name)).then_some((group, name))
}

/// Whether a token can be called this: lowercase letters, digits and hyphens.
pub(crate) fn is_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase() || first.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_a_number_with_a_unit_and_nothing_else() {
        for (text, is) in [
            ("0", "0"),
            ("0px", "0"),
            ("-0rem", "0"),
            ("12px", "12px"),
            ("1.50rem", "1.5rem"),
            (".5em", ".5em"),
            ("-0.25rem", "-.25rem"),
            ("33.33333%", "33.3333%"),
            ("100svh", "100svh"),
        ] {
            assert_eq!(Length::read(text).unwrap().to_string(), is, "{text}");
        }
        for wrong in [
            "",
            "12",
            "px",
            "1..5px",
            "1.px",
            "--1px",
            "1-1px",
            "1e3px",
            "1 px",
            " 1px",
            "1px ",
            "1px;",
            "1PX",
            "99999px",
            "calc(1px)",
            "var(--x)",
            "1px/**/",
            "url(x)",
            "NaNpx",
            "infpx",
            "0000000000000001px",
            "1fr",
        ] {
            assert_eq!(Length::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_color_is_only_its_digits() {
        for (text, is) in [
            ("#0B7", "#00bb77"),
            ("#00bb77", "#00bb77"),
            ("#0008", "#00000088"),
            ("#11223344", "#11223344"),
        ] {
            assert_eq!(Color::read(text).unwrap().to_string(), is);
        }
        for wrong in [
            "",
            "#",
            "red",
            "#12",
            "#12345",
            "#gggggg",
            "#+12",
            "#1234567",
            "rgb(1,2,3)",
            "#123;",
            "#123456789",
        ] {
            assert_eq!(Color::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_token_has_a_group_and_a_name() {
        assert_eq!(token("space.8"), Some(("space", "8")));
        assert_eq!(token("color.on-accent"), Some(("color", "on-accent")));
        for wrong in [
            "space",
            "space.",
            ".8",
            "Space.8",
            "space.8.9",
            "space.a b",
            "space.a)",
            "space.-a",
            "1.5rem;",
        ] {
            assert_eq!(token(wrong), None, "{wrong}");
        }
        assert_eq!(token("1.5rem"), None, "a length is no token");
    }
}
