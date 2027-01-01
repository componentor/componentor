//! The fonts that a site has got itself (record 0005, decision 42).
//!
//! Which there are is a part of the design, and the files are kept as those of pictures are, each under a key that nobody can guess.
//! The address of a file has a hash of what is in it. So a browser never has to ask for it again.
//!
//! ```json
//! {"fonts": {"nunito-sans": {"name": "Nunito Sans", "like": "sans", "files": [
//!   {"key": "…", "hash": "0123456789abcdef", "bytes": 21480, "weight": [300, 700], "italic": false, "covers": "20-7e",
//!    "ascent": 1.011, "descent": 0.353, "gap": 0, "width": 0.46}]}}}
//! ```
//!
//! A token such as `font.heading` says the short name of a family, `nunito-sans`. Each family is a token of its own too,
//! `font.nunito-sans`, so it can be chosen wherever a font is. In CSS that is `var(--font-nunito-sans)`, or its own name.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value as Json, json};

use super::value::{Number, is_name, rounded};
use super::{FAMILIES, Group};
use crate::files::{FileKey, FilePath};
use crate::{Error, Result};

/// The most families of a site, and the most files in one.
pub const MAX_FAMILIES: usize = 20;
pub const MAX_FILES: usize = 40;
/// The most letters in the name of a family.
const MAX_NAME: usize = 60;
/// The most ranges that say which characters a file has.
const MAX_RANGES: usize = 60;

/// What is seen for as long as a font isn't there: one that computers have, made as wide and as high.
struct Like {
    name: &'static str,
    /// One of [`FAMILIES`], for whoever hasn't got it.
    then: usize,
    /// The names of it on computers and phones, how wide its letters are on average, and the same for its bold ones.
    regular: (&'static [&'static str], f64),
    bold: (&'static [&'static str], f64),
}

/// The widths are measured by `componentor-fonts`, as those of a new font are.
const LIKE: [Like; 3] = [
    Like {
        name: "sans",
        then: 2,
        regular: (&["Arial", "Roboto"], 0.441_3),
        bold: (&["Arial Bold", "Arial-BoldMT", "Roboto Bold"], 0.477_4),
    },
    Like {
        name: "serif",
        then: 1,
        regular: (&["Georgia", "Noto Serif"], 0.439_9),
        bold: (&["Georgia Bold", "Georgia-Bold", "Noto Serif Bold"], 0.513_3),
    },
    Like {
        name: "mono",
        then: 3,
        regular: (&[], 0.6),
        bold: (&[], 0.6),
    },
];

/// One file of a family.
#[derive(Debug, Clone, PartialEq)]
pub struct FontFile {
    /// Where it's kept.
    pub key: FileKey,
    /// Sixteen letters and digits that come from what is in it.
    pub hash: String,
    /// How large it is.
    pub bytes: u64,
    /// How bold it is, from and to.
    pub weight: (u16, u16),
    /// Whether it's slanted.
    pub is_italic: bool,
    /// How far it can lean, in degrees, when that can be changed.
    pub slant: Option<(f64, f64)>,
    /// How wide it can be, in percent, when that can be changed.
    pub stretch: Option<(f64, f64)>,
    /// The other axes that can be moved, such as `opsz`, with the least and the most.
    pub axes: Vec<(String, f64, f64)>,
    /// How far letters go above the line and below it, and the room between lines, as parts of the size.
    pub ascent: f64,
    /// See `ascent`.
    pub descent: f64,
    /// See `ascent`.
    pub gap: f64,
    /// How wide letters are on average, as a part of the size.
    pub width: f64,
    /// The characters that it has, from and to.
    pub covers: Vec<(u32, u32)>,
}

