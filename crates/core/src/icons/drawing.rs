//! A drawing that people brought, as what it's made of and never as the text that they sent.
//!
//! What is stored is a tree of parts from the lists here, with values that each have a grammar. The text for a page is
//! written from that every time. So there is no way from a file, a backup or an import to a page for anything that isn't on
//! the lists: a tree with something else in it is no drawing, and isn't shown.

use std::fmt::Write as _;

use serde_json::{Map, Value as Json, json};

/// How many parts a drawing has at most.
pub const MOST_PARTS: usize = 1_000;
/// How many parts can be in each other.
const DEEPEST: usize = 24;
/// How many letters all of its values have together.
pub const MOST_LETTERS: usize = 40_000;
/// How many parts are cut out by others. Each costs a browser as much as the whole drawing.
const MOST_CUT: usize = 24;

/// The color of the text around it.
pub const OF_THE_TEXT: &str = "currentColor";

/// What the value of an attribute is.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Number,
    Numbers,
    Path,
    Transform,
    Color,
    /// A color, nothing, or a gradient.
    Paint,
    /// Another part, by its number.
    Part,
    /// The number that others know the part by.
    Own,
    Word(&'static [&'static str]),
}

const UNITS: Kind = Kind::Word(&["userSpaceOnUse", "objectBoundingBox"]);
const RULE: Kind = Kind::Word(&["nonzero", "evenodd"]);

/// What every shape and group can have.
const LOOKS: &[(&str, Kind)] = &[
    ("clip-path", Kind::Part),
    ("clip-rule", RULE),
    ("display", Kind::Word(&["none"])),
    ("fill", Kind::Paint),
    ("fill-opacity", Kind::Number),
    ("fill-rule", RULE),
    ("mask", Kind::Part),
    ("opacity", Kind::Number),
    ("stroke", Kind::Paint),
    ("stroke-dasharray", Kind::Numbers),
    ("stroke-dashoffset", Kind::Number),
    ("stroke-linecap", Kind::Word(&["butt", "round", "square"])),
    ("stroke-linejoin", Kind::Word(&["miter", "round", "bevel"])),
    ("stroke-miterlimit", Kind::Number),
    ("stroke-opacity", Kind::Number),
    ("stroke-width", Kind::Number),
    ("transform", Kind::Transform),
    ("visibility", Kind::Word(&["visible", "hidden", "collapse"])),
];

const PLACE: &[(&str, Kind)] = &[
    ("height", Kind::Number),
    ("rx", Kind::Number),
    ("ry", Kind::Number),
    ("width", Kind::Number),
    ("x", Kind::Number),
    ("y", Kind::Number),
];

const GRADIENT: &[(&str, Kind)] = &[
    ("gradientTransform", Kind::Transform),
    ("gradientUnits", UNITS),
    ("href", Kind::Part),
    ("id", Kind::Own),
    ("spreadMethod", Kind::Word(&["pad", "reflect", "repeat"])),
];

/// An element: its name, whether it looks like something itself, and the attributes that it can have.
type Element = (&'static str, bool, &'static [&'static [(&'static str, Kind)]]);

/// Every element that a drawing can have, whether it looks like something itself, and what else it can have.
const ELEMENTS: &[Element] = &[
    (
        "circle",
        true,
        &[&[("cx", Kind::Number), ("cy", Kind::Number), ("r", Kind::Number)]],
    ),
    ("clipPath", true, &[&[("clipPathUnits", UNITS), ("id", Kind::Own)]]),
    ("defs", false, &[]),
    (
        "ellipse",
        true,
        &[&[
            ("cx", Kind::Number),
            ("cy", Kind::Number),
            ("rx", Kind::Number),
            ("ry", Kind::Number),
        ]],
    ),
    ("g", true, &[]),
    (
        "line",
        true,
        &[&[
            ("x1", Kind::Number),
            ("x2", Kind::Number),
            ("y1", Kind::Number),
            ("y2", Kind::Number),
        ]],
    ),
    (
        "linearGradient",
        false,
        &[
            GRADIENT,
            &[
                ("x1", Kind::Number),
                ("x2", Kind::Number),
                ("y1", Kind::Number),
                ("y2", Kind::Number),
            ],
        ],
    ),
    (
        "mask",
        true,
        &[
            PLACE,
            &[
                ("id", Kind::Own),
                ("mask-type", Kind::Word(&["luminance", "alpha"])),
                ("maskContentUnits", UNITS),
                ("maskUnits", UNITS),
            ],
        ],
    ),
    ("path", true, &[&[("d", Kind::Path)]]),
    ("polygon", true, &[&[("points", Kind::Numbers)]]),
    ("polyline", true, &[&[("points", Kind::Numbers)]]),
    (
        "radialGradient",
        false,
        &[
            GRADIENT,
            &[
                ("cx", Kind::Number),
                ("cy", Kind::Number),
                ("fr", Kind::Number),
                ("fx", Kind::Number),
                ("fy", Kind::Number),
                ("r", Kind::Number),
            ],
        ],
    ),
    ("rect", true, &[PLACE]),
    (
        "stop",
        false,
        &[&[
            ("offset", Kind::Number),
            ("stop-color", Kind::Color),
            ("stop-opacity", Kind::Number),
        ]],
    ),
];

