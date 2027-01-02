//! The guide for the first test version (record 0008, Decision 22), written as Markdown in `docs/guide` and built into
//! the program.
//!
//! - **Another language** is one more file for each page, such as `install.no.md`, a line for each in [`FILES`], and its
//!   words in [`words`].
//! - **What people copy** is in blocks marked `sh` and where it runs, such as `sh mac`. What they should see afterwards
//!   is in blocks marked `text`. The test in `crates/server/tests/browser/guide` runs the first and looks for the second.
//! - **`{version}`, `{downloads}` and `{image}`** come from the settings, so nothing here says where to download from.
//!
//! - **What is only true from a version on** stands after `<!-- from 0.2.0 -->`, and what is only true before it after
//!   `<!-- before 0.2.0 -->`, until `<!-- always -->`. The newest version decides, so a text can be here before that version
//!   is out. A whole page has [`File::from`].
//!
//! The download page knows the same, and opens together with the guide.

use std::fmt::Write as _;
use std::sync::Arc;

use componentor_migrations::Release;
use laravel::config::Config;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use serde::Serialize;

use crate::config::guide::Guide as Settings;
use crate::config::installations::Installations;

/// Leads to the first page.
pub const START: &str = "/guide";

const ENGLISH: &str = "en";

struct File {
    /// Pages link to each other by this name, so that the links also work in the repository.
    name: &'static str,
    address: &'static str,
    lang: &'static str,
    /// Whose pointer is on the heading: orange for the AI, blue for you.
    who: &'static str,
    /// For search engines.
    about: &'static str,
    source: &'static str,
    /// The version that brings what the page tells about.
    from: Option<&'static str>,
}

impl File {
    fn is_there(&self, newest: Release) -> bool {
        self.from.is_none_or(|from| is_reached(from, newest))
    }
}

