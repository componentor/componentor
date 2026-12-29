//! What a page can show of the site that it's on: what it's called, its front page and its menus.
//!
//! The server reads it from the database, and the editor gets it with the page. So the same renderer makes the same HTML
//! in both places (record 0005, decision 15).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value as Json, json};

use super::render::escape_all;
use super::{Fetch, Look, Placed, picture_html};
use crate::Id;
use crate::icons::{self, Drawing, Icon};

/// How wide the first level of a menu can be, in the height of its letters, to be one line on windows from each width on. On
/// narrower ones, and when it's wider than all of them, it's a button that opens it. There's room left beside it for a logo and
/// a button, and nothing has to be measured in the browser: a page has no script.
const FROM: [(f32, &str); 3] = [(26.0, "from-m"), (42.0, "from-l"), (54.0, "from-xl")];

/// The site around a page, in the language of the page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Site {
    /// What it's called.
    pub name: String,
    /// The address of its front page, as it's written in a link.
    pub home: String,
    /// The links of its menus, by the place that a menu was chosen for or by the id of a menu.
    pub menus: BTreeMap<String, Vec<SiteLink>>,
}

/// A page that nobody knows the site of.
pub(super) static NONE: Site = Site {
    name: String::new(),
    home: String::new(),
    menus: BTreeMap::new(),
};

/// An item of a menu: a link, or a heading over others.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SiteLink {
    /// What it's called. Empty for a front page that nobody has given a name, which has one in each language.
    pub name: String,
    /// Where it leads, as it's written in a link. Empty for a heading.
    pub href: String,
    /// Whether it opens in a new tab.
    pub new_tab: bool,
    /// Its icon.
    pub icon: Option<Icon<'static>>,
    /// Whether that is shown without the name.
    pub icon_only: bool,
    /// A short text about it, and a picture. Only a panel has room for them.
    pub about: String,
    /// See `about`.
    pub picture: Option<Id>,
    /// Whether what is under it opens as a panel, with columns.
    pub is_panel: bool,
    /// Whether it leads to the page that it's on.
    pub is_here: bool,
    /// Those under it.
    pub links: Vec<Self>,
    /// The language of what it leads to, when that is another one than that of the page.
    pub tag: String,
}

impl SiteLink {
    fn has_here(&self) -> bool {
        self.links.iter().any(|link| link.is_here || link.has_here())
    }

    fn to_json(&self) -> Json {
        let links: Json = self.links.iter().map(Self::to_json).collect();
        let mut json = json!({ "name": self.name, "href": self.href, "here": self.is_here, "links": links });
        // Most links are nothing but a name that leads somewhere.
        for (name, is_so) in [
            ("new_tab", self.new_tab),
            ("icon_only", self.icon_only),
            ("panel", self.is_panel),
        ] {
            if is_so {
                json[name] = true.into();
            }
        }
        match &self.icon {
            Some(Icon::Ours(icon)) => json["icon"] = icon.name.as_str().into(),
            Some(Icon::Own(drawing)) => json["drawing"] = drawing.to_json(),
            None => {}
        }
        if !self.about.is_empty() {
            json["about"] = self.about.as_str().into();
        }
        if let Some(id) = self.picture {
            json["picture"] = id.to_string().into();
        }
        json
    }

    fn from_json(json: &Json) -> Self {
        let text = |name: &str| json[name].as_str().unwrap_or_default().to_owned();
        Self {
            name: text("name"),
            href: text("href"),
            new_tab: json["new_tab"] == true,
            icon: match json["icon"].as_str() {
                Some(name) => icons::find(name).map(Icon::Ours),
                None => Drawing::from_json(&json["drawing"]).map(|drawing| Icon::Own(Cow::Owned(drawing))),
            },
            icon_only: json["icon_only"] == true,
            about: text("about"),
            picture: json["picture"].as_str().and_then(|id| id.parse().ok()),
            is_panel: json["panel"] == true,
            is_here: json["here"] == true,
            links: links_from(&json["links"]),
            tag: text("tag"),
        }
    }
}

fn links_from(json: &Json) -> Vec<SiteLink> {
    let all = json.as_array().into_iter().flatten();
    all.map(SiteLink::from_json).collect()
}

impl Site {
    /// The address of the front page.
    pub(super) fn home(&self) -> &str {
        if self.home.is_empty() { "/" } else { &self.home }
    }