fn element(name: &str) -> Option<&'static Element> {
    ELEMENTS.iter().find(|(element, ..)| *element == name)
}

/// What the attribute `name` of an element is. `None` when it can't have it.
fn attribute(element: &str, name: &str) -> Option<&'static (&'static str, Kind)> {
    let (_, has_looks, own) = self::element(element)?;
    let looks = has_looks.then_some(&LOOKS);
    let mut all = own.iter().chain(looks).flat_map(|some| some.iter());
    all.find(|(attribute, _)| *attribute == name)
}

/// Whether a drawing can have this element.
#[must_use]
pub fn is_element(name: &str) -> bool {
    element(name).is_some()
}

/// Whether an element can have an attribute with this value. `None` when it can't have the attribute at all.
#[must_use]
pub fn takes(element: &str, name: &str, value: &str) -> Option<bool> {
    attribute(element, name).map(|(_, kind)| kind.takes(value))
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_suffix('%').unwrap_or(text);
    let digits = digits.strip_prefix('-').unwrap_or(digits);
    let known = |char: char| char.is_ascii_digit() || char == '.';
    digits.chars().all(known) && digits.parse::<f64>().is_ok_and(f64::is_finite)
}

fn is_color(text: &str) -> bool {
    let digits =
        |digits: &str| matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|char| char.is_ascii_hexdigit());
    text == OF_THE_TEXT
        || text.strip_prefix('#').is_some_and(digits)
        // A name, such as `red`.
        || ((3..=20).contains(&text.len()) && text.chars().all(|char| char.is_ascii_lowercase()))
        || ["rgb(", "rgba("].iter().any(|start| {
            let inside = text.strip_prefix(start).and_then(|rest| rest.strip_suffix(')'));
            inside.is_some_and(|inside| inside.split([',', ' ', '/']).filter(|one| !one.is_empty()).all(is_number))
        })
}

/// `@3`, for the part with that number. How a page refers to it isn't known before it's written.
fn part(text: &str) -> Option<u16> {
    text.strip_prefix('@').and_then(number)
}

fn number(text: &str) -> Option<u16> {
    let is_plain = text.bytes().all(|byte| byte.is_ascii_digit());
    is_plain.then(|| text.parse().ok()).flatten()
}

fn is_transform(text: &str) -> bool {
    text.split_inclusive(')').all(|step| {
        let step = step.trim();
        let inside = step
            .split_once('(')
            .and_then(|(name, rest)| Some((name, rest.strip_suffix(')')?)));
        inside.is_some_and(|(name, inside)| {
            ["matrix", "translate", "scale", "rotate", "skewX", "skewY"].contains(&name) && is_numbers(inside)
        })
    })
}

fn is_numbers(text: &str) -> bool {
    let known = |char: char| char.is_ascii_digit() || " ,.-".contains(char);
    text.chars().all(known)
}

fn is_path(text: &str) -> bool {
    let known = |char: char| char.is_ascii_digit() || " ,.-MmLlHhVvCcSsQqTtAaZz".contains(char);
    text.starts_with(['M', 'm']) && text.chars().all(known)
}

