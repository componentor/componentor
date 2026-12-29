//! The CSS of a page: what its elements look like by themselves, and what someone chose for each.
//!
//! Every rule has a class made from what it says. So two elements that look the same share one, the same style has the
//! same class on every page, and changing one element changes no other class.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::WIDTHS;
use crate::page::element::Definition;

/// The rules of a page that is being written.
#[derive(Debug, Default)]
pub(in crate::page) struct Sheet<'a> {
    /// The CSS of the elements that have their own, by its class.
    elements: BTreeMap<String, &'a str>,
    /// For each width, the classes in the order that they came, with what they say.
    rules: [Vec<(String, String)>; WIDTHS.len()],
    /// What each class says, and for which width.
    known: BTreeMap<String, (usize, usize)>,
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
        for (index, (width, below)) in WIDTHS.iter().enumerate() {
            let mut css = String::new();
            for property in &definition.properties {
                let own = |width: &str| style.get(width)?.get(property.name);
                let named = |width: &str| named?.get(width)?.get(property.name);
                // What an element has on narrow windows from its named style, or from the start, no longer counts when
                // someone has chosen something nearer for wider ones. Columns are the exception: they are under each other
                // on phones until someone says otherwise there (decision 19).
                let has_wider = |says: &dyn Fn(&str) -> bool| {
                    property.name != "columns" && WIDTHS[..index].iter().any(|(wider, _)| says(wider))
                };
                let of_name = || named(width).filter(|_| !has_wider(&|wider| own(wider).is_some()));
                let start = || {
                    let start = definition.starts.get(*width)?.get(property.name)?;
                    (!has_wider(&|wider| own(wider).is_some() || named(wider).is_some())).then_some(start)
                };
                let value = own(width).or_else(of_name).or_else(start);
                if let Some(value) = value {
                    property.write(value, &mut css);
                }
            }
            if css.is_empty() {
                continue;
            }
            let class = self.rule(index, *below, css);
            if !classes.is_empty() {
                classes.push(' ');
            }
            classes.push_str(&class);
        }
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
        if !self.elements.is_empty() {
            css.push_str("@layer elements{");
            for own in self.elements.values() {
                css.push_str(own);
            }
            css.push('}');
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

/// A class for a rule: `s-` and eight letters and digits that come from what it says (FNV-1a, 64 bits).
fn class_of(salt: u32, css: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in salt.to_le_bytes().iter().chain(css.as_bytes()) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut class = String::from("s-");
    for _ in 0..8 {
        let digit = u32::try_from(hash % 36).unwrap_or_default();
        class.push(char::from_digit(digit, 36).unwrap_or('0'));
        hash /= 36;
    }
    class
}
