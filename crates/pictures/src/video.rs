//! Videos (MP4), for behind something on a page. A video isn't decoded here, only looked through: what it's made of, whether
//! every browser can play it, and what it says besides its picture and sound. All of that is overwritten: the place where it was
//! filmed, the names of people and programs, and tracks that are neither picture nor sound, which some cameras write a map in.
//!
//! A file of this kind is boxes in boxes, each with its size and four letters. What goes away becomes a box of the same size
//! that says that it's empty (`free`), so everything else is where it was.

use std::ops::Range;

/// What a video is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
}

/// Why a file isn't taken as a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAVideo {
    /// It's another kind of file, or has no picture in it.
    Other,
    /// Some browsers can't play what is in it, such as HEVC from a phone.
    NotEverywhere,
    /// It ends before its last box does, or a box is larger than the one that it's in.
    Broken,
}

/// The kinds of pictures that all browsers of today play.
const PLAYED: [&[u8; 4]; 5] = [b"avc1", b"avc3", b"av01", b"vp08", b"vp09"];
/// What has other boxes in it that we look at.
const HOLDERS: [&[u8; 4]; 4] = [b"mdia", b"minf", b"stbl", b"edts"];
/// More boxes than any real one has on the levels that we read.
const MOST_BOXES: usize = 100_000;
/// `stbl` is in `minf`, and that in `mdia`.
const DEEPEST: usize = 3;

/// The boxes of a part of a file.
struct Boxes<'a> {
    file: &'a [u8],
    at: usize,
    end: usize,
}

struct Found {
    name: [u8; 4],
    /// Where its size is.
    start: usize,
    inside: Range<usize>,
}

fn number(file: &[u8], at: usize) -> Option<u32> {
    let bytes = file.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn long(file: &[u8], at: usize) -> Option<u64> {
    let bytes = file.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

fn place(file: &[u8], at: usize) -> Option<usize> {
    usize::try_from(number(file, at)?).ok()
}

impl Iterator for Boxes<'_> {
    type Item = Result<Found, NotAVideo>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at == self.end {
            return None;
        }
        let read = || {
            let start = self.at;
            let name = self.file.get(start + 4..start + 8)?.try_into().ok()?;
            let (size, head) = match number(self.file, start)? {
                0 => (self.end - start, 8),
                1 => (usize::try_from(long(self.file, start + 8)?).ok()?, 16),
                size => (usize::try_from(size).ok()?, 8),
            };
            let end = start.checked_add(size)?;
            (size >= head && end <= self.end).then_some(Found {
                name,
                start,
                inside: start + head..end,
            })
        };
        let found = read();
        self.at = found.as_ref().map_or(self.end, |found| found.inside.end);
        Some(found.ok_or(NotAVideo::Broken))
    }
}

fn boxes<'a>(file: &'a [u8], within: &Range<usize>) -> Boxes<'a> {
    Boxes {
        file,
        at: within.start,
        end: within.end,
    }
}

/// One of the tracks of a file: its picture, its sound, or something else.
#[derive(Default)]
struct Track {
    kind: [u8; 4],
    /// The four letters of how it's written, and how large a picture is.
    written: Option<([u8; 4], u32, u32)>,
    chunks: Option<(Range<usize>, bool)>,
    per_chunk: Option<Range<usize>>,
    sizes: Option<Range<usize>>,
}

/// What is to be done to a file.
#[derive(Default)]
struct Plan {
    /// Boxes that become empty ones: where each begins, and what is inside.
    empty: Vec<(usize, Range<usize>)>,
    /// Bytes that become nothing.
    blank: Vec<Range<usize>>,
    boxes: usize,
}

impl Plan {
    fn count(&mut self) -> Result<(), NotAVideo> {
        self.boxes += 1;
        if self.boxes > MOST_BOXES {
            return Err(NotAVideo::Broken);
        }
        Ok(())
    }

    fn drop(&mut self, found: Found) {
        self.empty.push((found.start, found.inside));
    }

    /// `deep` is how many boxes it's in, below the track itself.
    fn track(&mut self, file: &[u8], within: &Range<usize>, track: &mut Track, deep: usize) -> Result<(), NotAVideo> {
        if deep > DEEPEST {
            return Err(NotAVideo::Broken);
        }
        for found in boxes(file, within) {
            let found = found?;
            self.count()?;
            let inside = found.inside.clone();
            match &found.name {
                name if HOLDERS.contains(&name) => self.track(file, &inside, track, deep + 1)?,
                b"hdlr" => {
                    let kind = file.get(inside.start + 8..inside.start + 12);
                    // Some files have a second one of these further in, about where the samples are.
                    if track.kind == [0; 4] {
                        track.kind = kind.and_then(|kind| kind.try_into().ok()).ok_or(NotAVideo::Broken)?;
                    }
                }
                b"stsd" => {
                    let entry = inside.start + 8;
                    let name = file.get(entry + 4..entry + 8).and_then(|name| name.try_into().ok());
                    let sides = number(file, entry + 32).unwrap_or_default();
                    track.written = name.map(|name| (name, sides >> 16, sides & 0xffff));
                }
                b"stco" => track.chunks = Some((inside, false)),
                b"co64" => track.chunks = Some((inside, true)),
                b"stsc" => track.per_chunk = Some(inside),
                b"stsz" => track.sizes = Some(inside),
                b"udta" | b"meta" | b"uuid" => self.drop(found),
                _ => {}
            }
        }
        Ok(())
    }