impl Kind {
    fn takes(self, value: &str) -> bool {
        match self {
            Self::Number => is_number(value),
            Self::Numbers => is_numbers(value),
            Self::Path => is_path(value),
            Self::Transform => is_transform(value),
            Self::Color => is_color(value),
            // `none` is a color by its letters.
            Self::Paint => is_color(value) || part(value).is_some(),
            Self::Part => part(value).is_some(),
            Self::Own => number(value).is_some(),
            Self::Word(words) => words.contains(&value),
        }
    }
}

/// A part of a drawing: a shape, a group, or what others are painted or cut out with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    element: &'static str,
    /// In the order of the alphabet.
    attributes: Vec<(&'static str, String)>,
    parts: Vec<Self>,
}

impl Part {
    /// A part, if it's one that a drawing can have. Attributes that it can't have, or with a value that isn't one, aren't
    /// there.
    #[must_use]
    pub fn new<'a>(
        element: &str,
        attributes: impl IntoIterator<Item = (&'a str, String)>,
        parts: Vec<Self>,
    ) -> Option<Self> {
        let (element, ..) = self::element(element)?;
        let known = |(name, value): (&str, String)| {
            let (name, kind) = attribute(element, name)?;
            kind.takes(&value).then_some((*name, value))
        };
        let mut attributes: Vec<_> = attributes.into_iter().filter_map(known).collect();
        attributes.sort_unstable();
        attributes.dedup_by_key(|(name, _)| *name);
        Some(Self {
            element,
            attributes,
            parts,
        })
    }

    fn get(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(attribute, _)| *attribute == name);
        found.map(|(_, value)| value.as_str())
    }

    fn to_json(&self) -> Json {
        let mut json = Map::new();
        for (name, value) in &self.attributes {
            json.insert((*name).to_owned(), value.clone().into());
        }
        if !self.parts.is_empty() {
            json.insert("parts".into(), self.parts.iter().map(Self::to_json).collect());
        }
        json!({ self.element: json })
    }

    /// `None` for anything that isn't on the lists.
    fn from_json(json: &Json, deep: usize) -> Option<Self> {
        let whole = json.as_object().filter(|whole| whole.len() == 1 && deep <= DEEPEST)?;
        let (name, inside) = whole.iter().next()?;
        let inside = inside.as_object()?;
        let parts = match inside.get("parts") {
            Some(parts) => parts_from(parts, deep + 1)?,
            None => Vec::new(),
        };
        let attributes = inside.iter().filter(|(name, _)| *name != "parts");
        let attributes: Option<Vec<_>> = attributes
            .map(|(name, value)| Some((name.as_str(), value.as_str()?.to_owned())))
            .collect();
        let attributes = attributes?;
        let count = attributes.len();
        Self::new(name, attributes, parts).filter(|part| part.attributes.len() == count)
    }

    fn write(&self, html: &mut String, ids: &str) {
        let _ = write!(html, "<{}", self.element);
        for (name, value) in &self.attributes {
            let _ = match part(value) {
                Some(part) if *name == "href" => write!(html, " href=\"#{ids}-{part}\""),
                Some(part) => write!(html, " {name}=\"url(#{ids}-{part})\""),
                None if *name == "id" => write!(html, " id=\"{ids}-{value}\""),
                None => write!(html, " {name}=\"{value}\""),
            };
        }
        if self.parts.is_empty() {
            html.push_str("/>");
            return;
        }
        html.push('>');
        for part in &self.parts {
            part.write(html, ids);
        }
        let _ = write!(html, "</{}>", self.element);
    }
}

fn parts_from(json: &Json, deep: usize) -> Option<Vec<Part>> {
    json.as_array()?
        .iter()
        .map(|part| Part::from_json(part, deep))
        .collect()
}

/// Why parts are no icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoIcon {
    /// Nothing of it can be seen.
    Empty,
    /// It's more than an icon has.
    TooMuch,
}

/// A drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    /// The part of the plane that is seen: from where, how wide and how high.
    seen: String,
    /// Whether it has colors of its own. One without them has the color of the text around it.
    has_colors: bool,
    parts: Vec<Part>,
}

/// The colors that a shape has, or has from what is around it.
#[derive(Debug, Clone, Copy)]
struct Paints<'a> {
    fill: &'a str,
    stroke: &'a str,
}

