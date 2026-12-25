//! What a drawing says about how something looks, in one normal form.
//!
//! **Only what was understood is written.** Each property has a strict grammar here. A value that doesn't follow it isn't
//! in the copy, and then the browser and the scale (`weight`) both take what the element would have without it. So there
//! is no value that one of them reads and the other doesn't. That was how earlier versions could be fooled: they took
//! over what looked harmless, and guessed what a browser would make of it.
//!
//! Colors become plain sRGB, lengths become pixels, and a value is put where browsers read it: most of them as an
//! attribute, and the few that only count in a style there.

use super::color;
use super::css::{Token, is_digit, is_name};
use super::link::Link;
use super::number;

/// Where something is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Attribute,
    /// The style of the element itself.
    Own,
    /// A rule for several elements.
    Sheet,
}

/// A piece of a value.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// Another part of the drawing, by its id.
    Part(String),
}

/// A property and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    pub name: &'static str,
    /// None when the element takes what it would have if nothing was said.
    pub value: Option<Vec<Piece>>,
}

impl Set {
    #[cfg(test)]
    pub fn text(&self) -> String {
        let pieces = self.value.iter().flatten().map(|piece| match piece {
            Piece::Text(text) => text.clone(),
            Piece::Part(id) => format!("url({id})"),
        });
        pieces.collect()
    }
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Paint,
    Color,
    /// From 0 to 1, or in percent.
    Share,
    /// A length that isn't negative.
    Size,
    Length,
    /// `normal`, or a length.
    Spacing,
    /// `sub` and `super`, or a length.
    Shift,
    FontSize,
    FontWeight,
    FontFamily,
    /// One of these words.
    Word(&'static [&'static str]),
    /// Several of these words, each once.
    Words(&'static [&'static str]),
    /// A number that is at least this.
    Number(f64),
    Dashes,
    /// Another part of the drawing, which is this kind of element.
    Part,
    Effects,
    Transform,
    Origin,
    /// `"liga" 0`.
    Features,
    /// Something that no browser shows in a drawing, such as the height of its lines. It's left out silently.
    Unseen,
}

struct Property {
    name: &'static str,
    kind: Kind,
    /// Whether what is inside gets it too. Then `inherit` says the same as nothing.
    inherited: bool,
    /// Browsers read it as an attribute as well. The others only count in a style.
    attribute: bool,
}

const fn handed(name: &'static str, kind: Kind) -> Property {
    Property {
        name,
        kind,
        inherited: true,
        attribute: true,
    }
}

const fn own(name: &'static str, kind: Kind) -> Property {
    Property {
        name,
        kind,
        inherited: false,
        attribute: true,
    }
}

const fn styled(name: &'static str, inherited: bool, kind: Kind) -> Property {
    Property {
        name,
        kind,
        inherited,
        attribute: false,
    }
}

const EVEN_ODD: Kind = Kind::Word(&["nonzero", "evenodd"]);
const SPACE: Kind = Kind::Word(&["auto", "sRGB", "linearRGB"]);
const BASELINES: &[&str] = &[
    "auto",
    "baseline",
    "before-edge",
    "text-before-edge",
    "middle",
    "central",
    "after-edge",
    "text-after-edge",
    "ideographic",
    "alphabetic",
    "hanging",
    "mathematical",
    "text-bottom",
    "text-top",
];

