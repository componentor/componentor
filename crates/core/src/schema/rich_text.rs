//! A text with formatting as the value of a field (record 0015, decision 33).
//!
//! It's a small page: paragraphs, headings, lists and quotes, with the elements and the checks that the main text has. So nothing
//! in it can be a script or anything else that visitors shouldn't get, and it's written, compared and shown by the same code.
//!
//! ```json
//! { "_text": [ { "id": "k3v9x2m7qa", "type": "core/paragraph", "version": 1, "props": { "text": "Bring a coat" } } ] }
//! ```
//!
//! No field can be called [`TEXT`], because names start with a letter. So it's known for what it is without its definition.

use std::cell::Cell;

use serde_json::{Map, Value as Json, json};

use crate::Result;
use crate::page::{BlockId, Edit, Element, Elements, FORMAT, Page, Text, together};
use crate::ports::Rng;

/// What holds the elements of the text.
pub const TEXT: &str = "_text";

/// Whether an object is a text with formatting.
pub fn is_one(value: &Map<String, Json>) -> bool {
    value.get(TEXT).is_some_and(Json::is_array)
}

/// The text as a page. `None` when it's something else.
pub fn page(value: &Json) -> Option<Page> {
    let root = value.as_object()?.get(TEXT)?;
    Page::from_json(&json!({ "format": FORMAT, "root": root }), &Elements::of_text()).ok()
}

fn stored(page: &Page) -> Json {
    json!({ TEXT: page.to_json()["root"].take() })
}

/// A text that somebody sends, in the form to store: its elements, the [text of a page](Page::from_text), or plain text, where an
/// empty line begins a new paragraph. `None` when nothing is in it. What is the same as in `was`, the text from before, keeps
/// its ids.
///
/// # Errors
///
/// Returns what is wrong, as the end of a sentence.
pub fn read(value: &Json, was: Option<&Json>) -> std::result::Result<Option<Json>, String> {
    let elements = Elements::of_text();
    let page = match value {
        Json::String(text) if text.trim().is_empty() => return Ok(None),
        Json::String(text) if is_markup(text) => {
            let was = was.and_then(page).unwrap_or_else(|| Page::empty(elements));
            was.edited_as_text(&was, text, &Counted::of(text))
                .map(|edited| edited.page)
        }
        Json::String(text) => Page::from_new_json(&json!({ "root": paragraphs(text) }), &elements, &Counted::of(text)),
        Json::Object(object) if object.len() == 1 && is_one(object) => {
            let seed = Counted::of(&object[TEXT].to_string());
            Page::from_new_json(&json!({ "root": object[TEXT] }), &elements, &seed)
        }
        _ => {
            return Err(format!(
                "must be text, such as `Plain words` or `<paragraph>Some <b>bold</b> words</paragraph>`, not {}",
                super::describe(value)
            ));
        }
    };
    let page = page.map_err(|error| format!("isn't right: {error}"))?;
    if page.elements().any(Element::has_style) {
        return Err("has the look of the page that it's on, so nothing in it has a `style`".into());
    }
    let is_empty = page
        .elements()
        .all(|element| element.text().is_none_or(|text| text.as_str().trim().is_empty()));
    Ok((!is_empty).then(|| stored(&page)))
}

fn is_markup(text: &str) -> bool {
    let after = text.trim_start().strip_prefix('<');
    after.is_some_and(|rest| rest.starts_with(|letter: char| letter.is_ascii_lowercase()))
}

fn paragraphs(text: &str) -> Json {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut all = vec![String::new()];
    for line in text.lines().map(str::trim_end) {
        let last = all.last_mut();
        match last {
            Some(last) if line.is_empty() && !last.is_empty() => all.push(String::new()),
            Some(last) if !line.is_empty() => {
                if !last.is_empty() {
                    last.push('\n');
                }
                last.push_str(line);
            }
            _ => {}
        }
    }
    all.iter()
        .filter(|text| !text.is_empty())
        .map(|text| json!({ "type": "core/paragraph", "props": { "text": text } }))
        .collect()
}

/// What a text with formatting says, without its look. `None` when the value is something else.
#[must_use]
pub fn plain(value: &Json) -> Option<String> {
    page(value).map(|page| page.to_plain_text())
}

/// Every text with formatting in `value` as [text](Page::to_text), for those who read words better than elements.
pub fn as_words(value: &mut Json) {
    if let Some(page) = page(value) {
        *value = page.to_text(false).into();
        return;
    }
    match value {
        Json::Object(object) => object.values_mut().for_each(as_words),
        Json::Array(list) => list.iter_mut().for_each(as_words),
        _ => {}
    }
}

/// What two made of the same text, when both can be. In one paragraph, what each of them wrote is put together word by word.
pub fn both(seen: &Json, mine: &Json, theirs: &Json) -> Option<Json> {
    let read = |value: &Json| match value {
        Json::Null => Some(Page::empty(Elements::of_text())),
        value => page(value),
    };
    let (seen, mut mine, mut theirs) = (read(seen)?, read(mine)?, read(theirs)?);
    // A paragraph that both have written in says what both wrote, and is no change of either any more.
    let written: Vec<_> = seen
        .elements()
        .filter_map(|was| {
            let texts = [was.text()?, mine.get(was.id())?.text()?, theirs.get(was.id())?.text()?];
            let [was_text, my, their] = &texts;
            let is_both = my != was_text && their != was_text && my != their;
            is_both.then(|| together(was_text, my, their).map(|text| (was.id(), text)))
        })
        .collect::<Option<_>>()?;
    let says = |(block, text): &(BlockId, Text)| Edit::ReplaceText {
        block: *block,
        text: text.as_str().to_owned(),
        marks: text.marks().to_vec(),
    };
    let written: Vec<_> = written.iter().map(says).collect();
    if !written.is_empty() {
        // Nothing in it is new, so it needs no ids.
        let seed = Counted::of("");
        mine = mine.edited(&written, &seed).ok()?.page;
        theirs = theirs.edited(&written, &seed).ok()?.page;
    }
    let page = theirs.revert(&mine, &seen).ok()?.ok()?;
    Some(if page.is_empty() { Json::Null } else { stored(&page) })
}