/// What a browser uses when a drawing doesn't say.
const USUAL: Paints = Paints {
    fill: BLACK,
    stroke: NOTHING,
};
const BLACK: &str = "#000";
const NOTHING: &str = "none";

impl<'a> Paints<'a> {
    fn of(self, part: &'a Part) -> Self {
        Self {
            fill: part.get("fill").unwrap_or(self.fill),
            stroke: part.get("stroke").unwrap_or(self.stroke),
        }
    }
}

/// Black has several names.
fn plain(color: &str) -> &str {
    match color {
        "black" | "#000000" => BLACK,
        color => color,
    }
}

/// Every color that is seen. What cuts others out has none.
fn colors<'a>(parts: &'a [Part], around: Paints<'a>, found: &mut Vec<&'a str>) {
    for part in parts {
        let paints = around.of(part);
        match part.element {
            "clipPath" | "mask" => {}
            "circle" | "ellipse" | "path" | "polygon" | "polyline" | "rect" => {
                found.extend([paints.fill, paints.stroke])
            }
            "line" => found.push(paints.stroke),
            // It's seen as the color of a shape, and that is no plain one.
            _ => colors(&part.parts, paints, found),
        }
    }
}

/// Give every part the color of the text.
fn follow_the_text(parts: &mut [Part], around: Paints) {
    for part in parts {
        if part.element == "clipPath" {
            continue;
        }
        let owned = [part.get("fill"), part.get("stroke")].map(|paint| paint.map(str::to_owned));
        let paints = Paints {
            fill: owned[0].as_deref().unwrap_or(around.fill),
            stroke: owned[1].as_deref().unwrap_or(around.stroke),
        };
        if part.element == "mask" {
            // How bright its colors are says how much is seen. So it keeps them, also those from around it.
            part.set("fill", paints.fill);
            part.set("stroke", paints.stroke);
            continue;
        }
        for (name, own) in ["fill", "stroke"].into_iter().zip(&owned) {
            if own.as_deref().is_some_and(|own| own != NOTHING) {
                part.set(name, OF_THE_TEXT);
            }
        }
        follow_the_text(&mut part.parts, paints);
    }
}

impl Part {
    fn set(&mut self, name: &'static str, value: &str) {
        self.attributes.retain(|(attribute, _)| *attribute != name);
        self.attributes.push((name, value.to_owned()));
        self.attributes.sort_unstable();
    }
}

impl Drawing {
    /// A drawing of these parts, where `seen` is from where, how wide and how high: `0 0 24 24`.
    ///
    /// One with a single color gets that of the text around it, whatever it was. One with several keeps them.
    ///
    /// # Errors
    ///
    /// [`NoIcon`] says why it isn't one.
    pub fn new(seen: &str, mut parts: Vec<Part>) -> std::result::Result<Self, NoIcon> {
        let mut found = Vec::new();
        colors(&parts, USUAL, &mut found);
        found.retain(|color| *color != NOTHING);
        let mut all: Vec<_> = found.into_iter().map(plain).collect();
        all.sort_unstable();
        all.dedup();
        // One that can be seen through isn't only a color.
        let is_plain =
            |color: &str| !color.contains(['(', '@']) && !(color.starts_with('#') && matches!(color.len(), 5 | 9));
        let has_colors = match all[..] {
            [] => return Err(NoIcon::Empty),
            [color] => !is_plain(color),
            [BLACK, OF_THE_TEXT] => false,
            _ => true,
        };
        if !has_colors {
            follow_the_text(&mut parts, USUAL);
        }
        let drawing = Self {
            seen: seen.to_owned(),
            has_colors,
            parts,
        };
        if drawing.is_one() {
            Ok(drawing)
        } else {
            Err(NoIcon::TooMuch)
        }
    }

    fn is_one(&self) -> bool {
        let sides: Vec<f64> = self.seen.split(' ').filter_map(|side| side.parse().ok()).collect();
        let is_box = is_numbers(&self.seen) && sides.len() == 4 && sides[2] > 0.0 && sides[3] > 0.0;
        // The parts, how many are cut out, and the letters.
        fn count(parts: &[Part], deep: usize, all: &mut [usize; 3]) -> bool {
            deep <= DEEPEST
                && parts.iter().all(|part| {
                    all[0] += 1;
                    all[1] += usize::from(part.get("mask").is_some()) + usize::from(part.get("clip-path").is_some());
                    all[2] += part.attributes.iter().map(|(_, value)| value.len()).sum::<usize>();
                    count(&part.parts, deep + 1, all)
                })
        }
        let mut all = [0; 3];
        is_box
            && count(&self.parts, 0, &mut all)
            && all[0] <= MOST_PARTS
            && all[1] <= MOST_CUT
            && all[2] <= MOST_LETTERS
    }

