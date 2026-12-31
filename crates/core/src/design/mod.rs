//! The design of a site: the colors, fonts, sizes, room, corners, shadows and movement that everything on it is made with (record
//! 0005, decision 20).
//!
//! Each is a token, with a group and a name: `color.accent`, `space.8`. The style of an element says which token it
//! uses, so one change here changes every page. **The names that are here from the start are in every design,** so a page
//! looks right with another one too. A site can add names of its own.
//!
//! A site stores only what it has changed, as `{"color": {"accent": {"light": "#7a4a1f", "dark": "#e0b184"}}}`.

mod value;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use serde_json::{Map, Value as Json, json};

use crate::page::NamedStyles;
use crate::{Error, Result};
pub use value::{Color, Length};
pub(crate) use value::{Number, is_name, rounded, token};

/// The most tokens that a site can add to a group.
const MAX_OWN: usize = 50;
/// Text is as small as it gets on a window this wide, in `rem`, and as large as it gets on [`WIDEST`].
const NARROWEST: f64 = 22.5;
const WIDEST: f64 = 80.0;

/// The families that a page can be written with. Fonts of one's own come with themes (record 0005, decision 42), served
/// from the site itself.
const FAMILIES: [(&str, &str); 4] = [
    (
        "sans",
        "\"Instrument Sans\", \"Instrument Fallback\", system-ui, sans-serif",
    ),
    (
        "serif",
        "Charter, \"Bitstream Charter\", \"Sitka Text\", Cambria, serif",
    ),
    ("system", "system-ui, sans-serif"),
    ("mono", "ui-monospace, \"SF Mono\", Menlo, Consolas, monospace"),
];

/// What visitors see between two pages of the site: nothing, one that fades into the other, or that and the picture of an entry
/// that grows into the one on its own page.
const BETWEEN: [&str; 3] = [NOTHING, "fade", "grow"];
pub(crate) const NOTHING: &str = "none";
/// The most that something moves, in hundredths of what is usual.
const MOST_STRENGTH: u64 = 300;
/// The most milliseconds that a movement takes, and that it waits before that. Together with those that come one after another
/// it's less than five seconds, so nothing needs a button that stops it (record 0005, decision 36).
pub(crate) const MOST_SPEED: u64 = 1_500;
pub(crate) const MOST_DELAY: u64 = 1_000;

/// What the tokens of a group are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Colors, each with one for light and one for dark.
    Color,
    /// Fonts.
    Font,
    /// How large text is. It can grow with the window.
    Size,
    /// The room between things and inside them.
    Space,
    /// How round corners are.
    Radius,
    /// Shadows.
    Shadow,
    /// How wide what is in a section is.
    Width,
    /// How much something moves.
    Strength,
    /// How long a movement takes.
    Speed,
    /// How long it waits before that.
    Delay,
    /// What is seen between two pages. It has one token, `pages.change`, that no element uses.
    Pages,
}

impl Group {
    /// All of them.
    pub const ALL: [Self; 11] = [
        Self::Color,
        Self::Font,
        Self::Size,
        Self::Space,
        Self::Radius,
        Self::Shadow,
        Self::Width,
        Self::Strength,
        Self::Speed,
        Self::Delay,
        Self::Pages,
    ];