#[rustfmt::skip]
const PROPERTIES: &[Property] = &[
    handed("fill", Kind::Paint),
    handed("stroke", Kind::Paint),
    handed("fill-opacity", Kind::Share),
    handed("stroke-opacity", Kind::Share),
    handed("fill-rule", EVEN_ODD),
    handed("clip-rule", EVEN_ODD),
    handed("stroke-width", Kind::Size),
    handed("stroke-linecap", Kind::Word(&["butt", "round", "square"])),
    handed("stroke-linejoin", Kind::Word(&["miter", "round", "bevel"])),
    handed("stroke-miterlimit", Kind::Number(1.0)),
    handed("stroke-dasharray", Kind::Dashes),
    handed("stroke-dashoffset", Kind::Length),
    handed("paint-order", Kind::Words(&["normal", "fill", "stroke", "markers"])),
    handed("marker-start", Kind::Part),
    handed("marker-mid", Kind::Part),
    handed("marker-end", Kind::Part),
    handed("color", Kind::Color),
    handed("color-interpolation", SPACE),
    handed("color-interpolation-filters", SPACE),
    handed("color-rendering", Kind::Unseen),
    handed("visibility", Kind::Word(&["visible", "hidden", "collapse"])),
    handed("shape-rendering", Kind::Word(&["auto", "optimizeSpeed", "crispEdges", "geometricPrecision"])),
    handed("text-rendering", Kind::Word(&["auto", "optimizeSpeed", "optimizeLegibility", "geometricPrecision"])),
    handed("image-rendering", Kind::Word(&["auto", "optimizeSpeed", "optimizeQuality", "pixelated", "crisp-edges"])),
    handed("font-family", Kind::FontFamily),
    handed("font-size", Kind::FontSize),
    handed("font-size-adjust", Kind::Unseen),
    handed("font-style", Kind::Word(&["normal", "italic", "oblique"])),
    handed("font-weight", Kind::FontWeight),
    handed("font-stretch", Kind::Word(STRETCHES)),
    handed("font-variant", Kind::Word(&["normal", "small-caps"])),
    styled("font-variant-caps", true, Kind::Word(&["normal", "small-caps", "all-small-caps"])),
    styled("font-variant-ligatures", true, Kind::Word(&["normal", "none"])),
    styled("font-variant-numeric", true, Kind::Words(&[
        "normal", "lining-nums", "oldstyle-nums", "proportional-nums", "tabular-nums", "slashed-zero", "ordinal",
    ])),
    styled("font-kerning", true, Kind::Word(&["auto", "normal", "none"])),
    styled("font-feature-settings", true, Kind::Features),
    styled("font-variation-settings", true, Kind::Features),
    handed("letter-spacing", Kind::Spacing),
    handed("word-spacing", Kind::Spacing),
    handed("text-anchor", Kind::Word(&["start", "middle", "end"])),
    handed("direction", Kind::Word(&["ltr", "rtl"])),
    handed("writing-mode", Kind::Word(&[
        "horizontal-tb", "vertical-rl", "vertical-lr", "lr", "lr-tb", "rl", "rl-tb", "tb", "tb-rl",
    ])),
    handed("glyph-orientation-horizontal", Kind::Unseen),
    handed("glyph-orientation-vertical", Kind::Word(&["auto", "0", "90", "0deg", "90deg"])),
    styled("text-orientation", true, Kind::Word(&["mixed", "upright", "sideways"])),
    styled("text-transform", true, Kind::Word(&["none", "capitalize", "uppercase", "lowercase"])),
    styled("white-space", true, Kind::Word(&["normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces"])),
    handed("dominant-baseline", Kind::Word(BASELINES)),
    own("alignment-baseline", Kind::Word(BASELINES)),
    own("baseline-shift", Kind::Shift),
    own("unicode-bidi", Kind::Word(&[
        "normal", "embed", "isolate", "bidi-override", "isolate-override", "plaintext",
    ])),
    own("text-decoration", Kind::Words(&["none", "underline", "overline", "line-through"])),
    own("display", Kind::Word(&["none", "inline", "block", "inline-block"])),
    own("opacity", Kind::Share),
    own("overflow", Kind::Word(&["visible", "hidden", "scroll", "auto", "clip"])),
    own("clip-path", Kind::Part),
    own("mask", Kind::Part),
    own("mask-type", Kind::Word(&["luminance", "alpha"])),
    own("filter", Kind::Effects),
    own("stop-color", Kind::Color),
    own("stop-opacity", Kind::Share),
    own("flood-color", Kind::Color),
    own("flood-opacity", Kind::Share),
    own("lighting-color", Kind::Color),
    own("vector-effect", Kind::Word(&["none", "non-scaling-stroke"])),
    styled("mix-blend-mode", false, Kind::Word(super::lists::BLENDS)),
    styled("isolation", false, Kind::Word(&["auto", "isolate"])),
    styled("background-color", false, Kind::Color),
    styled("transform-box", false, Kind::Word(&["view-box", "fill-box", "stroke-box", "border-box", "content-box"])),
    styled("transform-origin", false, Kind::Origin),
    // How large something is. In a style they count more than the attributes with the same names, so they take their place.
    styled("transform", false, Kind::Transform),
    styled("cx", false, Kind::Length),
    styled("cy", false, Kind::Length),
    styled("r", false, Kind::Size),
    styled("rx", false, Kind::Size),
    styled("ry", false, Kind::Size),
    styled("x", false, Kind::Length),
    styled("y", false, Kind::Length),
    styled("width", false, Kind::Size),
    styled("height", false, Kind::Size),
    // Only for text that fills lines, which drawings in browsers don't have.
    styled("inline-size", false, Kind::Unseen),
    styled("line-height", true, Kind::Unseen),
    styled("shape-inside", false, Kind::Unseen),
    styled("shape-padding", false, Kind::Unseen),
    styled("text-align", true, Kind::Unseen),
    styled("text-indent", true, Kind::Unseen),
];

