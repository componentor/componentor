//! A menu as the templates want it.

use componentor_core::Id;
use componentor_core::page::{Fetch, Look, Pictures, Placed, SiteLink, picture_html};
use componentor_core::visitors::{Link, LinkTarget};
use fluent_bundle::FluentArgs;
use serde::Serialize;

use super::encoded;
use crate::languages::Language;

/// How wide the text of a site is, in letters of the menu's size. See `body` in the style.
const LINE: f32 = 43.5;
/// How wide a picture is in a panel: at the top of a column, and beside a link.
const SIZES: [&str; 2] = ["20rem", "3rem"];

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
    /// `None` for a heading.
    href: Option<String>,
    new_tab: bool,
    /// The element `svg`.
    icon: Option<String>,
    /// The same for the phone's sheet, where a heading that opens is written once more. Names inside a drawing are there
    /// only once on a page.
    icon_in_fold: Option<String>,
    icon_only: bool,
    /// Only where a panel shows them. The picture is HTML.
    about: Option<String>,
    picture: String,
    /// Whether it leads to the page that it's on.
    is_here: bool,
    /// Whether something under it does.
    is_around: bool,
    links: Vec<Self>,
    /// The same links in columns, when they open as a panel. Then `links` is empty.
    columns: Vec<Column>,
}

/// A column of a panel.
#[derive(Debug, Serialize)]
struct Column {
    /// Whether it has several links with nothing under them, and not one with others under it.
    is_shared: bool,
    links: Vec<ShownLink>,
}

/// Where a link is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Top,
    List,
    /// The first in a column of a panel.
    Column,
    /// Under that one.
    InColumn,
}

impl Shown {
    /// The menu of the header, where some of it can open as a panel. `here` is the address of the page that it's on, as
    /// in a link.
    pub(super) fn header(links: Vec<Link>, pictures: &Pictures, here: Option<&str>, language: Language) -> Self {
        Self::new(links, Some(pictures), here, language)
    }

    /// The menu of the footer, where nothing opens and everything is a list.
    pub(super) fn footer(links: Vec<Link>, here: Option<&str>, language: Language) -> Self {
        Self::new(links, None, here, language)
    }

    fn new(links: Vec<Link>, pictures: Option<&Pictures>, here: Option<&str>, language: Language) -> Self {
        let home = language.text("site-home", &FluentArgs::new()).unwrap_or_default();
        let page = Page {
            here,
            home: &home,
            pictures,
        };
        // The names of the two are never the same, because both are on every page.
        let id = if pictures.is_some() { "menu" } else { "foot" };
        let links = page.links(links, id, At::Top);
        Self {
            is_long: width(&links) > LINE,
            has_levels: links.iter().any(|link| !link.links.is_empty()),
            links,
        }
    }

    /// Whether it's only names that lead somewhere, in lists. Then it needs no more than the usual style.
    pub(super) fn is_plain(&self) -> bool {
        fn are(links: &[ShownLink]) -> bool {
            links.iter().all(|link| {
                let is_name = link.href.is_some() && !link.new_tab && link.icon.is_none();
                is_name && link.columns.is_empty() && are(&link.links)
            })
        }
        are(&self.links)
    }
}

/// The same links for the elements that show a menu.
pub(super) fn links(links: &[Link], here: Option<&str>) -> Vec<SiteLink> {
    let one = |link: &Link| {
        let href = link.to.as_ref().map(address).unwrap_or_default();
        SiteLink {
            name: link.name.clone().unwrap_or_default(),
            is_here: !href.is_empty() && here == Some(href.as_str()),
            href,
            new_tab: link.to.as_ref().is_some_and(|to| to.new_tab),
            icon: link.icon.clone(),
            icon_only: link.icon_only,
            about: link.about.clone().unwrap_or_default(),
            picture: link.picture,
            is_panel: link.is_panel,
            links: self::links(&link.links, here),
            ..SiteLink::default()
        }
    };
    links.iter().map(one).collect()
}

