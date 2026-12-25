//! Colors, all written as sRGB: a name, `#rrggbb`, or `rgba(…)` when something shows through. Every browser reads those,
//! so there is none that takes another color, or another pattern, from around the part.

use super::css::Token;
use super::lists::COLORS;
use super::number;
use super::value::{degrees, inside};

pub fn read(tokens: &[Token]) -> Option<String> {
    let (channels, alpha) = match tokens {
        [Token::Word(word)] => {
            let word = word.to_ascii_lowercase();
            return match word.as_str() {
                "currentcolor" => Some("currentColor".to_owned()),
                "transparent" => Some("rgba(0,0,0,0)".to_owned()),
                _ => COLORS.binary_search(&word.as_str()).is_ok().then_some(word),
            };
        }
        [Token::Hash(digits)] => hash(digits)?,
        [Token::Function(name), rest @ ..] => {
            let mut rest = rest;
            let values = inside(&mut rest)?;
            if !rest.is_empty() {
                return None;
            }
            function(name, values)?
        }
        _ => return None,
    };
    // Browsers round to 8 bits too.
    let [red, green, blue] = channels.map(|channel| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // It's between 0 and 255.
        let byte = (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    });
    if alpha >= 1.0 {
        return Some(format!("#{red:02x}{green:02x}{blue:02x}"));
    }
    let alpha = (alpha.max(0.0) * 1e4).round() / 1e4;
    Some(format!("rgba({red},{green},{blue},{})", number::written(alpha)))
}

type Color = ([f64; 3], f64);

fn hash(digits: &str) -> Option<Color> {
    let digits: Vec<f64> = digits
        .chars()
        .map(|char| char.to_digit(16).map(f64::from))
        .collect::<Option<_>>()?;
    let of = |values: Vec<f64>| {
        let alpha = values.get(3).copied().unwrap_or(1.0);
        ([values[0], values[1], values[2]], alpha)
    };
    match digits.len() {
        3 | 4 => Some(of(digits.iter().map(|digit| digit / 15.0).collect())),
        6 | 8 => Some(of(digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| (two[0] * 16.0 + two[1]) / 255.0)
            .collect())),
        _ => None,
    }
}

/// A number in a color.
#[derive(Clone, Copy)]
enum Value {
    Number(f64),
    /// Between 0 and 1.
    Percent(f64),
    Angle(f64),
}

impl Value {
    fn new(token: &Token) -> Option<Self> {
        if matches!(token, Token::Word(word) if word.eq_ignore_ascii_case("none")) {
            return Some(Self::Number(0.0));
        }
        let Token::Number(text) = token else { return None };
        if let Some(percent) = text.strip_suffix('%') {
            return Some(Self::Percent(number::read(percent)? / 100.0));
        }
        number::read(text)
            .map(Self::Number)
            .or_else(|| degrees(token).map(Self::Angle))
    }

    /// As a number, where 100% is `whole`.
    const fn of(self, whole: f64) -> Option<f64> {
        match self {
            Self::Number(number) => Some(number),
            Self::Percent(part) => Some(part * whole),
            Self::Angle(_) => None,
        }
    }

    const fn angle(self) -> Option<f64> {
        match self {
            Self::Number(angle) | Self::Angle(angle) => Some(angle),
            Self::Percent(_) => None,
        }
    }
}

fn function(name: &str, tokens: &[Token]) -> Option<Color> {
    let mut tokens = tokens.iter().filter(|token| **token != Token::Space).peekable();
    let space = if name == "color" {
        let Token::Word(space) = tokens.next()? else {
            return None;
        };
        Some(space.to_ascii_lowercase())
    } else {
        None
    };
    // `1, 2, 3, .5` or `1 2 3 / .5`.
    let mut values = Vec::new();
    let mut commas = 0;
    while let Some(token) = tokens.next() {
        values.push(Value::new(token)?);
        match tokens.peek() {
            Some(Token::Sign(',')) => {
                commas += 1;
                tokens.next();
                tokens.peek()?;
            }
            Some(Token::Sign('/')) if values.len() == 3 => {
                tokens.next();
            }
            // Browsers don't take `rgb(1 2 3 .5)`.
            Some(_) if values.len() == 3 && commas == 0 => return None,
            _ => {}
        }
    }
    let may_have_commas = matches!(name, "rgb" | "rgba" | "hsl" | "hsla");
    if commas != 0 && (!may_have_commas || commas != values.len() - 1) {
        return None;
    }
    mixed(name, space.as_deref(), &values)
}