const STRETCHES: &[&str] = &[
    "normal",
    "ultra-condensed",
    "extra-condensed",
    "condensed",
    "semi-condensed",
    "semi-expanded",
    "expanded",
    "extra-expanded",
    "ultra-expanded",
];

/// Several properties in one.
const SHORT: &[&str] = &["background", "font", "marker", "text-decoration-line"];
/// What can be said about lines of text besides which there are. It's left out.
const DECORATIONS: &[&str] = &["text-decoration-color", "text-decoration-style"];

fn find(name: &str) -> Option<&'static Property> {
    PROPERTIES.iter().find(|property| property.name == name)
}

/// Whether anything about this name is known. An attribute that only counts in a style isn't one.
pub fn is_property(name: &str) -> bool {
    find(name).is_some() || SHORT.contains(&name) || DECORATIONS.contains(&name)
}

/// Whether browsers read it as an attribute.
pub fn is_attribute(name: &str) -> bool {
    find(name).is_some_and(|property| property.attribute)
}

/// Read what is said about a property. None when it isn't understood.
pub fn property(name: &str, tokens: &[Token], source: Source) -> Option<Vec<Set>> {
    if source == Source::Attribute && !is_attribute(name) {
        // The attribute with this name, if there is one, says something else, or nothing at all.
        return Some(Vec::new());
    }
    if tokens.is_empty() {
        return None;
    }
    if let Some(sets) = shorthand(name, tokens, source) {
        return sets;
    }
    let property = find(name)?;
    let set = |value| {
        Some(vec![Set {
            name: property.name,
            value,
        }])
    };
    if let [Token::Word(word)] = tokens {
        match word.to_ascii_lowercase().as_str() {
            "inherit" | "unset" if property.inherited => return set(None),
            "unset" | "initial" if !property.inherited => return set(None),
            "inherit" | "unset" | "initial" | "revert" | "revert-layer" => return None,
            _ => {}
        }
    }
    let Some(tokens) = super::css::without_variables(tokens, MOST_VARIABLES) else {
        // A picture has no page that sets the variable, so for a browser it's `unset`. If the drawing sets it itself,
        // people hear that its styles lost something when that is read.
        return set(None);
    };
    let tokens = super::css::trim(&tokens);
    if tokens.is_empty() {
        return None;
    }
    let value = match property.kind {
        Kind::Unseen => return Some(Vec::new()),
        kind => read(kind, tokens, source)?,
    };
    set(Some(value))
}

/// More of them inside each other than this is nothing that a program wrote.
const MOST_VARIABLES: u8 = 10;

/// The outer None when it isn't one, the inner when it isn't understood.
#[allow(clippy::option_option)]
fn shorthand(name: &str, tokens: &[Token], source: Source) -> Option<Option<Vec<Set>>> {
    let all = |names: &[&str]| {
        let sets = names.iter().map(|name| property(name, tokens, source));
        sets.collect::<Option<Vec<_>>>().map(|sets| sets.concat())
    };
    Some(match name {
        "marker" => all(&["marker-start", "marker-mid", "marker-end"]),
        "background" => all(&["background-color"]),
        "text-decoration-line" => all(&["text-decoration"]),
        "text-decoration-color" | "text-decoration-style" => Some(Vec::new()),
        "font" => font(tokens),
        _ => return None,
    })
}

