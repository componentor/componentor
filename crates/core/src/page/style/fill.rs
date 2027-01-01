//! What fills a surface: gradients in layers, one on top of the other, and plain colors among them.
//!
//! ```text
//! radial(60% 40% at 50% 0%, color.accent/40%, transparent), linear(120deg, #e8662a, #f58a1f 80%)
//! ```
//!
//! The first one is on top, as in CSS. It's read into its parts and written again from them, like every value of a style, so
//! nothing of what somebody wrote gets into the CSS as it was. What people copy from CSS is read too, when it says no more than
//! this can: `linear-gradient(…)` and `radial-gradient(…)` are the same as `linear(…)` and `radial(…)`.

use std::fmt::{self, Write as _};

use crate::design::{self, Color, Group, Length, Number, rounded};

/// The fill that says that there's none, for a width that is to have none.
pub(in crate::page) const NO_FILL: &str = "none";
/// More than anyone needs, so that a style never becomes a page of its own.
const MOST_LAYERS: usize = 6;
const MOST_STOPS: usize = 8;

/// A color as a part of something larger: a token or one of its own, of which only a part can be there.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::page) struct Shade {
    /// `color.accent`, `#e8662a` or `transparent`.
    pub color: String,
    /// How much of it there is, from 0 to 100.
    pub part: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Stop {
    shade: Shade,
    at: Option<Length>,
}

