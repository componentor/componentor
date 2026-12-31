//! How an element looks: its own changes to its style, for each of three widths (record 0005, decisions 18 to 21).
//!
//! ```json
//! {"base": {"paddingBlockStart": "space.20", "columns": 3}, "phone": {"columns": 1}}
//! ```
//!
//! `base` counts everywhere, `tablet` below 1,024 pixels and `phone` below 768. What a style can say is the closed list
//! in [`ALL`]. A value is a token of the site's [design](crate::design), such as `space.8`, or one of a few typed
//! things, such as `12px` or `#7a4a1f`. **None of what someone wrote gets into the CSS as it was:** it's read, and
//! written again from its parts. So a style can't have an address, a script, a rule for something else on the page, or
//! anything that isn't in the list.
//!
//! What a newer version saved, and this one can't read, is kept and not shown.
//!
//! Beside the widths, a style has [words](WORDS) about the element: `called`, which is what people call it where they
//! build, `named`, the [named style](named) that it has the look of, and `example`, which says that its text came with
//! something that was made already. `motion` says how it [moves](super::motion), on every width. And `from` says what it shows of the entry or the site: see [`value`](super::value). They are here, and not beside `props`, because every version so far keeps whatever is
//! in a style and refuses a page with anything else that it doesn't know.

mod named;
mod sheet;

use std::fmt::Write as _;

use serde_json::{Map, Value as Json, json};

use super::element::{Definition, one_line};
use super::motion::{self, MOTION};
use super::value::{self, FROM};
use crate::design::{self, Color, Group, Length, Number, rounded};
use crate::schema::describe;
use crate::{Error, Result};
pub(super) use named::NONE;
pub use named::{NamedStyle, NamedStyles};
pub(super) use sheet::{Sheet, counts};

/// The widths that a style can be for, with the one below which each counts. A narrower one takes over what the wider
/// ones say, until it says something itself.
pub const WIDTHS: [(&str, Option<u32>); 3] = [("base", None), ("tablet", Some(1024)), ("phone", Some(768))];

/// What people call an element, where they build. Visitors never get it.
pub(super) const CALLED: &str = "called";
/// The [named style](NamedStyles) that an element has the look of.
pub(super) const NAMED: &str = "named";
/// The [mark](mark_of) of the text that an element was made with, when that is an example of what to write there. It's an
/// example for as long as the text has the same mark. So whoever writes something else has nothing to take away, undo brings
/// the example back as one, and nobody's own words are ever taken for one of ours.
pub(super) const EXAMPLE: &str = "example";
/// What a style says beside the widths.
const WORDS: [&str; 3] = [CALLED, NAMED, EXAMPLE];
/// Those that are written in the code.
pub(super) const IN_CODE: [&str; 2] = [CALLED, NAMED];
/// The most characters in what an element is called.
const MAX_CALLED: usize = 80;
/// The property that nothing is seen of an element with.
const HIDDEN: &str = "hidden";