    /// Those that the style of an element can use.
    pub(crate) fn of_styles() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|group| *group != Self::Pages)
    }

    /// Those that only say how something moves.
    pub(crate) const fn is_of_motion(self) -> bool {
        matches!(self, Self::Strength | Self::Speed | Self::Delay)
    }

    /// Its name, as before the point in `color.accent`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Font => "font",
            Self::Size => "size",
            Self::Space => "space",
            Self::Radius => "radius",
            Self::Shadow => "shadow",
            Self::Width => "width",
            Self::Strength => "strength",
            Self::Speed => "speed",
            Self::Delay => "delay",
            Self::Pages => "pages",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.name() == name)
    }

    /// The names that every design has, with what they are before anyone changes them.
    fn standard(self) -> &'static [(&'static str, Token)] {
        static ALL: LazyLock<[Vec<(&'static str, Token)>; Group::ALL.len()]> =
            LazyLock::new(|| Group::ALL.map(Group::at_the_start));
        &ALL[self as usize]
    }

    fn at_the_start(self) -> Vec<(&'static str, Token)> {
        let color = |light: &str, dark: &str| Color::read(light).zip(Color::read(dark));
        let length = |text: &str| Length::read(text);
        let all: Vec<(&'static str, Option<Token>)> = match self {
            Self::Color => [
                ("page", "#fff", "#14171a"),
                ("surface", "#f1f3f5", "#1f2428"),
                ("text", "#15181c", "#f2f4f5"),
                ("soft", "#4c535b", "#b0b8bf"),
                ("faint", "#626a73", "#929ba4"),
                ("rule", "#e6e9ec", "#2e343a"),
                ("line", "#858d96", "#747d86"),
                ("accent", "#15181c", "#f2f4f5"),
                ("on-accent", "#fff", "#14171a"),
                ("focus", "#2d6fdc", "#6fa8f8"),
            ]
            .map(|(name, light, dark)| {
                (
                    name,
                    color(light, dark).map(|(light, dark)| Token::Color { light, dark }),
                )
            })
            .into(),
            Self::Font => vec![("text", Some(Token::Font(0))), ("heading", Some(Token::Font(0)))],
            Self::Size => [
                ("xs", ".875rem", ".875rem"),
                ("s", "1rem", "1rem"),
                ("m", "1.125rem", "1.125rem"),
                ("l", "1.25rem", "1.3125rem"),
                ("xl", "1.5rem", "1.625rem"),
                ("2xl", "1.75rem", "2rem"),
                ("3xl", "2rem", "2.625rem"),
                ("4xl", "2.375rem", "3.5rem"),
                ("5xl", "2.625rem", "4.5rem"),
            ]
            .map(|(name, from, to)| {
                (
                    name,
                    length(from).zip(length(to)).map(|(from, to)| Token::Size { from, to }),
                )
            })
            .into(),
            // In quarters of the size of the text: `space.8` is 2rem.
            Self::Space => [
                ("0", "0"),
                ("1", ".25rem"),
                ("2", ".5rem"),
                ("3", ".75rem"),
                ("4", "1rem"),
                ("5", "1.25rem"),
                ("6", "1.5rem"),
                ("8", "2rem"),
                ("10", "2.5rem"),
                ("12", "3rem"),
                ("16", "4rem"),
                ("20", "5rem"),
                ("24", "6rem"),
                ("32", "8rem"),
            ]
            .map(|(name, long)| (name, length(long).map(Token::Length)))
            .into(),
            Self::Radius => [("s", "3px"), ("m", "6px"), ("l", "14px"), ("full", "999px")]
                .map(|(name, long)| (name, length(long).map(Token::Length)))
                .into(),
            Self::Shadow => [
                ("s", "1px", "3px", 10),
                ("m", "4px", "14px", 10),
                ("l", "12px", "36px", 14),
            ]
            .map(|(name, down, blur, strength)| {
                let lengths = length(down).zip(length(blur));
                (name, lengths.map(|(down, blur)| Token::Shadow { down, blur, strength }))
            })
            .into(),
            Self::Width => [("text", "43.5rem"), ("wide", "72rem")]
                .map(|(name, long)| (name, length(long).map(Token::Length)))
                .into(),
            Self::Strength => [("little", 50), ("medium", 100), ("much", 200)]
                .map(|(name, share)| (name, Some(Token::Share(share))))
                .into(),
            Self::Speed => [("quick", 200), ("calm", 500), ("slow", 900)]
                .map(|(name, long)| (name, Some(Token::Time(long))))
                .into(),
            Self::Delay => [("none", 0), ("short", 150), ("long", 400)]
                .map(|(name, long)| (name, Some(Token::Time(long))))
                .into(),
            Self::Pages => vec![("change", Some(Token::Between(0)))],
        };
        // Every one of them can be read, or the tests say so.
        all.into_iter()
            .filter_map(|(name, token)| Some((name, token?)))
            .collect()
    }
}

/// What a token stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Color {
        light: Color,
        dark: Color,
    },
    /// A place in [`FAMILIES`].
    Font(usize),
    /// On the narrowest windows and on the widest.
    Size {
        from: Length,
        to: Length,
    },
    Length(Length),
    /// How far down it is, how blurred, and how much of it there is, in hundredths.
    Shadow {
        down: Length,
        blur: Length,
        strength: u64,
    },
    /// Hundredths of what is usual.
    Share(u64),
    /// Milliseconds.
    Time(u64),
    /// A place in [`BETWEEN`].
    Between(usize),
}