/// Where a link leads, as it's written in one.
fn address(to: &LinkTarget) -> String {
    if to.is_ours {
        encoded(&to.address)
    } else {
        to.address.clone()
    }
}

/// What the links depend on.
struct Page<'a> {
    here: Option<&'a str>,
    home: &'a str,
    /// `None` where there are no panels.
    pictures: Option<&'a Pictures>,
}

impl Page<'_> {
    fn links(&self, links: Vec<Link>, id: &str, at: At) -> Vec<ShownLink> {
        let link = |(index, link): (usize, Link)| {
            let id = format!("{id}-{}", index + 1);
            let is_panel = at == At::Top && link.is_panel && self.pictures.is_some();
            let under = match at {
                At::Top if is_panel => At::Column,
                At::Column => At::InColumn,
                _ => At::List,
            };
            let links = self.links(link.links, &id, under);
            let href = link.to.as_ref().map(address);
            let has_room = matches!(at, At::Column | At::InColumn);
            let picture = link.picture.filter(|_| has_room);
            let (links, columns) = if is_panel {
                (Vec::new(), columns(links))
            } else {
                (links, Vec::new())
            };
            let mut inside = links.iter().chain(columns.iter().flat_map(|column| &column.links));
            ShownLink {
                name: link.name.unwrap_or_else(|| self.home.to_owned()),
                is_here: href.is_some() && self.here == href.as_deref(),
                is_around: inside.any(|link| link.is_here || link.is_around),
                href,
                new_tab: link.to.as_ref().is_some_and(|to| to.new_tab),
                icon_in_fold: link
                    .icon
                    .as_ref()
                    .filter(|_| at == At::Top && link.to.is_none())
                    .map(|icon| icon.html(&format!("{id}-f"), "")),
                icon: link.icon.map(|icon| icon.html(&id, "")),
                icon_only: link.icon_only,
                about: link.about.filter(|_| has_room),
                picture: picture
                    .map(|id| self.picture(id, at == At::InColumn))
                    .unwrap_or_default(),
                links,
                columns,
                id,
            }
        };
        links.into_iter().enumerate().map(link).collect()
    }

    /// The name beside it says what it's about. One in the trash leaves no empty place here.
    fn picture(&self, id: Id, is_small: bool) -> String {
        let there = |pictures: &&Pictures| pictures.get(id).is_some_and(|picture| picture.trashed_at.is_none());
        let Some(pictures) = self.pictures.filter(there) else {
            return String::new();
        };
        let look = Look {
            sizes: SIZES,
            stop: None,
            ..Look::plain(pictures)
        };
        let placed = Placed {
            id,
            description: "",
            decorative: true,
            caption: "",
            wide: is_small,
        };
        picture_html(&placed, &look, "", Fetch::Near)
    }
}

/// The newest posts, for the end of a menu that nobody chose.
pub(super) fn posts(address: String, language: Language) -> Link {
    Link {
        name: Some(language.text("site-posts", &FluentArgs::new()).unwrap_or_default()),
        to: Some(LinkTarget {
            address,
            is_ours: true,
            new_tab: false,
        }),
        about: None,
        picture: None,
        icon: None,
        icon_only: false,
        is_panel: false,
        links: Vec::new(),
    }
}

/// Those with something under them and those with a picture have a column of their own. The others share one with those
/// beside them, so that a few short links don't stand each at the top of an empty column.
fn columns(links: Vec<ShownLink>) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    for link in links {
        let is_shared = link.links.is_empty() && link.picture.is_empty();
        match columns.last_mut().filter(|last| is_shared && last.is_shared) {
            Some(last) => last.links.push(link),
            None => columns.push(Column {
                is_shared,
                links: vec![link],
            }),
        }
    }
    columns
}

