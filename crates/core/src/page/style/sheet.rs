//! The CSS of a page: what its elements look like by themselves, and what someone chose for each.
//!
//! Every rule has a class made from what it says. So two elements that look the same share one, the same style has the
//! same class on every page, and changing one element changes no other class.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::{CLASS, Screens, WIDTHS, classes};
use crate::Id;
use crate::css::{self, Place};
use crate::page::details::{self, FRAME};
use crate::page::element::Definition;
use crate::page::extra::{self, Extra};
use crate::page::motion::Motion;

/// The rules of a page that is being written.
#[derive(Debug, Default)]
pub(in crate::page) struct Sheet<'a> {
    /// The CSS of the elements that have their own, by its class.
    elements: BTreeMap<String, &'a str>,
    /// For each width, the classes in the order that they came, with what they say.
    rules: [Vec<(String, String)>; WIDTHS.len()],
    /// What each class says, and for which width.
    known: BTreeMap<String, (usize, usize)>,
    /// What moves.
    motion: Motion,
    /// The parts that only some pages need.
    extras: BTreeSet<Extra>,
    /// The CSS that somebody wrote for pages, in the order that it came, and for elements.
    of_pages: String,
    of_elements: String,
    /// The class for each of those texts. `None` for one that can't be read any longer.
    written: BTreeMap<&'a str, Option<String>>,
    /// The names in it that can be those of fonts.
    families: BTreeSet<String>,
}

impl<'a> Sheet<'a> {
    /// Take in the CSS of an element, and give its class.
    pub fn element(&mut self, definition: &'a Definition, classes: &mut String) {
        if let Some(class) = &definition.class {
            classes.push_str(class);
            if !self.elements.contains_key(class) {
                self.elements.insert(class.clone(), &definition.css);
            }
        }
    }

    /// The classes for an element with this style, with spaces between them. `named` is the look of the named style that
    /// it follows, if it does.
    pub fn style(
        &mut self,
        definition: &Definition,
        style: &Map<String, Json>,
        named: Option<&Map<String, Json>>,
        classes: &mut String,
    ) {
        if style.is_empty() && definition.starts.is_empty() {
            return;
        }
        for index in 0..WIDTHS.len() {
            let mut css = String::new();
            for property in &definition.properties {
                // The three parts of a frame are one thing, which is written where the first of them is.
                let is_said = |name: &&str| says(definition, style, named, index, name).is_some();
                if property.name == FRAME[0] && FRAME.iter().any(is_said) {
                    let said = Said {
                        definition,
                        style,
                        named,
                    };
                    details::frame(said, index, &mut css);
                    continue;
                }
                if let Some(value) = says(definition, style, named, index, property.name) {
                    property.write(value, &mut css);
                }
            }
            if css.is_empty() {
                continue;
            }
            let class = self.rule(index, css);
            add(&class, classes);
        }
    }

    /// The names that somebody gave the element, and the class for the CSS that they wrote for it.
    pub fn written(
        &mut self,
        style: &'a Map<String, Json>,
        css: Option<&'a str>,
        address_of: &dyn Fn(Id) -> Option<String>,
        names: &mut String,
    ) {
        for name in style.get(CLASS).and_then(Json::as_str).into_iter().flat_map(classes) {
            add(name, names);
        }
        let Some(text) = css else { return };
        if !self.written.contains_key(text) {
            let class = format!("k-{}", hash_of(0, text));
            let read = css::read(text, Place::Element(&class), address_of).ok();
            let class = read.map(|read| {
                self.of_elements.push_str(&read.css);
                self.families.extend(read.families);
                class
            });
            self.written.insert(text, class);
        }
        if let Some(class) = &self.written[text] {
            add(class, names);
        }
    }

    /// CSS that somebody wrote for a whole page.
    pub fn of_page(&mut self, text: &str, address_of: &dyn Fn(Id) -> Option<String>) {
        if let Ok(read) = css::read(text, Place::Page, address_of) {
            self.of_pages.push_str(&read.css);
            self.families.extend(read.families);
        }
    }

    /// The names in what somebody wrote that can be those of fonts.
    pub fn families(&mut self) -> BTreeSet<String> {
        std::mem::take(&mut self.families)
    }

    /// The classes for how an element with this style moves.
    pub fn motion(&mut self, definition: &Definition, style: &Map<String, Json>, classes: &mut String) {
        let (names, css) = self.motion.of(definition, style);
        let says = (!css.is_empty()).then(|| self.rule(0, css));
        for name in names.into_iter().chain(says.as_deref()) {
            add(name, classes);
        }
    }

    /// The class for the picture of an entry that a browser lets grow into the one on another page. One on each page.
    pub fn grow(&mut self, entry: Id, classes: &mut String) {
        if let Some(class) = self.motion.grow(entry) {
            add(&class, classes);
        }
    }

    /// One of the parts that only some pages need is needed.
    pub fn extra(&mut self, extra: Extra) {
        self.extras.insert(extra);
    }

    /// Those of them that are needed.
    pub fn extras(&self) -> BTreeSet<Extra> {
        let seen = self.motion.waits().then_some(Extra::Seen);
        self.extras.iter().copied().chain(seen).collect()
    }

    /// The classes for something that says all of this on each width.
    pub fn each_width(&mut self, says: &[String; WIDTHS.len()], classes: &mut String) {
        for (index, css) in says.iter().enumerate() {
            let is_new = index == 0 || says[index - 1] != *css;
            if is_new && !css.is_empty() {
                let class = self.rule(index, css.clone());
                add(&class, classes);
            }
        }
    }