/// In the order that people read them.
const FILES: [File; 15] = [
    File {
        name: "install.md",
        address: "/guide/install",
        lang: ENGLISH,
        who: "You",
        about: "How to install the first test version of Componentor on a Mac, on Linux, on Windows with Docker, or on a server.",
        source: include_str!("../../../docs/guide/install.md"),
        from: None,
    },
    File {
        name: "first-page.md",
        address: "/guide/first-page",
        lang: ENGLISH,
        who: "You",
        about: "How to set up a Componentor site in the browser, and write and publish your first page.",
        source: include_str!("../../../docs/guide/first-page.md"),
        from: None,
    },
    File {
        name: "menus.md",
        address: "/guide/menus",
        lang: ENGLISH,
        who: "You",
        about: "How to make a menu for a Componentor site, put it in the header or the footer, and change it.",
        source: include_str!("../../../docs/guide/menus.md"),
        from: Some("0.3.0"),
    },
    File {
        name: "icons.md",
        address: "/guide/icons",
        lang: ENGLISH,
        who: "You",
        about: "How to add your own SVG icons to a Componentor site, one by one or as a set, and use them in a menu.",
        source: include_str!("../../../docs/guide/icons.md"),
        from: Some("0.4.0"),
    },
    File {
        name: "templates.md",
        address: "/guide/templates",
        lang: ENGLISH,
        who: "You",
        about: "How to make your own header and footer for a Componentor site, and decide what is around each post and page.",
        source: include_str!("../../../docs/guide/templates.md"),
        from: Some("0.5.0"),
    },
    File {
        name: "content-types.md",
        address: "/guide/content-types",
        lang: ENGLISH,
        who: "You",
        about: "How to make your own kinds of content for a Componentor site, with fields that you drag into place, and show them to visitors.",
        source: include_str!("../../../docs/guide/content-types.md"),
        from: Some("0.7.0"),
    },
    File {
        name: "motion.md",
        address: "/guide/motion",
        lang: ENGLISH,
        who: "You",
        about: "How to let something move on a Componentor site when it comes into view, when somebody points at it and between two pages.",
        source: include_str!("../../../docs/guide/motion.md"),
        from: Some("0.8.0"),
    },
    File {
        name: "looks.md",
        address: "/guide/looks",
        lang: ENGLISH,
        who: "You",
        about: "How to put a picture, a glow or a video behind a section of a Componentor site, and add slides and numbers that count.",
        source: include_str!("../../../docs/guide/looks.md"),
        from: Some("0.10.0"),
    },
    File {
        name: "css-and-fonts.md",
        address: "/guide/css-and-fonts",
        lang: ENGLISH,
        who: "You",
        about: "How to use your own fonts on a Componentor site, and write CSS for one element, one page or the whole site.",
        source: include_str!("../../../docs/guide/css-and-fonts.md"),
        from: Some("0.10.0"),
    },
    File {
        name: "search-engines.md",
        address: "/guide/search-engines",
        lang: ENGLISH,
        who: "You",
        about: "How a Componentor site is found in search engines, what you can choose for each page, and how to keep something out.",
        source: include_str!("../../../docs/guide/search-engines.md"),
        from: Some("0.5.0"),
    },
    File {
        name: "ai-tools.md",
        address: "/guide/ai-tools",
        lang: ENGLISH,
        who: "AI",
        about: "How to connect Claude Code or another AI tool to a Componentor site, see what it did, and take it back.",
        source: include_str!("../../../docs/guide/ai-tools.md"),
        from: None,
    },
    File {
        name: "plugins.md",
        address: "/guide/plugins",
        lang: ENGLISH,
        who: "You",
        about: "How to add a plugin to a Componentor site, see what it may do before you say yes, and turn it off or remove it.",
        source: include_str!("../../../docs/guide/plugins.md"),
        from: Some("0.6.0"),
    },
    File {
        name: "email.md",
        address: "/guide/email",
        lang: ENGLISH,
        who: "You",
        about: "How a Componentor site sends email through your own mail server or a supplier, also inside your own network.",
        source: include_str!("../../../docs/guide/email.md"),
        from: Some("0.6.0"),
    },
    File {
        name: "backup-and-upgrade.md",
        address: "/guide/backup-and-upgrade",
        lang: ENGLISH,
        who: "You",
        about: "How to back up a Componentor site, get the backup back, and upgrade to a new version.",
        source: include_str!("../../../docs/guide/backup-and-upgrade.md"),
        from: None,
    },
    File {
        name: "update.md",
        address: "/guide/update",
        lang: ENGLISH,
        who: "You",
        about: "How a Componentor site gets new versions by itself, how to choose the larger ones, and how to go back.",
        source: include_str!("../../../docs/guide/update.md"),
        from: Some("0.2.0"),
    },
];

fn is_reached(version: &str, newest: Release) -> bool {
    newest >= version.parse().expect("a version in the guide is one")
}

/// What is true with the newest version.
fn true_now(source: &str, newest: Release) -> String {
    let mut is_true = true;
    let mut text = String::new();
    for line in source.split_inclusive('\n') {
        let mark = line
            .trim()
            .strip_prefix("<!-- ")
            .and_then(|line| line.strip_suffix(" -->"));
        match mark.map(|mark| mark.split_once(' ').unwrap_or((mark, ""))) {
            Some(("from", version)) => is_true = is_reached(version, newest),
            Some(("before", version)) => is_true = !is_reached(version, newest),
            Some(("always", "")) => is_true = true,
            _ if is_true => text.push_str(line),
            _ => {}
        }
    }
    text
}

/// The words around the texts.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Words {
    guide: &'static str,
    on_this_page: &'static str,
    next: &'static str,
    copy: &'static str,
    copied: &'static str,
    /// When the browser doesn't let us copy.
    selected: &'static str,
    you_see: &'static str,
}

fn words(_lang: &str) -> Words {
    Words {
        guide: "Guide",
        on_this_page: "On this page",
        next: "Next",
        copy: "Copy",
        copied: "Copied",
        selected: "Selected. Copy it with the keyboard",
        you_see: "You see",
    }
}