/// `italic bold 12px/1.2 Arial, sans-serif`.
fn font(tokens: &[Token]) -> Option<Vec<Set>> {
    let tokens = super::css::without_variables(tokens, MOST_VARIABLES)?;
    let mut sets = Vec::new();
    let mut rest = &tokens[..];
    // Everything that isn't said gets what is usual.
    let mut looks = [
        ("font-style", "normal"),
        ("font-variant", "normal"),
        ("font-weight", "400"),
        ("font-stretch", "normal"),
    ]
    .map(|(name, usual)| (name, usual.to_owned(), false));
    loop {
        let [first, after @ ..] = rest else { return None };
        if *first == Token::Space {
            rest = after;
            continue;
        }
        let one = std::slice::from_ref(first);
        if matches!(first, Token::Word(word) if word.eq_ignore_ascii_case("normal")) {
            rest = after;
            continue;
        }
        let known = looks.iter_mut().find(|(name, _, said)| {
            !said
                && find(name)
                    .and_then(|property| read(property.kind, one, Source::Sheet))
                    .is_some()
        });
        let Some((name, value, said)) = known else { break };
        let Some(Piece::Text(text)) = read(find(name)?.kind, one, Source::Sheet)?.pop() else {
            return None;
        };
        (*value, *said) = (text, true);
        rest = after;
    }
    let [size, after @ ..] = rest else { return None };
    let size = read(Kind::FontSize, std::slice::from_ref(size), Source::Sheet)?;
    let mut rest = super::css::trim(after);
    if let [Token::Sign('/'), after @ ..] = rest {
        let [Token::Number(_) | Token::Word(_), after @ ..] = super::css::trim(after) else {
            return None;
        };
        rest = super::css::trim(after);
    }
    let family = read(Kind::FontFamily, rest, Source::Sheet)?;
    sets.extend(looks.map(|(name, value, _)| Set {
        name,
        value: Some(vec![Piece::Text(value)]),
    }));
    sets.push(Set {
        name: "font-size",
        value: Some(size),
    });
    sets.push(Set {
        name: "font-family",
        value: Some(family),
    });
    Some(sets)
}

fn text(text: impl Into<String>) -> Vec<Piece> {
    vec![Piece::Text(text.into())]
}

fn read(kind: Kind, tokens: &[Token], source: Source) -> Option<Vec<Piece>> {
    Some(match kind {
        Kind::Paint => return paint(tokens),
        Kind::Color => text(color::read(tokens)?),
        Kind::Share => text(number::written(share(tokens)?)),
        Kind::Size => text(length(one(tokens)?).filter(|size| !size.starts_with('-'))?),
        Kind::Length => text(length(one(tokens)?)?),
        Kind::Spacing if is_word(tokens, "normal") => text("normal"),
        Kind::Spacing => text(styled_length(one(tokens)?, source)?),
        Kind::Shift => match tokens {
            [Token::Word(word)] => text(among(&["baseline", "sub", "super"], word)?),
            _ => text(length(one(tokens)?)?),
        },
        Kind::FontSize => text(font_size(one(tokens)?, source)?),
        Kind::FontWeight => text(match one(tokens)? {
            Token::Word(word) => among(&["normal", "bold", "bolder", "lighter"], word)?.to_owned(),
            token => {
                let weight = plain(token).filter(|weight| (1.0..=1000.0).contains(weight))?;
                number::written(weight)
            }
        }),
        Kind::FontFamily => text(font_family(tokens)?),
        Kind::Word(words) => match one(tokens)? {
            Token::Word(word) | Token::Number(word) => text(among(words, word)?),
            _ => return None,
        },
        Kind::Words(words) => {
            let mut found: Vec<&str> = Vec::new();
            for token in tokens.iter().filter(|token| **token != Token::Space) {
                let Token::Word(word) = token else { return None };
                let word = among(words, word)?;
                // The first word of each list says that there are no others.
                if found.contains(&word) || found.first() == Some(&words[0]) || (word == words[0] && !found.is_empty())
                {
                    return None;
                }
                found.push(word);
            }
            text(found.join(" "))
        }
        Kind::Number(least) => text(number::written(plain(one(tokens)?).filter(|number| *number >= least)?)),
        Kind::Dashes => text(dashes(tokens)?),
        Kind::Part => match one(tokens)? {
            Token::Word(word) if word.eq_ignore_ascii_case("none") => text("none"),
            token => vec![part(token)?],
        },
        Kind::Effects => return effects(tokens),
        Kind::Transform => text(super::transform::style(tokens)?),
        Kind::Origin => text(origin(tokens)?),
        Kind::Features => text(features(tokens)?),
        Kind::Unseen => return None,
    })
}

const fn one(tokens: &[Token]) -> Option<&Token> {
    match tokens {
        [token] => Some(token),
        _ => None,
    }
}

fn is_word(tokens: &[Token], word: &str) -> bool {
    matches!(tokens, [Token::Word(its)] if its.eq_ignore_ascii_case(word))
}