    /// Blank what a track has in the file, for one that goes away.
    fn blank(&mut self, file: &[u8], track: &Track) -> Option<()> {
        let (chunks, is_long) = track.chunks.clone()?;
        let (per_chunk, sizes) = (track.per_chunk.clone()?, track.sizes.clone()?);
        let part = |of: &Range<usize>, at: usize| place(&file[..of.end], of.start.checked_add(at)?);
        let (same, samples) = (part(&sizes, 4)?, part(&sizes, 8)?);
        // Each has a byte at least, so the work is never more than the file is long.
        if samples > file.len() {
            return None;
        }
        let (count, runs) = (part(&chunks, 4)?, part(&per_chunk, 4)?);
        let (mut run, mut sample) = (0, 0);
        for chunk in 0..count {
            // Each run says from which chunk on it counts, from 1.
            while run + 1 < runs && part(&per_chunk, 8 + (run + 1) * 12)? <= chunk + 1 {
                run += 1;
            }
            let mut at = if is_long {
                usize::try_from(long(&file[..chunks.end], chunks.start + 8 + chunk * 8)?).ok()?
            } else {
                part(&chunks, 8 + chunk * 4)?
            };
            for _ in 0..part(&per_chunk, 12 + run * 12)? {
                if sample == samples {
                    return Some(());
                }
                let size = if same == 0 {
                    part(&sizes, 12 + sample * 4)?
                } else {
                    same
                };
                let end = at.checked_add(size)?;
                if end > file.len() {
                    return None;
                }
                match self.blank.last_mut() {
                    Some(last) if last.end == at => last.end = end,
                    _ => self.blank.push(at..end),
                }
                (at, sample) = (end, sample + 1);
            }
        }
        Some(())
    }
}

/// How long all of it takes.
fn seconds(file: &[u8], header: &Range<usize>) -> Option<f64> {
    let is_long = *file.get(header.start)? == 1;
    let (scale, length) = if is_long {
        (number(file, header.start + 20)?, long(file, header.start + 24)?)
    } else {
        (
            number(file, header.start + 12)?,
            number(file, header.start + 16)?.into(),
        )
    };
    #[allow(clippy::cast_precision_loss)] // Nobody needs the seconds that exactly.
    let seconds = length as f64 / f64::from(scale.max(1));
    Some(seconds)
}

