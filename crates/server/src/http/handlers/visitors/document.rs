//! A whole page for visitors, with everything it looks like inside it.
//!
//! **The CSS is in the page, all of it** (record 0005, "As built"). So the HTML and the CSS that somebody gets are always
//! made at the same time from the same things. There's no moment, and no server beside this one, that can mix a new page
//! with an old look. A page that has been open for a week, or that a cache has kept, needs nothing more either.
//!
//! **Most pages have no script.** One where something waits to be seen has the few lines for that in it too, and its policy
//! allows those and no others.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use componentor_core::design::Design;
use componentor_core::page::{Rendered, between_pages};
use laravel::prelude::*;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::MadeFor;
use crate::languages::Language;

/// What wins over what: the site's own look, the elements, styles with a name, the styles of one page, and CSS that
/// someone writes. Two of them have nothing in them yet, and their place is known.
const LAYERS: &str = "@layer base,elements,named,page,custom;";

/// The look that every page has, without the comments and the space that only people need.
static BASE: LazyLock<String> = LazyLock::new(|| short(include_str!("../../../../resources/site/style.css")));

/// What only some menus need: icons, headings and panels. No page without them has it.
static MENUS: LazyLock<String> = LazyLock::new(|| short(include_str!("../../../../resources/site/menus.css")));

/// The `<style>` of a page. `has_more` is whether its menus need more than the usual look.
fn look(design: &Design, has_more: bool, css: &str) -> String {
    let menus = if has_more { MENUS.as_str() } else { "" };
    let mut all = String::with_capacity(BASE.len() + menus.len() + css.len() + 2_048);
    let _ = write!(all, "{LAYERS}@layer base{{{}{}{menus}}}{css}", design.to_css(), *BASE);
    all.push_str(&between_pages(design));
    all
}

fn short(css: &str) -> String {
    let mut parts = css.split("/*");
    let mut without = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        without.push_str(part.split_once("*/").map_or("", |(_, after)| after));
    }
    let mut short = without.split_whitespace().collect::<Vec<_>>().join(" ");
    for (long, brief) in [
        (" {", "{"),
        ("{ ", "{"),
        ("; ", ";"),
        (" }", "}"),
        ("} ", "}"),
        (";}", "}"),
    ] {
        short = short.replace(long, brief);
    }
    short
}

/// A page as visitors get it.
#[derive(Debug, Clone)]
pub struct Document {
    pub html: String,
    /// Its `Content-Security-Policy`: only this look and this script, and only the websites of the videos that are on it.
    pub policy: String,
    /// Who gets the same from the plugins.
    pub(crate) made_for: MadeFor,
}

impl Document {
    /// The view `site.name` in the design of the site, with what is on the page. `has_more` is whether the menus around
    /// it need more than the usual look.
    pub fn new(
        name: &str,
        language: Language,
        design: &Design,
        has_more: bool,
        rendered: &Rendered,
        data: impl Serialize,
    ) -> laravel::Result<Self> {
        let look = look(design, has_more, &rendered.css);
        let hash = BASE64_STANDARD.encode(Sha256::digest(&look));
        let page = view(
            format!("server::site.{name}"),
            data! { page => data, look => look, script => rendered.script },
        );
        let html = page.with_value("t", language.for_templates()).render()?.into_string();
        let mut policy = format!(
            "default-src 'none'; style-src 'sha256-{hash}'; font-src 'self'; img-src 'self'; base-uri 'none'; \
             form-action {}; frame-ancestors 'none'",
            // A form of a plugin comes to this site, and to nobody else.
            if rendered.has_forms { "'self'" } else { "'none'" }
        );
        if !rendered.script.is_empty() {
            let hash = BASE64_STANDARD.encode(Sha256::digest(rendered.script));
            let _ = write!(policy, "; script-src 'sha256-{hash}'");
        }
        let outside: BTreeSet<&str> = rendered.outside.iter().map(String::as_str).collect();
        if !outside.is_empty() {
            policy.push_str("; frame-src");
            for address in outside {
                let _ = write!(policy, " {address}");
            }
        }
        Ok(Self {
            html,
            policy,
            made_for: MadeFor::Everyone,
        })
    }

    /// For the person who builds the page, in a frame on a page of ours that lets nothing out: with `script`, and `more` of
    /// a look for what isn't on the page itself.
    pub fn for_building(self, script: &str, more: &str) -> Response {
        let hash = |text: &str| BASE64_STANDARD.encode(Sha256::digest(text));
        let more = short(more);
        // The frame counts as another site. A browser that has the letters from before they could go there asks once more.
        let (_, look) = self.html.split_once("<style>").unwrap_or_default();
        let (look, _) = look.split_once("</style>").unwrap_or_default();
        let again = look.replace(".woff2", ".woff2?frame");
        let policy = self.policy.replace(&hash(look), &hash(&again));
        // Nothing on it is opened here, so nothing takes the focus either.
        let html = self
            .html
            .replacen(look, &again, 1)
            .replace(".woff2\"", ".woff2?frame\"")
            .replace(" autofocus", "");
        let end = format!("<style>{more}</style><script type=\"module\">{script}</script></body>");
        let policy = policy
            .replace(
                "style-src ",
                &format!(
                    "script-src 'sha256-{}'; style-src 'sha256-{}' ",
                    hash(script),
                    hash(&more)
                ),
            )
            .replace("frame-ancestors 'none'", "frame-ancestors 'self'");
        html.replacen("</body>", &end, 1)
            .with_headers([
                ("content-type", "text/html; charset=utf-8"),
                ("content-security-policy", policy.as_str()),
                ("x-frame-options", "SAMEORIGIN"),
            ])
            .into_response()
    }

    /// For the person who looks at a draft.
    pub fn for_preview(self) -> Response {
        self.html
            .with_headers([
                ("content-type", "text/html; charset=utf-8"),
                ("content-security-policy", &self.policy),
            ])
            .into_response()
    }
}

/// A page from before version 0.4.0 has the address of its look, and browsers and caches can have such pages still. This
/// one fits them: it has everything that theirs had.
pub async fn from_before(Params(name): Params<String>) -> laravel::Result<Response> {
    let is_one = name
        .strip_suffix(".css")
        .is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if !is_one {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let headers = [
        ("content-type", "text/css; charset=utf-8"),
        ("cache-control", "public, no-cache"),
    ];
    Ok(look(&Design::default(), false, "")
        .with_headers(headers)
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::{BASE, MENUS, short};

    #[test]
    fn the_look_gets_short_and_says_the_same() {
        let css = "/* One. */\na b { color: red; }\n\n/* Two. */ c:not(.d) > e { margin: 0 auto; }";
        assert_eq!(short(css), "a b{color: red}c:not(.d) > e{margin: 0 auto}");
        // It goes in a `<style>`, and in a layer.
        for look in [&*BASE, &*MENUS] {
            assert!(!look.contains("</") && !look.contains("/*") && !look.contains("@import"));
            assert_eq!(look.matches('{').count(), look.matches('}').count());
        }
    }
}
