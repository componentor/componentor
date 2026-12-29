//! What search engines and shared links get to know, for every page that they may list. A new public page has to be in the
//! sitemap, and is then looked at here too.

use std::collections::{BTreeMap, BTreeSet};

use laravel::testing::prelude::*;

use crate::support::stand_in;

const SITE: &str = "https://componentor.com";

/// The site as it is with something to download and with people who sign in.
fn whole_site() -> Application {
    with(&[
        ("GUIDE_OPEN", "true"),
        ("NEWEST_VERSION", "0.3.1"),
        ("DOWNLOADS_FROM", "https://downloads.example/files"),
        ("IMAGE_FROM", "images.example/componentor"),
        ("COUNTING_WORDS_FROM", "2026-12-24"),
        ("UPDATE_WORDS_FROM", "2026-12-25"),
    ])
}

fn with(settings: &[(&'static str, &'static str)]) -> Application {
    let settings = settings.iter().copied().chain(stand_in::SETTINGS);
    app::testing::configure().with_envs(settings).create()
}

fn between<'a>(html: &'a str, start: &'a str, end: &'a str) -> Vec<&'a str> {
    let parts = html.split(start).skip(1);
    parts.map(|rest| rest.split(end).next().unwrap()).collect()
}

fn only<'a>(html: &'a str, start: &'a str, end: &'a str, page: &str) -> &'a str {
    let found = between(html, start, end);
    assert_eq!(found.len(), 1, "{page} has {} of {start}", found.len());
    found[0]
}