/// The word as it's in the list.
fn among(words: &[&'static str], word: &str) -> Option<&'static str> {
    words.iter().find(|known| known.eq_ignore_ascii_case(word)).copied()
}

/// A number without a unit.
pub fn plain(token: &Token) -> Option<f64> {
    match token {
        Token::Number(text) => number::read(text),
        _ => None,
    }
}

fn percent(token: &Token) -> Option<f64> {
    match token {
        Token::Number(text) => number::read(text.strip_suffix('%')?),
        _ => None,
    }
}

fn share(tokens: &[Token]) -> Option<f64> {
    let token = one(tokens)?;
    let share = plain(token).or_else(|| percent(token).map(|percent| percent / 100.0))?;
    Some(share.clamp(0.0, 1.0))
}

/// How a unit is written, and what one of it is.
enum Unit {
    Pixels(f64),
    /// As many times as large as the letters.
    Letters(f64),
    Percent,
}

fn unit(name: &str) -> Option<Unit> {
    Some(match name.to_ascii_lowercase().as_str() {
        "" | "px" => Unit::Pixels(1.0),
        "pt" => Unit::Pixels(96.0 / 72.0),
        "pc" | "rem" => Unit::Pixels(16.0),
        "mm" => Unit::Pixels(96.0 / 25.4),
        "cm" => Unit::Pixels(96.0 / 2.54),
        "q" => Unit::Pixels(96.0 / 101.6),
        "in" => Unit::Pixels(96.0),
        "em" => Unit::Letters(1.0),
        "ex" | "ch" => Unit::Letters(0.5),
        "%" => Unit::Percent,
        _ => return None,
    })
}

/// A length in pixels, or with `em` or `%`, which only say something where it's used.
pub fn length_of(text: &str) -> Option<String> {
    let end = text
        .trim_end_matches(|char: char| char.is_ascii_alphabetic() || char == '%')
        .len();
    // The `e` of `1em` isn't the one of `1e3`.
    let number = number::read(&text[..end])?;
    Some(match unit(&text[end..])? {
        Unit::Pixels(pixels) => number::written(number * pixels),
        Unit::Letters(_) | Unit::Percent if number == 0.0 => "0".to_owned(),
        Unit::Letters(letters) => number::written(number * letters) + "em",
        Unit::Percent => number::written(number) + "%",
    })
}

fn length(token: &Token) -> Option<String> {
    match token {
        Token::Number(text) => length_of(text),
        _ => None,
    }
}

/// In a style sheet, a length that is about text needs its unit, or it isn't one. In an element's own style, most
/// browsers take it without.
fn styled_length(token: &Token, source: Source) -> Option<String> {
    let has_unit = plain(token).is_none_or(|number| number == 0.0);
    (source != Source::Sheet || has_unit).then(|| length(token)).flatten()
}

fn font_size(token: &Token, source: Source) -> Option<String> {
    let Token::Word(word) = token else {
        let size = styled_length(token, source).filter(|size| !size.starts_with('-'))?;
        return Some(match size.strip_suffix('%') {
            Some(percent) => number::written(number::read(percent)? / 100.0) + "em",
            None => size,
        });
    };
    let size = match word.to_ascii_lowercase().as_str() {
        "xx-small" => "9",
        "x-small" => "10",
        "small" => "13",
        "medium" => "16",
        "large" => "18",
        "x-large" => "24",
        "xx-large" => "32",
        "xxx-large" => "48",
        "larger" => "1.2em",
        "smaller" => ".8333em",
        _ => return None,
    };
    Some(size.to_owned())
}

fn part(token: &Token) -> Option<Piece> {
    let Token::Url(url) = token else { return None };
    let Link::Inside(id) = Link::new(url) else { return None };
    (!id.is_empty()).then_some(Piece::Part(id))
}

/// What follows a reference is only for when it leads nowhere. It's kept until that is known.
fn paint(tokens: &[Token]) -> Option<Vec<Piece>> {
    if let [url @ Token::Url(_), rest @ ..] = tokens {
        let mut pieces = vec![part(url)?];
        if let rest @ [_, ..] = super::css::trim(rest) {
            pieces.extend(paint(rest).filter(|rest| matches!(rest[..], [Piece::Text(_)]))?);
        }
        return Some(pieces);
    }
    if let [Token::Word(word)] = tokens {
        // What can be seen through as a whole isn't there.
        if let Some(word) = among(&["none", "context-fill", "context-stroke", "transparent"], word) {
            return Some(text(if word == "transparent" { "none" } else { word }));
        }
    }
    Some(text(color::read(tokens)?))
}

fn dashes(tokens: &[Token]) -> Option<String> {
    if is_word(tokens, "none") {
        return Some("none".to_owned());
    }
    let mut lengths = Vec::new();
    // Whether a length can come now, and whether one must.
    let (mut may, mut must) = (true, true);
    for token in tokens {
        match token {
            Token::Space => may = true,
            Token::Sign(',') if !must => (may, must) = (true, true),
            token @ Token::Number(_) if may => {
                lengths.push(length(token).filter(|length| !length.starts_with('-'))?);
                (may, must) = (false, false);
            }
            _ => return None,
        }
    }
    if must {
        return None;
    }
    Some(if lengths.iter().all(|length| length == "0") {
        "none".to_owned()
    } else {
        lengths.join(" ")
    })
}

/// The numbers in `blur(…)` and the like, which are all between 0 and this.
const LARGEST_EFFECT: f64 = 1_000.0;

fn effects(tokens: &[Token]) -> Option<Vec<Piece>> {
    if is_word(tokens, "none") {
        return Some(text("none"));
    }
    let mut pieces = Vec::new();
    let mut rest = tokens;
    while let [first, after @ ..] = rest {
        rest = after;
        let name = match first {
            Token::Space => continue,
            Token::Url(_) => {
                pieces.push(part(first)?);
                continue;
            }
            Token::Function(name) => name.as_str(),
            _ => return None,
        };
        let inside = inside(&mut rest)?;
        let amount = |usual: f64| match super::css::trim(inside) {
            [] => Some(usual),
            [token] => plain(token)
                .or_else(|| percent(token).map(|percent| percent / 100.0))
                .filter(|amount| (0.0..=LARGEST_EFFECT).contains(amount)),
            _ => None,
        };
        let written = match name {
            "blur" => {
                let size = match super::css::trim(inside) {
                    [] => "0".to_owned(),
                    [token] => pixels(token)
                        .filter(|size| (0.0..=LARGEST_EFFECT).contains(size))
                        .map(number::written)?,
                    _ => return None,
                };
                format!("blur({size}px)")
            }
            "brightness" | "contrast" | "saturate" => format!("{name}({})", number::written(amount(1.0)?)),
            "grayscale" | "invert" | "opacity" | "sepia" => {
                format!("{name}({})", number::written(amount(1.0)?.min(1.0)))
            }
            "hue-rotate" => match super::css::trim(inside) {
                [] => "hue-rotate(0deg)".to_owned(),
                [token] => format!("hue-rotate({}deg)", number::written(degrees(token)?)),
                _ => return None,
            },
            "drop-shadow" => shadow(inside)?,
            _ => return None,
        };
        pieces.push(Piece::Text(written));
    }
    Some(pieces)
}

/// Up to the `)` that belongs to the `(` before it, which is passed.
pub fn inside<'a>(rest: &mut &'a [Token]) -> Option<&'a [Token]> {
    let mut open = 0_u32;
    let end = rest.iter().position(|token| match token {
        Token::Function(_) | Token::Sign('(') => {
            open += 1;
            false
        }
        Token::Sign(')') if open > 0 => {
            open -= 1;
            false
        }
        other => *other == Token::Sign(')'),
    })?;
    let inside = &rest[..end];
    *rest = &rest[end + 1..];
    Some(inside)
}