/// What a property of a style takes.
#[derive(Debug, Clone, Copy)]
pub(super) enum Takes {
    Color,
    /// A length, or a token of the group.
    Length {
        from: Option<Group>,
        may_be_negative: bool,
    },
    /// Only a token of the group.
    Token(Group),
    /// One of these names, with what it is in CSS.
    Choice(&'static [(&'static str, &'static str)]),
    /// A number from one to another.
    Number {
        least: f64,
        most: f64,
        is_whole: bool,
    },
    /// Yes. There's no "no": that is the same as not saying it.
    Yes,
}

/// One thing that a style can say.
#[derive(Debug)]
pub(super) struct Property {
    pub name: &'static str,
    /// What it is in CSS, with `$` for the value. Empty for something that isn't said in CSS.
    css: &'static str,
    pub takes: Takes,
}

const fn length(from: Option<Group>) -> Takes {
    Takes::Length {
        from,
        may_be_negative: false,
    }
}

const fn number(least: f64, most: f64, is_whole: bool) -> Takes {
    Takes::Number { least, most, is_whole }
}

pub(super) const fn property(name: &'static str, css: &'static str, takes: Takes) -> Property {
    Property { name, css, takes }
}

const SPACE: Takes = length(Some(Group::Space));
const MARGIN: Takes = Takes::Length {
    from: Some(Group::Space),
    may_be_negative: true,
};

/// Everything that a style can say, in the order that it's written in.
pub(super) const ALL: &[Property] = &[
    // First, because the colors after it can be others.
    property(
        "scheme",
        "color-scheme:$;background-color:var(--color-page);color:var(--color-text)",
        Takes::Choice(&[("light", "light"), ("dark", "dark")]),
    ),
    property("font", "font-family:$", Takes::Token(Group::Font)),
    property("fontSize", "font-size:$", length(Some(Group::Size))),
    property("fontWeight", "font-weight:$", number(100.0, 900.0, true)),
    property("lineHeight", "line-height:$", number(0.8, 3.0, false)),
    property(
        "letterSpacing",
        "letter-spacing:$",
        Takes::Length {
            from: None,
            may_be_negative: true,
        },
    ),
    property(
        "textAlign",
        "text-align:$",
        Takes::Choice(&[("start", "start"), ("center", "center"), ("end", "end")]),
    ),
    property("color", "color:$", Takes::Color),
    property("background", "background-color:$", Takes::Color),
    property("paddingBlockStart", "padding-block-start:$", SPACE),
    property("paddingBlockEnd", "padding-block-end:$", SPACE),
    property("paddingInlineStart", "padding-inline-start:$", SPACE),
    property("paddingInlineEnd", "padding-inline-end:$", SPACE),
    property("marginBlockStart", "margin-block-start:$", MARGIN),
    property("marginBlockEnd", "margin-block-end:$", MARGIN),
    property("marginInlineStart", "margin-inline-start:$", MARGIN),
    property("marginInlineEnd", "margin-inline-end:$", MARGIN),
    property("borderWidth", "border-style:solid;border-width:$", length(None)),
    property("borderColor", "border-color:$", Takes::Color),
    property("radius", "border-radius:$", length(Some(Group::Radius))),
    property("shadow", "box-shadow:$", Takes::Token(Group::Shadow)),
    property("thickness", "border-block-start-width:$", length(None)),
    property("width", "width:$", length(Some(Group::Width))),
    property("maxWidth", "max-width:$", length(Some(Group::Width))),
    property("minHeight", "min-height:$", length(None)),
    property("height", "height:$", SPACE),
    property(
        "direction",
        "flex-direction:$",
        Takes::Choice(&[("column", "column"), ("row", "row")]),
    ),
    property("wrap", "flex-wrap:wrap", Takes::Yes),
    property(
        "columns",
        "grid-template-columns:repeat($,minmax(0,1fr))",
        number(1.0, 12.0, true),
    ),
    property(
        "columnWidth",
        "grid-template-columns:repeat(auto-fill,minmax(min($,100%),1fr))",
        length(None),
    ),
    property("gap", "gap:$", SPACE),
    property(
        "align",
        "align-items:$",
        Takes::Choice(&[
            ("stretch", "stretch"),
            ("start", "flex-start"),
            ("center", "center"),
            ("end", "flex-end"),
            ("baseline", "baseline"),
        ]),
    ),
    property(
        "justify",
        "justify-content:$",
        Takes::Choice(&[
            ("start", "flex-start"),
            ("center", "center"),
            ("end", "flex-end"),
            ("between", "space-between"),
        ]),
    ),
    property(
        "alignSelf",
        "align-self:$",
        Takes::Choice(&[
            ("stretch", "stretch"),
            ("start", "flex-start"),
            ("center", "center"),
            ("end", "flex-end"),
        ]),
    ),
    property("grow", "flex:$ 1 0;min-width:0", number(1.0, 12.0, true)),
    property("span", "grid-column:span $", number(1.0, 12.0, true)),
    // The element says in its own CSS what these are about.
    property(
        "ratio",
        "--ratio:$",
        Takes::Choice(&[
            ("16:9", "16/9"),
            ("3:2", "3/2"),
            ("4:3", "4/3"),
            ("1:1", "1"),
            ("4:5", "4/5"),
            ("3:4", "3/4"),
            ("2:3", "2/3"),
        ]),
    ),
    property("round", "--round:$", length(Some(Group::Radius))),
    // Last, so that nothing before it shows the element again.
    property(HIDDEN, "display:none", Takes::Yes),
];

/// The styles that belong together, as an element says which it takes.
const GROUPS: [(&str, &[&str]); 17] = [
    (
        "typography",
        &[
            "font",
            "fontSize",
            "fontWeight",
            "lineHeight",
            "letterSpacing",
            "textAlign",
            "color",
        ],
    ),
    ("icon", &["fontSize", "color"]),
    ("background", &["scheme", "background"]),
    (
        "padding",
        &[
            "paddingBlockStart",
            "paddingBlockEnd",
            "paddingInlineStart",
            "paddingInlineEnd",
        ],
    ),
    (
        "margin",
        &[
            "marginBlockStart",
            "marginBlockEnd",
            "marginInlineStart",
            "marginInlineEnd",
        ],
    ),
    ("border", &["borderWidth", "borderColor", "radius", "shadow"]),
    ("line", &["thickness", "color"]),
    ("size", &["width", "maxWidth"]),
    ("height", &["minHeight"]),
    ("space", &["height"]),
    ("layout", &["gap", "align", "justify"]),
    ("direction", &["direction", "wrap"]),
    ("columns", &["columns", "columnWidth"]),
    ("place", &["alignSelf", "grow", "span", "hidden"]),
    ("hiding", &["hidden"]),
    ("picture", &["ratio", "round"]),
    ("ratio", &["ratio"]),
];

/// Short names for two properties at once. They are stored as those two.
pub(super) const PAIRS: [(&str, [&str; 2]); 4] = [
    ("paddingBlock", ["paddingBlockStart", "paddingBlockEnd"]),
    ("paddingInline", ["paddingInlineStart", "paddingInlineEnd"]),
    ("marginBlock", ["marginBlockStart", "marginBlockEnd"]),
    ("marginInline", ["marginInlineStart", "marginInlineEnd"]),
];

/// The names of the properties in a group.
pub(super) fn of_group(name: &str) -> Option<&'static [&'static str]> {
    GROUPS.iter().find(|(group, _)| *group == name).map(|(_, names)| *names)
}