impl Token {
    fn read(group: Group, json: &Json) -> Option<Self> {
        let only = |keys: &[&str]| {
            let object = json.as_object()?;
            (object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))).then_some(())
        };
        let color = |key: &str| json[key].as_str().and_then(Color::read);
        let positive = |json: &Json| {
            json.as_str()
                .and_then(Length::read)
                .filter(|length| !length.is_negative())
        };
        match group {
            Group::Color => {
                only(&["light", "dark"])?;
                Some(Self::Color {
                    light: color("light")?,
                    dark: color("dark")?,
                })
            }
            Group::Font => {
                let name = json.as_str()?;
                FAMILIES.iter().position(|(one, _)| *one == name).map(Self::Font)
            }
            Group::Size => {
                if let Some(same) = positive(json) {
                    return same.in_rem().map(|_| Self::Size { from: same, to: same });
                }
                only(&["from", "to"])?;
                let (from, to) = (positive(&json["from"])?, positive(&json["to"])?);
                // Text that isn't in `rem` can't be made larger by those who need it to be.
                (from.in_rem()? <= to.in_rem()?).then_some(Self::Size { from, to })
            }
            Group::Space | Group::Radius | Group::Width => positive(json).map(Self::Length),
            Group::Shadow => {
                only(&["down", "blur", "strength"])?;
                Some(Self::Shadow {
                    down: positive(&json["down"])?,
                    blur: positive(&json["blur"])?,
                    strength: json["strength"].as_u64().filter(|strength| *strength <= 100)?,
                })
            }
            Group::Strength => json.as_u64().filter(|share| *share <= MOST_STRENGTH).map(Self::Share),
            Group::Speed => json.as_u64().filter(|long| *long <= MOST_SPEED).map(Self::Time),
            Group::Delay => json.as_u64().filter(|long| *long <= MOST_DELAY).map(Self::Time),
            Group::Pages => {
                let name = json.as_str()?;
                BETWEEN.iter().position(|one| *one == name).map(Self::Between)
            }
        }
    }

    const fn looks_like(group: Group) -> &'static str {
        match group {
            Group::Color => "{\"light\": \"#7a4a1f\", \"dark\": \"#e0b184\"}",
            Group::Font => "`sans`, `serif`, `system` or `mono`",
            Group::Size => {
                "a length in rem, or {\"from\": \"2rem\", \"to\": \"3rem\"} for one that grows with the window"
            }
            Group::Space | Group::Radius | Group::Width => "a length, such as \"1.5rem\" or \"12px\"",
            Group::Shadow => "{\"down\": \"4px\", \"blur\": \"14px\", \"strength\": 10}, with a strength from 0 to 100",
            Group::Strength => "a whole number from 0 to 300, where 100 is as much as usual",
            Group::Speed => "a whole number of milliseconds from 0 to 1500",
            Group::Delay => "a whole number of milliseconds from 0 to 1000",
            Group::Pages => "`none`, `fade` or `grow`",
        }
    }

    fn to_json(self) -> Json {
        match self {
            Self::Color { light, dark } => json!({ "light": light.to_string(), "dark": dark.to_string() }),
            Self::Font(place) => FAMILIES[place].0.into(),
            Self::Size { from, to } if from == to => from.to_string().into(),
            Self::Size { from, to } => json!({ "from": from.to_string(), "to": to.to_string() }),
            Self::Length(length) => length.to_string().into(),
            Self::Shadow { down, blur, strength } => {
                json!({ "down": down.to_string(), "blur": blur.to_string(), "strength": strength })
            }
            Self::Share(number) | Self::Time(number) => number.into(),
            Self::Between(place) => BETWEEN[place].into(),
        }
    }

    fn write(self, css: &mut String) {
        let _ = match self {
            Self::Color { light, dark } if light == dark => write!(css, "{light}"),
            Self::Color { light, dark } => write!(css, "light-dark({light},{dark})"),
            Self::Font(place) => css.write_str(FAMILIES[place].1),
            Self::Size { from, to } => {
                let (least, most) = (from.in_rem().unwrap_or_default(), to.in_rem().unwrap_or_default());
                if from == to {
                    write!(css, "{from}")
                } else {
                    // The straight line between the two. The part in `rem` keeps it growing when someone zooms in.
                    let slope = (most - least) / (WIDEST - NARROWEST);
                    let start = Number(slope.mul_add(-NARROWEST, least));
                    write!(css, "clamp({from},{start}rem + {}vw,{to})", Number(slope * 100.0))
                }
            }
            Self::Length(length) => write!(css, "{length}"),
            Self::Shadow { down, blur, strength } => {
                #[expect(clippy::cast_precision_loss, reason = "it's at most 100")]
                let part = Number(strength as f64 / 100.0);
                write!(css, "0 {down} {blur} rgb(20 23 26/{part})")
            }
            Self::Share(share) => {
                #[expect(clippy::cast_precision_loss, reason = "it's at most 300")]
                let part = Number(share as f64 / 100.0);
                write!(css, "{part}")
            }
            Self::Time(long) => write!(css, "{long}ms"),
            // It isn't in the CSS of the design.
            Self::Between(_) => Ok(()),
        };
    }
}