/// A length that is known without anything around it.
pub fn pixels(token: &Token) -> Option<f64> {
    number::read(&length(token)?)
}

pub fn degrees(token: &Token) -> Option<f64> {
    let Token::Number(text) = token else { return None };
    let end = text.trim_end_matches(|char: char| char.is_ascii_alphabetic()).len();
    let number = number::read(&text[..end])?;
    Some(match text[end..].to_ascii_lowercase().as_str() {
        "" if number == 0.0 => 0.0,
        "deg" => number,
        "grad" => number * 0.9,
        "rad" => number.to_degrees(),
        "turn" => number * 360.0,
        _ => return None,
    })
}

fn shadow(tokens: &[Token]) -> Option<String> {
    let tokens = super::css::trim(tokens);
    let is_length = |token: &Token| matches!(token, Token::Number(_));
    // The color can be before or after the lengths.
    let first = tokens.iter().position(is_length)?;
    let mut end = first;
    let mut lengths = Vec::new();
    while let Some(token) = tokens.get(end) {
        match token {
            Token::Space => {}
            token if is_length(token) => {
                lengths.push(pixels(token).filter(|length| length.abs() <= LARGEST_EFFECT)?);
            }
            _ => break,
        }
        end += 1;
    }
    // Numbers in the color are inside its parentheses, so a color that comes first is found by them.
    if let [Token::Function(_), ..] = tokens {
        let mut rest = &tokens[1..];
        inside(&mut rest)?;
        let color = &tokens[..tokens.len() - rest.len()];
        return shadow_of(&all_lengths(rest)?, Some(color));
    }
    let color = [super::css::trim(&tokens[..first]), super::css::trim(&tokens[end..])];
    let color = match color {
        [[], []] => None,
        [color, []] | [[], color] => Some(color),
        _ => return None,
    };
    shadow_of(&lengths, color)
}