/// The groups with their properties.
pub(super) fn groups() -> impl Iterator<Item = (&'static str, impl Iterator<Item = &'static Property>)> {
    GROUPS.iter().map(|(name, properties)| {
        let properties = properties.iter();
        (
            *name,
            properties.filter_map(|name| ALL.iter().find(|property| property.name == *name)),
        )
    })
}

impl Property {
    /// A value in the form to store. `None` when it isn't one.
    pub fn read(&self, value: &Json) -> Option<Json> {
        let text = value.as_str();
        match self.takes {
            Takes::Color => {
                let text = text?;
                let color = || Color::read(text).map(|color| color.to_string());
                let named = || (text == "transparent" || is_token_of(text, Group::Color)).then(|| text.to_owned());
                named().or_else(color).map(Json::String)
            }
            Takes::Length { from, may_be_negative } => {
                let text = text?;
                if from.is_some_and(|group| is_token_of(text, group)) {
                    return Some(text.into());
                }
                Length::read(text)
                    .filter(|length| may_be_negative || !length.is_negative())
                    .map(|length| length.to_string().into())
            }
            Takes::Token(group) => text.filter(|text| is_token_of(text, group)).map(Json::from),
            Takes::Choice(choices) => text
                .filter(|text| choices.iter().any(|(name, _)| name == text))
                .map(Json::from),
            Takes::Number { least, most, is_whole } => {
                let number = value.as_f64().filter(|number| (least..=most).contains(number))?;
                if number.fract() == 0.0 {
                    // One and the same number is stored as one and the same text.
                    #[expect(clippy::cast_possible_truncation, reason = "no property takes more than 900")]
                    return Some(Json::from(number as i64));
                }
                (!is_whole).then(|| json!(rounded(number)))
            }
            Takes::Yes => (value == true).then_some(Json::Bool(true)),
        }
    }

    /// `value` in CSS, by itself.
    fn css_of(&self, value: &Json) -> Option<String> {
        let mut css = String::new();
        self.write(value, &mut css);
        css.split_once(':').map(|(_, value)| value.to_owned())
    }

    /// The property with `value` as CSS, when it's one that can be read.
    pub fn write(&self, value: &Json, css: &mut String) {
        let Some(value) = self.read(value).filter(|_| !self.css.is_empty()) else {
            return;
        };
        let text = value.as_str().unwrap_or_default();
        let value = match self.takes {
            Takes::Choice(choices) => choices
                .iter()
                .find(|(name, _)| *name == text)
                .map_or_else(String::new, |(_, css)| (*css).to_owned()),
            Takes::Number { .. } => Number(value.as_f64().unwrap_or_default()).to_string(),
            Takes::Yes => String::new(),
            Takes::Color | Takes::Length { .. } | Takes::Token(_) => match design::token(text) {
                Some((group, name)) => format!("var(--{group}-{name})"),
                None => text.to_owned(),
            },
        };
        if !css.is_empty() {
            css.push(';');
        }
        css.push_str(&self.css.replace('$', &value));
    }

