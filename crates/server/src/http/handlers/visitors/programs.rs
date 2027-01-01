//! What a site says to programs that read it: `/robots.txt`, `/sitemap.xml` and `/llms.txt` (record 0016).
//!
//! They are made when somebody asks, from what is published at that moment, and take a few queries however large the site
//! is. So there is nothing to keep up to date, and nothing that can be out of date.

use std::fmt::Write as _;

use componentor_core::LanguageTag;
use componentor_core::page::Elements;
use componentor_core::visitors::{Listed, Visitors};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;

use super::head::time;
use super::{Shows, encoded, kept, not_found, whole, words};
use crate::http::handlers::start;
use crate::site;

const SITEMAP: &str = "/sitemap.xml";
const ROBOTS: &str = "/robots.txt";
const FOR_AI: &str = "/llms.txt";
const XML: &str = "application/xml; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";

/// No entry has an address with a dot in it.
pub(super) fn is_one(path: &str) -> bool {
    [SITEMAP, ROBOTS, FOR_AI].contains(&path) || part_in(path).is_some()
}

/// Which part of the list of addresses it is: `/sitemap-2.xml` is the second. Each has only one address.
fn part_in(path: &str) -> Option<usize> {
    let number = path.strip_prefix("/sitemap-")?.strip_suffix(".xml")?;
    let part: usize = number.parse().ok().filter(|part| *part > 0)?;
    (part.to_string() == number).then_some(part)
}

pub(super) async fn answer(request: &Request, path: &str, elements: Elements) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage, elements.clone()).await? else {
        return start::not_found();
    };
    let is_hidden = visitors.search().hidden;
    let found = match path {
        ROBOTS => Some((robots(is_hidden), TEXT)),
        // A site that isn't ready lists nothing.
        _ if is_hidden => None,
        FOR_AI => Some((for_ai(&visitors).await?, TEXT)),
        _ => sitemap(&visitors, part_in(path)).await?.map(|xml| (xml, XML)),
    };
    match found {
        Some((text, content_type)) => Ok(kept(request, text, content_type, Shows::Everyone, true)),
        None => not_found(request, elements).await,
    }
}

/// `$` is the end of an address. A page can be called `/dashboard-2`.
fn robots(is_hidden: bool) -> String {
    let mut text = String::from("User-agent: *\n");
    for own in ["/dashboard$", "/dashboard/", "/api/", "/mcp$", "/oauth/"] {
        let _ = writeln!(text, "Disallow: {own}");
    }
    if is_hidden {
        // They have to read a page to see that it asks them to stay away.
        text.push_str("\n# This site isn't ready. Every page asks search engines to leave it out.\n");
    } else {
        let _ = writeln!(text, "\nSitemap: {}", whole(SITEMAP));
    }
    text
}

/// The list of everything, or of its parts when there are several.
async fn sitemap(visitors: &Visitors<'_, LaravelStore>, part: Option<usize>) -> laravel::Result<Option<String>> {
    let starts = visitors.list_parts().await?;
    let part = match part {
        Some(part) if part > starts.len() => return Ok(None),
        Some(part) => part,
        None if starts.len() > 1 => {
            let mut xml = begin("sitemapindex", "");
            for part in 1..=starts.len() {
                let address = whole(&format!("/sitemap-{part}.xml"));
                let _ = writeln!(xml, "<sitemap><loc>{}</loc></sitemap>", escaped(&address));
            }
            xml.push_str("</sitemapindex>\n");
            return Ok(Some(xml));
        }
        None => 1,
    };
    let mut xml = begin("urlset", " xmlns:xhtml=\"http://www.w3.org/1999/xhtml\"");
    if part == 1 {
        // A page that is the front page is among the entries.
        let lists = visitors.lists().await?;
        let lists = lists.into_iter().map(|(tag, address)| (tag, address, None));
        write_group(&mut xml, visitors, lists);
    }
    if let Some(from) = starts.get(part - 1) {
        for group in visitors.list_part(*from, starts.get(part).copied()).await? {
            let versions = group.into_iter();
            let versions =
                versions.map(|one| (one.language, one.address, time(one.changed).as_str().map(str::to_owned)));
            write_group(&mut xml, visitors, versions);
        }
    }
    xml.push_str("</urlset>\n");
    Ok(Some(xml))
}

fn begin(name: &str, more: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{name} xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"{more}>\n"
    )
}

