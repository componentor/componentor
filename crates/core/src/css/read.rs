//! The rules of a text of CSS: which there are, what each can reach, and what can't be there.

use std::collections::BTreeSet;

use cssparser::Token;

use super::address::brief;
use super::tree::{Is, Piece, Result, Wrong, trim, wrong};
use super::write::{How, Writer};
use super::{Place, Sheet};
use crate::Id;

/// The rules that have others in them.
const GROUPS: [&str; 6] = ["media", "container", "supports", "layer", "scope", "starting-style"];
/// Those that only have properties.
const WITH_PROPERTIES: [&str; 5] = [
    "property",
    "counter-style",
    "font-palette-values",
    "position-try",
    "view-transition",
];
/// Those with properties, and with rules of their own around some.
const WITH_BOTH: [&str; 2] = ["page", "font-feature-values"];
/// Where an element can be in relation to what is around it. `fixed` would take it out of its place, over everything.
const POSITIONS: [&str; 9] = [
    "static",
    "relative",
    "absolute",
    "sticky",
    "inherit",
    "initial",
    "unset",
    "revert",
    "revert-layer",
];

/// What a rule can match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    /// Something inside the element.
    Inside,
    /// The element itself.
    Own,
    /// Anything.
    Free,
}

/// What can be where it's being read.
#[derive(Debug, Clone, Copy)]
struct Around {
    /// What the rule around it matches. `None` outside of rules.
    rule: Option<Reach>,
    has_properties: bool,
    has_rules: bool,
    /// Whether nothing is around it at all.
    is_outermost: bool,
}

struct Reading<'a> {
    text: &'a str,
    place: Place<'a>,
    to: Writer<'a>,
    /// The names of the animations of an element.
    animations: BTreeSet<String>,
    /// The animations of an element, which can't be in a rule.
    apart: String,
    families: BTreeSet<String>,
    moves: bool,
    minds_motion: bool,
}

pub(super) fn sheet<'a>(
    text: &'a str,
    pieces: &[Piece<'_>],
    place: Place<'a>,
    address_of: &'a dyn Fn(Id) -> Option<String>,
) -> Result<Sheet> {
    let mut reading = Reading {
        text,
        place,
        to: Writer::new(address_of),
        animations: BTreeSet::new(),
        apart: String::new(),
        families: BTreeSet::new(),
        moves: false,
        minds_motion: false,
    };
    let is_element = matches!(place, Place::Element(_));
    if let Place::Element(class) = place {
        reading.animations = animations(pieces);
        reading.to.sign(".");
        reading.to.name(class);
        reading.to.sign("{");
    }
    let start = reading.to.css.len();
    reading.body(
        pieces,
        Around {
            rule: is_element.then_some(Reach::Own),
            has_properties: is_element,
            has_rules: true,
            is_outermost: true,
        },
    )?;
    if is_element {
        if reading.to.css.len() == start {
            reading.to.css.clear();
        } else {
            reading.to.close();
        }
    }
    let mut css = reading.to.css;
    css.push_str(&reading.apart);
    // Nothing above lets it through. This is what everything depends on, so it's looked at once more.
    if css.contains("</") || css.contains("<!") {
        return wrong(0, "`</` can't be in CSS");
    }
    Ok(Sheet {
        css,
        pictures: reading.to.pictures,
        families: reading.families,
        moves_for_all: reading.moves && !reading.minds_motion,
    })
}

/// The names of the `@keyframes` that are outermost.
fn animations(pieces: &[Piece<'_>]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = pieces;
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        let is_animation = at_name(first).is_some_and(|name| is_keyframes(&name));
        if let Some((name, _)) = is_animation.then(|| trim(after).split_first()).flatten()
            && let Is::One(Token::Ident(name) | Token::QuotedString(name)) = &name.is
        {
            found.insert(name.to_string());
        }
    }
    found
}

fn at_name(piece: &Piece<'_>) -> Option<String> {
    match &piece.is {
        Is::One(Token::AtKeyword(name)) => Some(name.to_ascii_lowercase()),
        _ => None,
    }
}

