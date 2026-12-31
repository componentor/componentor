//! The CSS of a page: what its elements look like by themselves, and what someone chose for each.
//!
//! Every rule has a class made from what it says. So two elements that look the same share one, the same style has the
//! same class on every page, and changing one element changes no other class.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::WIDTHS;
use crate::Id;
use crate::page::element::Definition;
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
        for (index, (_, below)) in WIDTHS.iter().enumerate() {
            let mut css = String::new();
            for property in &definition.properties {
                if let Some(value) = says(definition, style, named, index, property.name) {
                    property.write(value, &mut css);
                }
            }
            if css.is_empty() {
                continue;
            }
            let class = self.rule(index, *below, css);
            add(&class, classes);
        }
    }

    /// The classes for how an element with this style moves.
    pub fn motion(&mut self, definition: &Definition, style: &Map<String, Json>, classes: &mut String) {
        let (names, css) = self.motion.of(definition, style);
        let says = (!css.is_empty()).then(|| self.rule(0, None, css));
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

    /// Whether something waits to be seen, which takes a script.
    pub const fn waits(&self) -> bool {
        self.motion.waits()
    }

    fn rule(&mut self, index: usize, below: Option<u32>, css: String) -> String {
        let mut salt = below.unwrap_or_default();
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

    /// All of it, as CSS.
    pub fn finish(self) -> String {
        let mut css = String::new();
        let mut elements: String = self.elements.values().copied().collect();
        self.motion.write(&mut elements);
        if !elements.is_empty() {
            let _ = write!(css, "@layer elements{{{elements}}}");
        }
        if self.rules.iter().any(|rules| !rules.is_empty()) {
            css.push_str("@layer page{");
            for ((_, below), rules) in WIDTHS.iter().zip(&self.rules) {
                if rules.is_empty() {
                    continue;
                }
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
        css
    }
}

/// One more class.
fn add(class: &str, classes: &mut String) {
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
    let width = WIDTHS[index].0;
    let own = |width: &str| style.get(width)?.get(name);
    let named = |width: &str| named?.get(width)?.get(name);
    // What an element has on narrow windows from its named style, or from the start, no longer counts when someone has
    // chosen something nearer for wider ones. Columns are the exception: they are under each other on phones until someone
    // says otherwise there (decision 19).
    let has_wider =
        |says: &dyn Fn(&str) -> bool| name != "columns" && WIDTHS[..index].iter().any(|(wider, _)| says(wider));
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
