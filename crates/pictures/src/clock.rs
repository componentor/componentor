//! When a file has had its time. A thread that works can't be stopped from the outside, so everything that can take long
//! looks at the clock itself: the readers of files, the loops in between, and the writer of copies.

use std::io::{BufRead, Cursor, Error, ErrorKind, Read, Result as IoResult, Seek, SeekFrom};
use std::time::{Duration, Instant};

use crate::refused::Refused;

/// How much of a file is given out at once. A few bytes can stand for many pixels, so the clock is looked at often.
const PIECE: usize = 4_096;

/// One time limit for the whole of a file, whatever it is.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// `None` when the time is so long that it never ends.
    until: Option<Instant>,
}

impl Clock {
    pub fn new(time: Duration) -> Self {
        Self {
            until: Instant::now().checked_add(time),
        }
    }

    pub fn is_over(self) -> bool {
        #[cfg(test)]
        if tests::looks_are_over() {
            return true;
        }
        self.until.is_some_and(|until| Instant::now() >= until)
    }

    pub fn check(self) -> Result<(), Refused> {
        if self.is_over() { Err(Refused::TooSlow) } else { Ok(()) }
    }

    /// `refused`, unless the time is over. Readers that are stopped by the clock say that the file is damaged.
    pub fn or_slow(self, refused: Refused) -> Refused {
        if self.is_over() { Refused::TooSlow } else { refused }
    }

    /// `file` for a reader, which can't go on with it when the time is over.
    pub fn watch(self, file: &[u8]) -> Watched<'_> {
        Watched {
            file: Cursor::new(file),
            clock: self,
        }
    }
}

/// A file that ends in an error when the time is over.
#[derive(Debug)]
pub struct Watched<'a> {
    file: Cursor<&'a [u8]>,
    clock: Clock,
}

impl Read for Watched<'_> {
    fn read(&mut self, into: &mut [u8]) -> IoResult<usize> {
        if into.len() >= PIECE && self.clock.is_over() {
            return Err(Error::from(ErrorKind::TimedOut));
        }
        self.file.read(into)
    }
}

impl BufRead for Watched<'_> {
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        // At the start of each piece, and not each time that a few bytes of one are asked for.
        let at = usize::try_from(self.file.position()).unwrap_or(usize::MAX) % PIECE;
        if at < 8 && self.clock.is_over() {
            return Err(Error::from(ErrorKind::TimedOut));
        }
        let rest = self.file.fill_buf()?;
        Ok(&rest[..rest.len().min(PIECE - at)])
    }

    fn consume(&mut self, bytes: usize) {
        self.file.consume(bytes);
    }
}

impl Seek for Watched<'_> {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        self.file.seek(to)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Read as _;
    use std::time::Duration;

    use image::{DynamicImage, ImageFormat, RgbaImage};

    use super::Clock;
    use crate::format::Format;
    use crate::moving::Moving;
    use crate::refused::Refused;
    use crate::{Limits, Made, raster, svg};

    thread_local! {
        /// How often the clock can still be looked at before the time is over, so that a test ends at the same place
        /// each time.
        static LOOKS: Cell<u32> = const { Cell::new(u32::MAX) };
    }

    pub fn looks_are_over() -> bool {
        LOOKS.set(LOOKS.get().saturating_sub(1));
        LOOKS.get() == 0
    }

    fn make(file: &[u8]) -> Result<Made, Refused> {
        let (limits, clock) = (Limits::default(), Clock::new(Duration::MAX));
        match Format::of(file).unwrap() {
            Format::Svg => svg::make(file, &limits, clock),
            format => raster::make(file, format, &limits, clock),
        }
    }

    /// Wherever the time ends, it's said, and nothing goes on without looking.
    #[test]
    fn reading_and_writing_every_kind_of_file_stops_when_the_time_is_over() {
        let picture = RgbaImage::from_fn(200, 150, |x, y| {
            image::Rgba([(x * y) as u8, (x ^ y) as u8, y as u8, (x + y) as u8])
        });
        let saved = |format| {
            let picture = DynamicImage::ImageRgba8(picture.clone());
            let mut bytes = std::io::Cursor::new(Vec::new());
            match format {
                ImageFormat::Jpeg => DynamicImage::ImageRgb8(picture.into_rgb8()).write_to(&mut bytes, format),
                _ => picture.write_to(&mut bytes, format),
            }
            .unwrap();
            bytes.into_inner()
        };
        let mut film = Moving::new((200, 150), 0, 100_000, Clock::new(Duration::MAX));
        let turned = image::imageops::rotate180(&picture);
        for (at, picture) in (0..).zip([&turned, &picture, &turned]) {
            film.add(picture, at * 100).unwrap();
        }
        let png = saved(ImageFormat::Png);
        let drawing = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>",
            "<path d=\"M0 0H9V9Z\"/>".repeat(5_000)
        );
        let files = [
            ("jpeg", saved(ImageFormat::Jpeg)),
            ("webp", saved(ImageFormat::WebP)),
            ("gif", saved(ImageFormat::Gif)),
            ("png", png),
            ("moving webp", film.finish(300).unwrap()),
            ("drawing", drawing.into_bytes()),
        ];
        for (kind, file) in files {
            LOOKS.set(u32::MAX);
            make(&file).unwrap();
            let looks = u32::MAX - LOOKS.get();
            assert!(looks > 15, "{kind}: {looks}");
            // The first ones, the last ones, and some in between.
            let some = (looks / 15).max(1) as usize;
            for look in (1..10).chain((10..looks).step_by(some)).chain(looks - 4..=looks) {
                LOOKS.set(look);
                let stopped = make(&file);
                assert_eq!(stopped, Err(Refused::TooSlow), "{kind}: look {look} of {looks}");
            }
        }
        LOOKS.set(u32::MAX);
    }

    #[test]
    fn a_file_can_be_read_until_the_time_is_over() {
        let file: Vec<u8> = (0..20_000_u32).map(|byte| byte as u8).collect();
        let read = |time| {
            let mut read = Vec::new();
            Clock::new(time).watch(&file).read_to_end(&mut read).map(|_| read)
        };
        assert_eq!(read(Duration::MAX).unwrap(), file);
        assert!(read(Duration::ZERO).is_err());
        assert_eq!(Clock::new(Duration::ZERO).check(), Err(Refused::TooSlow));
    }
}