/// What the named styles are under, where the design is stored.
const STYLES: &str = "styles";

/// The design of a site.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Design {
    /// Only what differs from the start.
    changed: BTreeMap<(Group, String), Token>,
    /// The styles that the site has given a name.
    styles: NamedStyles,
    /// What is stored that this version can't read, because a newer one wrote it: its values by group and name. They
    /// change nothing here, and are still there when the site is on the newer version again.
    unread: Map<String, Json>,
}

impl Design {
    /// Read what is stored. What can't be read looks as it did from the start, and is kept: a site must never go down
    /// because of a color, nor lose one because an older version was there in between.
    #[must_use]
    pub fn from_stored(stored: &Json) -> Self {
        let mut design = Self::default();
        for (group, tokens) in stored.as_object().into_iter().flatten() {
            let Some(tokens) = tokens.as_object() else {
                design.unread.insert(group.clone(), tokens.clone());
                continue;
            };
            for (name, value) in tokens {
                let one = json!({ group.as_str(): { name.as_str(): value.clone() } });
                match design.changed(&one) {
                    Ok(with_it) => design = with_it,
                    Err(_) => design.keep(group, name, value),
                }
            }
        }
        design
    }

    fn keep(&mut self, group: &str, name: &str, value: &Json) {
        let tokens = self.unread.entry(group).or_insert_with(|| json!({}));
        if let Some(tokens) = tokens.as_object_mut() {
            tokens.insert(name.to_owned(), value.clone());
        }
    }

    /// Someone has said what this is now.
    fn forget(&mut self, group: &str, name: &str) {
        let Some(tokens) = self.unread.get_mut(group) else {
            return;
        };
        let is_empty = tokens.as_object_mut().is_none_or(|tokens| {
            tokens.remove(name);
            tokens.is_empty()
        });
        if is_empty {
            self.unread.remove(group);
        }
    }

