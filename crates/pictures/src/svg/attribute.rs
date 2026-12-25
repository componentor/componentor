//! The attributes that aren't styles: where something is, how large it is and what an effect does. Each has a strict
//! grammar here, as the values of styles have in `value`. An element only gets those that it knows.

use super::lists::BLENDS;
use super::{number, path, transform, value};

/// What the value of an attribute is.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Length,
    /// A length that isn't negative.
    Size,
    /// One for each letter.
    Lengths,
    Number,
    /// Between so many numbers.
    Numbers(usize, usize),
    /// Numbers that aren't negative.
    Sizes(usize, usize),
    /// Whole numbers, from 1 on.
    Counts(usize, usize),
    /// From 0 to 1, or in percent.
    Share,
    Angles,
    Path,
    Points,
    Transform,
    /// One of these words, exactly.
    Word(&'static [&'static str]),
    ViewBox,
    /// `xMidYMid meet`.
    Fit,
    /// `auto`, or an angle.
    Turn,
    /// Which people see it, such as `en, nb-NO`.
    Languages,
}

const UNITS: Kind = Kind::Word(&["userSpaceOnUse", "objectBoundingBox"]);
const LARGE: usize = 1_000;

/// The elements of an effect that make a picture out of others.
pub const STEPS: &[&str] = &[
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDropShadow",
    "feFlood",
    "feGaussianBlur",
    "feMerge",
    "feMorphology",
    "feOffset",
    "feSpecularLighting",
    "feTile",
    "feTurbulence",
];

