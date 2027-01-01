//! What has to be shown again when a page has changed, for whoever has it on a screen.
//!
//! Only the outermost elements that look different are in it, so a change in a long page is a small one on the screen
//! too. What is shown is always made by the [renderer](super::render) that visitors get their pages from.

use serde_json::{Value as Json, json};

use super::element::{ENTRIES, ROWS, SECTION};
use super::{BlockId, Element, Look, Page};

/// The way from one page on a screen to the next.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Patch {
    /// The elements on the page itself, in their order, when that is new. Those that aren't in it are gone.
    pub order: Option<Vec<BlockId>>,
    /// The elements to show again, with their HTML.
    pub changed: Vec<(BlockId, String)>,
}

impl Patch {
    /// For a script that changes what is on the screen.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let order = self.order.as_ref();
        json!({
            "order": order.map(|order| order.iter().map(BlockId::as_str).collect::<Vec<_>>()),
            "changed": self.changed.iter().map(|(id, html)| json!([id.as_str(), html])).collect::<Json>(),
        })
    }
}

impl Page {
    /// What to show again when `was` is on the screen, and this page is to be. `None` when all of it has to be: something
    /// on it has no box of its own on the screen, because the site doesn't have that element.
    #[must_use]
    pub fn patch_from(&self, was: &Self, look: &Look<'_>) -> Option<Patch> {
        if self.elements().chain(was.elements()).any(|element| !element.is_known()) {
            return None;
        }
        let mut changed = Vec::new();
        let is_same_order = has_same_order(&was.root, &self.root);
        for element in &self.root {
            match was.root.iter().find(|other| other.id == element.id) {
                Some(other) => compare(other, element, None, &mut changed),
                None => changed.push((element, None)),
            }
        }
        // The first picture of a page is fetched before the others. On a screen that shows the page already, none is.
        let look = Look {
            first_at_once: false,
            ..*look
        };
        Some(Patch {
            order: (!is_same_order).then(|| self.root.iter().map(|element| element.id).collect()),
            changed: changed
                .into_iter()
                .map(|(element, around)| (element.id, element.to_html(around, &look)))
                .collect(),
        })
    }
}

fn has_same_order(was: &[Element], now: &[Element]) -> bool {
    was.len() == now.len() && was.iter().zip(now).all(|(was, now)| was.id == now.id)
}

/// Whether the same lists can hide both, and ask for the same. What each of them says depends on all of them.
fn can_hide_alike(was: &Element, now: &Element) -> bool {
    let (was, now) = (was.hiding_lists(), now.hiding_lists());
    was.len() == now.len()
        && was
            .iter()
            .zip(&now)
            .all(|(was, now)| (was.id, &was.props) == (now.id, &now.props))
}

/// An element to show again, and what it's in: that can say how it looks.
type Changed<'a> = (&'a Element, Option<&'a Element>);

