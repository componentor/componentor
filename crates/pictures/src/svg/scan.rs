//! A quick look at the text of a drawing before the real parser gets it. It finds what must never reach the parser:
//! document types that define anything, and so many parts, attributes or names, or parts so deep in each other, that
//! reading them would take the server's time or memory.

use std::borrow::Cow;
use std::ops::Range;

use crate::refused::Found;

/// The most elements in a file. A detailed map has tens of thousands.
const MOST_ELEMENTS: u32 = 100_000;
/// The most attributes of one element. Checking them against each other takes the square of this.
const MOST_ATTRIBUTES: u32 = 250;
/// The most attributes in a file. The parser keeps about 80 bytes for each.
const MOST_IN_ALL: u32 = 500_000;
/// The most notes, instructions and the like, which the parser keeps too.
const MOST_NOTES: u32 = 100_000;
/// The most names for other kinds of elements (`xmlns:…`) that count at one place. Programs write a handful.
const MOST_NAMES: u32 = 100;
/// All of these, for each element that has one of its own: the parser gives it a list of those around it as well.
const MOST_NAMES_IN_ALL: u32 = 1_000_000;
/// Drawing programs rarely get past 30.
const DEEPEST: usize = 100;

/// The text of a file, or none when it isn't text. XML is UTF-8, or UTF-16 with a mark at the beginning.
pub fn text(file: &[u8]) -> Option<Cow<'_, str>> {
    let wide = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|two| read(*two)).collect();
        String::from_utf16(&units).ok().map(Cow::Owned)
    };
    match file {
        [0xef, 0xbb, 0xbf, rest @ ..] => std::str::from_utf8(rest).ok().map(Cow::Borrowed),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => std::str::from_utf8(file).ok().map(Cow::Borrowed),
    }
}

/// Whether a file's first element is `svg`. It can still be broken or hostile.
pub fn is_drawing(file: &[u8]) -> bool {
    let owned;
    let mut rest = match file {
        [0xef, 0xbb, 0xbf, rest @ ..] => rest,
        [0xff, 0xfe, ..] | [0xfe, 0xff, ..] => {
            let Some(text) = text(file) else { return false };
            owned = text;
            owned.as_bytes()
        }
        _ => file,
    };
    let after = |rest: &'_ [u8], end: &[u8]| rest.windows(end.len()).position(|part| part == end);
    loop {
        rest = rest.trim_ascii_start();
        let end: &[u8] = if rest.starts_with(b"<?") {
            b"?>"
        } else if rest.starts_with(b"<!--") {
            b"-->"
        } else {
            break;
        };
        let Some(at) = after(rest, end) else { return false };
        rest = &rest[at + end.len()..];
    }
    let name = match rest {
        [b'<', b'!', rest @ ..] if rest.len() > 8 && rest[..7].eq_ignore_ascii_case(b"doctype") => {
            rest[7..].trim_ascii_start()
        }
        [b'<', rest @ ..] => rest,
        _ => return false,
    };
    let end = name
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/' | b'['))
        .unwrap_or(name.len());
    let name = &name[..end];
    name == b"svg" || name.ends_with(b":svg")
}

/// Something that isn't allowed, and where in the text.
pub type Danger = (Found, usize);

/// The text for the parser. A document type that only names the standard is replaced by spaces, so everything else
/// keeps its place and its line. The parser refuses every document type, so one that was missed here is an error there.
pub fn checked(text: &str) -> Result<Cow<'_, str>, Danger> {
    let Some(document_type) = scan(text)? else {
        return Ok(Cow::Borrowed(text));
    };
    let mut text = text.to_owned();
    let blank: String = text[document_type.clone()]
        .bytes()
        .map(|byte| if byte == b'\n' { '\n' } else { ' ' })
        .collect();
    text.replace_range(document_type, &blank);
    Ok(Cow::Owned(text))
}

/// Where the harmless document type is, if there is one.
///
/// A text that isn't XML gives no danger: the parser then says that it's broken.
fn scan(text: &str) -> Result<Option<Range<usize>>, Danger> {
    let mut document_type = None;
    walk(text, &mut document_type).map_or(Ok(document_type), Err)
}