    /// The links of a menu. None when visitors can't see it.
    pub(super) fn menu(&self, name: &str) -> &[SiteLink] {
        self.menus.get(name).map(Vec::as_slice).unwrap_or_default()
    }

    /// For the editor.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let menus: serde_json::Map<String, Json> = self
            .menus
            .iter()
            .map(|(name, links)| (name.clone(), links.iter().map(SiteLink::to_json).collect()))
            .collect();
        json!({ "name": self.name, "home": self.home, "menus": menus })
    }

    /// What [`to_json`](Self::to_json) wrote.
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        let text = |name: &str| json[name].as_str().unwrap_or_default().to_owned();
        let menus = json["menus"].as_object().into_iter().flatten();
        Self {
            name: text("name"),
            home: text("home"),
            menus: menus.map(|(name, links)| (name.clone(), links_from(links))).collect(),
        }
    }
}

/// What a menu says itself, in the language of the page.
pub(super) struct MenuWords<'a> {
    pub open: &'a str,
    pub close: &'a str,
    pub more: &'a str,
    pub home: &'a str,
    pub empty: &'a str,
    pub new_tab: &'a str,
}

/// How wide a picture is in a panel: at the top of a column, and beside a link.
const SIZES: [&str; 2] = ["20rem", "3rem"];
const LINES: &str = "M4 8h16M4 16h16";
const CROSS: &str = "m6 6 12 12M18 6 6 18";
const DOWN: &str = "m7 10 5 5 5-5";
const AWAY: &str = "M9 5h10v10M19 5 6 18";

/// The links as HTML. On one line it's also a sheet that a button opens where there's no room for a line. The browser does all
/// of it, without a script: Escape closes what is open, and the focus goes back to its button. `id` is of the element, so that
/// a page can have several menus. Where somebody builds, nothing takes the focus.
pub(super) fn write_menu(
    links: &[SiteLink],
    is_column: bool,
    words: &MenuWords<'_>,
    (id, look): (&str, &Look<'_>),
    html: &mut String,
) {
    if links.is_empty() {
        html.push_str("<p>");
        escape_all(words.empty, html);
        html.push_str("</p>");
        return;
    }
    let mut writing = Writing { words, look, html };
    let id = format!("menu-{id}");
    if is_column {
        writing.list(links, &id);
        return;
    }
    let width = width(links, words);
    let from = FROM.iter().find(|(most, _)| width <= *most);
    let from = from.map_or_else(String::new, |(_, class)| format!(" {class}"));
    writing.button(&format!("open{from}"), &id, "", LINES, words.open);
    let _ = write!(writing.html, "<div class=\"sheet{from}\" id=\"{id}\" popover=\"\">");
    let first = if look.ids { "" } else { " autofocus" };
    let hides = format!(" popovertargetaction=\"hide\"{first}");
    writing.button("close", &id, &hides, CROSS, words.close);
    writing.line(links, &id);
    writing.html.push_str("</div>");
}

struct Writing<'a> {
    words: &'a MenuWords<'a>,
    look: &'a Look<'a>,
    html: &'a mut String,
}