fn all_lengths(tokens: &[Token]) -> Option<Vec<f64>> {
    let lengths = tokens.iter().filter(|token| **token != Token::Space);
    lengths
        .map(|token| pixels(token).filter(|length| length.abs() <= LARGEST_EFFECT))
        .collect()
}

fn shadow_of(lengths: &[f64], color: Option<&[Token]>) -> Option<String> {
    if !matches!(lengths.len(), 2 | 3) || lengths.get(2).is_some_and(|size| *size < 0.0) {
        return None;
    }
    let lengths: Vec<_> = lengths.iter().map(|length| number::written(*length) + "px").collect();
    let color = match color {
        Some(color) => format!(" {}", color::read(color)?),
        None => String::new(),
    };
    Some(format!("drop-shadow({}{color})", lengths.join(" ")))
}

fn origin(tokens: &[Token]) -> Option<String> {
    let parts = tokens.iter().filter(|token| **token != Token::Space);
    let parts: Option<Vec<String>> = parts
        .map(|token| match token {
            Token::Word(word) => among(&["left", "center", "right", "top", "bottom"], word).map(str::to_owned),
            token => Some(match length(token)? {
                length if length.ends_with(['%', 'm']) => length,
                length => length + "px",
            }),
        })
        .collect();
    let parts = parts.filter(|parts| matches!(parts.len(), 1 | 2))?;
    let is = |at: usize, words: &[&str]| parts.get(at).is_some_and(|part| words.contains(&part.as_str()));
    // Across comes before down, unless both are words.
    let (across, down) = (["left", "right"], ["top", "bottom"]);
    let word = |at: usize| parts[at].starts_with(|char: char| char.is_ascii_lowercase());
    let fits = parts.len() == 1
        || (!is(0, &down) && !is(1, &across))
        || (word(0) && word(1) && !(is(0, &across) && is(1, &across)) && !(is(0, &down) && is(1, &down)));
    fits.then(|| parts.join(" "))
}

fn features(tokens: &[Token]) -> Option<String> {
    if is_word(tokens, "normal") {
        return Some("normal".to_owned());
    }
    let features = super::css::split(tokens, ',').map(|feature| {
        let mut parts = feature.iter().filter(|token| **token != Token::Space);
        let Some(Token::Text(name)) = parts.next() else {
            return None;
        };
        let value = match parts.next() {
            None => 1.0,
            Some(Token::Word(word)) => f64::from(among(&["off", "on"], word)? == "on"),
            Some(token) => plain(token)?,
        };
        let known = name.len() == 4 && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
        (known && parts.next().is_none()).then(|| format!("\"{name}\" {}", number::written(value)))
    });
    features.collect::<Option<Vec<_>>>().map(|features| features.join(","))
}

/// The names of fonts. One with a sign in it that no program writes there is left out as a whole.
fn font_family(tokens: &[Token]) -> Option<String> {
    let families = super::css::split(tokens, ',').map(|family| {
        let words = super::css::trim(family);
        match words {
            [] => None,
            [Token::Text(name)] => is_quotable(name).then(|| format!("\"{name}\"")),
            words => {
                let words = words
                    .iter()
                    .filter(|token| **token != Token::Space)
                    .map(|token| match token {
                        Token::Word(word) if is_plain(word) => Some(word.as_str()),
                        _ => None,
                    });
                words.collect::<Option<Vec<_>>>().map(|words| words.join(" "))
            }
        }
    });
    families.collect::<Option<Vec<_>>>().map(|families| families.join(", "))
}

/// A word that needs no `\` when it's written.
fn is_plain(word: &str) -> bool {
    let start = word.strip_prefix('-').unwrap_or(word);
    word.chars().all(is_name) && !start.is_empty() && !start.starts_with(|char| is_digit(char) || char == '-')
}