    /// Read what a site has changed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with the first thing that is wrong and what is allowed instead.
    pub fn from_json(json: &Json) -> Result<Self> {
        Self::default().changed(json)
    }

    /// This design with some tokens as in `json`. One that is `null` there is as it was from the start, and is gone if
    /// the site added it.
    ///
    /// # Errors
    ///
    /// As [`from_json`](Self::from_json).
    pub fn changed(&self, json: &Json) -> Result<Self> {
        let invalid = |message: String| Err(Error::Invalid(message));
        let Some(groups) = json.as_object() else {
            return invalid("a design is an object with groups of tokens, such as {\"color\": {}}".into());
        };
        let mut design = self.clone();
        for (group_name, tokens) in groups {
            if group_name == STYLES {
                let Some(styles) = tokens.as_object() else {
                    return invalid(format!(
                        "`{STYLES}` of a design must be an object with styles by their short names"
                    ));
                };
                for (name, style) in styles {
                    design.styles.change(name, style)?;
                    design.forget(group_name, name);
                }
                continue;
            }
            let Some(group) = Group::from_name(group_name) else {
                let mut names = Group::ALL.map(Group::name).to_vec();
                names.push(STYLES);
                return invalid(format!(
                    "a design has no `{}`. It has `{}`",
                    group_name.chars().take(60).collect::<String>(),
                    names.join("`, `")
                ));
            };
            let Some(tokens) = tokens.as_object() else {
                return invalid(format!(
                    "`{group_name}` of a design must be an object with tokens by their names"
                ));
            };
            let standard = group.standard();
            for (name, value) in tokens {
                if !value::is_name(name) {
                    return invalid(format!(
                        "{:?} can't be the name of a token: it's at most 30 lowercase letters, digits and hyphens",
                        name.chars().take(60).collect::<String>()
                    ));
                }
                let key = (group, name.clone());
                if value.is_null() {
                    design.forget(group_name, name);
                    design.changed.remove(&key);
                    continue;
                }
                let Some(token) = Token::read(group, value) else {
                    return invalid(format!("`{group_name}.{name}` must be {}", Token::looks_like(group)));
                };
                if group == Group::Pages && !standard.iter().any(|(one, _)| one == name) {
                    return invalid(format!("`{group_name}` of a design has only `change`"));
                }
                design.forget(group_name, name);
                if standard.iter().any(|(one, was)| one == name && *was == token) {
                    design.changed.remove(&key);
                } else {
                    design.changed.insert(key, token);
                }
            }
            let own = design
                .changed
                .keys()
                .filter(|(one, name)| *one == group && !standard.iter().any(|(standard, _)| standard == name));
            if own.count() > MAX_OWN {
                return invalid(format!("a site can add at most {MAX_OWN} tokens to `{group_name}`"));
            }
        }
        Ok(design)
    }