/// About how wide the first level is on one line. A letter takes a little more than half its height, and one of the
/// scripts that fill a square takes all of it.
fn width(links: &[ShownLink]) -> f32 {
    let letter = |letter: char| if letter < '\u{1100}' { 0.55 } else { 1.0 };
    let name = |link: &ShownLink| {
        let button = if link.links.is_empty() && link.columns.is_empty() {
            0.0
        } else {
            1.75
        };
        let icon = if link.icon.is_some() { 1.625 } else { 0.0 };
        let name = if link.icon_only {
            0.0
        } else {
            link.name.chars().map(letter).sum()
        };
        let new_tab = if link.new_tab { 1.0 } else { 0.0 };
        name + icon + new_tab + button + 1.5
    };
    links.iter().map(name).sum::<f32>() - 1.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(name: Option<&str>, address: &str, links: Vec<Link>) -> Link {
        let to = LinkTarget {
            address: address.into(),
            is_ours: !address.contains(':'),
            new_tab: false,
        };
        Link {
            name: name.map(str::to_owned),
            to: Some(to).filter(|to| !to.address.is_empty()),
            about: Some("About it".into()),
            picture: None,
            icon: None,
            icon_only: false,
            is_panel: false,
            links,
        }
    }

    fn header(links: Vec<Link>, here: Option<&str>, language: &str) -> Shown {
        Shown::header(links, &Pictures::default(), here, Language::preferred(language))
    }

    #[test]
    fn a_menu_knows_where_it_is() {
        let under = vec![link(Some("Åpent"), "/om/åpent", vec![])];
        let links = vec![
            link(None, "/nb", vec![]),
            link(Some("Om"), "/om", under),
            link(Some("There"), "https://example.com/å?b=c", vec![]),
        ];
        let menu = header(links, Some("/om/%C3%A5pent"), "nb");
        assert_eq!(menu.links[0].name, "Hjem");
        assert!(menu.links[1].is_around && !menu.links[1].is_here && menu.links[1].links[0].is_here);
        assert_eq!(menu.links[1].links[0].id, "menu-2-1");
        assert_eq!(menu.links[2].href.as_deref(), Some("https://example.com/å?b=c"));
        assert!(menu.has_levels && !menu.is_long && menu.is_plain());
        assert_eq!(menu.links[1].about, None, "only panels show it");
    }

    #[test]
    fn a_menu_is_long_when_it_needs_two_lines() {
        let is_long = |count: usize, name: &str| {
            let links = (0..count).map(|_| link(Some(name), "/a", vec![])).collect();
            header(links, None, "en").is_long
        };
        assert!(!is_long(5, "Contact"));
        assert!(!is_long(7, "Contact"));
        assert!(is_long(9, "Contact"));
        assert!(is_long(2, &"long ".repeat(9)));
        assert!(is_long(7, "お問い合わせ"));
    }

    #[test]
    fn what_is_in_a_panel_stands_in_columns() {
        let one = |name: &str, links| link(Some(name), "/a", links);
        let under = || {
            vec![
                one("Bread", vec![one("Rye", vec![])]),
                one("Hours", vec![]),
                one("Map", vec![]),
                link(Some("Cakes"), "", vec![one("Tart", vec![])]),
                one("Jobs", vec![]),
            ]
        };
        let panel = || {
            vec![Link {
                is_panel: true,
                ..link(Some("Shop"), "", under())
            }]
        };
        let menu = header(panel(), Some("/a"), "en");
        assert!(!menu.is_plain());
        let shop = &menu.links[0];
        assert!(shop.href.is_none() && !shop.is_here && shop.is_around && shop.links.is_empty());
        let columns: Vec<_> = shop
            .columns
            .iter()
            .map(|column| (column.is_shared, column.links.len()))
            .collect();
        assert_eq!(columns, [(false, 1), (true, 2), (false, 1), (true, 1)]);
        assert_eq!(shop.columns[0].links[0].links[0].about.as_deref(), Some("About it"));

        let footer = Shown::footer(panel(), None, Language::preferred("en"));
        assert!(footer.has_levels && footer.links[0].columns.is_empty());
        assert_eq!(footer.links[0].links.len(), 5);
    }
}