fn is_quotable(text: &str) -> bool {
    !text.contains(['"', '\\', '<', '>', ';', '{', '}', '@', '(', ')']) && !text.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Source, property};
    use crate::clock::Clock;
    use crate::svg::css::{tokens, trim};
    use crate::svg::work::Work;

    fn read(name: &str, value: &str, source: Source) -> Option<String> {
        let tokens = tokens(value, &mut Work::new(Clock::new(Duration::MAX))).unwrap();
        let sets = property(name, trim(&tokens), source)?;
        let sets = sets.iter().map(|set| {
            if sets.len() == 1 {
                set.text()
            } else {
                format!("{}:{}", set.name, set.text())
            }
        });
        Some(sets.collect::<Vec<_>>().join(";"))
    }

    #[test]
    fn a_value_is_written_in_one_way_or_not_at_all() {
        for (name, value, expected) in [
            ("fill", "RED", "red"),
            ("fill", "transparent", "none"),
            ("fill", "url(#a) none", "url(a)none"),
            ("fill", "u\\72l('#a (b)')", "url(a (b))"),
            ("fill", "var(--a,var( --b , rgb(1,2,3) ))", "#010203"),
            ("fill", "var(--a)", ""),
            ("fill", "inherit", ""),
            ("stroke-width", "1in", "96"),
            ("stroke-width", "50%", "50%"),
            ("stroke-width", "1EM", "1em"),
            ("stroke-dasharray", "1,2 .5 3e2", "1 2 .5 300"),
            ("stroke-dasharray", "0 0", "none"),
            ("opacity", "50%/* half */", ".5"),
            ("opacity", "7", "1"),
            ("font-size", "larger", "1.2em"),
            ("font-size", "150%", "1.5em"),
            (
                "font-family",
                "'Open Sans', Noto  Sans,serif",
                "\"Open Sans\", Noto Sans, serif",
            ),
            (
                "font",
                "italic var(--size, 9px)/1.2 serif",
                "font-style:italic;font-variant:normal;font-weight:400;font-stretch:normal;font-size:9;font-family:serif",
            ),
            ("filter", "blur(3px) url(#a)", "blur(3px)url(a)"),
            (
                "filter",
                "drop-shadow(rgb(1 2 3 / .5) 1px 2px)",
                "drop-shadow(1px 2px rgba(1,2,3,.5))",
            ),
            ("filter", "drop-shadow(1px 2px 3px red)", "drop-shadow(1px 2px 3px red)"),
            (
                "transform",
                "translate(1px, 2px) rotate(.5turn)",
                "translate(1 2)rotate(180)",
            ),
            ("transform-origin", "center 3px", "center 3px"),
            ("text-decoration", "underline overline", "underline overline"),
            ("font-feature-settings", "'liga' off,\"kern\"", "\"liga\" 0,\"kern\" 1"),
        ] {
            assert_eq!(
                read(name, value, Source::Sheet).as_deref(),
                Some(expected),
                "{name}: {value}"
            );
        }
        for (name, value) in [
            ("fill", ""),
            ("fill", "new-word"),
            ("fill", "url(#a) url(#b)"),
            ("fill", "url(#)"),
            ("fill", "url(data:image/png;base64,AAAA)"),
            ("fill", "#12345"),
            ("fill", "rgb(1"),
            ("fill", "red}"),
            ("fill", "red red"),
            ("fill", "initial"),
            ("mask", "inherit"),
            // The ones that browsers read in another way than we did.
            ("stroke-dasharray", "1000000 -5"),
            ("stroke-dasharray", "1,,2"),
            ("stroke-dasharray", "1,"),
            ("stroke-dasharray", "1 2deg"),
            ("stroke-width", "-1"),
            ("stroke-width", "1 1"),
            ("stroke-width", "1px\\3b"),
            ("stroke-width", "1\\65 5"),
            ("font-size", "12"),
            ("letter-spacing", "2"),
            ("opacity", "calc(1)"),
            ("paint-order", "fill fill"),
            ("text-decoration", "underline none"),
            ("filter", "blur(-1px)"),
            ("filter", "blur(9999px)"),
            ("filter", "none blur(1px)"),
            ("transform", "scale(50%)"),
            ("transform-origin", "3px left"),
            ("font-family", "'a\\22 b'"),
            ("font-family", "1a"),
            ("cursor", "auto"),
        ] {
            assert_eq!(read(name, value, Source::Sheet), None, "{name}: {value}");
        }
    }

    #[test]
    fn an_attribute_that_browsers_do_not_read_says_nothing() {
        for name in [
            "marker",
            "font",
            "mix-blend-mode",
            "background",
            "isolation",
            "transform-origin",
        ] {
            assert_eq!(read(name, "none", Source::Attribute).as_deref(), Some(""), "{name}");
        }
        for source in [Source::Attribute, Source::Own] {
            assert_eq!(read("font-size", "12", source).as_deref(), Some("12"));
        }
        assert_eq!(read("marker-mid", "none", Source::Attribute).as_deref(), Some("none"));
        assert_eq!(
            read("marker", "none", Source::Sheet).as_deref(),
            Some("marker-start:none;marker-mid:none;marker-end:none")
        );
    }
}