fn kind(element: &str, name: &str) -> Option<Kind> {
    if STEPS.contains(&element) || element == "filter" {
        match name {
            "x" | "y" => return Some(Kind::Length),
            "width" | "height" => return Some(Kind::Size),
            _ => {}
        }
    }
    Some(match (element, name) {
        ("svg" | "rect" | "image" | "use" | "pattern" | "mask" | "symbol", "x" | "y") => Kind::Length,
        ("svg" | "rect" | "image" | "use" | "pattern" | "mask" | "symbol", "width" | "height") => Kind::Size,
        ("rect" | "ellipse", "rx" | "ry") | ("circle" | "radialGradient", "r") | ("radialGradient", "fr") => Kind::Size,
        ("circle" | "ellipse" | "radialGradient", "cx" | "cy") | ("radialGradient", "fx" | "fy") => Kind::Length,
        ("line" | "linearGradient", "x1" | "x2" | "y1" | "y2") => Kind::Length,
        ("circle" | "ellipse" | "line" | "path" | "polygon" | "polyline" | "rect", "pathLength") => Kind::Sizes(1, 1),
        ("path", "d") => Kind::Path,
        ("polygon" | "polyline", "points") => Kind::Points,
        ("text" | "tspan", "x" | "y" | "dx" | "dy") => Kind::Lengths,
        ("text" | "tspan", "rotate") => Kind::Angles,
        ("text" | "tspan" | "textPath", "textLength") => Kind::Size,
        ("text" | "tspan" | "textPath", "lengthAdjust") => Kind::Word(&["spacing", "spacingAndGlyphs"]),
        ("textPath", "startOffset") => Kind::Length,
        ("textPath", "method") => Kind::Word(&["align", "stretch"]),
        ("textPath", "spacing") => Kind::Word(&["auto", "exact"]),
        ("textPath", "side") => Kind::Word(&["left", "right"]),
        ("linearGradient" | "radialGradient", "gradientUnits")
        | ("pattern", "patternUnits" | "patternContentUnits")
        | ("mask", "maskUnits" | "maskContentUnits")
        | ("clipPath", "clipPathUnits")
        | ("filter", "filterUnits" | "primitiveUnits") => UNITS,
        ("linearGradient" | "radialGradient", "gradientTransform") | ("pattern", "patternTransform") => Kind::Transform,
        ("linearGradient" | "radialGradient", "spreadMethod") => Kind::Word(&["pad", "reflect", "repeat"]),
        ("stop", "offset") => Kind::Share,
        ("svg" | "symbol" | "marker" | "pattern", "viewBox") => Kind::ViewBox,
        ("svg" | "symbol" | "marker" | "pattern" | "image", "preserveAspectRatio") => Kind::Fit,
        ("marker" | "symbol", "refX" | "refY") => Kind::Length,
        ("marker", "markerWidth" | "markerHeight") => Kind::Size,
        ("marker", "markerUnits") => Kind::Word(&["strokeWidth", "userSpaceOnUse"]),
        ("marker", "orient") => Kind::Turn,
        (
            "circle" | "clipPath" | "ellipse" | "g" | "image" | "line" | "path" | "polygon" | "polyline" | "rect"
            | "svg" | "switch" | "text" | "use",
            "transform",
        ) => Kind::Transform,
        ("feBlend", "mode") => Kind::Word(BLENDS),
        ("feColorMatrix", "type") => Kind::Word(&["matrix", "saturate", "hueRotate", "luminanceToAlpha"]),
        ("feColorMatrix", "values") => Kind::Numbers(1, 20),
        ("feFuncA" | "feFuncB" | "feFuncG" | "feFuncR", name) => match name {
            "type" => Kind::Word(&["identity", "table", "discrete", "linear", "gamma"]),
            "tableValues" => Kind::Numbers(1, LARGE),
            "slope" | "intercept" | "amplitude" | "exponent" | "offset" => Kind::Number,
            _ => return None,
        },
        ("feComposite", "operator") => Kind::Word(&["over", "in", "out", "atop", "xor", "lighter", "arithmetic"]),
        ("feComposite", "k1" | "k2" | "k3" | "k4") => Kind::Number,
        ("feConvolveMatrix", name) => match name {
            "order" => Kind::Counts(1, 2),
            "kernelMatrix" => Kind::Numbers(1, LARGE),
            "divisor" | "bias" | "targetX" | "targetY" => Kind::Number,
            "edgeMode" => Kind::Word(&["duplicate", "wrap", "none"]),
            "preserveAlpha" => Kind::Word(&["false", "true"]),
            _ => return None,
        },
        ("feDiffuseLighting" | "feSpecularLighting", "surfaceScale") => Kind::Number,
        ("feDiffuseLighting", "diffuseConstant") | ("feSpecularLighting", "specularConstant" | "specularExponent") => {
            Kind::Sizes(1, 1)
        }
        ("feDistantLight", "azimuth" | "elevation") | ("fePointLight" | "feSpotLight", "x" | "y" | "z") => Kind::Number,
        ("feSpotLight", "pointsAtX" | "pointsAtY" | "pointsAtZ" | "specularExponent" | "limitingConeAngle") => {
            Kind::Number
        }
        ("feDisplacementMap", "scale") => Kind::Number,
        ("feDisplacementMap", "xChannelSelector" | "yChannelSelector") => Kind::Word(&["R", "G", "B", "A"]),
        ("feDropShadow" | "feOffset", "dx" | "dy") => Kind::Number,
        ("feDropShadow" | "feGaussianBlur", "stdDeviation") | ("feMorphology", "radius") => Kind::Sizes(1, 2),
        ("feGaussianBlur", "edgeMode") => Kind::Word(&["duplicate", "wrap", "none"]),
        ("feMorphology", "operator") => Kind::Word(&["erode", "dilate"]),
        ("feTurbulence", "baseFrequency") => Kind::Sizes(1, 2),
        ("feTurbulence", "numOctaves") => Kind::Counts(1, 1),
        ("feTurbulence", "seed") => Kind::Number,
        ("feTurbulence", "stitchTiles") => Kind::Word(&["stitch", "noStitch"]),
        ("feTurbulence", "type") => Kind::Word(&["fractalNoise", "turbulence"]),
        (_, "systemLanguage" | "requiredExtensions") => Kind::Languages,
        _ => return None,
    })
}

/// Whether an element has an attribute with this name.
pub fn is_known(element: &str, name: &str) -> bool {
    kind(element, name).is_some()
}