/// The same numbers for the same text, for the ids in it. Two elements only have to differ in one text.
struct Counted(Cell<u64>);

impl Counted {
    fn of(text: &str) -> Self {
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        Self(Cell::new(hash))
    }
}

impl Rng for Counted {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        for bytes in buffer.chunks_mut(8) {
            let next = self.0.get().wrapping_add(0x9e37_79b9_7f4a_7c15);
            self.0.set(next);
            let mixed = (next ^ (next >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            bytes.copy_from_slice(&(mixed ^ (mixed >> 31)).to_le_bytes()[..bytes.len()]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{TEXT, as_words, both, page, read};

    fn markup(value: &Json) -> String {
        page(value).unwrap().to_text(false)
    }

    fn text(from: &str) -> Json {
        read(&from.into(), None).unwrap().unwrap()
    }

    #[test]
    fn it_can_be_sent_in_three_ways() {
        let words = text("Bring a <coat>\r\nand boots\n\n\nThen walk\n");
        assert_eq!(
            markup(&words),
            "<paragraph>Bring a &lt;coat&gt;<br>and boots</paragraph>\n<paragraph>Then walk</paragraph>\n"
        );
        let written = text("<heading level=\"2\">Day <b>one</b></heading><list><list-item>Bread</list-item></list>");
        assert_eq!(
            read(&written, None).unwrap().unwrap(),
            written,
            "what is stored stays as it is"
        );
        assert_eq!(text(&markup(&written))[TEXT].as_array().unwrap().len(), 2);
        assert_eq!(
            words,
            text("Bring a <coat>\r\nand boots\n\n\nThen walk\n"),
            "the ids are the same each time"
        );
        for nothing in [
            json!(""),
            json!(" \n "),
            json!("<paragraph></paragraph>"),
            json!({ TEXT: [] }),
        ] {
            assert_eq!(read(&nothing, None), Ok(None), "{nothing}");
        }
    }

    #[test]
    fn nothing_but_text_gets_in() {
        let refused = [
            json!("<script>alert(1)</script>"),
            json!("<paragraph onclick=\"x\">A</paragraph>"),
            json!("<paragraph><a href=\"javascript:alert(1)\">A</a></paragraph>"),
            json!("<paragraph style=\"color: color.brand\">A</paragraph>"),
            json!("<section><paragraph>A</paragraph></section>"),
            json!("<divider/>"),
            json!({ TEXT: [{ "type": "core/video", "props": {} }] }),
            json!({ TEXT: [{ "type": "acme/note", "props": {} }] }),
            json!({ TEXT: [], "more": 1 }),
            json!({ TEXT: "A" }),
            json!(5),
            json!(["A"]),
        ];
        for value in refused {
            assert!(read(&value, None).is_err(), "{value}");
        }
    }

    #[test]
    fn what_stays_the_same_keeps_its_ids() {
        let was = text("One\n\nTwo\n\nThree");
        let now = read(
            &"<paragraph>One</paragraph><paragraph>Three</paragraph>".into(),
            Some(&was),
        );
        let now = now.unwrap().unwrap();
        assert_eq!(now[TEXT][0], was[TEXT][0]);
        assert_eq!(now[TEXT][1], was[TEXT][2]);
    }

    #[test]
    fn two_people_can_write_in_the_same_text() {
        let was = text("The bread is warm\n\nCome early");
        let says = |index: usize, words: &str| {
            let mut value = was.clone();
            value[TEXT][index]["props"]["text"] = words.into();
            value
        };
        let made = |mine: &Json, theirs: &Json| both(&was, mine, theirs).map(|value| markup(&value));
        let lines = |one: &str, other: &str| {
            Some(format!(
                "<paragraph>{one}</paragraph>\n<paragraph>{other}</paragraph>\n"
            ))
        };
        assert_eq!(
            made(&says(0, "The bread is hot"), &says(1, "Come late")),
            lines("The bread is hot", "Come late")
        );
        assert_eq!(
            made(&says(0, "The dark bread is warm"), &says(0, "The bread is warm today")),
            lines("The dark bread is warm today", "Come early")
        );
        assert_eq!(made(&says(0, "The bread is hot"), &says(0, "The bread is cold")), None);
        assert_eq!(
            made(&Json::Null, &says(0, "The bread is cold")),
            None,
            "nobody has seen that"
        );
        assert_eq!(
            both(&Json::Null, &text("One"), &text("Two")).map(|value| markup(&value).lines().count()),
            Some(2)
        );
    }

    #[test]
    fn a_tool_reads_it_as_words() {
        let mut fields = json!({ "days": [{ "_id": "aaaaaaaaaa", "notes": text("A <b>") }], "price": 5 });
        as_words(&mut fields);
        assert_eq!(
            fields,
            json!({ "days": [{ "_id": "aaaaaaaaaa", "notes": "<paragraph>A &lt;b&gt;</paragraph>\n" }], "price": 5 })
        );
    }
}