/// Look through a file, and take away what isn't picture or sound.
///
/// # Errors
///
/// Says why it can't be used.
pub fn video(mut file: Vec<u8>) -> Result<(Vec<u8>, Video), NotAVideo> {
    if file.get(4..8) != Some(b"ftyp") {
        return Err(NotAVideo::Other);
    }
    let (mut plan, mut video, mut length) = (Plan::default(), None, 0.0);
    let mut is_in_pieces = false;
    let mut others = Vec::new();
    let all = 0..file.len();
    for found in boxes(&file, &all) {
        let found = found?;
        plan.count()?;
        match &found.name {
            b"moov" => {
                for found in boxes(&file, &found.inside) {
                    let found = found?;
                    plan.count()?;
                    match &found.name {
                        b"mvhd" => length = seconds(&file, &found.inside).ok_or(NotAVideo::Broken)?,
                        b"trak" => {
                            let mut track = Track::default();
                            plan.track(&file, &found.inside, &mut track, 0)?;
                            match (&track.kind, track.written) {
                                (b"vide", Some((name, width, height))) => {
                                    if !PLAYED.contains(&&name) {
                                        return Err(NotAVideo::NotEverywhere);
                                    }
                                    video = video.or(Some((width, height)));
                                }
                                (b"soun", _) => {}
                                _ => {
                                    others.push(track);
                                    plan.drop(found);
                                }
                            }
                        }
                        b"mvex" | b"iods" => {}
                        _ => plan.drop(found),
                    }
                }
            }
            b"moof" => is_in_pieces = true,
            b"ftyp" | b"mdat" | b"styp" | b"sidx" | b"mfra" => {}
            _ => plan.drop(found),
        }
    }
    let (width, height) = video.ok_or(NotAVideo::Other)?;
    if width == 0 || height == 0 {
        return Err(NotAVideo::Broken);
    }
    // What a track has in a file that comes in pieces is described in each of them, and nobody makes such files with a camera.
    if is_in_pieces && !others.is_empty() {
        return Err(NotAVideo::Broken);
    }
    for track in &others {
        // One without anything in it has nothing to say.
        let is_empty = track
            .chunks
            .as_ref()
            .is_none_or(|(chunks, _)| place(&file, chunks.start + 4) == Some(0));
        if !is_empty {
            plan.blank(&file, track).ok_or(NotAVideo::Broken)?;
        }
    }
    for (start, inside) in plan.empty {
        file[start + 4..start + 8].copy_from_slice(b"free");
        file[inside].fill(0);
    }
    for range in plan.blank {
        file[range].fill(0);
    }
    Ok((
        file,
        Video {
            width,
            height,
            seconds: length,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::{NotAVideo, Video, video};

    fn of(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        let size = u32::try_from(inside.len() + 8).unwrap();
        [&size.to_be_bytes(), &name[..], inside].concat()
    }

    fn numbers(all: &[u32]) -> Vec<u8> {
        all.iter().flat_map(|number| number.to_be_bytes()).collect()
    }

    /// A track whose samples are `size` bytes from `at` on.
    fn track(kind: &[u8; 4], written: &[u8; 4], at: u32, size: u32) -> Vec<u8> {
        let mut entry = vec![0; 78];
        entry[24..28].copy_from_slice(&[2, 128, 1, 104]);
        let stbl = [
            of(b"stsd", &[numbers(&[0, 1]), of(written, &entry)].concat()),
            of(b"stsz", &numbers(&[0, 0, 2, size - 1, 1])),
            of(b"stsc", &numbers(&[0, 1, 1, 2, 1])),
            of(b"stco", &numbers(&[0, 1, at])),
        ];
        let handler = [numbers(&[0, 0]), kind.to_vec(), vec![0; 12]].concat();
        let minf = of(b"minf", &of(b"stbl", &stbl.concat()));
        of(b"trak", &of(b"mdia", &[of(b"hdlr", &handler), minf].concat()))
    }

    fn file(codec: &[u8; 4]) -> Vec<u8> {
        let head = of(b"ftyp", b"isom\0\0\0\0");
        let data = of(b"mdat", b"PICTURESPLACE!!");
        let at = u32::try_from(head.len() + 8).unwrap();
        let moov = [
            of(b"mvhd", &numbers(&[0, 0, 0, 1000, 9500, 0])),
            track(b"vide", codec, at, 8),
            track(b"meta", b"mebx", at + 8, 7),
            of(b"udta", b"+59.91+010.75/"),
        ];
        [head, data, of(b"moov", &moov.concat()), of(b"uuid", b"Kari's phone")].concat()
    }

    #[test]
    fn what_it_says_besides_its_picture_is_gone_and_the_rest_is_where_it_was() {
        let before = file(b"avc1");
        let (after, about) = video(before.clone()).unwrap();
        assert_eq!(
            about,
            Video {
                width: 640,
                height: 360,
                seconds: 9.5
            }
        );
        assert_eq!(after.len(), before.len());
        let has = |part: &[u8]| after.windows(part.len()).any(|one| one == part);
        for gone in [&b"PLACE"[..], b"+59.91", b"Kari", b"mebx", b"udta"] {
            assert!(!has(gone), "{}", String::from_utf8_lossy(gone));
        }
        for kept in [&b"PICTURES"[..], b"avc1", b"free"] {
            assert!(has(kept), "{}", String::from_utf8_lossy(kept));
        }
        // It's as it should be now.
        assert_eq!(video(after.clone()).unwrap(), (after, about));
    }

    #[test]
    fn what_some_browsers_cannot_play_and_what_is_no_video_is_refused() {
        assert_eq!(video(file(b"hvc1")).unwrap_err(), NotAVideo::NotEverywhere);
        for other in [&b""[..], b"GIF89a", b"\x1aE\xdf\xa3webm", &of(b"ftyp", b"isom")] {
            assert_eq!(video(other.to_vec()).unwrap_err(), NotAVideo::Other);
        }
    }

    /// A stranger wrote it, so any byte can be anything.
    #[test]
    fn a_broken_one_is_refused_and_never_ends_the_program() {
        let whole = file(b"avc1");
        for end in 0..whole.len() {
            let _ = video(whole[..end].to_vec());
        }
        assert_eq!(video(whole[..whole.len() - 1].to_vec()).unwrap_err(), NotAVideo::Broken);
        let mut deep = of(b"mdia", b"");
        for _ in 0..100 {
            deep = of(b"mdia", &deep);
        }
        let deep = [of(b"ftyp", b"isom"), of(b"moov", &of(b"trak", &deep))].concat();
        assert_eq!(video(deep).unwrap_err(), NotAVideo::Broken);
        for at in 0..whole.len() {
            for byte in [0, 1, 127, 255] {
                let mut other = whole.clone();
                other[at] = byte;
                let _ = video(other);
            }
        }
    }
}