    /// What it takes, in words.
    fn takes_in_words(&self) -> String {
        let tokens = |group| {
            let names: Vec<_> = design::standard_names(group).collect();
            format!("`{}`", names.join("`, `"))
        };
        match self.takes {
            Takes::Color => format!(
                "a color of the design ({}), one such as `#7a4a1f`, or `transparent`",
                tokens(Group::Color)
            ),
            Takes::Length { from, may_be_negative } => {
                let sign = if may_be_negative { ", also below 0" } else { "" };
                let length = format!("a length such as `12px`, `1.5rem` or `50%`{sign}");
                from.map_or_else(
                    || length.clone(),
                    |group| format!("one of the design ({}), or {length}", tokens(group)),
                )
            }
            Takes::Token(group) => format!("one of the design: {}", tokens(group)),
            Takes::Choice(choices) => {
                let names: Vec<_> = choices.iter().map(|(name, _)| *name).collect();
                format!("`{}`", names.join("` or `"))
            }
            Takes::Number { least, most, is_whole } => {
                let kind = if is_whole { "a whole number" } else { "a number" };
                format!("{kind} from {least} to {most}")
            }
            Takes::Yes => "true, or left out".into(),
        }
    }

    /// It for a JSON Schema. [`tokens_in_words`] says which tokens there are.
    pub fn schema(&self) -> Json {
        let text = |about: String| json!({ "type": "string", "description": about });
        match self.takes {
            Takes::Color => text("A token, `#7a4a1f` or `transparent`.".into()),
            Takes::Length { from, .. } => text(match from {
                Some(group) => format!("A token of `{}`, or a length such as `12px` or `50%`.", group.name()),
                None => "A length, such as `12px`, `1.5rem` or `50%`.".into(),
            }),
            Takes::Token(group) => text(format!("A token of `{}`.", group.name())),
            Takes::Choice(choices) => json!({ "enum": choices.iter().map(|(name, _)| *name).collect::<Vec<_>>() }),
            Takes::Number { least, most, is_whole } => {
                let kind = if is_whole { "integer" } else { "number" };
                json!({ "type": kind, "minimum": least, "maximum": most })
            }
            Takes::Yes => json!({ "const": true }),
        }
    }

    /// What it takes, for a program that shows it to people: a kind, with the choices or the limits.
    pub fn describe(&self) -> Json {
        match self.takes {
            Takes::Color => json!({ "type": "color", "tokens": "color" }),
            Takes::Length { from, may_be_negative } => json!({
                "type": "length", "tokens": from.map(Group::name), "may_be_negative": may_be_negative,
            }),
            Takes::Token(group) => json!({ "type": "token", "tokens": group.name() }),
            Takes::Choice(choices) => json!({
                "type": "select", "choices": choices.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            }),
            Takes::Number { least, most, is_whole } => {
                json!({ "type": "number", "min": least, "max": most, "whole": is_whole })
            }
            Takes::Yes => json!({ "type": "true_false" }),
        }
    }

    /// The group of tokens that it takes one of.
    pub const fn tokens(&self) -> Option<Group> {
        match self.takes {
            Takes::Color => Some(Group::Color),
            Takes::Length { from, .. } => from,
            Takes::Token(group) => Some(group),
            Takes::Choice(_) | Takes::Number { .. } | Takes::Yes => None,
        }
    }
}

/// The tokens that every design has, group by group: those that say how something moves, or the rest.
pub(super) fn tokens_in_words(of_motion: bool) -> String {
    let groups = Group::of_styles()
        .filter(|group| group.is_of_motion() == of_motion)
        .map(|group| {
            let names: Vec<_> = design::standard_names(group).collect();
            names.join(", ")
        });
    groups.collect::<Vec<_>>().join("; ")
}

fn is_token_of(text: &str, group: Group) -> bool {
    design::token(text).is_some_and(|(of, _)| of == group.name())
}