impl Writing<'_> {
    fn button(&mut self, class: &str, opens: &str, more: &str, path: &str, says: &str) {
        let _ = write!(
            self.html,
            "<button class=\"{class}\" type=\"button\" popovertarget=\"{opens}\"{more}>"
        );
        drawing("icon", path, self.html);
        escape_all(says, self.html);
        self.html.push_str("</button>");
    }

    /// The first level of a menu on one line. What is under an item opens from a button, and in the sheet it folds out in its
    /// place. `id` is what the ids of everything in it begin with.
    fn line(&mut self, links: &[SiteLink], id: &str) {
        self.html.push_str("<ul>");
        for (index, link) in links.iter().enumerate() {
            let id = format!("{id}-{}", index + 1);
            self.html.push_str("<li>");
            if !link.href.is_empty() || link.links.is_empty() {
                self.leads(link, &id);
            }
            if !link.links.is_empty() {
                self.opens(link, &id);
                let panel = if link.is_panel { " panel" } else { "" };
                let _ = write!(self.html, "<div class=\"under{panel}\" id=\"{id}\" popover=\"\">");
                if link.is_panel {
                    self.columns(&link.links, &id);
                } else {
                    self.list(&link.links, &id);
                }
                self.html.push_str("</div>");
            }
            self.html.push_str("</li>");
        }
        self.html.push_str("</ul>");
    }

    /// Links under each other, with everything open.
    fn list(&mut self, links: &[SiteLink], id: &str) {
        self.html.push_str("<ul>");
        for (index, link) in links.iter().enumerate() {
            let id = format!("{id}-{}", index + 1);
            self.html.push_str("<li>");
            self.leads(link, &id);
            if !link.links.is_empty() {
                self.list(&link.links, &id);
            }
            self.html.push_str("</li>");
        }
        self.html.push_str("</ul>");
    }

    /// What is in a panel. Those with something under them and those with a picture have a column of their own. The others share
    /// one with those beside them, so that a few short links don't stand each at the top of an empty column.
    fn columns(&mut self, links: &[SiteLink], id: &str) {
        self.html.push_str("<ul>");
        let mut is_shared = false;
        for (index, link) in links.iter().enumerate() {
            let id = format!("{id}-{}", index + 1);
            let shares = link.links.is_empty() && self.picture_of(link).is_none();
            if is_shared && !shares {
                self.html.push_str("</ul></li>");
            }
            if shares {
                if !is_shared {
                    self.html.push_str("<li class=\"column is-shared\"><ul>");
                }
                self.html.push_str("<li>");
                self.entry(link, &id, false);
                self.html.push_str("</li>");
            } else {
                self.html.push_str("<li class=\"column\">");
                self.entry(link, &id, false);
                if !link.links.is_empty() {
                    self.html.push_str("<ul>");
                    for (index, link) in link.links.iter().enumerate() {
                        self.html.push_str("<li>");
                        self.entry(link, &format!("{id}-{}", index + 1), true);
                        self.html.push_str("</li>");
                    }
                    self.html.push_str("</ul>");
                }
                self.html.push_str("</li>");
            }
            is_shared = shares;
        }
        if is_shared {
            self.html.push_str("</ul></li>");
        }
        self.html.push_str("</ul>");
    }

    /// An item in a panel, with the picture and the words about it that a list has no room for.
    fn entry(&mut self, link: &SiteLink, id: &str, is_small: bool) {
        let picture = self.picture_of(link);
        let has = if picture.is_some() { " has-picture" } else { "" };
        let _ = write!(self.html, "<div class=\"entry{has}\">");
        if let Some(picture) = picture {
            let look = Look {
                sizes: SIZES,
                stop: None,
                ..*self.look
            };
            // The name beside it says what it's about.
            let placed = Placed {
                id: picture,
                description: "",
                decorative: true,
                caption: "",
                wide: is_small,
            };
            self.html.push_str(&picture_html(&placed, &look, "", Fetch::Near));
        }
        self.leads(link, id);
        if !link.about.is_empty() {
            self.html.push_str("<p>");
            escape_all(&link.about, self.html);
            self.html.push_str("</p>");
        }
        self.html.push_str("</div>");
    }

    /// The picture, if it's there. One in the trash leaves no empty place.
    fn picture_of(&self, link: &SiteLink) -> Option<Id> {
        let id = link.picture?;
        let is_there = |id| {
            self.look
                .pictures
                .get(id)
                .is_some_and(|picture| picture.trashed_at.is_none())
        };
        is_there(id).then_some(id)
    }

    /// The item itself.
    fn leads(&mut self, link: &SiteLink, id: &str) {
        let is_link = !link.href.is_empty();
        if is_link {
            self.html.push_str("<a href=\"");
            escape_all(&link.href, self.html);
            self.html.push('"');
        } else {
            self.html.push_str("<span");
        }
        let class = match (is_link, link.has_here() && !link.is_here) {
            (true, true) => " class=\"is-around\"",
            (true, false) => "",
            (false, true) => " class=\"label is-around\"",
            (false, false) => " class=\"label\"",
        };
        self.html.push_str(class);
        if link.is_here && is_link {
            self.html.push_str(" aria-current=\"page\"");
        }
        if link.new_tab && is_link {
            self.html.push_str(" target=\"_blank\" rel=\"noopener\"");
        }
        self.titled(link);
        self.says(link, id);
        self.html.push_str(if is_link { "</a>" } else { "</span>" });
    }

    /// The buttons that open what is under an item: one on the line, and one in the sheet. A heading leads nowhere, so there
    /// the button is all of it.
    fn opens(&mut self, link: &SiteLink, id: &str) {
        let is_whole = link.href.is_empty();
        let _ = write!(self.html, "<button type=\"button\" popovertarget=\"{id}\"");
        if is_whole {
            let around = if link.has_here() { " is-around" } else { "" };
            let _ = write!(self.html, " class=\"is-label{around}\"");
            self.titled(link);
        } else {
            self.more_under(link);
        }
        self.html.push('>');
        if is_whole {
            self.says_only(link, id);
        }
        drawing("icon down", DOWN, self.html);
        let whole = if is_whole { " is-whole" } else { "" };
        let open = if link.is_here || link.has_here() {
            " open=\"\""
        } else {
            ""
        };
        let _ = write!(self.html, "</button><details class=\"fold{whole}\"{open}><summary");
        if !is_whole {
            self.more_under(link);
        }
        self.html.push('>');
        if is_whole {
            // A name inside a drawing is there only once on a page.
            self.says_only(link, &format!("{id}-f"));
        }
        drawing("icon down", DOWN, self.html);
        self.html.push_str("</summary></details>");
    }

    fn more_under(&mut self, link: &SiteLink) {
        self.html.push_str(" aria-label=\"");
        escape_all(self.words.more, self.html);
        self.html.push(' ');
        escape_all(name_of(link, self.words), self.html);
        self.html.push('"');
    }

    /// What it's called, for whoever points at an icon without a name.
    fn titled(&mut self, link: &SiteLink) {
        if link.icon_only {
            self.html.push_str(" title=\"");
            escape_all(name_of(link, self.words), self.html);
            self.html.push('"');
        }
    }

    /// The rest of the tag, and what is in it.
    fn says(&mut self, link: &SiteLink, id: &str) {
        self.html.push('>');
        self.says_only(link, id);
        if link.new_tab && !link.href.is_empty() {
            drawing("icon new-tab", AWAY, self.html);
            self.html.push_str("<span class=\"heard\"> ");
            escape_all(self.words.new_tab, self.html);
            self.html.push_str("</span>");
        }
    }

    fn says_only(&mut self, link: &SiteLink, id: &str) {
        if let Some(icon) = &link.icon {
            self.html.push_str(&icon.html(id, "icon"));
        }
        let name = name_of(link, self.words);
        if link.icon_only {
            self.html.push_str("<span class=\"only-heard\">");
        } else if link.icon.is_some() {
            self.html.push_str("<span>");
        }
        escape_all(name, self.html);
        if link.icon.is_some() || link.icon_only {
            self.html.push_str("</span>");
        }
    }
}

