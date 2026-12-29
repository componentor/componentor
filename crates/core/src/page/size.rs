//! How many bytes a page takes as JSON. Every page that is read is measured, so this makes neither the JSON nor its
//! text.

use std::io;

use serde_json::{Map, Value as Json, to_writer};

use super::{Element, FORMAT, Page};

/// Counts what is written to it.
struct Bytes(usize);

impl io::Write for Bytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The same of one element with what is in it.
pub(super) fn of_one(element: &Element) -> usize {
    of_element(element)
}

/// The length of the text of [`Page::to_json`].
pub(super) fn of(page: &Page) -> usize {
    format!(r#"{{"format":{FORMAT},"root":}}"#).len() + of_list(&page.root)
}

fn of_list(elements: &[Element]) -> usize {
    let commas = elements.len().saturating_sub(1);
    "[]".len() + commas + elements.iter().map(of_element).sum::<usize>()
}

fn of_element(element: &Element) -> usize {
    let version = element.version.checked_ilog10().unwrap_or(0) as usize + 1;
    let mut bytes = r#"{"id":"","type":,"version":,"props":}"#.len()
        + element.id.as_str().len()
        + of_text(&element.ty)
        + version
        + of_map(&element.props);
    if !element.style.is_empty() {
        bytes += r#","style":"#.len() + of_map(&element.style);
    }
    if !element.slots.is_empty() {
        let slots = element.slots.iter();
        let inside = slots.map(|(name, inside)| of_text(name) + ":".len() + of_list(inside));
        bytes += r#","slots":{}"#.len() + inside.sum::<usize>() + element.slots.len() - 1;
    }
    bytes
}

fn of_text(text: &str) -> usize {
    let mut bytes = Bytes(0);
    // Counting doesn't fail, and neither does writing a text.
    let _ = to_writer(&mut bytes, text);
    bytes.0
}

fn of_map(map: &Map<String, Json>) -> usize {
    let mut bytes = Bytes(0);
    // The same: its keys are texts.
    let _ = to_writer(&mut bytes, map);
    bytes.0
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_page_is_as_long_as_its_json() {
        let paragraph = |id: &str, text: &str| json!({ "id": id, "type": "core/paragraph", "version": 1, "props": { "text": text } });
        let list = json!({ "id": "listlistli", "type": "core/list", "version": 1, "props": { "ordered": true },
            "slots": { "default": [
                { "id": "itemitemit", "type": "core/list-item", "version": 1,
                  "props": { "text": "Bl\u{e5}b\u{e6}r", "marks": [{ "type": "bold", "from": 0, "to": 3 }] } },
                { "id": "itemitemi2", "type": "core/list-item", "version": 1, "props": { "text": "" } },
            ] } });
        let unknown = json!({ "id": "unknownone", "type": "other/thing", "version": 1200, "props": { "n": 1.5 },
            "style": { "color": "red" },
            "slots": { "a \"slot\"": [paragraph("paragraph3", "\t\"")], "b": [paragraph("paragraph4", "4")] } });
        let pages = [
            json!([]),
            json!([paragraph("paragraph1", "\"Fresh\"\n\\ \u{1f35e}")]),
            json!([paragraph("paragraph1", "one"), list, unknown]),
        ];
        for root in pages {
            let page = super::super::tests::stored(&json!({ "format": FORMAT, "root": root })).unwrap();
            assert_eq!(of(&page), page.to_json().to_string().len(), "{root}");
        }
    }
}