/// The one that is called this, among everything that a style can say, also about motion.
fn property_called(name: &str) -> Option<&'static Property> {
    ALL.iter().chain(motion::ALL).find(|property| property.name == name)
}

/// The style of a new element, or one that someone changed, in the form to store.
pub(super) fn check(definition: &Definition, style: Map<String, Json>) -> Result<Map<String, Json>> {
    let mut widths = Map::new();
    let mut checked = Map::new();
    for (name, value) in style {
        if WORDS.contains(&name.as_str()) {
            let word = check_word(&name, &value)?;
            checked.extend(word.map(|word| (name, word)));
        } else if name == FROM {
            let Json::Object(patterns) = value else {
                return Err(not_patterns(&value));
            };
            let mut found = Map::new();
            for (setting, pattern) in patterns {
                let pattern = value::check(definition, &setting, &pattern)?;
                found.insert(setting, pattern);
            }
            if !found.is_empty() {
                checked.insert(name, found.into());
            }
        } else if name == MOTION {
            let motion = check_all(&motion::taken_by(definition), &definition.name, MOTION, value)?;
            if !motion.is_empty() {
                checked.insert(name, motion.into());
            }
        } else {
            widths.insert(name, value);
        }
    }
    checked.extend(check_among(&definition.properties, &definition.name, widths)?);
    Ok(checked)
}

fn not_patterns(value: &Json) -> Error {
    Error::Invalid(format!(
        "`{FROM}` in a `style` is an object, such as `{{\"text\": \"{{entry.title}}\"}}`, not {}",
        describe(value)
    ))
}

/// What a style says of each width, when it takes these properties. `whose` says in a message what it's the style of.
fn check_among(takes: &[&'static Property], whose: &str, style: Map<String, Json>) -> Result<Map<String, Json>> {
    let mut checked = Map::new();
    for (width, properties) in style {
        check_width(&width)?;
        let found = check_all(takes, whose, &width, properties)?;
        if !found.is_empty() {
            checked.insert(width, found.into());
        }
    }
    Ok(checked)
}

/// What a style says in `part`: of a width, or about motion.
fn check_all(takes: &[&'static Property], whose: &str, part: &str, properties: Json) -> Result<Map<String, Json>> {
    let Json::Object(properties) = properties else {
        return Err(not_properties(part, &properties));
    };
    let mut found = Map::new();
    for (name, value) in &properties {
        for name in single(&name.as_str()) {
            found.insert((*name).into(), check_value(takes, whose, name, value)?);
        }
    }
    Ok(found)
}

fn not_properties(part: &str, value: &Json) -> Error {
    Error::Invalid(format!(
        "`{part}` of a `style` must be an object with properties, not {}",
        describe(value)
    ))
}

/// One of the [`WORDS`] in the form to store. `None` when it says nothing.
fn check_word(name: &str, value: &Json) -> Result<Option<Json>> {
    let text = value.as_str().map(|text| one_line(text).trim().to_owned());
    let is_right = |text: &String| match name {
        CALLED => text.chars().count() <= MAX_CALLED,
        EXAMPLE => text.is_empty() || (text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_alphanumeric())),
        _ => text.is_empty() || design::is_name(text),
    };
    match text.filter(is_right) {
        Some(text) if text.is_empty() => Ok(None),
        Some(text) => Ok(Some(text.into())),
        None if name == CALLED => Err(Error::Invalid(format!(
            "`{CALLED}` is what people call the element, in at most {MAX_CALLED} characters"
        ))),
        None if name == EXAMPLE => Err(Error::Invalid(format!(
            "`{EXAMPLE}` is the mark of a text that somebody still has to write. Take it away with `null`"
        ))),
        None => Err(Error::Invalid(format!(
            "`{NAMED}` is the short name of one of the site's named styles, such as `primary-button`"
        ))),
    }
}

fn check_width(width: &str) -> Result<()> {
    if WIDTHS.iter().any(|(name, _)| *name == width) {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "a `style` has no `{}`. It has `base` for every width, `tablet` below 1024 pixels, `phone` below 768, \
         `motion`, `called` and `named`",
        width.chars().take(60).collect::<String>()
    )))
}

/// The properties that `name` stands for.
pub(super) fn single<'a>(name: &'a &'a str) -> &'a [&'a str] {
    PAIRS
        .iter()
        .find(|(pair, _)| pair == name)
        .map_or(std::slice::from_ref(name), |(_, two)| two)
}