    fn rule(&mut self, index: usize, css: String) -> String {
        // The same on every site, wherever its widths are.
        let mut salt = Screens::USUAL.below(index).unwrap_or_default();
        loop {
            let class = class_of(salt, &css);
            let Some((width, place)) = self.known.get(&class) else {
                self.known.insert(class.clone(), (index, self.rules[index].len()));
                self.rules[index].push((class.clone(), css));
                return class;
            };
            if *width == index && self.rules[index][*place].1 == css {
                return class;
            }
            // Another one has it, which nobody will ever see happen.
            salt = salt.wrapping_add(10_000);
        }
    }

    /// All of it, as CSS for a site with these widths.
    pub fn finish(self, screens: Screens) -> String {
        let mut css = String::new();
        let mut elements: String = self.elements.values().copied().collect();
        self.motion.write(&mut elements);
        extra::css_of(&self.extras, &mut elements);
        if !elements.is_empty() {
            let _ = write!(css, "@layer elements{{{}}}", screens.put_in(&elements));
        }
        if self.rules.iter().any(|rules| !rules.is_empty()) {
            css.push_str("@layer page{");
            for (index, rules) in self.rules.iter().enumerate() {
                if rules.is_empty() {
                    continue;
                }
                let below = screens.below(index);
                if let Some(below) = below {
                    let _ = write!(css, "@media (width<{below}px){{");
                }
                for (class, says) in rules {
                    let _ = write!(css, ".{class}{{{says}}}");
                }
                if below.is_some() {
                    css.push('}');
                }
            }
            css.push('}');
        }
        // What is for one element is stronger than what is for the page, and that is stronger than what is for the site, which
        // comes first.
        for (layer, own) in [("page", &self.of_pages), ("element", &self.of_elements)] {
            if !own.is_empty() {
                let _ = write!(css, "@layer custom.{layer}{{{own}}}");
            }
        }
        css
    }
}

/// One more class.
pub(in crate::page) fn add(class: &str, classes: &mut String) {
    if !classes.is_empty() {
        classes.push(' ');
    }
    classes.push_str(class);
}

/// What is said for one width about the property `name`, by the element itself, by the named style that it follows or from the
/// start.
fn says<'a>(
    definition: &'a Definition,
    style: &'a Map<String, Json>,
    named: Option<&'a Map<String, Json>>,
    index: usize,
    name: &str,
) -> Option<&'a Json> {
    let width = WIDTHS[index];
    let own = |width: &str| style.get(width)?.get(name);
    let named = |width: &str| named?.get(width)?.get(name);
    // What an element has on narrow windows from its named style, or from the start, no longer counts when someone has
    // chosen something nearer for wider ones. Columns are the exception: they are under each other on phones until someone
    // says otherwise there (decision 19).
    let has_wider = |says: &dyn Fn(&str) -> bool| name != "columns" && WIDTHS[..index].iter().any(|wider| says(wider));
    let of_name = || named(width).filter(|_| !has_wider(&|wider| own(wider).is_some()));
    let start = || {
        let start = definition.starts.get(width)?.get(name)?;
        (!has_wider(&|wider| own(wider).is_some() || named(wider).is_some())).then_some(start)
    };
    own(width).or_else(of_name).or_else(start)
}

/// What counts on one width about the property `name`: a narrower one takes over what the wider ones say.
pub(in crate::page) fn counts<'a>(
    definition: &'a Definition,
    style: &'a Map<String, Json>,
    named: Option<&'a Map<String, Json>>,
    index: usize,
    name: &str,
) -> Option<&'a Json> {
    (0..=index)
        .rev()
        .find_map(|index| says(definition, style, named, index, name))
}

/// What counts for an element, for whoever writes more than the CSS of one property. Only what can be read is told: what is
/// stored can be from another version, and can say anything.
#[derive(Clone, Copy)]
pub(in crate::page) struct Said<'a> {
    pub definition: &'a Definition,
    pub style: &'a Map<String, Json>,
    /// The look of the named style that it follows.
    pub named: Option<&'a Map<String, Json>>,
}

impl<'a> Said<'a> {
    /// On one of the [`WIDTHS`].
    pub fn get(self, index: usize, name: &str) -> Option<&'a Json> {
        let property = self.definition.property(name)?;
        counts(self.definition, self.style, self.named, index, name).filter(|value| property.read(value).is_some())
    }

    pub fn word(self, index: usize, name: &str) -> Option<&'a str> {
        self.get(index, name)?.as_str()
    }

    /// What a choice is in CSS.
    pub fn choice(self, index: usize, name: &str) -> Option<&'static str> {
        let word = self.word(index, name)?;
        Some(self.definition.property(name)?.css_of_choice(word))
    }

    /// Whether it says something on some width.
    pub fn has(self, name: &str) -> bool {
        (0..WIDTHS.len()).any(|index| self.get(index, name).is_some())
    }
}

/// A class for a rule: `s-` and eight letters and digits that come from what it says (FNV-1a, 64 bits).
fn class_of(salt: u32, css: &str) -> String {
    format!("s-{}", hash_of(salt, css))
}

pub(super) fn hash_of(salt: u32, text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in salt.to_le_bytes().iter().chain(text.as_bytes()) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut name = String::new();
    for _ in 0..8 {
        let digit = u32::try_from(hash % 36).unwrap_or_default();
        name.push(char::from_digit(digit, 36).unwrap_or('0'));
        hash /= 36;
    }
    name
}