/// What people read of some HTML.
fn words(html: &str) -> String {
    let text: String = html
        .split('<')
        .enumerate()
        .map(|(at, part)| {
            if at == 0 {
                part
            } else {
                part.split_once('>').map_or("", |(_, text)| text)
            }
        })
        .collect();
    text.replace("&nbsp;", " ")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn listed(app: &Application) -> Vec<String> {
    let sitemap = app.get("/sitemap.xml").await;
    sitemap
        .assert_ok()
        .assert_header_contains("content-type", "application/xml");
    let addresses: Vec<_> = between(&sitemap.text(), "<loc>", "</loc>")
        .into_iter()
        .map(|address| address.strip_prefix(SITE).expect("it is on our site").to_owned())
        .collect();
    assert_eq!(addresses.iter().collect::<BTreeSet<_>>().len(), addresses.len());
    addresses
}

#[laravel::test(app = whole_site)]
async fn every_listed_page_says_what_it_is(app: Application) {
    let pages = listed(&app).await;
    for path in [
        "/",
        "/download",
        "/why",
        "/ai",
        "/website-builder",
        "/plugins",
        "/security",
        "/fast",
        "/guide/install",
        "/guide/update",
        "/terms",
        "/privacy/no",
    ] {
        assert!(pages.iter().any(|page| page == path), "{path} is missing");
    }
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for path in &pages {
        let answer = app.get(path).await;
        answer
            .assert_ok()
            .assert_header_missing("x-robots-tag")
            .assert_dont_see("noindex");
        let html = answer.text();
        let title = only(&html, "<title>", "</title>", path);
        let about = only(&html, "<meta name=\"description\" content=\"", "\"", path);
        assert!((10..=65).contains(&title.chars().count()), "{path}: {title}");
        assert!((50..=170).contains(&about.chars().count()), "{path}: {about}");
        for text in [title, about] {
            let before = seen.insert(text.to_owned(), path.clone());
            assert!(before.is_none(), "{path} and {before:?} both say: {text}");
        }
        assert_eq!(
            only(&html, "<link rel=\"canonical\" href=\"", "\"", path),
            format!("{SITE}{path}")
        );
        assert_eq!(
            only(&html, "<meta property=\"og:url\" content=\"", "\"", path),
            format!("{SITE}{path}")
        );
        assert_eq!(only(&html, "<meta property=\"og:title\" content=\"", "\"", path), title);
        assert_eq!(
            only(&html, "<meta property=\"og:description\" content=\"", "\"", path),
            about
        );
        only(&html, "<meta property=\"og:image\" content=\"https://", "\"", path);
        assert!(html.contains("<html lang=\""), "{path}");
        // One heading at the top, and none below that skips a level. Headings in the page only, not in the footer.
        let main = html
            .split_once("<main")
            .and_then(|(_, rest)| rest.split_once("</main>"))
            .unwrap()
            .0;
        let levels: Vec<u32> = between(main, "<h", ">")
            .into_iter()
            .filter_map(|tag| tag.chars().next()?.to_digit(10))
            .collect();
        assert_eq!(levels.first(), Some(&1), "{path}: {levels:?}");
        assert_eq!(levels.iter().filter(|level| **level == 1).count(), 1, "{path}");
        assert!(levels.windows(2).all(|two| two[1] <= two[0] + 1), "{path}: {levels:?}");
        for picture in between(&html, "<img", ">") {
            let is_described = ["alt=", "width=", "height="].iter().all(|part| picture.contains(part));
            assert!(is_described, "{path}: {picture}");
        }
        for link in between(main, "<a ", "</a>") {
            let text = words(&format!("<a {link}")).to_lowercase();
            let says_nothing = ["", "here", "click here", "read more", "more", "link"];
            assert!(!says_nothing.contains(&text.as_str()), "{path}: {link}");
        }
    }
}

/// Structured data must say what visitors can read.
#[laravel::test(app = whole_site)]
async fn structured_data_is_whole_and_says_what_the_page_says(app: Application) {
    drop(app);
    for app in [whole_site(), with(&[])] {
        for path in listed(&app).await {
            let html = app.get(&path).await.text();
            let visible = words(html.split_once("<body").unwrap().1);
            for data in between(&html, "<script type=\"application/ld+json\">", "</script>") {
                let data: serde_json::Value =
                    serde_json::from_str(data).unwrap_or_else(|error| panic!("{path}: {error}"));
                let things = data["@graph"].as_array().cloned().unwrap_or_else(|| vec![data.clone()]);
                for thing in &things {
                    for question in thing["mainEntity"].as_array().into_iter().flatten() {
                        for text in [&question["name"], &question["acceptedAnswer"]["text"]] {
                            let text = text.as_str().unwrap();
                            assert!(visible.contains(text), "{path} doesn't show: {text}");
                        }
                    }
                    if let Some(version) = thing["softwareVersion"].as_str() {
                        assert!(visible.contains(&format!("Componentor {version}")), "{path}");
                    }
                }
            }
        }
    }
}

#[laravel::test(app = whole_site)]
async fn every_link_on_the_site_leads_somewhere(app: Application) {
    let mut links = BTreeSet::new();
    for path in listed(&app).await {
        let html = app.get(&path).await.text();
        for link in between(&html, "<a ", ">")
            .into_iter()
            .flat_map(|tag| between(tag, "href=\"", "\""))
        {
            match link.chars().next() {
                Some('/') => links.insert(link.to_owned()),
                Some('#') => links.insert(format!("{path}{link}")),
                _ => false,
            };
        }
    }
    assert!(links.len() > 30, "{}", links.len());
    for link in links {
        let (path, part) = link.split_once('#').unwrap_or((&link, ""));
        let answer = app.get(path).await;
        answer.assert_ok();
        if !part.is_empty() {
            answer.assert_see(&format!("id=\"{part}\""));
        }
    }
}

#[laravel::test(app = whole_site)]
async fn what_is_private_old_or_missing_is_not_listed(app: Application) {
    let pages = listed(&app).await;
    for path in &pages {
        assert!(!path.starts_with("/sign-in") && !path.starts_with("/account") && !path.starts_with("/staff"));
    }
    app.get("/sign-in")
        .await
        .assert_ok()
        .assert_see("noindex")
        .assert_dont_see("canonical");
    app.get("/privacy/2026-12-23")
        .await
        .assert_ok()
        .assert_see("noindex")
        .assert_dont_see("canonical");
    for missing in ["/no-such-page", "/guide/no-such-page", "/staff"] {
        app.get(missing)
            .await
            .assert_status(404)
            .assert_see("noindex")
            .assert_dont_see("canonical");
    }
}

/// The languages of a text name each other, and themselves.
#[laravel::test(app = whole_site)]
async fn the_texts_in_two_languages_name_each_other(app: Application) {
    for (english, norwegian) in [("/terms", "/terms/no"), ("/privacy", "/privacy/no")] {
        for path in [english, norwegian] {
            let page = app.get(path).await;
            for (language, address) in [("en", english), ("nb", norwegian), ("x-default", english)] {
                page.assert_see(&format!(r#"hreflang="{language}" href="{SITE}{address}""#));
            }
        }
    }
}

/// Without a guide and without a way to sign in, their pages aren't there, so nothing leads search engines to them.
#[laravel::test]
async fn only_pages_that_are_there_are_listed(app: Application) {
    let pages = [
        "/",
        "/download",
        "/why",
        "/ai",
        "/website-builder",
        "/plugins",
        "/security",
        "/fast",
    ];
    assert_eq!(listed(&app).await, pages);
}

/// The pages about one thing each are also in the summary for AI tools.
#[laravel::test(app = whole_site)]
async fn ai_tools_get_every_page_about_one_thing(app: Application) {
    drop(app);
    for app in [whole_site(), with(&[])] {
        let summary = app.get("/llms.txt").await;
        for path in ["/why", "/ai", "/website-builder", "/plugins", "/security", "/fast"] {
            summary.assert_see(&format!("({SITE}{path})"));
        }
    }
}