#[derive(Debug, Clone, PartialEq)]
enum Layer {
    Plain(Shade),
    Linear {
        angle: f64,
        stops: Vec<Stop>,
    },
    Radial {
        /// Its size to both sides, or up to where it goes. None for the usual, which is the corner that is farthest away.
        size: Option<Size>,
        /// Where its middle is.
        at: [Length; 2],
        stops: Vec<Stop>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Size {
    Circle(Option<Length>),
    Both(Length, Length),
    To(&'static str),
}

const TO: [&str; 4] = ["closest-side", "farthest-side", "closest-corner", "farthest-corner"];

/// All of its layers, the first on top. Empty for none.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::page) struct Fill(Vec<Layer>);

/// `text` in its parts between commas, as far as they aren't inside parentheses. None when those don't fit.
fn parts(text: &str) -> Option<Vec<&str>> {
    let (mut found, mut from, mut depth) = (Vec::new(), 0, 0_usize);
    for (at, letter) in text.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                found.push(text[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    found.push(text[from..].trim());
    (depth == 0).then_some(found)
}

impl Shade {
    fn read(text: &str) -> Option<Self> {
        let (color, part) = match text.split_once('/') {
            Some((color, part)) => {
                let part = part.strip_suffix('%')?;
                let is_number =
                    (1..=6).contains(&part.len()) && part.bytes().all(|one| one.is_ascii_digit() || one == b'.');
                let part = part.parse::<f64>().ok().filter(|part| is_number && *part <= 100.0)?;
                (color, rounded(part))
            }
            None => (text, 100.0),
        };
        let is_token = design::token(color).is_some_and(|(group, _)| group == Group::Color.name());
        let color = match color {
            "transparent" => color.to_owned(),
            _ if is_token => color.to_owned(),
            _ => Color::read(color)?.to_string(),
        };
        Some(Self { color, part })
    }

    fn css(&self) -> String {
        let color = match design::token(&self.color) {
            Some((group, name)) => format!("var(--{group}-{name})"),
            None => self.color.clone(),
        };
        if self.part >= 100.0 {
            return color;
        }
        format!("color-mix(in srgb,{color} {}%,transparent)", Number(self.part))
    }
}

impl fmt::Display for Shade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.color)?;
        if self.part < 100.0 {
            write!(f, "/{}%", Number(self.part))?;
        }
        Ok(())
    }
}

impl Stop {
    fn read(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let shade = Shade::read(words.next()?)?;
        let at = match words.next() {
            Some(at) => Some(Length::read(at)?),
            None => None,
        };
        words.next().is_none().then_some(Self { shade, at })
    }

    fn all(parts: &[&str]) -> Option<Vec<Self>> {
        let fits = (2..=MOST_STOPS).contains(&parts.len());
        fits.then(|| parts.iter().map(|part| Self::read(part)).collect())?
    }

    fn write(stops: &[Self], shade: impl Fn(&Shade) -> String, between: &str) -> String {
        let one = |stop: &Self| {
            let mut text = shade(&stop.shade);
            if let Some(at) = stop.at {
                let _ = write!(text, " {}", percent(at));
            }
            text
        };
        stops.iter().map(one).collect::<Vec<_>>().join(between)
    }
}

/// A place along a gradient. Nothing is `0%` there, which reads better among the others.
fn percent(length: Length) -> String {
    let text = length.to_string();
    if text == "0" { "0%".to_owned() } else { text }
}

fn degrees(text: &str) -> Option<f64> {
    if let Some(side) = text.strip_prefix("to ") {
        let sides = [("top", 0.0), ("right", 90.0), ("bottom", 180.0), ("left", 270.0)];
        return sides
            .iter()
            .find(|(name, _)| *name == side.trim())
            .map(|(_, angle)| *angle);
    }
    let number = text.strip_suffix("deg")?;
    let digits = number.strip_prefix('-').unwrap_or(number);
    let is_number = (1..=8).contains(&digits.len()) && digits.bytes().all(|one| one.is_ascii_digit() || one == b'.');
    let angle = number.parse::<f64>().ok().filter(|_| is_number)?;
    (angle.abs() <= 3_600.0).then(|| rounded(angle.rem_euclid(360.0)))
}

/// Where the middle of a round gradient is, as `50% 0%`, `top` or `left bottom`.
fn place(words: &[&str]) -> Option<[Length; 2]> {
    let half = Length::read("50%")?;
    let named = |word: &str| {
        let (axis, at) = match word {
            "left" => (0, "0%"),
            "right" => (0, "100%"),
            "top" => (1, "0%"),
            "bottom" => (1, "100%"),
            _ => return None,
        };
        Some((axis, Length::read(at)?))
    };
    let mut place = [half; 2];
    match words {
        [] | [_, _, _, ..] => return None,
        [one] => match named(one) {
            Some((axis, at)) => place[axis] = at,
            None if *one == "center" => {}
            None => place[0] = Length::read(one)?,
        },
        [one, two] => {
            let mut is_said = [false; 2];
            for (index, word) in [one, two].into_iter().enumerate() {
                let (axis, at) = match named(word) {
                    Some(found) => found,
                    None if *word == "center" => continue,
                    None => (index, Length::read(word)?),
                };
                if std::mem::replace(&mut is_said[axis], true) {
                    return None;
                }
                place[axis] = at;
            }
        }
    }
    Some(place)
}

impl Layer {
    fn read(text: &str) -> Option<Self> {
        let Some(inside) = text.strip_suffix(')') else {
            return Shade::read(text).map(Self::Plain);
        };
        let (kind, inside) = inside.split_once('(')?;
        let all = parts(inside)?;
        let first = *all.first()?;
        match kind.strip_suffix("-gradient").unwrap_or(kind) {
            "linear" => {
                let angle = degrees(first);
                Some(Self::Linear {
                    angle: angle.unwrap_or(180.0),
                    stops: Stop::all(&all[usize::from(angle.is_some())..])?,
                })
            }
            "radial" => {
                let around = Self::around(first);
                let stops = Stop::all(&all[usize::from(around.is_some())..])?;
                let (size, at) = around.or_else(|| Some((None, place(&["center"])?)))?;
                Some(Self::Radial { size, at, stops })
            }
            _ => None,
        }
    }

    /// What is said before the stops of a round gradient: its size, and where its middle is.
    fn around(text: &str) -> Option<(Option<Size>, [Length; 2])> {
        let mut words: Vec<&str> = text.split_whitespace().collect();
        let at = words.iter().position(|word| *word == "at");
        let at = match at {
            Some(index) => {
                let at = place(&words[index + 1..])?;
                words.truncate(index);
                at
            }
            None => place(&["center"])?,
        };
        let is_circle = words.contains(&"circle");
        let before = words.len();
        words.retain(|word| !["circle", "ellipse"].contains(word));
        if before - words.len() > 1 {
            return None;
        }
        let length = |text: &str| Length::read(text).filter(|length| !length.is_negative());
        let size = match words[..] {
            [] if is_circle => Some(Size::Circle(None)),
            [] => None,
            [one] if TO.contains(&one) && !is_circle => TO.iter().find(|to| **to == one).map(|to| Size::To(to)),
            // A circle has one size, which can't be a part of a surface that has two.
            [one] if !one.ends_with('%') => Some(Size::Circle(Some(length(one)?))),
            [one, two] if !is_circle => Some(Size::Both(length(one)?, length(two)?)),
            _ => return None,
        };
        Some((size, at))
    }

    fn write(&self, is_css: bool) -> String {
        let shade = |shade: &Shade| if is_css { shade.css() } else { shade.to_string() };
        let between = if is_css { "," } else { ", " };
        let gradient = if is_css { "-gradient" } else { "" };
        match self {
            // A color can't be a layer in CSS, and a gradient from it to itself is the same.
            Self::Plain(one) if is_css => format!("linear-gradient({0},{0})", one.css()),
            Self::Plain(one) => one.to_string(),
            Self::Linear { angle, stops } => {
                let stops = Stop::write(stops, shade, between);
                format!("linear{gradient}({}deg{between}{stops})", Number(*angle))
            }
            Self::Radial { size, at, stops } => {
                let size = match size {
                    None => String::new(),
                    Some(Size::Circle(None)) => "circle ".into(),
                    Some(Size::Circle(Some(length))) if length.to_string() == "0" => "0px ".into(),
                    Some(Size::Circle(Some(length))) => format!("{length} "),
                    Some(Size::Both(one, two)) => format!("{} {} ", percent(*one), percent(*two)),
                    Some(Size::To(to)) => format!("{to} "),
                };
                let stops = Stop::write(stops, shade, between);
                let [x, y] = at.map(percent);
                format!("radial{gradient}({size}at {x} {y}{between}{stops})")
            }
        }
    }

    fn shades(&self) -> Vec<&Shade> {
        match self {
            Self::Plain(shade) => vec![shade],
            Self::Linear { stops, .. } | Self::Radial { stops, .. } => stops.iter().map(|stop| &stop.shade).collect(),
        }
    }
}

impl Fill {
    /// Read one. `none` is one without layers.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == NO_FILL {
            return Some(Self(Vec::new()));
        }
        let layers = parts(text).filter(|layers| layers.len() <= MOST_LAYERS)?;
        layers.into_iter().map(Layer::read).collect::<Option<_>>().map(Self)
    }