fn walk(text: &str, document_type: &mut Option<Range<usize>>) -> Option<Danger> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let (mut elements, mut attributes, mut notes, mut names) = (0_u32, 0_u32, 0_u32, 0_u32);
    // For each element that is open, how many names count in it.
    let mut open: Vec<u32> = Vec::new();
    while let Some(next) = text[at..].find('<') {
        let start = at + next;
        let rest = &text[start..];
        if rest[1..].starts_with(['!', '?']) {
            notes += 1;
            if notes > MOST_NOTES {
                return Some((Found::TooMuch, start));
            }
        }
        let end = if let Some(comment) = rest.strip_prefix("<!--") {
            comment.find("-->")? + 7
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>")? + 3
        } else if rest.starts_with("<!") {
            // One at most, and before the drawing begins.
            if document_type.is_some() || elements > 0 {
                return Some((Found::DocumentType, start));
            }
            match harmless_document_type(rest) {
                Ok(length) => {
                    *document_type = Some(start..start + length);
                    length
                }
                Err((found, place)) => return Some((found, start + place)),
            }
        } else if rest.starts_with("<?") {
            if rest.starts_with("<?xml-stylesheet") {
                return Some((Found::External, start));
            }
            rest.find("?>")? + 2
        } else if rest.starts_with("</") {
            open.pop();
            rest.find('>')? + 1
        } else {
            let tag = tag(&bytes[start..])?;
            elements += 1;
            attributes += tag.attributes;
            let around = open.last().copied().unwrap_or_default();
            // None can be more than `MOST_NAMES` and one tag, so these don't overflow.
            let here = around + tag.names;
            if tag.names > 0 {
                names += here;
            }
            if tag.attributes > MOST_ATTRIBUTES
                || elements > MOST_ELEMENTS
                || attributes > MOST_IN_ALL
                || here > MOST_NAMES
                || names > MOST_NAMES_IN_ALL
            {
                return Some((Found::TooMuch, start));
            }
            if bytes[start + tag.length - 2] != b'/' {
                open.push(here);
                if open.len() > DEEPEST {
                    return Some((Found::TooDeep, start));
                }
            }
            tag.length
        };
        at = start + end;
    }
    None
}

/// The length of a document type that only names the drawing and the standard it follows, as many programs write it:
/// `<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">`. The address in
/// it is never asked for anything.
///
/// Between `[` and `]` it can define entities: names that the text then unfolds into something else, which can hide a
/// script or grow without end. Only spaces and comments may be there.
fn harmless_document_type(text: &str) -> Result<usize, Danger> {
    // Everything that isn't exactly as XML writes it is refused, because others may read it in another way.
    let wrong = |rest: &str| (Found::DocumentType, text.len() - rest.len());
    let spaces = |rest: &'_ str| -> usize { rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len() };
    let quoted = |rest: &str| -> Option<usize> {
        let quote = rest.chars().next().filter(|char| matches!(char, '"' | '\''))?;
        rest[1..].find(quote).map(|end| end + 2)
    };

    let mut rest = text.strip_prefix("<!DOCTYPE").ok_or(wrong(text))?;
    let mut identifiers = 0;
    if spaces(rest) == 0 {
        return Err(wrong(rest));
    }
    rest = &rest[spaces(rest)..];
    let name = rest
        .find(|char: char| !(char.is_ascii_alphanumeric() || matches!(char, ':' | '-' | '_' | '.')))
        .unwrap_or(rest.len());
    if rest[..name] != *"svg" && !rest[..name].ends_with(":svg") {
        return Err(wrong(rest));
    }
    rest = &rest[name..];
    let after = &rest[spaces(rest)..];
    for (word, count) in [("PUBLIC", 2), ("SYSTEM", 1)] {
        if spaces(rest) > 0 && after.starts_with(word) {
            identifiers = count;
        }
    }
    if identifiers > 0 {
        rest = &after[6..];
        for _ in 0..identifiers {
            let start = spaces(rest);
            let length = quoted(&rest[start..]).filter(|_| start > 0).ok_or(wrong(rest))?;
            rest = &rest[start + length..];
        }
    }
    rest = &rest[spaces(rest)..];
    if let Some(inside) = rest.strip_prefix('[') {
        rest = &inside[spaces(inside)..];
        while let Some(comment) = rest.strip_prefix("<!--") {
            let end = comment.find("-->").ok_or(wrong(rest))?;
            rest = &comment[end + 3..];
            rest = &rest[spaces(rest)..];
        }
        let Some(after) = rest.strip_prefix(']') else {
            return Err((Found::Definitions, wrong(rest).1));
        };
        rest = &after[spaces(after)..];
    }
    let after = rest.strip_prefix('>').ok_or(wrong(rest))?;
    Ok(text.len() - after.len())
}