fn is_keyframes(name: &str) -> bool {
    name == "keyframes" || name == "-webkit-keyframes"
}

/// Whether one of these, or of what is in them, is so.
fn any(pieces: &[Piece<'_>], is_so: &dyn Fn(&Piece<'_>) -> bool) -> bool {
    pieces.iter().any(|piece| {
        is_so(piece)
            || match &piece.is {
                Is::Block(_, inside) => any(inside, is_so),
                _ => false,
            }
    })
}

fn parts<'a, 'i>(pieces: &'a [Piece<'i>]) -> impl Iterator<Item = &'a [Piece<'i>]> {
    pieces.split(|piece| piece.is_sign(',')).map(trim)
}

/// What an item begins as: the name of a property, with what comes after its colon.
fn property<'a, 'i>(item: &'a [Piece<'i>]) -> Option<(&'a str, &'a [Piece<'i>])> {
    let (name, rest) = item.split_first()?;
    let name = name.word()?;
    let (colon, value) = trim(rest).split_first()?;
    colon.is_sign(':').then_some((name, value))
}

impl Reading<'_> {
    /// As it was written, for a message.
    fn source(&self, pieces: &[Piece<'_>]) -> String {
        let pieces = trim(pieces);
        let from = pieces.first().map_or(0, |first| first.at);
        let to = pieces.last().map_or(from, |last| last.at + last.source.len());
        brief(&self.text[from..to])
    }

    fn body(&mut self, pieces: &[Piece<'_>], around: Around) -> Result<()> {
        let mut rest = pieces;
        while let Some(first) = rest.first() {
            if first.is_space() || first.is_sign(';') {
                rest = &rest[1..];
                continue;
            }
            let semicolon = rest.iter().position(|piece| piece.is_sign(';'));
            let braces = rest.iter().position(|piece| piece.braces().is_some());
            let line = &rest[..semicolon.unwrap_or(rest.len())];
            if let Some(name) = at_name(first) {
                let (before, inside, next) = match braces.filter(|at| semicolon.is_none_or(|end| *at < end)) {
                    Some(at) => (&rest[1..at], rest[at].braces(), at + 1),
                    None => (&line[1..], None, line.len()),
                };
                self.at_rule(first, &name, trim(before), inside, around)?;
                rest = &rest[next..];
                continue;
            }
            if let Some((name, value)) = property(line) {
                let is_property = name.starts_with("--") || !value.iter().any(|piece| piece.braces().is_some());
                if is_property && around.has_properties {
                    self.property(first.at, name, trim(value))?;
                    rest = &rest[line.len()..];
                    continue;
                }
                if is_property {
                    return wrong(
                        first.at,
                        format!(
                            "`{name}` isn't in a rule. Write what it's for around it, as in `.card {{ {name}: … }}`"
                        ),
                    );
                }
            }
            match braces.filter(|at| semicolon.is_none_or(|end| *at < end)) {
                Some(at) if around.has_rules => {
                    let inside = rest[at].braces().unwrap_or_default();
                    self.rule(first.at, trim(&rest[..at]), inside, around)?;
                    rest = &rest[at + 1..];
                }
                Some(_) => return wrong(first.at, "only properties can be here, as in `color: red;`"),
                None => {
                    let what = self.source(line);
                    return wrong(
                        first.at,
                        format!("`{what}` isn't complete. A property looks like `color: red;`"),
                    );
                }
            }
        }
        Ok(())
    }

    fn property(&mut self, at: usize, name: &str, value: &[Piece<'_>]) -> Result<()> {
        let lower = name.to_ascii_lowercase();
        let is_own = name.starts_with("--");
        if value.is_empty() && !is_own {
            return wrong(
                at,
                format!("`{name}` says nothing. A property looks like `color: red;`"),
            );
        }
        if !is_own {
            if let Some(colon) = value.iter().position(|piece| piece.is_sign(':')) {
                let before = value[..colon].iter().rev().find(|piece| !piece.is_space());
                return match before.and_then(|piece| Some((piece.at, piece.word()?))) {
                    Some((at, next)) => wrong(at, format!("there's a `;` missing before `{next}`")),
                    None => wrong(value[colon].at, "a `:` can't be here"),
                };
            }
            if let Some(mark) = value.iter().position(|piece| piece.is_sign('!')) {
                let after = trim(&value[mark + 1..]);
                let is_important =
                    matches!(after, [only] if only.word().is_some_and(|word| word.eq_ignore_ascii_case("important")));
                if !is_important {
                    return wrong(value[mark].at, "only `!important` can begin with `!`, at the end");
                }
            }
        }
        if lower == "position" && matches!(self.place, Place::Element(_)) {
            let word = value
                .first()
                .and_then(Piece::word)
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !POSITIONS.contains(&word.as_str()) {
                return wrong(
                    at,
                    "`position` of one element is `static`, `relative`, `absolute` or `sticky`. Write another in the CSS of the page",
                );
            }
        }
        if is_own || lower == "font" || lower == "font-family" {
            self.families_in(value);
        }
        let is_animation = [
            "animation",
            "animation-name",
            "-webkit-animation",
            "-webkit-animation-name",
        ];
        let is_animation = is_animation.contains(&lower.as_str());
        if is_animation || lower == "animation-duration" {
            self.moves |= any(value, &|piece| match &piece.is {
                Is::One(Token::Dimension { value, unit, .. }) => {
                    (unit.eq_ignore_ascii_case("s") && *value >= 0.1)
                        || (unit.eq_ignore_ascii_case("ms") && *value >= 100.0)
                }
                _ => false,
            });
        }
        self.to.name(name);
        self.to.sign(":");
        let class = match self.place {
            Place::Element(class) => class,
            _ => "",
        };
        let how = How {
            renamed: is_animation.then_some((&self.animations, class)),
            ..How::default()
        };
        self.to.pieces(value, how)?;
        self.to.sign(";");
        Ok(())
    }

    /// Every name that can be one of a font: texts, and words after each other.
    fn families_in(&mut self, value: &[Piece<'_>]) {
        for part in parts(value) {
            let mut words: Vec<&str> = Vec::new();
            for piece in part {
                match &piece.is {
                    Is::One(Token::QuotedString(name)) => {
                        self.families.insert(name.to_lowercase());
                    }
                    Is::One(Token::Ident(word)) => words.push(word),
                    Is::Space => {}
                    // A variable of the design, such as `var(--font-heading)`.
                    Is::Block(Token::Function(_), inside) => {
                        let names = inside.iter().filter_map(Piece::word);
                        self.families
                            .extend(names.filter(|name| name.starts_with("--")).map(str::to_lowercase));
                        words.clear();
                    }
                    // In `font`, the size comes before the name.
                    _ => words.clear(),
                }
            }
            if !words.is_empty() {
                self.families.insert(words.join(" ").to_lowercase());
            }
        }
    }

    fn rule(&mut self, at: usize, selectors: &[Piece<'_>], inside: &[Piece<'_>], around: Around) -> Result<()> {
        if selectors.is_empty() {
            return wrong(
                at,
                "this rule doesn't say what it's for. It looks like `.card { color: red; }`",
            );
        }
        let mut reach = Reach::Inside;
        for (index, selector) in parts(selectors).enumerate() {
            if selector.is_empty() {
                return wrong(at, "there's a `,` too many before `{`");
            }
            if index > 0 {
                self.to.sign(",");
            }
            reach = reach.max(self.selector(selector, around.rule)?);
        }
        self.to.sign("{");
        self.body(
            inside,
            Around {
                rule: Some(reach),
                has_properties: true,
                has_rules: true,
                is_outermost: false,
            },
        )?;
        self.to.close();
        Ok(())
    }

    /// Write one selector, and say what it can match when the rule around it matches `around`.
    fn selector(&mut self, selector: &[Piece<'_>], around: Option<Reach>) -> Result<Reach> {
        let Some(around) = around else {
            self.to.pieces(selector, How::default())?;
            return Ok(Reach::Free);
        };
        let has_own = any(selector, &|piece| piece.is_sign('&'));
        let reach = if around == Reach::Free {
            Reach::Free
        } else {
            reach(selector, has_own, around)?
        };
        // That is what it means without it, and older browsers want to see it.
        if !has_own {
            self.to.sign("& ");
        }
        self.to.pieces(selector, How::default())?;
        Ok(reach)
    }

    fn at_rule(
        &mut self,
        at: &Piece<'_>,
        name: &str,
        before: &[Piece<'_>],
        inside: Option<&[Piece<'_>]>,
        around: Around,
    ) -> Result<()> {
        let at = at.at;
        let is_element = matches!(self.place, Place::Element(_));
        let refused = match name {
            "import" => "`@import` can't be used. Write the rules themselves here",
            "font-face" => {
                "a font is added under Fonts in the design of the site. Then it can be used here by its name"
            }
            "charset" | "namespace" => "this isn't needed here. Take it away",
            _ => "",
        };
        if !refused.is_empty() {
            return wrong(at, refused);
        }
        let is_known = GROUPS.contains(&name)
            || is_keyframes(name)
            || WITH_PROPERTIES.contains(&name)
            || WITH_BOTH.contains(&name);
        if !is_known {
            return wrong(
                at,
                format!(
                    "`@{}` can't be used. These can: `@{}`, `@keyframes`, `@{}` and `@{}`",
                    brief(name),
                    GROUPS.join("`, `@"),
                    WITH_PROPERTIES.join("`, `@"),
                    WITH_BOTH.join("`, `@"),
                ),
            );
        }
        if !around.has_rules {
            return wrong(at, "only properties can be here, as in `color: red;`");
        }
        let is_for_all =
            ["layer", "scope"].contains(&name) || WITH_PROPERTIES.contains(&name) || WITH_BOTH.contains(&name);
        if is_element && is_for_all {
            return wrong(
                at,
                format!("`@{name}` counts for the whole page. Write it in the CSS of the page"),
            );
        }
        let is_apart = !GROUPS.contains(&name);
        if is_apart && (around.rule.is_some() && !(is_element && around.is_outermost)) {
            return wrong(at, format!("`@{name}` can't be inside another rule. Move it out"));
        }
        self.minds_motion |= any(before, &|piece| {
            piece
                .word()
                .is_some_and(|word| word.eq_ignore_ascii_case("prefers-reduced-motion"))
        });
        let Some(inside) = inside else {
            if name == "layer" && !before.is_empty() {
                self.to.sign("@layer ");
                self.to.pieces(before, How::default())?;
                self.to.sign(";");
                return Ok(());
            }
            return wrong(at, format!("`@{name}` has no `{{`. It looks like `@{name} … {{ … }}`"));
        };
        if is_keyframes(name) {
            return self.keyframes(at, name, before, inside);
        }
        self.to.sign("@");
        self.to.sign(name);
        if !before.is_empty() {
            self.to.sign(" ");
            self.to.pieces(before, How::default())?;
        }
        self.to.sign("{");
        let around = if GROUPS.contains(&name) {
            Around {
                // What is in a `@scope` begins anew.
                rule: around.rule.filter(|_| name != "scope"),
                has_properties: around.has_properties,
                has_rules: true,
                is_outermost: false,
            }
        } else {
            Around {
                rule: None,
                has_properties: true,
                has_rules: false,
                is_outermost: false,
            }
        };
        if WITH_BOTH.contains(&name) {
            self.with_both(inside, around)?;
        } else {
            self.body(inside, around)?;
        }
        self.to.close();
        Ok(())
    }

    /// Properties, and rules such as `@top-left` with more of them.
    fn with_both(&mut self, pieces: &[Piece<'_>], around: Around) -> Result<()> {
        let mut rest = pieces;
        while let Some(at) = rest.iter().position(|piece| at_name(piece).is_some()) {
            self.body(&rest[..at], around)?;
            let after = trim(&rest[at + 1..]);
            let Some(inside) = after.first().and_then(Piece::braces) else {
                return wrong(rest[at].at, "this has no `{`");
            };
            self.to.sign("@");
            self.to.name(&at_name(&rest[at]).unwrap_or_default());
            self.to.sign("{");
            self.body(inside, around)?;
            self.to.close();
            rest = &after[1..];
        }
        self.body(rest, around)
    }

    fn keyframes(&mut self, at: usize, rule: &str, name: &[Piece<'_>], steps: &[Piece<'_>]) -> Result<()> {
        let [
            Piece {
                is: Is::One(Token::Ident(name) | Token::QuotedString(name)),
                ..
            },
        ] = name
        else {
            return wrong(at, "an animation has a name, as in `@keyframes appear { … }`");
        };
        let (name, start) = match self.place {
            Place::Element(class) => (format!("{class}-{name}"), self.to.css.len()),
            _ => (name.to_string(), self.to.css.len()),
        };
        self.to.sign("@");
        self.to.sign(rule);
        self.to.sign(" ");
        self.to.name(&name);
        self.to.sign("{");
        let mut rest = trim(steps);
        while let Some(first) = rest.first() {
            let Some(braces) = rest.iter().position(|piece| piece.braces().is_some()) else {
                return wrong(first.at, "a step of an animation looks like `50% { opacity: 0; }`");
            };
            let when = trim(&rest[..braces]);
            if when.is_empty() || any(when, &|piece| piece.is_sign(';') || piece.is_sign(':')) {
                return wrong(first.at, "a step of an animation looks like `50% { opacity: 0; }`");
            }
            self.to.pieces(when, How::default())?;
            self.to.sign("{");
            self.body(
                rest[braces].braces().unwrap_or_default(),
                Around {
                    rule: None,
                    has_properties: true,
                    has_rules: false,
                    is_outermost: false,
                },
            )?;
            self.to.close();
            rest = trim(&rest[braces + 1..]);
        }
        self.to.close();
        if matches!(self.place, Place::Element(_)) {
            let own = self.to.css.split_off(start);
            self.apart.push_str(&own);
        }
        Ok(())
    }
}

/// What a selector for an element can match. It's followed from the element, or from what is inside it.
fn reach(selector: &[Piece<'_>], has_own: bool, around: Reach) -> Result<Reach> {
    let beside = |at: usize| -> Result<Reach> {
        if around == Reach::Inside {
            return Ok(Reach::Inside);
        }
        Err(Wrong {
            at,
            says: "`+`, `~` and `||` reach what is beside the element. Write that in the CSS of the page".into(),
        })
    };
    let is_beside = |piece: &Piece<'_>| piece.is_sign('+') || piece.is_sign('~') || piece.is_sign('|');
    if !has_own {
        return match selector.first() {
            Some(first) if is_beside(first) => beside(first.at),
            _ => Ok(Reach::Inside),
        };
    }
    let Some(last) = selector.iter().rposition(|piece| piece.is_sign('&')) else {
        let at = selector.first().map_or(0, |first| first.at);
        return wrong(
            at,
            "begin this with `&`, which is the element. Otherwise it reaches all of the page",
        );
    };
    let after = &selector[last + 1..];
    let next = after.iter().enumerate().find(|(index, piece)| {
        // One `|` is between a namespace and a name, and two are something else.
        piece.is_space()
            || piece.is_sign('>')
            || piece.is_sign('+')
            || piece.is_sign('~')
            || (piece.is_sign('|') && after.get(index + 1).is_some_and(|next| next.is_sign('|')))
    });
    let Some((index, _)) = next else {
        return Ok(around);
    };
    match trim(&after[index..]).first() {
        Some(first) if is_beside(first) => beside(first.at),
        _ => Ok(Reach::Inside),
    }
}
