//! What a font says about itself.

use read_fonts::tables::name::NameId;
use read_fonts::types::{GlyphId, Tag};
use read_fonts::{FontRef, TableProvider as _};

use crate::{Font, Kind, Refused};

/// How often each letter is in ordinary text, in thousandths. It's between English and Norwegian, and only the average of the widths
/// comes from it.
const TEXT: [(char, f32); 27] = [
    (' ', 170.0),
    ('e', 125.0),
    ('t', 72.0),
    ('a', 62.0),
    ('n', 65.0),
    ('i', 58.0),
    ('r', 62.0),
    ('o', 55.0),
    ('s', 58.0),
    ('d', 38.0),
    ('l', 40.0),
    ('h', 30.0),
    ('g', 24.0),
    ('k', 20.0),
    ('m', 26.0),
    ('u', 20.0),
    ('v', 15.0),
    ('f', 18.0),
    ('p', 16.0),
    ('c', 14.0),
    ('b', 13.0),
    ('y', 11.0),
    ('w', 10.0),
    ('j', 4.0),
    ('x', 1.5),
    ('z', 1.0),
    ('q', 0.7),
];
/// The most letters in the name of a family.
const MAX_NAME: usize = 60;

pub(crate) fn of(bytes: &[u8]) -> Result<Font, Refused> {
    let broken = |_| Refused::Broken;
    let font = FontRef::new(bytes).map_err(broken)?;
    let head = font.head().map_err(broken)?;
    let count = font.maxp().map_err(broken)?.num_glyphs();
    let size = head.units_per_em();
    if !(16..=16_384).contains(&size) || count == 0 {
        return Err(Refused::Broken);
    }
    let part = |units: i32| {
        #[expect(clippy::cast_precision_loss, reason = "it's a few thousand")]
        let units = units as f32;
        units / f32::from(size)
    };
    every_letter(&font, count)?;

    let covers = covers(&font)?;
    let cmap = font.cmap().map_err(broken)?;
    let widths = font.hmtx().map_err(broken)?;
    let (mut width, mut of) = (0.0, 0.0);
    for (letter, often) in TEXT {
        let glyph = cmap.map_codepoint(letter).filter(|glyph| *glyph != GlyphId::NOTDEF);
        if let Some(advance) = glyph.and_then(|glyph| widths.advance(glyph)) {
            width += part(advance.into()) * often;
            of += often;
        }
    }
    let width = if of > 0.0 { width / of } else { 0.5 };

    let hhea = font.hhea().map_err(broken)?;
    let os2 = font.os2().ok();
    let own = [
        hhea.ascender().to_i16(),
        hhea.descender().to_i16(),
        hhea.line_gap().to_i16(),
    ];
    let of_text = os2
        .as_ref()
        .map(|os2| [os2.s_typo_ascender(), os2.s_typo_descender(), os2.s_typo_line_gap()]);
    let lines = of_text.filter(|_| own[..2] == [0, 0]).unwrap_or(own);

    let bold = os2.as_ref().map_or(400, |os2| os2.us_weight_class());
    // Old programs wrote 1 to 9.
    let bold = if (1..10).contains(&bold) {
        bold * 100
    } else {
        bold.clamp(1, 1000)
    };
    let slanted =
        os2.as_ref().is_some_and(|os2| os2.fs_selection().bits() & 1 != 0) || head.mac_style().bits() & 2 != 0;
    let mut found = Font {
        woff2: Vec::new(),
        family: family(&font),
        weight: (bold, bold),
        is_italic: slanted,
        slant: None,
        stretch: None,
        axes: Vec::new(),
        kind: kind(&font),
        ascent: part(lines[0].into()).clamp(0.0, 4.0),
        descent: part(-i32::from(lines[1])).clamp(0.0, 4.0),
        gap: part(lines[2].into()).clamp(0.0, 4.0),
        width: width.clamp(0.05, 4.0),
        covers,
    };
    if let Ok(fvar) = font.fvar() {
        for axis in fvar.axes().map_err(broken)? {
            let (least, most) = (axis.min_value().to_f32(), axis.max_value().to_f32());
            if least > most || !least.is_finite() || !most.is_finite() {
                return Err(Refused::Broken);
            }
            let tag = axis.axis_tag();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "it's between 1 and 1000"
            )]
            let whole = |number: f32| number.clamp(1.0, 1000.0).round() as u16;
            match &tag.to_be_bytes() {
                b"wght" => found.weight = (whole(least), whole(most)),
                b"wdth" => found.stretch = Some((least.max(1.0), most.max(1.0))),
                // A font leans to the right below zero, and CSS above it.
                b"slnt" => found.slant = Some(((-most).max(-90.0), (-least).min(90.0))),
                _ => found.axes.push((name_of(tag), least, most)),
            }
        }
    }
    Ok(found)
}