fn mixed(name: &str, space: Option<&str>, values: &[Value]) -> Option<Color> {
    let (first, second, third, alpha) = match values {
        [first, second, third] => (*first, *second, *third, 1.0),
        [first, second, third, alpha] => (*first, *second, *third, alpha.of(1.0)?.clamp(0.0, 1.0)),
        _ => return None,
    };
    let channels = match name {
        "rgb" | "rgba" => [
            first.of(255.0)? / 255.0,
            second.of(255.0)? / 255.0,
            third.of(255.0)? / 255.0,
        ],
        "hsl" | "hsla" => {
            let (saturation, light) = (second.of(100.0)? / 100.0, third.of(100.0)? / 100.0);
            let (saturation, light) = (saturation.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
            hue(first.angle()?).map(|pure| light + saturation * light.min(1.0 - light) * (2.0 * pure - 1.0))
        }
        "hwb" => {
            let (white, black) = (second.of(100.0)?.max(0.0) / 100.0, third.of(100.0)?.max(0.0) / 100.0);
            let all = white + black;
            if all >= 1.0 {
                [white / all; 3]
            } else {
                hue(first.angle()?).map(|pure| pure * (1.0 - all) + white)
            }
        }
        "oklab" => oklab(first.of(1.0)?, second.of(0.4)?, third.of(0.4)?),
        "oklch" => {
            let (chroma, angle) = (second.of(0.4)?, third.angle()?.to_radians());
            oklab(first.of(1.0)?, chroma * angle.cos(), chroma * angle.sin())
        }
        "lab" => lab(first.of(100.0)?, second.of(125.0)?, third.of(125.0)?),
        "lch" => {
            let (chroma, angle) = (second.of(150.0)?, third.angle()?.to_radians());
            lab(first.of(100.0)?, chroma * angle.cos(), chroma * angle.sin())
        }
        "color" => {
            let channels = [first.of(1.0)?, second.of(1.0)?, third.of(1.0)?];
            match space? {
                "srgb" => channels,
                "srgb-linear" => channels.map(curved),
                "display-p3" => {
                    let [red, green, blue] = channels.map(straight);
                    [
                        1.224_94 * red - 0.224_94 * green,
                        -0.042_057 * red + 1.042_057 * green,
                        -0.019_638 * red - 0.078_636 * green + 1.098_274 * blue,
                    ]
                    .map(curved)
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((channels, alpha))
}

/// The pure color at an angle.
fn hue(angle: f64) -> [f64; 3] {
    let sixth = angle.rem_euclid(360.0) / 60.0;
    [
        ((sixth - 3.0).abs() - 1.0).clamp(0.0, 1.0),
        (2.0 - (sixth - 2.0).abs()).clamp(0.0, 1.0),
        (2.0 - (sixth - 4.0).abs()).clamp(0.0, 1.0),
    ]
}

/// From how much light there is to the number for it, and back.
fn curved(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

fn straight(number: f64) -> f64 {
    if number <= 0.040_45 {
        number / 12.92
    } else {
        ((number + 0.055) / 1.055).powf(2.4)
    }
}

fn oklab(light: f64, a: f64, b: f64) -> [f64; 3] {
    let long = (light + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let middle = (light - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let short = (light - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * long - 3.307_711_591_3 * middle + 0.230_969_929_2 * short,
        -1.268_438_004_6 * long + 2.609_757_401_1 * middle - 0.341_319_396_5 * short,
        -0.004_196_086_3 * long - 0.703_418_614_7 * middle + 1.707_614_701 * short,
    ]
    .map(curved)
}

fn lab(light: f64, a: f64, b: f64) -> [f64; 3] {
    let y = (light + 16.0) / 116.0;
    let from = |value: f64| {
        let cube = value.powi(3);
        if cube > 216.0 / 24_389.0 {
            cube
        } else {
            (116.0 * value - 16.0) * 27.0 / 24_389.0
        }
    };
    // The white of paper (D50), and what it is on a screen.
    let (x, y, z) = (from(y + a / 500.0) * 0.964_22, from(y), from(y - b / 200.0) * 0.825_21);
    [
        3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z,
        -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454 * z,
        0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z,
    ]
    .map(curved)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::read;
    use crate::clock::Clock;
    use crate::svg::css::tokens;
    use crate::svg::work::Work;

    fn color(text: &str) -> Option<String> {
        read(&tokens(text, &mut Work::new(Clock::new(Duration::MAX))).unwrap())
    }

    #[test]
    fn every_way_to_write_a_color_becomes_one() {
        for (text, expected) in [
            ("Red", "red"),
            ("currentcolor", "currentColor"),
            ("#FFF", "#ffffff"),
            ("#1234", "rgba(17,34,51,.2667)"),
            ("#11223380", "rgba(17,34,51,.502)"),
            ("rgb( 1, 2 ,3 )", "#010203"),
            ("rgb(100%,50%,0%)", "#ff8000"),
            ("rgba(1,2,3,0.5)", "rgba(1,2,3,.5)"),
            ("rgb(1 2 3 / 50%)", "rgba(1,2,3,.5)"),
            ("rgb(300,-5,0)", "#ff0000"),
            ("hsl(120, 100%, 50%)", "#00ff00"),
            ("hsl(210deg 50% 40%)", "#336699"),
            ("hwb(0 20% 20%)", "#cc3333"),
            ("oklch(62.8% 0.2577 29.23)", "#ff0000"),
            ("oklab(1 0 0)", "#ffffff"),
            ("lab(100 0 0)", "#ffffff"),
            ("lch(54.29 106.84 40.86)", "#ff0000"),
            ("color(display-p3 1 1 1)", "#ffffff"),
            ("color(srgb 1 0 0 / .5)", "rgba(255,0,0,.5)"),
        ] {
            let read = color(text);
            assert_eq!(read.as_deref(), Some(expected), "{text}");
            assert_eq!(color(expected), read);
        }
        for text in [
            "",
            "redd",
            "#12345",
            "#xyz",
            "rgb(1)",
            "rgb(1,2)",
            "rgb(1,2,3,4,5)",
            "rgb(1,2 3)",
            "rgb(1 2 3 .5)",
            "rgb(1,2,3,)",
            "rgb(a,b,c)",
            "rgb(1px,2,3)",
            "color(xyz 1 1 1)",
            "color(1 1 1)",
            "lab(1,2,3)",
            "red red",
            "rgb(1,2,3) red",
            "canvastext",
        ] {
            assert_eq!(color(text), None, "{text}");
        }
    }
}