impl FontFile {
    /// Its name in the storage, and at the end of its address.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{}.woff2", self.hash)
    }

    /// The address that browsers get it from.
    #[must_use]
    pub fn address(&self) -> String {
        format!("/fonts/{}/{}", self.key.as_str(), self.name())
    }

    /// Where it is in the storage.
    ///
    /// # Errors
    ///
    /// Never, for a file that was read here.
    pub fn path(&self) -> Result<FilePath> {
        self.key.file(&self.name())
    }

    /// Whether both are for the same words: as bold, as slanted and as wide.
    fn is_for_the_same(&self, other: &Self) -> bool {
        (
            self.weight,
            self.is_italic,
            self.slant.is_some(),
            self.stretch.is_some(),
        ) == (
            other.weight,
            other.is_italic,
            other.slant.is_some(),
            other.stretch.is_some(),
        )
    }

    fn has(&self, letter: u32) -> bool {
        self.covers.iter().any(|(from, to)| (*from..=*to).contains(&letter))
    }

    /// Whether it has every character that `other` has.
    fn has_all_of(&self, other: &Self) -> bool {
        let is_in = |(from, to): &(u32, u32)| self.covers.iter().any(|(least, most)| least <= from && to <= most);
        other.covers.iter().all(is_in)
    }

    fn read(json: &Json) -> Option<Self> {
        const KNOWN: [&str; 14] = [
            "key", "hash", "bytes", "weight", "italic", "slant", "stretch", "axes", "ascent", "descent", "gap",
            "width", "covers", "address",
        ];
        let object = json.as_object()?;
        if object.keys().any(|key| !KNOWN.contains(&key.as_str())) {
            return None;
        }
        let number = |json: &Json, most: f64| json.as_f64().filter(|number| number.abs() <= most).map(rounded);
        let two = |json: &Json, most: f64| {
            let [from, to] = json.as_array()?.as_slice() else {
                return None;
            };
            let (from, to) = (number(from, most)?, number(to, most)?);
            (from <= to).then_some((from, to))
        };
        let perhaps = |name: &str, most: f64| match &json[name] {
            Json::Null => Some(None),
            json => two(json, most).map(Some),
        };
        let hash = json["hash"].as_str()?;
        let weight = two(&json["weight"], 1000.0).filter(|(from, _)| *from >= 1.0)?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it's between 1 and 1000"
        )]
        let weight = (weight.0 as u16, weight.1 as u16);
        let axes = json["axes"].as_object().into_iter().flatten().map(|(name, limits)| {
            let is_name = name.len() == 4 && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
            let (least, most) = two(limits, 100_000.0).filter(|_| is_name)?;
            Some((name.clone(), least, most))
        });
        let positive = |name: &str| number(&json[name], 4.0).filter(|number| *number >= 0.0);
        Some(Self {
            key: FileKey::parse(json["key"].as_str()?)?,
            hash: is_hash(hash).then(|| hash.to_owned())?,
            bytes: json["bytes"].as_u64()?,
            weight,
            is_italic: json["italic"] == true,
            slant: perhaps("slant", 90.0)?,
            stretch: perhaps("stretch", 1000.0)?,
            axes: axes.collect::<Option<_>>()?,
            ascent: positive("ascent")?,
            descent: positive("descent")?,
            gap: positive("gap")?,
            width: positive("width").filter(|width| *width > 0.0)?,
            covers: read_ranges(json["covers"].as_str()?)?,
        })
    }

    fn to_json(&self) -> Json {
        let mut json = json!({
            "key": self.key.as_str(), "hash": self.hash, "bytes": self.bytes, "weight": [self.weight.0, self.weight.1],
            "italic": self.is_italic, "ascent": self.ascent, "descent": self.descent, "gap": self.gap, "width": self.width,
            "covers": write_ranges(&self.covers, ""),
        });
        for (name, limits) in [("slant", self.slant), ("stretch", self.stretch)] {
            if let Some((least, most)) = limits {
                json[name] = json!([least, most]);
            }
        }
        if !self.axes.is_empty() {
            let axes = self
                .axes
                .iter()
                .map(|(name, least, most)| (name.clone(), json!([least, most])));
            json["axes"] = axes.collect::<Map<_, _>>().into();
        }
        json
    }

    /// As people and programs see it: without what only a page needs.
    fn view(&self) -> Json {
        let mut json = json!({
            "id": self.hash, "weight": [self.weight.0, self.weight.1], "italic": self.is_italic, "bytes": self.bytes,
            "address": self.address(),
        });
        let mut axes = vec![];
        if self.weight.0 != self.weight.1 {
            axes.push("wght");
        }
        axes.extend(self.stretch.map(|_| "wdth"));
        axes.extend(self.slant.map(|_| "slnt"));
        axes.extend(self.axes.iter().map(|(name, ..)| name.as_str()));
        if !axes.is_empty() {
            json["axes"] = axes.into();
        }
        json
    }
}