/// The same thing in each of its languages, by address and when it changed. Each says where the others are.
fn write_group(
    xml: &mut String,
    visitors: &Visitors<'_, LaravelStore>,
    versions: impl Iterator<Item = (LanguageTag, String, Option<String>)>,
) {
    let (mut places, mut changes) = (Vec::new(), Vec::new());
    for (tag, address, changed) in versions {
        places.push((tag, escaped(&whole(&encoded(&address)))));
        changes.push(changed);
    }
    let mut others = String::new();
    if let Some(default) = visitors.default_of(&places) {
        let tags = places.iter().map(|(tag, address)| (tag.as_str(), address));
        for (tag, address) in tags.chain([("x-default", default)]) {
            let _ = write!(
                others,
                "<xhtml:link rel=\"alternate\" hreflang=\"{tag}\" href=\"{address}\"/>"
            );
        }
    }
    for ((_, address), changed) in places.iter().zip(changes) {
        let changed = changed.map_or_else(String::new, |at| format!("<lastmod>{at}</lastmod>"));
        let _ = writeln!(xml, "<url><loc>{address}</loc>{changed}{others}</url>");
    }
}

/// Text in XML, also in an attribute.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// What the site is, and what is on it, for AI tools that answer questions: a page of Markdown, as <https://llmstxt.org>
/// describes it.
async fn for_ai(visitors: &Visitors<'_, LaravelStore>) -> laravel::Result<String> {
    let site = site::title().await?;
    let mut text = format!("# {}\n", line(&site));
    let about = visitors.search().description(visitors.main());
    if !about.is_empty() {
        let _ = write!(text, "\n> {}\n", line(about));
    }
    let tags = visitors.with_something().await?;
    let has_languages = tags.len() > 1;
    for tag in tags {
        let listing = visitors.listing(&tag).await?;
        let about = visitors.search().description(&tag);
        let mut about = (tag != *visitors.main() && !about.is_empty()).then(|| line(about));
        for (name, listed) in [("site-pages", listing.pages), ("site-newest", listing.others)] {
            if listed.is_empty() {
                continue;
            }
            let name = words(&tag).text(name, &FluentArgs::new()).unwrap_or_default();
            let language = if has_languages {
                format!(" ({tag})")
            } else {
                String::new()
            };
            let _ = write!(text, "\n## {name}{language}\n\n");
            if let Some(about) = about.take() {
                let _ = write!(text, "{about}\n\n");
            }
            for Listed { title, address, .. } in listed {
                // A front page without a title is called what the site is.
                let title = [&title, &site, &address].into_iter().find(|name| !name.is_empty());
                let title = title.unwrap_or(&address);
                let _ = writeln!(text, "- [{}]({})", line(title), whole(&encoded(&address)));
            }
        }
    }
    let name = words(visitors.main())
        .text("site-every-address", &FluentArgs::new())
        .unwrap_or_default();
    let _ = write!(text, "\n## {name}\n\n- [sitemap.xml]({})\n", whole(SITEMAP));
    Ok(text)
}

/// What somebody wrote, on one line of Markdown, where it means nothing but itself.
fn line(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        for character in word.chars() {
            if matches!(character, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#') {
                line.push('\\');
            }
            line.push(character);
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::{escaped, line, part_in, robots};

    #[test]
    fn each_part_has_one_address() {
        assert_eq!(part_in("/sitemap-2.xml"), Some(2));
        for wrong in [
            "/sitemap.xml",
            "/sitemap-0.xml",
            "/sitemap-02.xml",
            "/sitemap-+2.xml",
            "/sitemap-2.xml/",
        ] {
            assert_eq!(part_in(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_somebody_writes_is_only_text() {
        assert_eq!(line(" [a](b)\n# *c* "), "\\[a\\](b) \\# \\*c\\*");
        assert_eq!(
            escaped("/a?b='1'&c=\"<2>\""),
            "/a?b=&apos;1&apos;&amp;c=&quot;&lt;2&gt;&quot;"
        );
    }

    #[test]
    fn a_page_can_have_a_name_that_begins_like_one_of_ours() {
        let text = robots(true);
        assert!(text.contains("Disallow: /dashboard$\nDisallow: /dashboard/\n"));
        assert!(!text.contains("Sitemap:") && !text.contains("Disallow: /\n"));
    }
}
