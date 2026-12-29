//! What a page says about itself to those who show links to it: search engines, and places where people share them (record
//! 0016). Everything in it is also on the page, or somebody wrote it for this.

use componentor_core::visitors::{OtherVersion, Shared, Shown, Visitors};
use componentor_core::{LanguageTag, Timestamp};
use componentor_store_laravel::LaravelStore;
use serde::Serialize;
use serde_json::{Value as Json, json};

use super::{encoded, older_at, whole};

/// The `<head>` of a page. The template is `site/layout.html`.
#[derive(Debug, Serialize, Default)]
pub(super) struct Head {
    /// The whole title of the page, as browsers and search engines show it.
    title: String,
    /// The title of a link to it. Empty for the second page of a list, which nobody shares.
    link: String,
    /// `article` or `website`.
    kind: &'static str,
    site: String,
    description: String,
    canonical: String,
    picture: Option<Picture>,
    /// This page in each language that it's in, this one too, by tag.
    languages: Vec<(String, String)>,
    /// The one of them for everyone else.
    default: Option<String>,
    /// The same as [structured data](https://schema.org), as JSON that is safe in HTML.
    data: Option<String>,
    is_hidden: bool,
}

#[derive(Debug, Serialize)]
struct Picture {
    address: String,
    width: u32,
    height: u32,
    description: String,
}

impl From<Shared<'_>> for Picture {
    fn from(shared: Shared<'_>) -> Self {
        Self {
            address: whole(&shared.address),
            width: shared.width,
            height: shared.height,
            description: shared.description.to_owned(),
        }
    }
}

/// How a page is told to those who may show a link to it. The dashboard shows the same before anybody has looked.
#[derive(Debug, Serialize)]
pub struct Told {
    /// The whole title of the page.
    pub title: String,
    /// What it's about. Empty when nobody has said that, and the page has no text either.
    pub description: String,
}

impl Told {
    /// An entry. What the site is about, `of_site`, is said with its front page, also when that is a page.
    pub(super) fn entry(visitors: &Visitors<'_, LaravelStore>, shown: &Shown, site: &str, of_site: &str) -> Self {
        let title = shown.title_for_search();
        let is_of_site = visitors.is_front(&shown.post) && !of_site.is_empty();
        Self {
            title: title.map_or_else(|| format!("{} · {site}", shown.post.title), ToOwned::to_owned),
            description: shown.said_for_search().unwrap_or_else(|| {
                if is_of_site {
                    of_site.to_owned()
                } else {
                    shown.description()
                }
            }),
        }
    }

    /// The newest posts, when they are the front page.
    pub(super) fn newest(site: &str, of_site: &str) -> Self {
        Self {
            title: site.to_owned(),
            description: of_site.to_owned(),
        }
    }
}

impl Head {
    pub async fn of_entry(
        visitors: &Visitors<'_, LaravelStore>,
        shown: &Shown,
        versions: &[OtherVersion],
        site: &str,
    ) -> laravel::Result<Self> {
        let post = &shown.post;
        let own = shown.title_for_search();
        let is_front = visitors.is_front(post);
        let of_site = visitors.search().description(&post.language);
        let told = Told::entry(visitors, shown, site, of_site);
        let mut head = Self {
            title: told.title,
            link: own.unwrap_or(&post.title).to_owned(),
            kind: if is_front { "website" } else { "article" },
            site: site.to_owned(),
            description: told.description,
            canonical: whole(&encoded(&shown.address)),
            picture: shown.shared().map(Picture::from),
            is_hidden: shown.is_hidden() || visitors.search().hidden,
            ..Self::default()
        };
        if head.is_hidden {
            return Ok(head);
        }
        let others = versions.iter().filter(|other| !other.is_hidden);
        let others = others.map(|other| (other.language.clone(), whole(&encoded(&other.address))));
        head.speak(
            visitors,
            [(post.language.clone(), head.canonical.clone())]
                .into_iter()
                .chain(others),
        );
        let front = whole(&encoded(&visitors.front(&post.language).unwrap_or_else(|| "/".into())));
        // A page is about something that lasts. Of the rest, only a post is surely an article.
        let is_post = post.post_type == "post";
        let mut about = json!({
            "@type": if is_post { "Article" } else { "WebPage" },
            "url": head.canonical,
            "inLanguage": post.language.as_str(),
            "dateModified": time(shown.changed),
            "isPartOf": { "@type": "WebSite", "name": site, "url": front },
        });
        about[if is_post { "headline" } else { "name" }] = json!(head.link);
        if let Some(at) = post.published_at {
            about["datePublished"] = time(at);
        }
        if !head.description.is_empty() {
            about["description"] = json!(head.description);
        }
        if let Some(picture) = &head.picture {
            about["image"] = json!({
                "@type": "ImageObject", "url": picture.address, "width": picture.width, "height": picture.height,
            });
        }
        let mut all = vec![about];
        if is_front {
            all.push(of_the_site(site, &head.canonical, &post.language, of_site));
        }
        let above = visitors.above(shown).await?;
        if !above.is_empty() {
            let mut steps = vec![(site.to_owned(), front)];
            steps.extend(
                above
                    .into_iter()
                    .map(|page| (page.title, whole(&encoded(&page.address)))),
            );
            steps.push((post.title.clone(), head.canonical.clone()));
            let step = |(index, (name, item)): (usize, (String, String))| json!({ "@type": "ListItem", "position": index + 1, "name": name, "item": item });
            all.push(json!({
                "@type": "BreadcrumbList",
                "itemListElement": steps.into_iter().enumerate().map(step).collect::<Json>(),
            }));
        }
        head.data = Some(safe(&json!({ "@context": "https://schema.org", "@graph": all })));
        Ok(head)
    }

