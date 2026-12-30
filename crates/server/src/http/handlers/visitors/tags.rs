//! The tags in the head of a page. The site makes the first list, in [`head`](super::head), and plugins can change it (record 0018).
//! The HTML of it is only ever written here.

use std::fmt::Write as _;

use componentor_plugin_sdk::hooks::Tag;
use serde_json::Value as Json;

const MOST: usize = 100;
/// In characters.
const LONGEST: usize = 2_000;
const MOST_DATA: usize = 100_000;
/// These say how the page itself works, and that isn't up to a plugin.
const OURS: [&str; 5] = ["viewport", "referrer", "theme-color", "color-scheme", "generator"];
/// Browsers load nothing for these.
const RELATIONS: [&str; 7] = ["canonical", "alternate", "author", "license", "me", "next", "prev"];

pub fn meta(name: &str, content: impl Into<String>) -> Tag {
    Tag::Meta {
        name: name.to_owned(),
        content: content.into(),
    }
}

pub fn property(property: &str, content: impl Into<String>) -> Tag {
    Tag::Property {
        property: property.to_owned(),
        content: content.into(),
    }
}

pub fn link(rel: &str, href: impl Into<String>, hreflang: Option<&str>) -> Tag {
    Tag::Link {
        rel: rel.to_owned(),
        href: href.into(),
        hreflang: hreflang.map(ToOwned::to_owned),
    }
}

/// What is wrong with the tags of a plugin, if something is. Those that it got from us are always right.
pub fn check(tags: &[Tag], had: &[Tag]) -> Result<(), String> {
    // A page in many languages has many of ours.
    let most = MOST + had.len();
    if tags.len() > most {
        return Err(format!("this page has at most {most} tags"));
    }
    tags.iter().filter(|tag| !had.contains(tag)).try_for_each(check_one)
}

fn check_one(tag: &Tag) -> Result<(), String> {
    let name = |name: &str| {
        let sign = |byte: u8| byte.is_ascii_alphanumeric() || b":._-".contains(&byte);
        let fits = (1..=100).contains(&name.len()) && name.bytes().all(sign);
        let is_ours = OURS.iter().any(|ours| ours.eq_ignore_ascii_case(name));
        (fits && !is_ours)
            .then_some(())
            .ok_or_else(|| format!("{name:?} can't be the name of a tag"))
    };
    let text = |text: &str| {
        (text.chars().count() <= LONGEST && !text.contains(char::is_control))
            .then_some(())
            .ok_or_else(|| format!("a tag has at most {LONGEST} characters, on one line"))
    };
    match tag {
        Tag::Meta { name: of, content } | Tag::Property { property: of, content } => {
            name(of).and_then(|()| text(content))
        }
        Tag::Link { rel, href, hreflang } => {
            if !RELATIONS.contains(&rel.as_str()) {
                return Err(format!(
                    "{rel:?} can't be a link in the head. These can: {}",
                    RELATIONS.join(", ")
                ));
            }
            let is_web = url::Url::parse(href).is_ok_and(|url| matches!(url.scheme(), "https" | "http"));
            if !is_web && (!href.starts_with('/') || href.starts_with("//")) {
                return Err(format!("{href:?} isn't an address on the web"));
            }
            hreflang.iter().try_for_each(|tag| name(tag))?;
            text(href)
        }
        Tag::Data { data } if !data.is_object() && !data.is_array() => Err("`data` must be an object or a list".into()),
        Tag::Data { data } if data.to_string().len() > MOST_DATA => Err("`data` is too long".into()),
        Tag::Data { .. } => Ok(()),
    }
}

pub fn to_html(tags: &[Tag]) -> String {
    let mut html = String::new();
    for tag in tags {
        match tag {
            Tag::Meta { name, content } => add(&mut html, "<meta", &[("name", name), ("content", content)]),
            Tag::Property { property, content } => {
                add(&mut html, "<meta", &[("property", property), ("content", content)]);
            }
            Tag::Link { rel, href, hreflang } => match hreflang {
                Some(language) => add(
                    &mut html,
                    "<link",
                    &[("rel", rel), ("hreflang", language), ("href", href)],
                ),
                None => add(&mut html, "<link", &[("rel", rel), ("href", href)]),
            },
            // Browsers don't run it, and nothing in it can end it.
            Tag::Data { data } => {
                let data = safe(data);
                let _ = writeln!(html, "<script type=\"application/ld+json\">{data}</script>");
            }
        }
    }
    html
}

fn add(html: &mut String, start: &str, attributes: &[(&str, &str)]) {
    html.push_str(start);
    for (name, value) in attributes {
        let _ = write!(html, " {name}=\"");
        escape(value, html);
        html.push('"');
    }
    html.push_str(">\n");
}

fn escape(text: &str, html: &mut String) {
    for sign in text.chars() {
        match sign {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            sign => html.push(sign),
        }
    }
}

/// JSON that can stand inside a `<script>`. Nothing in it can end that, or begin a comment.
fn safe(json: &Json) -> String {
    let mut text = String::new();
    for character in json.to_string().chars() {
        match character {
            // These are only ever inside texts.
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => {
                text.push_str(&format!("\\u{:04x}", u32::from(character)));
            }
            _ => text.push(character),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;

    #[test]
    fn nothing_in_a_tag_gets_out_of_it() {
        let tags = [
            meta("description", "\"><script>alert(1)</script>"),
            Tag::Data {
                data: json!({ "name": "</script><script>alert(1)</script>" }),
            },
        ];
        check(&tags, &[]).unwrap();
        let html = to_html(&tags);
        assert_eq!(
            (html.matches("<script").count(), html.matches("</script>").count()),
            (1, 1),
            "{html}"
        );
        assert!(html.contains("content=\"&quot;&gt;&lt;script&gt;alert(1)"), "{html}");
    }

    #[test]
    fn a_plugin_can_load_nothing_and_change_nothing_of_the_page_itself() {
        for wrong in [
            meta("Referrer", "unsafe-url"),
            meta("viewport", "width=1"),
            meta("a b", "c"),
            meta("robots", "a\nb"),
            meta("robots", "a".repeat(3_000)),
            link("stylesheet", "https://example.com/a.css", None),
            link("preconnect", "https://example.com", None),
            link("canonical", "javascript:alert(1)", None),
            link("canonical", "//example.com", None),
            link("alternate", "/no", Some("n\"o")),
            Tag::Data { data: json!("text") },
        ] {
            assert!(check(std::slice::from_ref(&wrong), &[]).is_err(), "{wrong:?}");
            // What the site made itself goes back in.
            assert!(check(std::slice::from_ref(&wrong), std::slice::from_ref(&wrong)).is_ok());
        }
        check(
            &[
                link("me", "https://example.com/@ann", None),
                property("og:type", "article"),
            ],
            &[],
        )
        .unwrap();
        assert!(check(&vec![meta("a", "b"); 101], &[]).is_err());
    }

    #[test]
    fn what_somebody_writes_stays_inside_its_text() {
        let json = json!({ "name": "</script><!-- <script>&amp; \"\\ \u{2028}\u{2029} æ" });
        let text = safe(&json);
        assert!(!text.contains(['<', '>', '&', '\u{2028}', '\u{2029}']), "{text}");
        assert_eq!(serde_json::from_str::<Json>(&text).unwrap(), json);
    }
}
