//! The tables of a font, and which of them visitors get.

use crate::Refused;

/// The tables that browsers draw text with.
const KEPT: [&[u8; 4]; 40] = [
    b"BASE", b"CFF ", b"CFF2", b"COLR", b"CPAL", b"GDEF", b"GPOS", b"GSUB", b"HVAR", b"JSTF", b"MATH", b"MVAR",
    b"OS/2", b"STAT", b"VDMX", b"VORG", b"VVAR", b"avar", b"cmap", b"cvar", b"cvt ", b"fpgm", b"fvar", b"gasp",
    b"glyf", b"gvar", b"hdmx", b"head", b"hhea", b"hmtx", b"kern", b"loca", b"maxp", b"name", b"post", b"prep",
    b"vhea", b"vmtx", b"LTSH", b"meta",
];
/// Those that every font has.
const NEEDED: [&[u8; 4]; 5] = [b"cmap", b"head", b"hhea", b"hmtx", b"maxp"];

pub(crate) struct Cleaned {
    pub bytes: Vec<u8>,
    /// Whether nothing was taken away.
    pub is_whole: bool,
}

fn sum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0_u32, |sum, chunk| {
        let mut four = [0; 4];
        four[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(four))
    })
}

/// The font with only the tables that are needed, each in a place of its own.
pub(crate) fn cleaned(font: &[u8]) -> Result<Cleaned, Refused> {
    let short = |at: usize| {
        let two = font.get(at..at + 2)?.try_into().ok()?;
        Some(u16::from_be_bytes(two))
    };
    let long = |at: usize| {
        let four = font.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(four)).ok()
    };
    let count = usize::from(short(4).ok_or(Refused::Broken)?);
    let mut tables: Vec<([u8; 4], &[u8])> = Vec::new();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag = font.get(at..at + 4).and_then(|tag| <[u8; 4]>::try_from(tag).ok());
        let place = long(at + 8).zip(long(at + 12));
        let (tag, (from, size)) = tag.zip(place).ok_or(Refused::Broken)?;
        let to = from.checked_add(size).ok_or(Refused::Broken)?;
        let table = font.get(from..to).ok_or(Refused::Broken)?;
        if tables.iter().any(|(other, _)| *other == tag) {
            return Err(Refused::Broken);
        }
        tables.push((tag, table));
    }
    let all = tables.len();
    tables.retain(|(tag, table)| KEPT.contains(&tag) && !table.is_empty());
    let has = |tag: &[u8; 4]| tables.iter().any(|(own, _)| own == tag);
    let is_drawn = (has(b"glyf") && has(b"loca")) || has(b"CFF ") || has(b"CFF2");
    if !NEEDED.iter().all(|tag| has(tag)) || !is_drawn {
        return Err(Refused::Broken);
    }
    let has_glyf = has(b"glyf");
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    Ok(Cleaned {
        is_whole: tables.len() == all,
        bytes: written(if has_glyf { [0, 1, 0, 0] } else { *b"OTTO" }, &tables),
    })
}

fn written(kind: [u8; 4], tables: &[([u8; 4], &[u8])]) -> Vec<u8> {
    // There are at most as many as in `KEPT`.
    let count = u16::try_from(tables.len()).unwrap_or_default();
    let power = count.checked_ilog2().unwrap_or_default();
    let range = (1_u16 << power) * 16;
    let mut font = kind.to_vec();
    for number in [
        count,
        range,
        u16::try_from(power).unwrap_or_default(),
        count * 16 - range,
    ] {
        font.extend(number.to_be_bytes());
    }
    let mut body: Vec<u8> = Vec::new();
    let start = 12 + tables.len() * 16;
    let mut head = None;
    for (tag, table) in tables {
        let mut table = table.to_vec();
        if tag == b"head" && table.len() >= 12 {
            // The sum of the whole font is written here when all of it is there.
            table[8..12].fill(0);
            head = Some(start + body.len() + 8);
        }
        font.extend(tag);
        // Nothing is larger than what may be unpacked.
        for number in [
            sum(&table),
            u32::try_from(start + body.len()).unwrap_or_default(),
            u32::try_from(table.len()).unwrap_or_default(),
        ] {
            font.extend(number.to_be_bytes());
        }
        body.extend(&table);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    font.extend(body);
    if let Some(head) = head {
        let rest = 0xB1B0_AFBA_u32.wrapping_sub(sum(&font));
        font[head..head + 4].copy_from_slice(&rest.to_be_bytes());
    }
    font
}