/// Whether this is the hash of a file, as in its address.
#[must_use]
pub fn is_hash(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_ranges(text: &str) -> Option<Vec<(u32, u32)>> {
    let number = |text: &str| u32::from_str_radix(text, 16).ok().filter(|number| *number <= 0x10_FFFF);
    let all: Option<Vec<_>> = text
        .split(',')
        .map(|range| {
            let (from, to) = range.split_once('-').unwrap_or((range, range));
            let (from, to) = (number(from)?, number(to)?);
            (from <= to).then_some((from, to))
        })
        .collect();
    all.filter(|all| all.len() <= MAX_RANGES)
}

fn write_ranges(ranges: &[(u32, u32)], before: &str) -> String {
    let one = |(from, to): &(u32, u32)| match from == to {
        true => format!("{before}{from:x}"),
        false => format!("{before}{from:x}-{to:x}"),
    };
    ranges.iter().map(one).collect::<Vec<_>>().join(",")
}

/// Fewer ranges, where those that are closest to each other become one. A browser looks for itself whether a character is there, so
/// saying too much costs nothing but the file.
#[must_use]
pub fn fewer_ranges(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut gaps: Vec<u32> = ranges.windows(2).map(|two| two[1].0 - two[0].1).collect();
    gaps.sort_unstable_by(|one, other| other.cmp(one));
    // Only the largest gaps stay.
    let least = gaps.get(MAX_RANGES - 1).copied().unwrap_or_default();
    let mut found: Vec<(u32, u32)> = Vec::new();
    for (from, to) in ranges {
        match found.last_mut() {
            Some(last) if from - last.1 <= least => last.1 = *to,
            _ => found.push((*from, *to)),
        }
    }
    found
}

/// A family of fonts.
#[derive(Debug, Clone, PartialEq)]
pub struct Family {
    /// What it's called, also in CSS.
    pub name: String,
    /// A place in [`LIKE`].
    like: usize,
    /// Its files, from the lightest to the boldest.
    pub files: Vec<FontFile>,
}

impl Family {
    fn read(json: &Json) -> Option<Self> {
        let object = json.as_object()?;
        if object
            .keys()
            .any(|key| !["name", "like", "files"].contains(&key.as_str()))
        {
            return None;
        }
        let name = json["name"].as_str().and_then(family_name)?;
        let files: Option<Vec<_>> = json["files"].as_array()?.iter().map(FontFile::read).collect();
        Some(Self {
            name,
            like: json["like"].as_str().and_then(like)?,
            files: files.filter(|files| !files.is_empty() && files.len() <= MAX_FILES)?,
        })
    }

    fn to_json(&self) -> Json {
        json!({
            "name": self.name, "like": LIKE[self.like].name, "files": self.files.iter().map(FontFile::to_json).collect::<Json>(),
        })
    }

    /// Whether a text of CSS can use it. Its short name is `short`.
    #[must_use]
    pub fn is_named_in(&self, short: &str, css: &str) -> bool {
        let css = css.to_lowercase();
        css.contains(&self.name.to_lowercase()) || css.contains(&variable(short))
    }

    /// The value of `font-family` in CSS.
    fn stack(&self) -> String {
        let like = &LIKE[self.like];
        let mut css = quoted(&self.name);
        if !like.regular.0.is_empty() {
            let _ = write!(css, ",{}", quoted(&format!("{} Fallback", self.name)));
        }
        let _ = write!(css, ",{}", FAMILIES[like.then].1);
        css
    }

    /// The file that a browser takes for words that are this bold and not slanted, by the rules of CSS.
    fn file_for(&self, weight: u16) -> Option<&FontFile> {
        let distance = |file: &&FontFile| {
            let (from, to) = file.weight;
            let far = if (from..=to).contains(&weight) {
                0
            } else if to < weight {
                // For ordinary text the lighter one is taken, and for bold text the bolder one.
                u32::from(weight - to) + if weight > 500 { 2_000 } else { 0 }
            } else if (400..=500).contains(&weight) && from <= 500 {
                u32::from(from - weight)
            } else {
                u32::from(from - weight) + if weight > 500 { 0 } else { 2_000 }
            };
            (file.is_italic, far)
        };
        // Of several with different characters, the one with ordinary letters.
        let latin = self.files.iter().filter(|file| file.has(0x61)).min_by_key(distance);
        latin.or_else(|| self.files.iter().min_by_key(distance))
    }

    /// The `@font-face` of each file, and of what is seen before they are there.
    fn write_faces(&self, css: &mut String) {
        for file in &self.files {
            let _ = write!(
                css,
                "@font-face{{font-family:{};src:url(\"{}\") format(\"woff2\");font-display:swap;font-weight:{}",
                quoted(&self.name),
                file.address(),
                file.weight.0
            );
            if file.weight.0 != file.weight.1 {
                let _ = write!(css, " {}", file.weight.1);
            }
            match file.slant {
                Some((least, most)) => {
                    let _ = write!(css, ";font-style:oblique {}deg {}deg", Number(least), Number(most));
                }
                None if file.is_italic => css.push_str(";font-style:italic"),
                None => {}
            }
            if let Some((least, most)) = file.stretch {
                let _ = write!(css, ";font-stretch:{}% {}%", Number(least), Number(most));
            }
            if self.files.iter().filter(|other| other.is_for_the_same(file)).count() > 1 {
                let _ = write!(css, ";unicode-range:{}", write_ranges(&file.covers, "U+"));
            }
            css.push('}');
        }
        let like = &LIKE[self.like];
        let Some(regular) = self.file_for(400).filter(|_| !like.regular.0.is_empty()) else {
            return;
        };
        let bold = self.file_for(700).filter(|file| file.weight.0 > 500);
        for (file, (names, width), weights) in [
            (
                Some(regular),
                like.regular,
                if bold.is_some() { "1 500" } else { "1 1000" },
            ),
            (bold, like.bold, "501 1000"),
        ] {
            let Some(file) = file else { continue };
            let size = file.width / width;
            let names: Vec<_> = names.iter().map(|name| format!("local(\"{name}\")")).collect();
            let part = |part: f64| Number(rounded(part / size * 100.0));
            let _ = write!(
                css,
                "@font-face{{font-family:{};src:{};font-weight:{weights};size-adjust:{}%;ascent-override:{}%;descent-override:{}%;line-gap-override:{}%}}",
                quoted(&format!("{} Fallback", self.name)),
                names.join(","),
                Number(rounded(size * 100.0)),
                part(file.ascent),
                part(file.descent),
                part(file.gap),
            );
        }
    }
}

fn like(name: &str) -> Option<usize> {
    LIKE.iter().position(|like| like.name == name)
}

/// The name of a family in the form to store. `None` when it can't be one.
#[must_use]
pub fn family_name(text: &str) -> Option<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_part = |letter: char| letter.is_alphanumeric() || " -_.&+'()".contains(letter);
    let is_one =
        name.chars().count() <= MAX_NAME && name.chars().all(is_part) && name.chars().any(char::is_alphanumeric);
    is_one.then_some(name)
}