/// The value written anew. None when it isn't understood, or when the element doesn't have it.
pub fn written(element: &str, name: &str, text: &str) -> Option<String> {
    let numbers = |from: usize, to: usize| {
        let numbers = number::list(text)?;
        (from..=to).contains(&numbers.len()).then_some(numbers)
    };
    let positive = |from, to| numbers(from, to).filter(|numbers| numbers.iter().all(|number| *number >= 0.0));
    let word = text.trim_matches(number::is_space);
    Some(match kind(element, name)? {
        Kind::Length => value::length_of(word)?,
        Kind::Size => value::length_of(word).filter(|size| !size.starts_with('-'))?,
        Kind::Lengths => lengths(text)?,
        Kind::Number => number::written_list(&numbers(1, 1)?),
        Kind::Numbers(from, to) => number::written_list(&numbers(from, to)?),
        Kind::Sizes(from, to) => number::written_list(&positive(from, to)?),
        Kind::Counts(from, to) => {
            let counts = numbers(from, to)?;
            counts
                .iter()
                .all(|count| *count >= 1.0 && count.fract() == 0.0)
                .then(|| number::written_list(&counts))?
        }
        Kind::Share => {
            let part = word.strip_suffix('%');
            let share = part.map_or_else(|| number::read(word), |part| Some(number::read(part)? / 100.0))?;
            number::written(share.clamp(0.0, 1.0))
        }
        Kind::Angles => number::written_list(&numbers(1, usize::MAX)?),
        Kind::Path => path::path(text),
        Kind::Points => path::points(text),
        Kind::Transform => transform::attribute(text)?,
        Kind::Word(words) => (*words.iter().find(|known| **known == word)?).to_owned(),
        Kind::ViewBox => number::written_list(&view_box(text)?),
        Kind::Fit => fit(word)?,
        Kind::Turn => match word {
            "auto" | "auto-start-reverse" => word.to_owned(),
            _ => number::written(number::read(word.strip_suffix("deg").unwrap_or(word))?),
        },
        Kind::Languages => {
            let known = |char: char| char.is_ascii_alphanumeric() || "-_, :/.#".contains(char);
            (!word.is_empty() && word.chars().all(known)).then(|| word.to_owned())?
        }
    })
}

pub fn view_box(text: &str) -> Option<[f64; 4]> {
    let numbers: [f64; 4] = number::list(text)?.try_into().ok()?;
    (numbers[2] > 0.0 && numbers[3] > 0.0).then_some(numbers)
}

fn lengths(text: &str) -> Option<String> {
    let mut lengths = Vec::new();
    for part in text.trim_matches(number::is_space).split(',') {
        let before = lengths.len();
        for length in part.split(number::is_space).filter(|length| !length.is_empty()) {
            lengths.push(value::length_of(length)?);
        }
        if lengths.len() == before {
            return None;
        }
    }
    Some(lengths.join(" "))
}

fn fit(text: &str) -> Option<String> {
    let mut words = text.split(number::is_space).filter(|word| !word.is_empty());
    let place = words.next()?;
    let known = ["xMin", "xMid", "xMax"].iter().any(|across| {
        let down = place.strip_prefix(across);
        down.is_some_and(|down| ["YMin", "YMid", "YMax"].contains(&down))
    });
    let how = words.next();
    let right = (known || place == "none") && matches!(how, None | Some("meet" | "slice")) && words.next().is_none();
    right.then(|| match how {
        Some("slice") if known => format!("{place} slice"),
        _ => place.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::written;

    #[test]
    fn an_attribute_is_written_in_one_way_or_not_at_all() {
        for (element, name, value, expected) in [
            ("rect", "x", " 1.0px ", Some("1")),
            ("rect", "width", "-1", None),
            ("rect", "width", "auto", None),
            ("rect", "d", "M0 0", None),
            ("g", "x", "1", None),
            ("svg", "width", "100%", Some("100%")),
            ("text", "x", "1px 2,3", Some("1 2 3")),
            ("text", "x", "1,,2", None),
            ("path", "d", "M0 0t1 1", Some("M0 0q0 0 1 1")),
            ("path", "transform", "scale(2", None),
            ("stop", "offset", "50%", Some(".5")),
            ("svg", "viewBox", "0,0 9-1", None),
            ("svg", "viewBox", "0-1 9 9", Some("0 -1 9 9")),
            ("svg", "preserveAspectRatio", "xMidYMid  slice", Some("xMidYMid slice")),
            ("svg", "preserveAspectRatio", "xMid", None),
            ("svg", "preserveAspectRatio", "none slice", Some("none")),
            ("marker", "orient", "45deg", Some("45")),
            ("mask", "maskUnits", "UserSpaceOnUse", None),
            ("feMorphology", "radius", "1 -1", None),
            ("feConvolveMatrix", "order", "3.5", None),
            ("feFuncR", "tableValues", "0 .5 1", Some("0 .5 1")),
            ("switch", "systemLanguage", "en, nb-NO", Some("en, nb-NO")),
        ] {
            assert_eq!(
                written(element, name, value).as_deref(),
                expected,
                "{element} {name}: {value}"
            );
        }
    }
}