fn check_value(takes: &[&'static Property], whose: &str, name: &str, value: &Json) -> Result<Json> {
    let Some(property) = takes.iter().find(|property| property.name == name) else {
        let names: Vec<_> = takes.iter().map(|property| property.name).collect();
        if names.is_empty() {
            return Err(Error::Invalid(format!("a `{whose}` can't have any motion")));
        }
        return Err(Error::Invalid(format!(
            "the style of a `{whose}` has no `{}`. It has `{}`",
            name.chars().take(60).collect::<String>(),
            names.join("`, `")
        )));
    };
    property.read(value).ok_or_else(|| {
        let mut message = format!("`{name}` in a style must be {}", property.takes_in_words());
        let _ = write!(
            message,
            ", not {}",
            value.to_string().chars().take(40).collect::<String>()
        );
        Error::Invalid(message)
    })
}

/// Change `style` as `changes` says, which is a style where `null` takes something away. What changed is the names in
/// the answer, such as `phone.columns`.
pub(super) fn change(
    definition: &Definition,
    style: &mut Map<String, Json>,
    changes: &Map<String, Json>,
) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for (width, properties) in changes {
        if WORDS.contains(&width.as_str()) {
            let word = if properties.is_null() {
                None
            } else {
                check_word(width, properties)?
            };
            put(style, width, word);
            names.push(width.clone());
            continue;
        }
        if width == FROM {
            let taken = Map::new();
            let patterns = match properties {
                // All of them at once.
                Json::Null => {
                    style.remove(FROM);
                    names.push(FROM.to_owned());
                    &taken
                }
                Json::Object(patterns) => patterns,
                other => return Err(not_patterns(other)),
            };
            for (setting, pattern) in patterns {
                let pattern = if pattern.is_null() {
                    None
                } else {
                    Some(value::check(definition, setting, pattern)?)
                };
                let name = format!("{FROM}.{setting}");
                put(style, &name, pattern);
                names.push(name);
            }
            continue;
        }
        let of_motion;
        let takes = if width == MOTION {
            of_motion = motion::taken_by(definition);
            &of_motion
        } else {
            check_width(width)?;
            &definition.properties
        };
        // All of it at once.
        if width == MOTION && properties.is_null() {
            style.remove(MOTION);
            names.push(MOTION.to_owned());
            continue;
        }
        let Some(properties) = properties.as_object() else {
            return Err(not_properties(width, properties));
        };
        for (name, value) in properties {
            for name in single(&name.as_str()) {
                let value = if value.is_null() {
                    // One that a newer version put there can be taken away too.
                    Json::Null
                } else {
                    check_value(takes, &definition.name, name, value)?
                };
                put(
                    style,
                    &format!("{width}.{name}"),
                    Some(value).filter(|value| !value.is_null()),
                );
                names.push(format!("{width}.{name}"));
            }
        }
    }
    Ok(names)
}

/// The changes to `style` that make it as `other`, as far as an element of this kind can have that.
pub(super) fn to_look_like(
    definition: &Definition,
    style: &Map<String, Json>,
    other: &Map<String, Json>,
    is_same_type: bool,
) -> Map<String, Json> {
    let of_motion = motion::taken_by(definition);
    let takes = |name: &str| match name.split_once('.') {
        Some((FROM, _)) => false,
        Some((MOTION, name)) => of_motion.iter().any(|property| property.name == name),
        Some((_, HIDDEN)) => false,
        Some((_, name)) => definition.properties.iter().any(|property| property.name == name),
        None => name == NAMED && is_same_type,
    };
    let mut names: Vec<String> = names(style).chain(names(other).filter(|name| takes(name))).collect();
    names.sort();
    names.dedup();
    let is_of_look = |name: &String| {
        ![CALLED, EXAMPLE].contains(&name.as_str())
            && !name.starts_with(&format!("{FROM}."))
            && !name.ends_with(&format!(".{HIDDEN}"))
    };
    let mut changes = Map::new();
    for name in names.iter().filter(|name| is_of_look(name)) {
        let value = get(other, name).filter(|_| takes(name));
        if value == get(style, name) {
            continue;
        }
        let value = value.cloned().unwrap_or_default();
        match name.split_once('.') {
            Some((width, property)) => changes.entry(width).or_insert_with(|| json!({}))[property] = value,
            None => drop(changes.insert(name.clone(), value)),
        }
    }
    changes
}