fn name_of<'a>(link: &'a SiteLink, words: &MenuWords<'a>) -> &'a str {
    if link.name.is_empty() { words.home } else { &link.name }
}

fn drawing(class: &str, path: &str, html: &mut String) {
    let _ = write!(
        html,
        "<svg class=\"{class}\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"{path}\"></path></svg>"
    );
}

/// About how wide the first level is on one line. A letter takes a little more than half its height, and one of the
/// scripts that fill a square takes all of it.
fn width(links: &[SiteLink], words: &MenuWords<'_>) -> f32 {
    let letter = |letter: char| if letter < '\u{1100}' { 0.55 } else { 1.0 };
    let one = |link: &SiteLink| {
        let button = if link.links.is_empty() { 0.0 } else { 1.75 };
        let icon = if link.icon.is_some() { 1.75 } else { 0.0 };
        let new_tab = if link.new_tab { 1.25 } else { 0.0 };
        let name = if link.icon_only {
            1.0
        } else {
            name_of(link, words).chars().map(letter).sum()
        };
        name + button + icon + new_tab + 1.5
    };
    links.iter().map(one).sum::<f32>() - 1.5
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Site, SiteLink};
    use crate::icons::Icon;
    use crate::page::tests::{Dice, PICTURES, assert_safe, new_page, pictures};
    use crate::page::{Look, Page, Pictures};

    fn link(name: &str, href: &str, links: Vec<SiteLink>) -> SiteLink {
        SiteLink {
            name: name.into(),
            href: href.into(),
            is_here: href == "/rye",
            links,
            ..SiteLink::default()
        }
    }

    fn site(links: Vec<SiteLink>) -> Site {
        Site {
            name: "Ann’s <Bakery>".into(),
            home: "/nb".into(),
            menus: [("header".to_owned(), links)].into(),
        }
    }

    fn page(element: &serde_json::Value) -> Page {
        new_page(&json!({ "root": [element] }), &Dice::new(1)).unwrap()
    }

    fn html(element: &serde_json::Value, site: &Site, ids: bool) -> String {
        let pictures = Pictures::default();
        let look = Look {
            site,
            ids,
            ..Look::plain(&pictures)
        };
        let html = page(element).render(&look).html;
        assert_safe(&html.replace(" autofocus", ""));
        html
    }

    #[test]
    fn a_logo_is_the_name_of_the_site_until_it_has_a_picture() {
        let logo = json!({ "type": "core/logo" });
        let seen = html(&logo, &site(Vec::new()), false);
        assert!(seen.contains("href=\"/nb\""), "{seen}");
        assert!(!seen.contains("aria-label"), "what it's called can be read: {seen}");
        assert!(seen.contains("<span>Ann’s &lt;Bakery&gt;</span>"), "{seen}");
        // Whoever builds sees it too.
        assert!(html(&logo, &site(Vec::new()), true).contains("<span>Ann’s"));
        // A page that nobody knows the site of still leads somewhere.
        assert!(html(&logo, &Site::default(), false).contains("href=\"/\""));
    }

    #[test]
    fn a_logo_can_be_a_picture_with_or_without_the_name() {
        let (name, id) = ("<span>Ann’s &lt;Bakery&gt;</span>", PICTURES[0]);
        let pictures = pictures();
        let site = site(Vec::new());
        let seen = |props: serde_json::Value| {
            let look = Look {
                site: &site,
                ..Look::plain(&pictures)
            };
            let mut props = props;
            props["picture"] = id.into();
            let html = page(&json!({ "type": "core/logo", "props": props })).render(&look).html;
            assert_safe(&html);
            // The room for it is there before it is, and it's fetched with the page.
            assert!(
                html.contains("width=\"") && html.contains("height=\"") && !html.contains("lazy"),
                "{html}"
            );
            html
        };
        let alone = seen(json!({}));
        assert!(
            !alone.contains(name) && alone.contains("aria-label=\"Ann’s &lt;Bakery&gt;\""),
            "{alone}"
        );
        let said = seen(json!({ "label": "The bakery, front page" }));
        assert!(said.contains("aria-label=\"The bakery, front page\""), "{said}");
        let both = seen(json!({ "name": true, "label": "Something else" }));
        assert!(
            both.contains(name) && !both.contains("aria-label"),
            "nobody hears another name than others read: {both}"
        );
    }

    #[test]
    fn a_menu_is_a_line_where_there_is_room_for_it() {
        let menu = json!({ "type": "core/menu" });
        for (count, from) in [
            (3, Some("from-m")),
            (6, Some("from-l")),
            (8, Some("from-xl")),
            (14, None),
        ] {
            let links = (0..count).map(|_| link("Our bread", "/bread", Vec::new())).collect();
            let seen = html(&menu, &site(links), false);
            let class = from.map_or_else(|| "class=\"open\"".to_owned(), |from| format!("class=\"open {from}\""));
            assert!(seen.contains(&class), "{count}: {seen}");
        }
    }

    #[test]
    fn a_menu_has_the_links_of_the_site() {
        let links = vec![
            link("Bread", "/bread", vec![link("Rye", "/rye", Vec::new())]),
            link("Fish & <chips>", "/fish", Vec::new()),
            link("", "/nb", Vec::new()),
        ];
        let menu = json!({ "type": "core/menu" });
        let seen = html(&menu, &site(links.clone()), false);
        assert!(seen.contains("<nav"), "{seen}");
        assert!(seen.contains("aria-current=\"page\""), "{seen}");
        assert!(
            seen.contains("Fish &amp; &lt;chips&gt;") && !seen.contains("<chips>"),
            "{seen}"
        );
        // The front page has a name in every language.
        assert!(seen.contains(">Home</a>"), "{seen}");
        // The one that opens it, the one that closes it, and the one for what is under Bread.
        assert_eq!(seen.matches("<button").count(), 3, "{seen}");
        assert_eq!(seen.matches("autofocus").count(), 1);
        assert!(!html(&menu, &site(links.clone()), true).contains("autofocus"));

        let list = json!({ "type": "core/menu", "props": { "look": "column" } });
        let seen = html(&list, &site(links), false);
        assert!(!seen.contains("<button") && seen.contains("Rye"), "{seen}");
    }

    #[test]
    fn a_menu_has_headings_panels_icons_and_links_in_a_new_tab() {
        let icon = |name: &str| Some(crate::icons::find(name).map(Icon::Ours).unwrap());
        let picture = PICTURES[0].parse().ok();
        let links = vec![
            SiteLink {
                is_panel: true,
                links: vec![
                    SiteLink {
                        about: "Dark & <sour>".into(),
                        picture,
                        links: vec![link("Seeds", "/seeds", Vec::new())],
                        ..link("Rye", "/rye", Vec::new())
                    },
                    link("Buns", "/buns", Vec::new()),
                    link("Cakes", "/cakes", Vec::new()),
                ],
                ..link("What we <bake>", "", Vec::new())
            },
            SiteLink {
                new_tab: true,
                icon: icon("mail"),
                icon_only: true,
                ..link("Write to \"us\"", "https://example.com", Vec::new())
            },
        ];
        let there = site(links);
        assert_eq!(Site::from_json(&there.to_json()), there, "the builder gets all of it");
        let pictures = pictures();
        let draw = |props: serde_json::Value| {
            let look = Look {
                site: &there,
                ..Look::plain(&pictures)
            };
            let element = json!({ "type": "core/menu", "props": props });
            let html = page(&element).render(&look).html;
            assert_safe(&html.replace(" autofocus", ""));
            html
        };
        let line = draw(json!({}));
        // A heading leads nowhere, so all of it opens what is under it. It's open where the reader is.
        assert_eq!(line.matches("class=\"is-label is-around\"").count(), 1, "{line}");
        assert!(line.contains("<details class=\"fold is-whole\" open"), "{line}");
        assert!(!line.contains("href=\"\"") && !line.contains("<bake>"), "{line}");
        assert!(line.contains("class=\"under panel\""), "{line}");
        assert!(line.contains("Dark &amp; &lt;sour&gt;"), "{line}");
        assert_eq!(line.matches("<img ").count(), 1, "{line}");
        // The short ones share a column.
        assert_eq!(line.matches("class=\"column\"").count(), 1, "{line}");
        assert_eq!(line.matches("class=\"column is-shared\"").count(), 1, "{line}");
        assert!(line.contains("title=\"Write to &quot;us&quot;\""), "{line}");
        assert!(line.contains("target=\"_blank\" rel=\"noopener\""), "{line}");
        assert!(line.contains("<span class=\"only-heard\">Write"), "{line}");

        let column = draw(json!({ "look": "column" }));
        assert!(column.contains("<span class=\"label is-around\">What we"), "{column}");
        assert!(column.contains("Seeds") && !column.contains("<button"), "{column}");
    }

    #[test]
    fn a_menu_without_links_is_only_seen_by_whoever_builds() {
        let menu = json!({ "type": "core/menu", "props": { "menu": "footer" } });
        assert!(!html(&menu, &site(Vec::new()), false).contains("<nav"));
        assert!(html(&menu, &site(Vec::new()), true).contains("<nav"));
    }

    #[test]
    fn a_menu_is_a_place_or_one_of_the_menus() {
        let id = "018f0000-0000-7000-8000-000000000001";
        assert!(page(&json!({ "type": "core/menu" })).menus().is_empty());
        let own = page(&json!({ "type": "core/menu", "props": { "menu": id } }));
        assert_eq!(own.menus().iter().map(ToString::to_string).collect::<Vec<_>>(), [id]);
        for wrong in [json!("sidebar"), json!("\"><script>"), json!(3)] {
            let element = json!({ "type": "core/menu", "props": { "menu": wrong } });
            assert!(
                new_page(&json!({ "root": [element] }), &Dice::new(1)).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn the_browser_gets_the_same_site() {
        let there = site(vec![link("Bread", "/bread", vec![link("Rye", "/rye", Vec::new())])]);
        assert_eq!(Site::from_json(&there.to_json()), there);
        assert_eq!(Site::from_json(&json!(null)), Site::default());
    }
}