    /// The newest posts, at the front or at an address of their own, or the older ones from `older` on. `name` is what the
    /// list is called.
    pub async fn of_newest(
        visitors: &Visitors<'_, LaravelStore>,
        tag: &LanguageTag,
        posts: &[Shown],
        older: Option<&str>,
        (site, name): (&str, &str),
    ) -> laravel::Result<Self> {
        let is_front = visitors.front_page(tag).is_none();
        let front = whole(&encoded(&visitors.front(tag).unwrap_or_else(|| "/".into())));
        let told = if is_front {
            Told::newest(site, visitors.search().description(tag))
        } else {
            Told {
                title: format!("{name} · {site}"),
                description: String::new(),
            }
        };
        let mut head = Self {
            title: told.title,
            kind: "website",
            site: site.to_owned(),
            canonical: whole(&encoded(&visitors.posts(tag).unwrap_or_else(|| "/".into()))),
            is_hidden: visitors.search().hidden,
            ..Self::default()
        };
        if let Some(older) = older {
            head.canonical = older_at(&head.canonical, older);
            return Ok(head);
        }
        head.link = if is_front { site } else { name }.to_owned();
        head.description = told.description;
        // The first picture that somebody sees there.
        head.picture = posts
            .iter()
            .filter(|shown| !shown.is_hidden())
            .find_map(Shown::shared)
            .map(Picture::from);
        if head.is_hidden {
            return Ok(head);
        }
        if visitors.has_languages() {
            let lists = visitors.lists().await?.into_iter();
            head.speak(visitors, lists.map(|(tag, address)| (tag, whole(&encoded(&address)))));
        }
        let mut about = if is_front {
            of_the_site(site, &front, tag, &head.description)
        } else {
            json!({
                "@type": "CollectionPage", "name": name, "url": head.canonical, "inLanguage": tag.as_str(),
                "isPartOf": { "@type": "WebSite", "name": site, "url": front },
            })
        };
        about["@context"] = "https://schema.org".into();
        head.data = Some(safe(&about));
        Ok(head)
    }

    fn speak(&mut self, visitors: &Visitors<'_, LaravelStore>, versions: impl Iterator<Item = (LanguageTag, String)>) {
        let versions: Vec<_> = versions.collect();
        self.default = visitors.default_of(&versions).cloned();
        if self.default.is_some() {
            let tagged = versions.into_iter();
            self.languages = tagged
                .map(|(tag, address)| (tag.as_str().to_owned(), address))
                .collect();
        }
    }
}

/// The site itself, as its front page says it.
fn of_the_site(name: &str, front: &str, tag: &LanguageTag, description: &str) -> Json {
    let mut site = json!({ "@type": "WebSite", "name": name, "url": front, "inLanguage": tag.as_str() });
    if !description.is_empty() {
        site["description"] = json!(description);
    }
    site
}

/// A moment, as programs write it.
pub(super) fn time(at: Timestamp) -> Json {
    laravel::time::Timestamp::from_millisecond(at.unix_millis()).map_or(Json::Null, |at| at.to_string().into())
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

    use super::safe;

    #[test]
    fn what_somebody_writes_stays_inside_its_text() {
        let json = json!({ "name": "</script><!-- <script>&amp; \"\\ \u{2028}\u{2029} æ" });
        let text = safe(&json);
        assert!(!text.contains(['<', '>', '&', '\u{2028}', '\u{2029}']), "{text}");
        assert_eq!(serde_json::from_str::<Json>(&text).unwrap(), json);
    }
}