fn name_of(tag: Tag) -> String {
    let letters = tag.to_be_bytes().into_iter().filter(u8::is_ascii_alphanumeric);
    letters.map(char::from).collect()
}

/// Read each letter once, so that a font that breaks off in the middle is found here and not by visitors.
fn every_letter(font: &FontRef<'_>, count: u16) -> Result<(), Refused> {
    let Ok(glyf) = font.glyf() else {
        // Fonts of the other kind have all of them in one table.
        let is_right = font.cff().is_ok() || font.cff2().is_ok();
        return if is_right { Ok(()) } else { Err(Refused::Broken) };
    };
    let loca = font.loca(None).map_err(|_| Refused::Broken)?;
    if loca.len() < usize::from(count) || !loca.all_offsets_are_ascending() {
        return Err(Refused::Broken);
    }
    for glyph in 0..count {
        loca.get_glyf(GlyphId::from(glyph), &glyf)
            .map_err(|_| Refused::Broken)?;
    }
    Ok(())
}

fn covers(font: &FontRef<'_>) -> Result<Vec<(u32, u32)>, Refused> {
    let cmap = font.cmap().map_err(|_| Refused::Broken)?;
    let (_, _, table) = cmap.best_subtable().ok_or(Refused::Empty)?;
    let mut all: Vec<u32> = table
        .iter()
        .take(0x11_0000)
        .filter(|(letter, glyph)| *glyph != GlyphId::NOTDEF && char::from_u32(*letter).is_some())
        .map(|(letter, _)| letter)
        .collect();
    all.sort_unstable();
    all.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for letter in all {
        match ranges.last_mut() {
            Some((_, to)) if *to + 1 == letter => *to = letter,
            _ => ranges.push((letter, letter)),
        }
    }
    let says =
        |(from, to): &(u32, u32)| (*from..=*to).any(|letter| char::from_u32(letter).is_some_and(char::is_alphanumeric));
    if !ranges.iter().any(says) {
        return Err(Refused::Empty);
    }
    Ok(ranges)
}

/// What the family is called, in English when the file says it in several languages. The name of the family for programs that know
/// more than four styles in one comes first.
fn family(font: &FontRef<'_>) -> Option<String> {
    let names = font.name().ok()?;
    let data = names.string_data();
    let mut found: Vec<(u8, String)> = Vec::new();
    for record in names.name_record() {
        let of = match record.name_id() {
            NameId::TYPOGRAPHIC_FAMILY_NAME => 0,
            NameId::FAMILY_NAME => 2,
            _ => continue,
        };
        // English for Windows, and the only language that a Mac and all the others are asked for.
        let is_english = matches!((record.platform_id(), record.language_id()), (3, 0x409) | (0 | 1, 0));
        let Ok(name) = record.string(data) else { continue };
        let name: String = name.chars().filter(|letter| !letter.is_control()).collect();
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if !name.is_empty() && !name.contains(['<', '>', '"', '\\', '{', '}', ';']) {
            found.push((of + u8::from(!is_english), name.chars().take(MAX_NAME).collect()));
        }
    }
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().next().map(|(_, name)| name)
}

fn kind(font: &FontRef<'_>) -> Kind {
    if font.post().is_ok_and(|post| post.is_fixed_pitch() != 0) {
        return Kind::Mono;
    }
    let name = family(font).unwrap_or_default().to_lowercase();
    let os2 = font.os2().ok();
    let looks = os2.as_ref().map(|os2| os2.panose_10().to_vec()).unwrap_or_default();
    let class = os2.as_ref().map_or(0, |os2| os2.s_family_class() >> 8);
    match looks.as_slice() {
        [2, _, _, 9, ..] => return Kind::Mono,
        [2, 2..=10, ..] => return Kind::Serif,
        [2, 11..=15, ..] => return Kind::Sans,
        _ => {}
    }
    match class {
        1..=5 | 7 => Kind::Serif,
        8 => Kind::Sans,
        _ if name.contains("mono") => Kind::Mono,
        _ if name.contains("serif") && !name.contains("sans") => Kind::Serif,
        _ => Kind::Sans,
    }
}
