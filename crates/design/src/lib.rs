//! The design language (record 0001, Decision 4; record 0006, Decision 4), once for every Componentor app that
//! people sign in to: the dashboard of a site, and the account pages of componentor.com.
//!
//! An app adds the provider [`Design`], serves the files below at addresses of its own, and gives its templates the
//! function `t`, which has the words in `resources/views/frame.html` in the languages of the app.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Every color, size and duration by its name.
pub const TOKENS: &str = include_str!("../resources/tokens.css");
/// The parts, which take every value from [`TOKENS`].
pub const PARTS: &str = include_str!("../resources/parts.css");
/// What the menus of the frame need beyond HTML and CSS. A module that depends on no other.
pub const FRAME: &str = include_str!("../resources/frame.js");

/// The first letters of the first and the last name, for the mark beside someone's name.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().and_then(|word| word.chars().next());
    let last = words.next_back().and_then(|word| word.chars().next());
    first.into_iter().chain(last).flat_map(char::to_uppercase).collect()
}

/// Registers the shared views under the `design::` namespace, built into the binary.
#[derive(Debug)]
pub struct Design;

impl ServiceProvider for Design {
    fn register(&self, app: &mut Registrar) {
        app.views().namespace("design", laravel::embed!("resources/views"));
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn a_name_has_one_or_two_initials() {
        for (name, expected) in [
            ("Ann", "A"),
            ("ann berg", "AB"),
            ("Åse Marie Østby", "ÅØ"),
            ("李 小龙", "李小"),
            ("", ""),
        ] {
            assert_eq!(initials(name), expected, "{name}");
        }
    }
}