/// The names of the parts of a style, such as `base.color`. One of the [`WORDS`] is a part of its own, and so is anything
/// else that isn't an object, which only an element that this version doesn't know can have.
pub(super) fn names(style: &Map<String, Json>) -> impl Iterator<Item = String> {
    style.iter().flat_map(|(width, properties)| match properties {
        Json::Object(properties) if !properties.is_empty() && !width.contains('.') => {
            properties.keys().map(|name| format!("{width}.{name}")).collect()
        }
        _ => vec![width.clone()],
    })
}

/// The part of a style that is called `name`.
pub(super) fn get<'a>(style: &'a Map<String, Json>, name: &str) -> Option<&'a Json> {
    match name.split_once('.') {
        Some((width, property)) if !style.contains_key(name) => style.get(width)?.as_object()?.get(property),
        _ => style.get(name),
    }
}

/// Give the part of a style that is called `name` another value, or take it away.
pub(super) fn put(style: &mut Map<String, Json>, name: &str, value: Option<Json>) {
    let Some((width, property)) = name.split_once('.').filter(|_| !style.contains_key(name)) else {
        match value {
            Some(value) => drop(style.insert(name.into(), value)),
            None => drop(style.remove(name)),
        }
        return;
    };
    match value {
        Some(value) => {
            let properties = style.entry(width).or_insert_with(|| json!({}));
            if !properties.is_object() {
                *properties = json!({});
            }
            properties[property] = value;
        }
        None => {
            if let Some(properties) = style.get_mut(width).and_then(Json::as_object_mut) {
                properties.remove(property);
                if properties.is_empty() {
                    style.remove(width);
                }
            }
        }
    }
}

/// The value of the property `name` in CSS, such as `var(--space-4)`.
pub(super) fn css_value(name: &str, value: &Json) -> Option<String> {
    ALL.iter().find(|property| property.name == name)?.css_of(value)
}

/// A short mark of a text: eight letters and digits that come from it.
pub(super) fn mark_of(text: &str) -> String {
    sheet::hash_of(0, text)
}

/// Whether an element with this style isn't shown on some width.
pub(super) fn hides(style: &Map<String, Json>) -> bool {
    style.values().any(|properties| properties[HIDDEN] == true)
}

/// The values in a style that aren't tokens, where there are tokens for them.
pub(super) fn free_values(style: &Map<String, Json>) -> impl Iterator<Item = (&'static str, &str)> {
    let widths = style.values().filter_map(Json::as_object);
    widths.flat_map(Map::iter).filter_map(|(name, value)| {
        let property = property_called(name)?;
        let (group, text) = (property.tokens()?, value.as_str()?);
        (!is_token_of(text, group) && !["0", "transparent"].contains(&text)).then_some((property.name, text))
    })
}

/// Which tokens a property takes, as a sentence.
pub(crate) fn tokens_for(name: &str) -> String {
    let property = property_called(name);
    let names = property.and_then(Property::tokens).map(design::standard_names);
    let names: Vec<String> = names.into_iter().flatten().collect();
    format!("The usual ones are `{}`", names.join("`, `"))
}

/// The names of the parts of a style with a token that `is_one`.
pub(super) fn parts_with_tokens(style: &Map<String, Json>, is_one: impl Fn(&str) -> bool) -> Vec<String> {
    let widths = style
        .iter()
        .filter_map(|(width, says)| Some((width, says.as_object()?)));
    let mut found = Vec::new();
    for (width, properties) in widths {
        for (name, value) in properties {
            let group = property_called(name).and_then(Property::tokens);
            if let Some((group, text)) = group.zip(value.as_str())
                && is_token_of(text, group)
                && is_one(text)
            {
                found.push(format!("{width}.{name}"));
            }
        }
    }
    found
}

/// The tokens in a style that not every design has.
pub(super) fn own_tokens(style: &Map<String, Json>) -> impl Iterator<Item = &str> {
    let widths = style.values().filter_map(Json::as_object);
    let values = widths.flat_map(|properties| properties.iter());
    values.filter_map(|(name, value)| {
        let group = property_called(name)?.tokens()?;
        let text = value.as_str()?;
        (is_token_of(text, group) && !design::is_standard(text)).then_some(text)
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