/// What the family with this short name is called as a variable in CSS.
pub(super) fn variable(short: &str) -> String {
    format!("--{}-{short}", Group::Font.name())
}

fn quoted(name: &str) -> String {
    // Only letters that mean nothing in CSS are in a name.
    format!("\"{name}\"")
}

/// The families of a site, by their short names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fonts(BTreeMap<String, Family>);

impl Fonts {
    /// Each family with its short name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Family)> {
        self.0.iter().map(|(name, family)| (name.as_str(), family))
    }

    /// The family with this short name.
    #[must_use]
    pub fn get(&self, short: &str) -> Option<&Family> {
        self.0.get(short)
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The short name of the family that is called `name`.
    #[must_use]
    pub fn called(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        self.iter()
            .find(|(_, family)| family.name.to_lowercase() == name)
            .map(|(short, _)| short)
    }

    pub(super) fn read_one(&mut self, short: &str, json: &Json) -> bool {
        let family = Family::read(json).filter(|_| is_name(short) && !is_ours(short));
        let is_one = family.is_some();
        self.0.extend(family.map(|family| (short.to_owned(), family)));
        is_one
    }

    pub(super) fn to_json(&self) -> Map<String, Json> {
        self.iter()
            .map(|(short, family)| (short.to_owned(), family.to_json()))
            .collect()
    }

    /// As people and programs see them.
    #[must_use]
    pub fn view(&self) -> Json {
        let one = |(short, family): (&str, &Family)| {
            json!({
                "font": short, "name": family.name, "like": LIKE[family.like].name, "css": family.stack(),
                "files": family.files.iter().map(FontFile::view).collect::<Json>(),
            })
        };
        self.iter().map(one).collect()
    }

    /// One more file in the family that is called `name`, which is made when there's none. What it takes the place of goes: a file
    /// for the same words that has no other characters. Gives the short name of the family.
    pub(super) fn add(&mut self, name: &str, like_name: &str, file: FontFile) -> Result<String> {
        let invalid = |says: String| Err(Error::Invalid(says));
        let Some(name) = family_name(name) else {
            return invalid(format!(
                "the name of a font is at most {MAX_NAME} letters, digits, spaces and hyphens"
            ));
        };
        let Some(like) = like(like_name) else {
            return invalid("`like` of a font is `sans`, `serif` or `mono`".into());
        };
        let short = match self.called(&name) {
            Some(short) => short.to_owned(),
            None if self.0.len() == MAX_FAMILIES => {
                return invalid(format!(
                    "a site has at most {MAX_FAMILIES} fonts of its own. Delete one that isn't used"
                ));
            }
            None => self.short_for(&name),
        };
        // The same file again: its address stays, and so does what browsers have.
        if self
            .get(&short)
            .is_some_and(|family| family.files.iter().any(|other| other.hash == file.hash))
        {
            return Ok(short);
        }
        let family = self.0.entry(short.clone()).or_insert_with(|| Family {
            name,
            like,
            files: Vec::new(),
        });
        family
            .files
            .retain(|other| !(other.is_for_the_same(&file) && file.has_all_of(other)));
        if family.files.len() == MAX_FILES {
            return invalid(format!(
                "a font has at most {MAX_FILES} files. Delete one that isn't used"
            ));
        }
        family.files.push(file);
        family.files.sort_by(|one, other| {
            (one.weight, one.is_italic, &one.covers).cmp(&(other.weight, other.is_italic, &other.covers))
        });
        Ok(short)
    }

    fn short_for(&self, name: &str) -> String {
        let mut short = String::new();
        for letter in name.to_lowercase().chars() {
            match letter {
                'æ' => short.push_str("ae"),
                'ø' | 'ö' => short.push('o'),
                'å' | 'ä' => short.push('a'),
                letter if letter.is_ascii_alphanumeric() => short.push(letter),
                _ if short.ends_with('-') || short.is_empty() => {}
                _ => short.push('-'),
            }
        }
        let short: String = short.chars().take(26).collect();
        let short = match short.trim_matches('-') {
            "" => "font",
            short => short,
        };
        // It's the name of a token too.
        let is_token = |name: &str| super::is_standard(&format!("{}.{name}", Group::Font.name()));
        let is_free = |name: &String| !self.0.contains_key(name) && !is_ours(name) && !is_token(name) && is_name(name);
        let numbered = (2..).map(|number| format!("{short}-{number}"));
        std::iter::once(short.to_owned())
            .chain(numbered)
            .find(is_free)
            .unwrap_or_default()
    }

    /// Take a family away, or one file of it. False when it isn't there.
    pub(super) fn remove(&mut self, short: &str, file: Option<&str>) -> bool {
        let Some(hash) = file else {
            return self.0.remove(short).is_some();
        };
        let Some(family) = self.0.get_mut(short) else {
            return false;
        };
        let before = family.files.len();
        family.files.retain(|file| file.hash != hash);
        let is_done = family.files.len() < before;
        if family.files.is_empty() {
            self.0.remove(short);
        }
        is_done
    }

    /// The key of every file.
    pub fn keys(&self) -> impl Iterator<Item = &FileKey> {
        self.0.values().flat_map(|family| &family.files).map(|file| &file.key)
    }

    /// The file with this key and this name.
    #[must_use]
    pub fn file(&self, key: &FileKey, name: &str) -> Option<&FontFile> {
        let mut files = self.0.values().flat_map(|family| &family.files);
        files.find(|file| file.key == *key && file.name() == name)
    }

    pub(super) fn stack(&self, short: &str) -> Option<String> {
        self.get(short).map(Family::stack)
    }

    /// The `@font-face` rules of `families`, by their short names.
    pub(super) fn faces(&self, families: &BTreeSet<&str>) -> String {
        let mut css = String::new();
        for (_, family) in self.iter().filter(|(short, _)| families.contains(short)) {
            family.write_faces(&mut css);
        }
        css
    }

    /// The address of the file that words of this weight are written with.
    pub(super) fn first_file(&self, short: &str, weight: u16) -> Option<String> {
        self.get(short)?.file_for(weight).map(FontFile::address)
    }
}

/// Whether it's the name of one that every site has.
fn is_ours(name: &str) -> bool {
    FAMILIES.iter().any(|(one, _)| *one == name)
}