/// What people can download, and where. The commands in the texts and the download page have to know.
#[derive(Debug, Serialize)]
pub struct Facts {
    version: String,
    #[serde(skip)]
    newest: Release,
    /// Whether that version gets the next small one by itself, and asks GitHub about it.
    updates_itself: bool,
    /// Whether that version has menus, and a password for whoever has no passkey.
    has_menus: bool,
    /// Whether that version has the website builder.
    has_builder: bool,
    /// Whether that version has templates, such as a header and a footer, and what search engines read.
    has_templates: bool,
    has_plugins: bool,
    /// Whether that version has the builder for content types, whose fields visitors see.
    has_types: bool,
    /// Whether that version has motion in the website builder.
    has_motion: bool,
    /// Whether that version has the shop.
    has_shop: bool,
    /// Own fonts, own CSS, and pictures and video behind sections.
    has_looks: bool,
    /// The folder with the files, without a slash at the end.
    downloads: String,
    image: String,
    /// The address of the source code, when the files are from a release beside it.
    source: Option<String>,
}

impl Facts {
    /// The summary for AI tools. Before there is something to download, it's `public/llms.txt`.
    pub fn for_ai_tools(&self) -> String {
        let source = match &self.source {
            Some(address) => format!("The source code is public, at {address}."),
            None => "The source repository is not public yet.".to_owned(),
        };
        true_now(include_str!("../resources/llms-when-open.txt"), self.newest).replace("{source}", &source)
    }

    fn put_in(&self, text: &str) -> String {
        text.replace("{version}", &self.version)
            .replace("{downloads}", &self.downloads)
            .replace("{image}", &self.image)
    }
}

/// The repository on GitHub whose release has the files.
fn source(downloads: &str) -> Option<String> {
    let mut path = downloads.strip_prefix("https://github.com/")?.split('/');
    let (owner, name) = (path.next()?, path.next()?);
    let is_release = path.next() == Some("releases") && path.next() == Some("download");
    (is_release && !owner.is_empty() && !name.is_empty()).then(|| format!("https://github.com/{owner}/{name}"))
}

/// A page in the list of all of them.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub address: &'static str,
    title: String,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub address: &'static str,
    /// For the `lang` attribute.
    lang: &'static str,
    who: &'static str,
    about: &'static str,
    words: Words,
    pub title: String,
    /// The title as HTML, with what the pointer has picked.
    heading: String,
    /// The first paragraph. This and the next are safe to put in a page as they are.
    lead: String,
    pub html: String,
    /// The parts of the page: the ID of each, and its name.
    parts: Vec<(String, String)>,
    pages: Vec<Entry>,
    next: Option<Entry>,
}

/// What the site has once there is something to download.
#[derive(Debug)]
pub struct Opened {
    pub facts: Arc<Facts>,
    pub pages: Vec<Arc<Page>>,
}

/// Nothing while the guide isn't open. Then the log says what is missing, if somebody wanted it open.
#[must_use]
pub fn opened(config: &Config) -> Option<Opened> {
    let settings = config.section::<Settings>();
    if !settings.is_open {
        return None;
    }
    let newest = config.section::<Installations>().newest;
    let missing: Vec<_> = [
        ("DOWNLOADS_FROM", !settings.downloads.starts_with("https://")),
        ("IMAGE_FROM", settings.image.is_empty()),
        ("NEWEST_VERSION", newest.is_none()),
    ]
    .into_iter()
    .filter_map(|(name, is_missing)| is_missing.then_some(name))
    .collect();
    if !missing.is_empty() {
        tracing::warn!("The guide stays closed, because it can't say where to download from: {missing:?}");
        return None;
    }
    let newest = newest?;
    let facts = Facts {
        version: newest.to_string(),
        newest,
        updates_itself: is_reached("0.2.0", newest),
        has_menus: is_reached("0.3.0", newest),
        has_builder: is_reached("0.4.0", newest),
        has_templates: is_reached("0.5.0", newest),
        has_plugins: is_reached("0.6.0", newest),
        has_types: is_reached("0.7.0", newest),
        has_motion: is_reached("0.8.0", newest),
        has_shop: is_reached("0.9.0", newest),
        has_looks: is_reached("0.10.0", newest),
        downloads: settings.downloads.trim_end_matches('/').to_owned(),
        image: settings.image.clone(),
        source: source(&settings.downloads),
    };
    Some(Opened {
        pages: pages(&facts),
        facts: Arc::new(facts),
    })
}