fn compare<'a>(was: &Element, now: &'a Element, around: Option<&'a Element>, changed: &mut Vec<Changed<'a>>) {
    let is_same_box = (&was.ty, was.version, &was.props, &was.style) == (&now.ty, now.version, &now.props, &now.style)
        && was.slots.len() == now.slots.len()
        && was
            .slots
            .iter()
            .zip(&now.slots)
            .all(|((was_name, was), (name, now))| was_name == name && has_same_order(was, now));
    if !is_same_box || (now.ty == SECTION && !can_hide_alike(was, now)) {
        changed.push((now, around));
        return;
    }
    if [ENTRIES, ROWS].contains(&now.ty.as_str()) {
        // What is in it is there once for each entry or row.
        if was != now {
            changed.push((now, around));
        }
        return;
    }
    for (was, child) in was.children().zip(now.children()) {
        compare(was, child, Some(now), changed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{Elements, Pictures};

    fn page(root: &Json) -> Page {
        Page::from_json(&json!({ "format": 1, "root": root }), &Elements::built_in()).unwrap()
    }

    fn text(id: &str, text: &str) -> Json {
        json!({ "id": id, "type": "core/paragraph", "version": 1, "props": { "text": text } })
    }

    fn section(id: &str, inside: &[Json]) -> Json {
        json!({ "id": id, "type": "core/section", "version": 1, "slots": { "default": inside } })
    }

    fn patch(was: &Json, now: &Json) -> Patch {
        let pictures = Pictures::default();
        let look = Look {
            ids: true,
            ..Look::plain(&pictures)
        };
        page(now).patch_from(&page(was), &look).unwrap()
    }

    #[test]
    fn only_the_outermost_that_changed_is_shown_again() {
        let was = json!([
            section("ssssssssss", &[text("aaaaaaaaaa", "Rye"), text("bbbbbbbbbb", "Oats")]),
            text("cccccccccc", "End")
        ]);
        assert_eq!(patch(&was, &was), Patch::default());

        let now = json!([
            section("ssssssssss", &[text("aaaaaaaaaa", "Rye"), text("bbbbbbbbbb", "Wheat")]),
            text("cccccccccc", "End")
        ]);
        let found = patch(&was, &now);
        assert_eq!(found.order, None);
        assert_eq!(found.changed.len(), 1);
        assert_eq!(found.changed[0].0.as_str(), "bbbbbbbbbb");
        assert!(found.changed[0].1.contains("Wheat") && !found.changed[0].1.contains("Rye"));

        // Another order inside something is a change of that.
        let now = json!([
            section("ssssssssss", &[text("bbbbbbbbbb", "Oats"), text("aaaaaaaaaa", "Rye")]),
            text("cccccccccc", "End")
        ]);
        let found = patch(&was, &now);
        assert_eq!(
            found.changed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            ["ssssssssss"]
        );

        // What lists say about the section around them is about all of it.
        let list = |hides: bool, says: &str| {
            json!([section(
                "ssssssssss",
                &[
                    text("aaaaaaaaaa", "Rye"),
                    json!({
                        "id": "llllllllll", "type": "core/entries", "version": 1, "props": { "hide-section": hides },
                        "slots": { "default": [text("bbbbbbbbbb", says)] },
                    })
                ]
            )])
        };
        let found = patch(&list(false, "Oats"), &list(true, "Oats"));
        assert!(
            found.changed[0].0.as_str() == "ssssssssss" && found.changed[0].1.contains("see this section now"),
            "{found:?}"
        );
        assert_eq!(
            patch(&list(true, "Oats"), &list(true, "Wheat")).changed[0].0.as_str(),
            "llllllllll"
        );

        // On the page itself, only what is new is made.
        let now = json!([text("dddddddddd", "New"), text("cccccccccc", "End")]);
        let found = patch(&was, &now).to_json();
        assert_eq!(found["order"], json!(["dddddddddd", "cccccccccc"]));
        assert_eq!(found["changed"].as_array().unwrap().len(), 1);
    }

    /// A point has the icon of its list and a part has the heading of its accordion, also when only that one is shown again.
    #[test]
    fn what_is_around_an_element_still_says_how_it_looks() {
        let list = |says: &str| {
            json!([{
                "id": "llllllllll", "type": "core/list", "version": 1, "style": { "base": { "bullet": "check" } },
                "slots": { "default": [{ "id": "pppppppppp", "type": "core/list-item", "version": 1, "props": { "text": says } }] },
            }])
        };
        let accordion = |says: &str| {
            json!([{
                "id": "llllllllll", "type": "core/accordion", "version": 1, "props": { "level": 4 },
                "slots": { "default": [{ "id": "pppppppppp", "type": "core/accordion-item", "version": 1, "props": { "text": says } }] },
            }])
        };
        for (was, now, part) in [
            (list("Rye"), list("Oats"), "</svg><span data-words>Oats"),
            (accordion("Rye"), accordion("Oats"), "<h4 class=\"title\"><span>Oats"),
        ] {
            let found = patch(&was, &now).changed;
            assert_eq!((found.len(), found[0].0.as_str()), (1, "pppppppppp"));
            assert!(found[0].1.contains(part), "{found:?}");
            let pictures = Pictures::default();
            let look = Look {
                ids: true,
                ..Look::plain(&pictures)
            };
            assert!(
                page(&now).to_html(&look).contains(&found[0].1),
                "the same as on the whole page"
            );
        }
    }

    #[test]
    fn an_element_that_nobody_knows_means_all_of_it() {
        let pictures = Pictures::default();
        let strange = page(&json!([{ "id": "aaaaaaaaaa", "type": "acme/note", "version": 1 }]));
        assert_eq!(strange.patch_from(&Page::default(), &Look::plain(&pictures)), None);
    }
}