struct Tag {
    length: usize,
    attributes: u32,
    /// How many of them are names for other kinds of elements.
    names: u32,
}

fn tag(bytes: &[u8]) -> Option<Tag> {
    let mut quote = None;
    let (mut attributes, mut names) = (0, 0);
    for (at, byte) in bytes.iter().enumerate() {
        match (quote, byte) {
            (Some(open), byte) if open == *byte => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(*byte),
            (None, b'=') => attributes += 1,
            (None, b'>') => {
                return Some(Tag {
                    length: at + 1,
                    attributes,
                    names,
                });
            }
            (None, b'x') if bytes[at..].starts_with(b"xmlns") => names += 1,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{checked, harmless_document_type};
    use crate::refused::Found;

    const USUAL: &str =
        "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\"\n \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">";

    #[test]
    fn a_document_type_that_only_names_the_standard_is_harmless() {
        for text in [
            USUAL,
            "<!DOCTYPE svg>",
            "<!DOCTYPE\n\tsvg >",
            "<!DOCTYPE s:svg SYSTEM 'svg.dtd'>",
            "<!DOCTYPE svg SYSTEM \"a>b[<!ENTITY '\">",
            "<!DOCTYPE svg []>",
            "<!DOCTYPE svg PUBLIC 'a' 'b' [\n <!-- <!ENTITY a 'b'> ]> --> ]\n>",
        ] {
            assert_eq!(harmless_document_type(text), Ok(text.len()), "{text}");
            assert_eq!(
                harmless_document_type(&format!("{text}<svg/>]>")),
                Ok(text.len()),
                "{text}"
            );
        }
    }

    #[test]
    fn one_that_defines_anything_is_not() {
        for inside in [
            "<!ENTITY a 'b'>",
            "<!ENTITY % a 'b'>",
            "<!ENTITY a SYSTEM 'file:///etc/passwd'>",
            "<!ELEMENT svg ANY>",
            "<!ATTLIST svg onload CDATA 'alert(1)'>",
            "<!NOTATION a SYSTEM 'b'>",
            "%a;",
            "<!entity a 'b'>",
            "<![INCLUDE[<!ENTITY a 'b'>]]>",
            "<?php ?>",
            "\u{a0}",
            "<!-- --><!ENTITY a 'b'>",
            "<!--> --><!ENTITY a 'b'>",
        ] {
            let text = format!("<!DOCTYPE svg PUBLIC 'a' 'b' [ {inside} ]>");
            let (found, _) = harmless_document_type(&text).unwrap_err();
            assert_eq!(found, Found::Definitions, "{text}");
        }
    }

    #[test]
    fn one_that_is_written_in_another_way_is_not() {
        for text in [
            "<!doctype svg>",
            "<!DocType svg>",
            "<!DOCTYPEsvg>",
            "<! DOCTYPE svg>",
            "<!DOCTYPE>",
            "<!DOCTYPE html>",
            "<!DOCTYPE SVG>",
            "<!DOCTYPE svg PUBLIC>",
            "<!DOCTYPE svg PUBLIC 'a'>",
            "<!DOCTYPE svg PUBLIC 'a''b'>",
            "<!DOCTYPE svg PUBLIC 'a' 'b' 'c'>",
            "<!DOCTYPE svg PUBLIC 'a\" 'b\">",
            "<!DOCTYPE svg SYSTEM a>",
            "<!DOCTYPE svg SYSTEM 'a",
            "<!DOCTYPE svg public 'a' 'b'>",
            "<!DOCTYPE\u{a0}svg>",
            "<!DOCTYPE svg\u{0}>",
            "<!DOCTYPE svg <!-- a --> >",
            "<!DOCTYPE svg [] []>",
            "<!DOCTYPE svg [] 'a'>",
            "<!ENTITY a 'b'>",
        ] {
            let (found, _) = harmless_document_type(text).unwrap_err();
            assert_eq!(found, Found::DocumentType, "{text}");
        }
    }

    #[test]
    fn it_leaves_every_line_where_it_was() {
        let text = format!("<?xml version='1.0'?>\n{USUAL}\n<svg>å</svg>");
        let kept = checked(&text).unwrap();
        assert_eq!(kept.len(), text.len());
        assert_eq!(kept.find("<svg>"), text.find("<svg>"));
        assert_eq!(kept.matches('\n').count(), text.matches('\n').count());
        assert!(!kept.contains("DOCTYPE") && !kept.contains("w3.org"));
    }
}