fn pages(facts: &Facts) -> Vec<Arc<Page>> {
    let mut pages: Vec<_> = FILES
        .iter()
        .filter(|file| file.is_there(facts.newest))
        .map(|file| read(file, facts))
        .collect();
    let all: Vec<_> = pages
        .iter()
        .map(|page| {
            let entry = Entry {
                address: page.address,
                title: page.title.clone(),
            };
            (page.lang, entry)
        })
        .collect();
    for page in &mut pages {
        let same = all.iter().filter(|(lang, _)| *lang == page.lang);
        page.pages = same.map(|(_, entry)| entry.clone()).collect();
        let here = page.pages.iter().position(|entry| entry.address == page.address);
        page.next = here.and_then(|here| page.pages.get(here + 1)).cloned();
    }
    pages.into_iter().map(Arc::new).collect()
}

fn to_html<'a>(events: impl IntoIterator<Item = Event<'a>>) -> String {
    let mut page = String::new();
    html::push_html(&mut page, events.into_iter());
    page
}

fn escaped(text: &str) -> String {
    to_html([Event::Text(text.into())])
}

/// What a link to a heading has after the `#`, the same as in the repository.
fn id_of(title: &str) -> String {
    let known = title.to_lowercase().replace(' ', "-");
    known
        .chars()
        .filter(|&one| one.is_alphanumeric() || one == '-')
        .collect()
}