    /// What the site has changed, as stored.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut groups = self.unread.clone();
        for ((group, name), token) in &self.changed {
            let group = groups.entry(group.name()).or_insert_with(|| json!({}));
            if !group.is_object() {
                *group = json!({});
            }
            group[name.as_str()] = token.to_json();
        }
        if let Json::Object(styles) = self.styles.to_json()
            && !styles.is_empty()
        {
            let all = groups.entry(STYLES).or_insert_with(|| json!({}));
            if let Some(all) = all.as_object_mut() {
                all.extend(styles);
            }
        }
        groups.into()
    }

    /// Every token it has, by its group and name: first those that every design has, and then the site's own.
    #[must_use]
    pub fn tokens(&self) -> Json {
        let mut groups = Map::new();
        for group in Group::ALL {
            let all = self.of(group);
            let all = all
                .into_iter()
                .map(|(name, token)| json!({ "name": format!("{}.{name}", group.name()), "value": token.to_json() }));
            groups.insert(group.name().into(), all.collect());
        }
        groups.into()
    }

    fn of(&self, group: Group) -> Vec<(String, Token)> {
        let standard = group.standard();
        let own = self
            .changed
            .iter()
            .filter(|((one, name), _)| *one == group && !standard.iter().any(|(standard, _)| standard == name))
            .map(|((_, name), token)| (name.clone(), *token));
        let own: Vec<_> = own.collect();
        standard
            .iter()
            .map(|(name, token)| {
                let changed = self.changed.get(&(group, (*name).to_owned()));
                ((*name).to_owned(), changed.copied().unwrap_or(*token))
            })
            .chain(own)
            .collect()
    }

    /// The styles that the site has given a name.
    #[must_use]
    pub const fn styles(&self) -> &NamedStyles {
        &self.styles
    }

    /// Whether there is a token called this, such as `color.accent`.
    #[must_use]
    pub fn has(&self, token: &str) -> bool {
        is_standard(token)
            || value::token(token).is_some_and(|(group, name)| {
                Group::from_name(group).is_some_and(|group| self.changed.contains_key(&(group, name.to_owned())))
            })
    }

    /// The color behind a page, in light and in dark.
    #[must_use]
    pub fn page_color(&self) -> (String, String) {
        let page = self.of(Group::Color).into_iter().find(|(name, _)| name == "page");
        match page {
            Some((_, Token::Color { light, dark })) => (light.to_string(), dark.to_string()),
            _ => <_>::default(),
        }
    }

    /// The color that `text` is, in light or in dark: a token, or one of its own.
    pub(crate) fn color(&self, text: &str, is_dark: bool) -> Option<Color> {
        match value::token(text).filter(|(group, _)| *group == Group::Color.name()) {
            None => Color::read(text),
            Some((_, wanted)) => match self.of(Group::Color).into_iter().find(|(name, _)| name == wanted)?.1 {
                Token::Color { light, dark } => Some(if is_dark { dark } else { light }),
                _ => None,
            },
        }
    }

    /// What visitors see between two pages: `none`, `fade` or `grow`.
    #[must_use]
    pub fn between_pages(&self) -> &'static str {
        match self.of(Group::Pages).first() {
            Some((_, Token::Between(place))) => BETWEEN[*place],
            _ => NOTHING,
        }
    }

    /// Whether the picture of an entry grows into the one on its own page.
    #[must_use]
    pub fn pictures_grow(&self) -> bool {
        self.between_pages() == "grow"
    }

    /// The token `strength.…` as a part of what is usual.
    pub(crate) fn strength(&self, token: &str) -> Option<f64> {
        let (_, wanted) = value::token(token).filter(|(group, _)| *group == Group::Strength.name())?;
        match self.of(Group::Strength).into_iter().find(|(name, _)| name == wanted)?.1 {
            #[expect(clippy::cast_precision_loss, reason = "it's at most 300")]
            Token::Share(share) => Some(share as f64 / 100.0),
            _ => None,
        }
    }

    /// How many pixels `text` is on the narrowest windows: a token, or a length of its own.
    pub(crate) fn pixels(&self, text: &str) -> Option<f64> {
        let length = |text: &str| Length::read(text)?.in_pixels();
        let Some((group, wanted)) = value::token(text) else {
            return length(text);
        };
        match self
            .of(Group::from_name(group)?)
            .into_iter()
            .find(|(name, _)| name == wanted)?
            .1
        {
            Token::Size { from: long, .. } | Token::Length(long) => long.in_pixels(),
            _ => None,
        }
    }

    /// It as CSS variables, for every page of the site.
    #[must_use]
    pub fn to_css(&self) -> String {
        let mut css = String::from(":root{");
        for group in Group::of_styles() {
            for (name, token) in self.of(group) {
                let _ = write!(css, "--{}-{name}:", group.name());
                token.write(&mut css);
                css.push(';');
            }
        }
        css.pop();
        css.push('}');
        css
    }
}