    /// It as the value of `background-image`.
    pub fn css(&self) -> String {
        self.write(true, ",")
    }

    fn write(&self, is_css: bool, between: &str) -> String {
        if self.0.is_empty() {
            return NO_FILL.to_owned();
        }
        let layers: Vec<_> = self.0.iter().map(|layer| layer.write(is_css)).collect();
        layers.join(between)
    }

    /// Its layers from the lowest to the one on top, each with the colors that are in it.
    pub fn layers(&self) -> impl Iterator<Item = Vec<&Shade>> {
        self.0.iter().rev().map(Layer::shades)
    }
}

impl fmt::Display for Fill {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.write(false, ", "))
    }
}

/// The colors in a fill as it's stored, without how much there is of each.
pub(super) fn colors(text: &str) -> impl Iterator<Item = &str> {
    text.split(['(', ')', ',', ' ', '/'])
        .filter(|word| word.starts_with('#') || word.starts_with("color."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fill_is_read_and_written_again_from_its_parts() {
        for (text, is, css) in [
            ("none", "none", "none"),
            ("#E66", "#ee6666", "linear-gradient(#ee6666,#ee6666)"),
            (
                "linear(120deg, #e8662a, color.accent 80%)",
                "linear(120deg, #e8662a, color.accent 80%)",
                "linear-gradient(120deg,#e8662a,var(--color-accent) 80%)",
            ),
            (
                "linear-gradient(to right,#fff 0%,#000/50% 100%)",
                "linear(90deg, #ffffff 0%, #000000/50% 100%)",
                "linear-gradient(90deg,#ffffff 0%,color-mix(in srgb,#000000 50%,transparent) 100%)",
            ),
            (
                "linear(#fff, #000)",
                "linear(180deg, #ffffff, #000000)",
                "linear-gradient(180deg,#ffffff,#000000)",
            ),
            (
                "radial( 60%  40% at top, color.glow/7.5%, transparent 70%) , linear(-90deg,#fff,#000,#fff)",
                "radial(60% 40% at 50% 0%, color.glow/7.5%, transparent 70%), linear(270deg, #ffffff, #000000, #ffffff)",
                "radial-gradient(60% 40% at 50% 0%,color-mix(in srgb,var(--color-glow) 7.5%,transparent),transparent 70%),\
                 linear-gradient(270deg,#ffffff,#000000,#ffffff)",
            ),
            (
                "radial(circle 200px at bottom left, #fff, #000)",
                "radial(200px at 0% 100%, #ffffff, #000000)",
                "radial-gradient(200px at 0% 100%,#ffffff,#000000)",
            ),
            (
                "radial(closest-side, #fff, #000)",
                "radial(closest-side at 50% 50%, #ffffff, #000000)",
                "radial-gradient(closest-side at 50% 50%,#ffffff,#000000)",
            ),
            (
                "radial(#fff, #000)",
                "radial(at 50% 50%, #ffffff, #000000)",
                "radial-gradient(at 50% 50%,#ffffff,#000000)",
            ),
        ] {
            let fill = Fill::read(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(fill.to_string(), is, "{text}");
            assert_eq!(fill.css(), css, "{text}");
            assert_eq!(Fill::read(is), Some(fill), "what is stored is read again as it was");
        }
    }

    #[test]
    fn nothing_else_is_a_fill() {
        let many = ["#fff"; 7].join(",");
        let stops = format!("linear({})", ["#fff"; 9].join(","));
        for wrong in [
            "",
            "red",
            "url(x)",
            "linear()",
            "linear(#fff)",
            "linear(1turn, #fff, #000)",
            "linear(9e9deg, #fff, #000)",
            "linear(to top left, #fff, #000)",
            "linear(#fff, #000",
            "linear(#fff, #000))",
            "linear(#fff, #000);color:red",
            "linear(#fff, url(x))",
            "linear(#fff 1% 2%, #000)",
            "linear(#fff/200%, #000)",
            "linear(#fff/1e1%, #000)",
            "conic(#fff, #000)",
            "radial(circle 10%, #fff, #000)",
            "radial(-1px -1px, #fff, #000)",
            "radial(at left right, #fff, #000)",
            "radial(circle ellipse, #fff, #000)",
            "color.a b",
            "space.4",
            "linear(var(--x), #fff)",
            "#fff,",
            &many,
            &stops,
        ] {
            assert_eq!(Fill::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn its_colors_are_known() {
        let text = "radial(60% 40% at 50% 0%, color.glow/70%, transparent), linear(120deg, #e8662a, color.accent 80%)";
        assert_eq!(
            colors(text).collect::<Vec<_>>(),
            ["color.glow", "#e8662a", "color.accent"]
        );
        assert_eq!(
            Fill::read(text).unwrap().layers().next().unwrap()[0].color,
            "#e8662a",
            "the lowest first"
        );
    }
}
