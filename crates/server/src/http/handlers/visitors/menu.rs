//! A menu as the templates want it.

use componentor_core::visitors::Link;
use fluent_bundle::FluentArgs;
use serde::Serialize;

use super::encoded;
use crate::languages::Language;

/// How wide the text of a site is, in letters of the menu's size. See `body` in the style.
const LINE: f32 = 43.5;

#[derive(Debug, Serialize)]
pub(super) struct Shown {
    links: Vec<ShownLink>,
    /// Whether its first level is too wide for one line.
    is_long: bool,
    /// Whether anything is under anything.
    has_levels: bool,
}

#[derive(Debug, Serialize)]
struct ShownLink {
    /// For the button that opens what is under it.
    id: String,
    name: String,
    href: String,
    /// Whether it leads to the page that it's on.
    is_here: bool,
    /// Whether something under it does.
    is_around: bool,
    links: Vec<Self>,
}

impl Shown {
    /// `here` is the address of the page that it's on, as in a link.
    pub(super) fn new(links: Vec<Link>, here: Option<&str>, language: Language) -> Self {
        let home = language.text("site-home", &FluentArgs::new()).unwrap_or_default();
        let links = shown(links, here, &home, "menu");
        Self {
            is_long: width(&links) > LINE,
            has_levels: links.iter().any(|link| !link.links.is_empty()),
            links,
        }
    }
}

fn shown(links: Vec<Link>, here: Option<&str>, home: &str, id: &str) -> Vec<ShownLink> {
    let link = |(index, link): (usize, Link)| {
        let id = format!("{id}-{}", index + 1);
        let href = if link.is_ours {
            encoded(&link.address)
        } else {
            link.address
        };
        let links = shown(link.links, here, home, &id);
        ShownLink {
            name: link.name.unwrap_or_else(|| home.to_owned()),
            is_here: here == Some(href.as_str()),
            is_around: links.iter().any(|link| link.is_here || link.is_around),
            href,
            links,
            id,
        }
    };
    links.into_iter().enumerate().map(link).collect()
}

/// About how wide the first level is on one line. A letter takes a little more than half its height, and one of the
/// scripts that fill a square takes all of it.
fn width(links: &[ShownLink]) -> f32 {
    let letter = |letter: char| if letter < '\u{1100}' { 0.55 } else { 1.0 };
    let name = |link: &ShownLink| {
        let button = if link.links.is_empty() { 0.0 } else { 1.75 };
        link.name.chars().map(letter).sum::<f32>() + button + 1.5
    };
    links.iter().map(name).sum::<f32>() - 1.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(name: Option<&str>, address: &str, links: Vec<Link>) -> Link {
        Link {
            name: name.map(str::to_owned),
            address: address.into(),
            is_ours: !address.contains(':'),
            links,
        }
    }

    #[test]
    fn a_menu_knows_where_it_is() {
        let under = vec![link(Some("Åpent"), "/om/åpent", vec![])];
        let links = vec![
            link(None, "/nb", vec![]),
            link(Some("Om"), "/om", under),
            link(Some("There"), "https://example.com/å?b=c", vec![]),
        ];
        let language = Language::preferred("nb");
        let menu = Shown::new(links, Some("/om/%C3%A5pent"), language);
        assert_eq!(menu.links[0].name, "Hjem");
        assert!(menu.links[1].is_around && !menu.links[1].is_here && menu.links[1].links[0].is_here);
        assert_eq!(menu.links[1].links[0].id, "menu-2-1");
        assert_eq!(menu.links[2].href, "https://example.com/å?b=c");
        assert!(menu.has_levels && !menu.is_long);
    }

    #[test]
    fn a_menu_is_long_when_it_needs_two_lines() {
        let is_long = |count: usize, name: &str| {
            let links = (0..count).map(|_| link(Some(name), "/a", vec![])).collect();
            Shown::new(links, None, Language::preferred("en")).is_long
        };
        assert!(!is_long(5, "Contact"));
        assert!(!is_long(7, "Contact"));
        assert!(is_long(9, "Contact"));
        assert!(is_long(2, &"long ".repeat(9)));
        assert!(is_long(7, "お問い合わせ"));
    }
}