/// What to say about a token that somebody uses and the design hasn't got.
pub(crate) fn no_such_token(token: &str) -> String {
    format!("the design of this site has no `{token}`. Read the design to see what it has")
}

/// Whether every design has this token.
pub(crate) fn is_standard(token: &str) -> bool {
    value::token(token).is_some_and(|(group, name)| {
        Group::from_name(group).is_some_and(|group| group.standard().iter().any(|(one, _)| *one == name))
    })
}

/// The names of the tokens that every design has in `group`, as `space.8`.
pub(crate) fn standard_names(group: Group) -> impl Iterator<Item = String> {
    let tokens = group.standard().iter();
    tokens.map(move |(name, _)| format!("{}.{name}", group.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_design_has_the_standard_names() {
        let design = Design::default();
        assert_eq!(design.to_json(), json!({}));
        let count = |group: &str| design.tokens()[group].as_array().unwrap().len();
        // Fewer would mean that one can't be read.
        assert_eq!(
            Group::ALL.map(|group| count(group.name())),
            [10, 2, 9, 14, 4, 3, 2, 3, 3, 3, 1]
        );
        let css = design.to_css();
        for part in [
            ":root{--color-page:light-dark(#ffffff,#14171a);",
            "--size-s:1rem;",
            "--size-4xl:clamp(2.375rem,1.9348rem + 1.9565vw,3.5rem);",
            "--space-8:2rem;",
            "--shadow-m:0 4px 14px rgb(20 23 26/.1);",
            "--width-wide:72rem;",
            "--strength-little:.5;",
            "--delay-long:400ms}",
        ] {
            assert!(css.contains(part), "{part} isn't in {css}");
        }
    }

    #[test]
    fn how_things_move_is_a_part_of_the_design_within_limits() {
        let read = |json: Json| Design::from_json(&json);
        let calm = read(json!({
            "strength": { "medium": 150, "mine": 0 }, "speed": { "calm": 700 }, "delay": { "long": 1000 },
            "pages": { "change": "grow" },
        }))
        .unwrap();
        let css = calm.to_css();
        for part in [
            "--strength-medium:1.5;",
            "--strength-mine:0;",
            "--speed-calm:700ms;",
            "--delay-long:1000ms",
        ] {
            assert!(css.contains(part), "{part} isn't in {css}");
        }
        assert!(!css.contains("pages"), "{css}");
        assert!(calm.pictures_grow() && calm.between_pages() == "grow" && calm.has("strength.mine"));
        assert_eq!(calm.strength("strength.medium"), Some(1.5));
        assert_eq!(Design::from_json(&calm.to_json()).unwrap(), calm);
        assert_eq!(
            (Design::default().between_pages(), Design::default().pictures_grow()),
            ("none", false)
        );
        for wrong in [
            json!({ "speed": { "calm": 1501 } }),
            json!({ "speed": { "calm": "500ms" } }),
            json!({ "delay": { "long": 1001 } }),
            json!({ "delay": { "long": -1 } }),
            json!({ "strength": { "much": 301 } }),
            json!({ "strength": { "much": 1.5 } }),
            json!({ "pages": { "change": "spin" } }),
            json!({ "pages": { "other": "fade" } }),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_site_stores_only_what_it_changed() {
        let brown = json!({ "light": "#7A4A1F", "dark": "#e0b184" });
        let design = Design::from_json(&json!({
            "color": { "accent": brown, "brand": brown, "page": { "light": "#ffffff", "dark": "#14171a" } },
            "font": { "heading": "serif" }, "size": { "m": "1.0625rem" },
        }))
        .unwrap();
        let brown = json!({ "light": "#7a4a1f", "dark": "#e0b184" });
        assert_eq!(
            design.to_json(),
            json!({ "color": { "accent": brown, "brand": brown }, "font": { "heading": "serif" }, "size": { "m": "1.0625rem" } })
        );
        assert_eq!(Design::from_json(&design.to_json()).unwrap(), design);
        assert!(design.has("color.brand") && design.has("space.8"));
        assert!(!design.has("color.other") && !design.has("other.brand") && !Design::default().has("color.brand"));
        assert!(design.to_css().contains("--color-brand:light-dark(#7a4a1f,#e0b184)"));
        let back = design
            .changed(&json!({ "color": { "accent": null, "brand": null } }))
            .unwrap();
        assert_eq!(
            back.to_json(),
            json!({ "font": { "heading": "serif" }, "size": { "m": "1.0625rem" } })
        );
    }

    #[test]
    fn named_styles_are_a_part_of_the_design() {
        let style =
            json!({ "name": "Primary button", "for": "core/button", "style": { "base": { "color": "color.brand" } } });
        let brown = json!({ "light": "#7a4a1f", "dark": "#e0b184" });
        let design =
            Design::from_json(&json!({ "styles": { "primary": style }, "color": { "brand": brown } })).unwrap();
        assert_eq!(design.styles().get("primary").unwrap().name, "Primary button");
        assert_eq!(design.to_json()["styles"]["primary"], style);
        assert_eq!(Design::from_stored(&design.to_json()), design);
        assert!(!design.to_css().contains("primary"));
        // Only what is said changes, and the rest of it stays.
        let renamed = design
            .changed(&json!({ "styles": { "primary": { "name": "Big" } } }))
            .unwrap();
        assert_eq!(renamed.to_json()["styles"]["primary"]["style"], style["style"]);
        assert_eq!(renamed.styles().new_tokens(design.styles()), ["color.brand"].into());
        assert!(design.styles().new_tokens(design.styles()).is_empty());
        let gone = design.changed(&json!({ "styles": { "primary": null } })).unwrap();
        assert_eq!(gone.to_json(), json!({ "color": { "brand": brown } }));
        // One that a newer version wrote is kept, until somebody says what it is now.
        let newer =
            json!({ "styles": { "primary": style, "glow": { "name": "Glow", "for": "core/button", "motion": 1 } } });
        let kept = Design::from_stored(&newer);
        assert_eq!(kept.to_json(), newer);
        let said = kept
            .changed(&json!({ "styles": { "glow": { "name": "Glow", "for": "core/button" } } }))
            .unwrap();
        assert_eq!(
            said.to_json()["styles"]["glow"],
            json!({ "name": "Glow", "for": "core/button", "style": {} })
        );
    }

    #[test]
    fn what_could_harm_the_site_is_refused() {
        let color = |value: Json| json!({ "color": { "accent": value } });
        for wrong in [
            json!([]),
            json!({ "colors": {} }),
            json!({ "color": [] }),
            color(json!("#fff")),
            color(json!({ "light": "#fff" })),
            color(json!({ "light": "#fff", "dark": "red" })),
            color(json!({ "light": "#fff", "dark": "#000;}*{display:none" })),
            color(json!({ "light": "#fff", "dark": "#000", "more": 1 })),
            json!({ "color": { "a}b": { "light": "#fff", "dark": "#000" } } }),
            json!({ "color": { "A": { "light": "#fff", "dark": "#000" } } }),
            json!({ "font": { "text": "url(https://evil.example/x)" } }),
            json!({ "size": { "m": "12px" } }),
            json!({ "size": { "m": { "from": "2rem", "to": "1rem" } } }),
            json!({ "space": { "8": "-1rem" } }),
            json!({ "space": { "8": 5 } }),
            json!({ "shadow": { "m": { "down": "1px", "blur": "1px", "strength": 101 } } }),
        ] {
            assert!(Design::from_json(&wrong).is_err(), "{wrong}");
        }
        let many: Map<String, Json> = (0..=MAX_OWN).map(|n| (format!("own{n}"), json!("1rem"))).collect();
        assert!(Design::from_json(&json!({ "space": many })).is_err());
    }
}