/// The first heading becomes the title, the first paragraph the lead, and the rest the page.
fn read(file: &File, facts: &Facts) -> Page {
    let words = words(file.lang);
    let source = true_now(file.source, facts.newest);
    let mut events = Parser::new_ext(&source, Options::ENABLE_SMART_PUNCTUATION).map(|event| match event {
        Event::Text(text) => Event::Text(facts.put_in(&text).into()),
        Event::Code(text) => Event::Code(facts.put_in(&text).into()),
        // HTML in the file is shown, and never becomes part of the page.
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: address(&dest_url).into(),
            title,
            id,
        }),
        other => other,
    });

    let mut title = String::new();
    let mut heading = Vec::new();
    for event in events.by_ref() {
        match event {
            Event::Start(Tag::Heading { .. }) => {}
            Event::End(TagEnd::Heading(_)) => break,
            // What is stressed in the title is what the pointer has picked.
            Event::Start(Tag::Emphasis) => heading.push(Event::Html(
                format!(r#"<span class="pick pick-{}">"#, file.who.to_lowercase()).into(),
            )),
            Event::End(TagEnd::Emphasis) => heading.push(Event::Html(cursor(file.who).into())),
            other => {
                if let Event::Text(text) = &other {
                    title.push_str(text);
                }
                heading.push(other);
            }
        }
    }
    let lead: Vec<_> = events
        .by_ref()
        .skip_while(|event| !matches!(event, Event::Start(Tag::Paragraph)))
        .skip(1)
        .take_while(|event| !matches!(event, Event::End(TagEnd::Paragraph)))
        .collect();

    let mut parts: Vec<(String, String)> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let mut rest = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let inside: Vec<_> = events
                    .by_ref()
                    .take_while(|event| !matches!(event, Event::End(TagEnd::Heading(_))))
                    .collect();
                let name: String = inside.iter().filter_map(words_in).collect();
                // The second with the same name gets a number, as in the repository.
                let id = id_of(&name);
                let before = taken.iter().filter(|other| **other == id).count();
                taken.push(id.clone());
                let id = if before == 0 { id } else { format!("{id}-{before}") };
                rest.push(Event::Html(format!(r#"<{level} id="{id}">"#).into()));
                rest.extend(inside);
                rest.push(Event::Html(format!("</{level}>\n").into()));
                if level == HeadingLevel::H2 {
                    parts.push((id, name));
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let text: String = events
                    .by_ref()
                    .take_while(|event| !matches!(event, Event::End(TagEnd::CodeBlock)))
                    .filter_map(|event| words_in(&event))
                    .collect();
                let is_command = matches!(kind, CodeBlockKind::Fenced(kind) if kind.starts_with("sh "));
                let block = if is_command {
                    command(&text, words)
                } else {
                    answer(&text, words)
                };
                rest.push(Event::Html(block.into()));
            }
            other => rest.push(other),
        }
    }
    Page {
        address: file.address,
        lang: file.lang,
        who: file.who,
        about: file.about,
        words,
        title,
        heading: to_html(heading),
        lead: to_html(lead),
        html: to_html(rest),
        parts,
        pages: Vec::new(),
        next: None,
    }
}

fn words_in(event: &Event<'_>) -> Option<String> {
    match event {
        Event::Text(text) | Event::Code(text) => Some(text.to_string()),
        _ => None,
    }
}

/// The address on the site of a link in a file: to another of the files, or unchanged.
fn address(link: &str) -> String {
    let (name, part) = link.find('#').map_or((link, ""), |at| link.split_at(at));
    FILES
        .iter()
        .find(|file| file.name == name)
        .map_or_else(|| link.to_owned(), |file| format!("{}{part}", file.address))
}

/// As the macro `cursor` in `partials/ui.html`.
fn cursor(who: &str) -> String {
    format!(
        r#"<span class="cursor cursor-{}" aria-hidden="true"><svg viewBox="0 0 20 20"><path d="M3 2.5 17 8.6l-6 2.2-2.6 5.9Z"/></svg><b>{who}</b></span></span>"#,
        who.to_lowercase()
    )
}

/// Each line by itself, so that one that is too long for the window shows where the next begins. The button does
/// nothing without the script, so only that shows it.
fn command(text: &str, words: Words) -> String {
    let mut lines = String::new();
    for line in text.lines() {
        let _ = writeln!(lines, "<span>{}</span>", escaped(line));
    }
    format!(
        r##"<div class="command"><pre><code>{}</code></pre><button class="button button-line button-small" type="button" data-copy hidden><svg class="icon" aria-hidden="true"><use href="#i-copy"/></svg><span>{}</span></button></div>
"##,
        lines.trim_end(),
        words.copy
    )
}

fn answer(text: &str, words: Words) -> String {
    format!(
        "<div class=\"answer\"><p>{}</p><pre>{}</pre></div>\n",
        words.you_see,
        escaped(text.trim_end())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Arc<Page>> {
        ["0.1.0", "0.2.0", "0.3.0", "0.4.0", "0.5.0"]
            .into_iter()
            .flat_map(at)
            .collect()
    }

    fn at(version: &str) -> Vec<Arc<Page>> {
        pages(&Facts {
            version: version.into(),
            newest: version.parse().unwrap(),
            updates_itself: true,
            has_menus: true,
            has_builder: false,
            has_templates: false,
            has_plugins: false,
            has_types: false,
            has_motion: false,
            has_shop: false,
            has_looks: false,
            downloads: "https://downloads.example/files".into(),
            image: "images.example/componentor".into(),
            source: None,
        })
    }

    #[test]
    fn only_a_release_on_github_has_its_source_code_beside_it() {
        let release = "https://github.com/someone/something/releases/download/v0.1.0";
        assert_eq!(source(release).as_deref(), Some("https://github.com/someone/something"));
        for other in [
            "https://downloads.example/files",
            "https://github.com/someone/something",
            "https://github.com/someone/something/raw/main/files",
            "https://github.com//something/releases/download/v0.1.0",
            "https://github.com.example/someone/something/releases/download/v0.1.0",
        ] {
            assert_eq!(source(other), None, "{other}");
        }
    }

    /// The files of the first version are built on our own computer, and GitHub makes no proof for those.
    #[test]
    fn nothing_promises_a_proof_that_the_files_do_not_have() {
        for page in all() {
            for promise in ["attestation", "public log"] {
                assert!(!page.html.contains(promise), "{promise} in {}", page.title);
            }
        }
    }

    fn between<'a>(html: &'a str, start: &'a str, end: &'a str) -> impl Iterator<Item = &'a str> {
        html.split(start)
            .skip(1)
            .map(move |rest| rest.split(end).next().unwrap())
    }

    /// Nobody can use it before that, so the site doesn't tell about it.
    #[test]
    fn updates_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.1.0"), at("0.2.0"));
        assert_eq!((before.len(), after.len()), (4, 5));
        for page in &before {
            for word in ["install themselves", "COMPONENTOR_UPDATES", "/guide/update"] {
                assert!(!page.html.contains(word), "{word} in {}", page.title);
            }
        }
        let text = |pages: &[Arc<Page>]| pages.iter().map(|page| page.html.as_str()).collect::<String>();
        assert!(text(&before).contains("Updating is done by hand for now"));
        assert!(!text(&after).contains("Updating is done by hand for now"));
        assert!(text(&after).contains("install themselves"));
    }

    #[test]
    fn menus_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.2.0"), at("0.3.0"));
        assert_eq!((before.len(), after.len()), (5, 6));
        assert!(before.iter().all(|page| !page.html.contains("/guide/menus")));
        assert_eq!(after[2].address, "/guide/menus");
        assert!(after[1].html.contains("/guide/menus"));
    }

    #[test]
    fn icons_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.3.1"), at("0.4.0"));
        assert_eq!((before.len(), after.len()), (6, 7));
        assert!(before.iter().all(|page| !page.html.contains("/guide/icons")));
        assert_eq!(after[3].address, "/guide/icons");
        assert!(after[2].html.contains("/guide/icons"));
    }

    #[test]
    fn content_types_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.6.0"), at("0.7.0"));
        assert_eq!((before.len(), after.len()), (11, 12));
        assert!(before.iter().all(|page| !page.html.contains("/guide/content-types")));
        assert_eq!(after[5].address, "/guide/content-types");
        assert!(after[4].html.contains("/guide/content-types"));
    }

    #[test]
    fn motion_is_in_the_guide_from_the_version_that_has_it() {
        let (before, after) = (at("0.7.0"), at("0.8.0"));
        assert_eq!((before.len(), after.len()), (12, 13));
        assert!(before.iter().all(|page| !page.html.contains("/guide/motion")));
        assert_eq!(after[6].address, "/guide/motion");
        assert!(after[4].html.contains("/guide/motion"));
    }

    #[test]
    fn backgrounds_and_slides_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.9.0"), at("0.10.0"));
        assert_eq!((before.len(), after.len()), (13, 15));
        assert!(before.iter().all(|page| !page.html.contains("/guide/looks")));
        assert_eq!(after[7].address, "/guide/looks");
        assert_eq!(after[8].address, "/guide/css-and-fonts");
        assert!(after[4].html.contains("/guide/looks"));
    }

    #[test]
    fn plugins_and_email_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.5.0"), at("0.6.0"));
        assert_eq!((before.len(), after.len()), (9, 11));
        assert!(before.iter().all(|page| !page.html.contains("/guide/plugins")));
        assert_eq!(after[7].address, "/guide/plugins");
        let page = after.iter().find(|page| page.address == "/guide/email").unwrap();
        // The dashboard leads here when a mail server is refused.
        assert!(page.html.contains("id=\"a-mail-server-in-your-own-network\""));
        // Where a setting goes in what people have downloaded, and in Docker.
        assert!(page.html.contains("<code>storage/settings.env</code>"));
        assert!(page.html.contains("<code>-e COMPONENTOR_MAIL_SERVERS="));
        // Only those who build it themselves have the other file.
        assert!(after.iter().all(|page| !page.html.contains("<code>.env</code>")));
    }

    #[test]
    fn templates_and_search_engines_are_in_the_guide_from_the_version_that_has_them() {
        let (before, after) = (at("0.4.1"), at("0.5.0"));
        assert_eq!((before.len(), after.len()), (7, 9));
        for (place, address) in [(4, "/guide/templates"), (5, "/guide/search-engines")] {
            assert!(before.iter().all(|page| !page.html.contains(address)), "{address}");
            assert_eq!(after[place].address, address);
            let others = after.iter().filter(|page| page.address != address);
            assert!(
                others.filter(|page| page.html.contains(address)).count() > 0,
                "{address}"
            );
        }
    }

    #[test]
    fn a_mark_holds_until_the_next_one() {
        let source = "a\n<!-- before 0.2.0 -->\nb\n<!-- from 0.2.0 -->\nc\n<!-- always -->\nd\n";
        assert_eq!(true_now(source, "0.1.9".parse().unwrap()), "a\nb\nd\n");
        assert_eq!(true_now(source, "0.2.0".parse().unwrap()), "a\nc\nd\n");
    }

    #[test]
    fn every_link_leads_somewhere() {
        for pages in [
            at("0.1.0"),
            at("0.2.0"),
            at("0.3.0"),
            at("0.4.0"),
            at("0.5.0"),
            at("0.6.0"),
            at("0.7.0"),
            at("0.8.0"),
        ] {
            lead_somewhere(&pages);
        }
    }

    fn lead_somewhere(pages: &[Arc<Page>]) {
        for page in pages {
            for link in between(&page.html, "href=\"", "\"").chain(between(&page.lead, "href=\"", "\"")) {
                if link == "#i-copy" || link.starts_with("https://") {
                    continue;
                }
                let (address, part) = link.split_once('#').unwrap_or((link, ""));
                let target = if address.is_empty() {
                    page
                } else {
                    let found = pages.iter().find(|page| page.address == address);
                    found.unwrap_or_else(|| panic!("{} links to {link}", page.title))
                };
                let id = format!("id=\"{part}\"");
                assert!(
                    part.is_empty() || target.html.contains(&id),
                    "{} links to {link}",
                    page.title
                );
            }
        }
    }

    #[test]
    fn every_block_is_a_command_or_an_answer_and_none_has_a_gap() {
        for file in &FILES {
            for (number, line) in file.source.lines().enumerate() {
                let Some(kind) = line.trim_start().strip_prefix("```") else {
                    continue;
                };
                let known = kind.is_empty() || kind == "text" || kind.starts_with("sh ");
                assert!(known, "{}:{}: {kind}", file.name, number + 1);
            }
        }
        for page in all() {
            assert!(!page.html.contains(['{', '}']), "{}", page.title);
        }
    }

    #[test]
    fn a_title_has_a_pointer_and_every_id_is_there_once() {
        for page in all() {
            assert_eq!(page.heading.matches("class=\"pick ").count(), 1, "{}", page.title);
            assert!(
                !page.title.contains(['<', '*']) && !page.lead.is_empty(),
                "{}",
                page.title
            );
            let mut ids: Vec<_> = between(&page.html, "id=\"", "\"").collect();
            let count = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), count, "{}", page.title);
        }
    }

    #[test]
    fn nothing_in_a_file_or_a_setting_becomes_code_in_the_page() {
        let source = "# A *b*\n\nLead <i>x</i>\n\n<script>alert(1)</script>\n\n```sh mac\necho \"<b>\" {image}\n```\n";
        let file = File { source, ..FILES[0] };
        let facts = Facts {
            version: String::new(),
            newest: "0.1.0".parse().unwrap(),
            updates_itself: true,
            has_menus: true,
            has_builder: false,
            has_templates: false,
            has_plugins: false,
            has_types: false,
            has_motion: false,
            has_shop: false,
            has_looks: false,
            downloads: String::new(),
            image: "<script>".into(),
            source: None,
        };
        let page = read(&file, &facts);
        assert!(
            !page.html.contains("<script") && !page.html.contains("<b>"),
            "{}",
            page.html
        );
        assert_eq!(page.lead, "Lead &lt;i&gt;x&lt;/i&gt;");
        assert_eq!(page.title, "A b");
    }
}