    /// Whether it has colors of its own, and not the one of the text.
    #[must_use]
    pub const fn has_colors(&self) -> bool {
        self.has_colors
    }

    /// It as it's stored.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "seen": self.seen,
            "colors": self.has_colors,
            "parts": self.parts.iter().map(Part::to_json).collect::<Json>(),
        })
    }

    /// Read what was stored. `None` when anything in it isn't what a drawing has.
    #[must_use]
    pub fn from_json(json: &Json) -> Option<Self> {
        let drawing = Self {
            seen: json.get("seen")?.as_str()?.to_owned(),
            has_colors: json.get("colors")?.as_bool()?,
            parts: parts_from(json.get("parts")?, 0)?,
        };
        drawing.is_one().then_some(drawing)
    }

    /// It for a page, as the element `svg`. `ids` goes in front of the names inside it, so that two drawings on one page
    /// never have the same. It's made of letters, digits and `-`.
    ///
    /// The page's style is for the built-in ones, which are lines. So what it says is said again inside, as it's when
    /// nobody says anything.
    #[must_use]
    pub fn html(&self, ids: &str, class: &str) -> String {
        let ids: String = ids
            .chars()
            .filter(|char| char.is_ascii_alphanumeric() || *char == '-')
            .collect();
        let fill = if self.has_colors { BLACK } else { OF_THE_TEXT };
        let mut html = String::from("<svg");
        if !class.is_empty() {
            let _ = write!(html, " class=\"{class}\"");
        }
        let _ = write!(
            html,
            " viewBox=\"{}\" aria-hidden=\"true\"><g fill=\"{fill}\" stroke=\"none\" stroke-width=\"1\" \
             stroke-linecap=\"butt\" stroke-linejoin=\"miter\">",
            self.seen
        );
        for part in &self.parts {
            part.write(&mut html, &ids);
        }
        html.push_str("</g></svg>");
        html
    }

    /// It as a file of its own, for programs.
    #[must_use]
    pub fn file(&self) -> String {
        let html = self.html("i", "");
        html.replacen("<svg", "<svg xmlns=\"http://www.w3.org/2000/svg\"", 1)
            .replacen(" aria-hidden=\"true\"", "", 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(element: &str, attributes: &[(&str, &str)], parts: Vec<Part>) -> Part {
        let attributes = attributes.iter().map(|(name, value)| (*name, (*value).to_owned()));
        Part::new(element, attributes, parts).unwrap()
    }

    fn drawn(parts: Vec<Part>) -> Drawing {
        Drawing::new("0 0 24 24", parts).unwrap()
    }

    #[test]
    fn a_line_and_a_filled_icon_follow_the_text() {
        let line = drawn(vec![one(
            "g",
            &[("fill", "none"), ("stroke", "#1a1a1a"), ("stroke-width", "2")],
            vec![one("path", &[("d", "M1 1L2 2")], vec![])],
        )]);
        assert!(!line.has_colors());
        assert!(
            line.html("a", "")
                .contains(r#"<g fill="none" stroke="currentColor" stroke-width="2"><path d="M1 1L2 2"/>"#)
        );
        // Nothing said is black, and that is the color of the text too.
        let filled = drawn(vec![one("path", &[("d", "M1 1L2 2z")], vec![])]);
        assert!(!filled.has_colors());
        assert!(filled.html("a", "icon").starts_with(
            r#"<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><g fill="currentColor" stroke="none""#
        ));
    }

    #[test]
    fn several_colors_stay() {
        let two = drawn(vec![
            one("rect", &[("width", "24"), ("height", "24"), ("fill", "#fff")], vec![]),
            one("circle", &[("r", "4"), ("fill", "red")], vec![]),
        ]);
        assert!(two.has_colors());
        let html = two.html("a", "");
        assert!(
            html.contains(r##"fill="#fff""##) && html.contains(r#"fill="red""#) && html.contains(r##"<g fill="#000""##)
        );
        let seen_through = drawn(vec![one("circle", &[("r", "4"), ("fill", "rgba(0,0,0,.5)")], vec![])]);
        assert!(seen_through.has_colors());
    }

    #[test]
    fn a_mask_keeps_its_colors_and_what_it_cuts_follows_the_text() {
        let mask = one(
            "mask",
            &[("id", "0")],
            vec![
                one("rect", &[("fill", "#fff"), ("width", "24"), ("height", "24")], vec![]),
                one("circle", &[("r", "4")], vec![]),
            ],
        );
        let shape = one(
            "path",
            &[("d", "M1 1L2 2z"), ("fill", "#123456"), ("mask", "@0")],
            vec![],
        );
        let html = drawn(vec![mask, shape]).html("x-1", "");
        assert!(
            html.contains(r##"<mask fill="#000" id="x-1-0" stroke="none">"##),
            "{html}"
        );
        assert!(html.contains(r##"fill="#fff""##));
        assert!(
            html.contains(r##"<path d="M1 1L2 2z" fill="currentColor" mask="url(#x-1-0)"/>"##),
            "{html}"
        );
    }

    #[test]
    fn a_gradient_has_its_own_name_on_a_page() {
        let stop = one("stop", &[("offset", "0"), ("stop-color", "red")], vec![]);
        let gradient = one("linearGradient", &[("id", "1")], vec![stop]);
        let other = one("linearGradient", &[("id", "2"), ("href", "@1")], vec![]);
        let shape = one("path", &[("d", "M0 0z"), ("fill", "@2")], vec![]);
        let drawing = drawn(vec![gradient, other, shape]);
        assert!(drawing.has_colors());
        let html = drawing.html("menu-2", "");
        for part in [
            r#"id="menu-2-1""#,
            r##"href="#menu-2-1""##,
            r##"fill="url(#menu-2-2)""##,
        ] {
            assert!(html.contains(part), "{part} {html}");
        }
        assert_eq!(Drawing::from_json(&drawing.to_json()).unwrap(), drawing);
    }

    /// Whatever is in a backup or an import.
    #[test]
    fn nothing_else_than_a_drawing_is_read() {
        let path = |name: &str, value: &str| json!([{ "path": { "d": "M0 0z", name: value } }]);
        let of = |parts: Json| Drawing::from_json(&json!({ "seen": "0 0 24 24", "colors": true, "parts": parts }));
        assert!(of(path("fill", "red")).is_some());
        for (name, value) in [
            ("onload", "alert(1)"),
            ("style", "fill:red"),
            ("href", "@1"),
            ("fill", "url(https://example.com/#a)"),
            ("fill", "red\" onload=\"alert(1)"),
            ("fill", "RED"),
            ("stroke-width", "1\"/><script>"),
            ("stroke-width", ""),
            ("transform", "rotate(1) url(1)"),
            ("transform", "rotate(1"),
            ("class", "a"),
        ] {
            assert!(of(path(name, value)).is_none(), "{name}={value}");
        }
        for parts in [
            json!([{ "script": {} }]),
            json!([{ "image": { "href": "@1" } }]),
            json!([{ "foreignObject": {} }]),
            json!([{ "path": { "d": "javascript:1" } }]),
            json!([{ "g": {}, "path": {} }]),
            json!([{ "g": { "parts": "x" } }]),
            json!(["text"]),
            json!({}),
        ] {
            assert!(of(parts.clone()).is_none(), "{parts}");
        }
        for seen in ["", "0 0 24", "0 0 0 24", "0 0 24 24\"", "0 0 24 24 24"] {
            let json = json!({ "seen": seen, "colors": false, "parts": path("fill", "red") });
            assert!(Drawing::from_json(&json).is_none(), "{seen}");
        }
        let mut deep = json!({ "g": {} });
        for _ in 0..40 {
            deep = json!({ "g": { "parts": [deep] } });
        }
        assert!(of(json!([deep])).is_none());
        assert!(of(json!(vec![json!({ "g": {} }); MOST_PARTS + 1])).is_none());
    }
}
