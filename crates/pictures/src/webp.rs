//! Writing WebP files with Google's own library, which is in C. It only gets pixels that Rust code has read already
//! (record 0009, Decision 14), so nothing here takes a file.
//!
//! The library takes 5 bytes of memory for each pixel, and 50 when a picture can be seen through or must be exact. So
//! how solid each pixel is, is written by `parts`, and a large picture is never tried exactly.
//!
//! Each function hands the library a buffer whose length it has checked, and frees what the library allocated.
#![allow(unsafe_code)]

use std::ffi::c_int;
use std::ptr;
use std::slice;

use image::DynamicImage;
use libwebp_sys::{
    WebPCleanupTransparentArea, WebPConfig, WebPEncCSP, WebPEncode, WebPMemoryWrite, WebPMemoryWriter,
    WebPMemoryWriterClear, WebPMemoryWriterInit, WebPPicture, WebPPictureFree, WebPPictureImportRGB,
    WebPPictureImportRGBA,
};

use crate::clock::Clock;
use crate::parts;

/// The largest width and height that the format has.
pub const LONGEST: u32 = 16_383;

/// The library couldn't write the file, which only happens when there is no memory for it or the time is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotWritten;

/// The library asks this from time to time, and stops when the answer is 0.
unsafe extern "C" fn go_on(_percent: c_int, picture: *const WebPPicture) -> c_int {
    // SAFETY: the library hands over the picture that it works on. `import` has set the address, and whoever holds the
    // picture also holds the clock.
    let over = unsafe { (*picture).user_data.cast::<Clock>().as_ref() }.is_some_and(|clock| clock.is_over());
    c_int::from(!over)
}

/// The second number is how much work to do for a smaller file, from 0 to 6.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quality {
    /// Every pixel as it is. The first number is also how much work to do, from 0 to 100.
    Exact(f32, u8),
    /// Small, and not every pixel as it is. The first number is how good it looks, from 0 to 100.
    Good(f32, u8),
}

impl Quality {
    fn config(self) -> Result<WebPConfig, NotWritten> {
        let mut config = WebPConfig::new().map_err(|()| NotWritten)?;
        let (Self::Exact(quality, work) | Self::Good(quality, work)) = self;
        config.lossless = matches!(self, Self::Exact(..)).into();
        config.quality = quality;
        config.method = work.into();
        Ok(config)
    }
}

/// The file of a picture that stands still.
pub fn write(picture: &DynamicImage, quality: Quality, clock: Clock) -> Result<Vec<u8>, NotWritten> {
    let size = (picture.width(), picture.height());
    match picture {
        DynamicImage::ImageRgb8(picture) => write_pixels(picture.as_raw(), size, 3, quality, clock),
        DynamicImage::ImageRgba8(picture) => write_pixels(picture.as_raw(), size, 4, quality, clock),
        other => write_pixels(other.to_rgba8().as_raw(), size, 4, quality, clock),
    }
}

/// `channels` is 3 for red, green and blue, and 4 with how solid each pixel is.
pub fn write_pixels(
    bytes: &[u8],
    size: (u32, u32),
    channels: usize,
    quality: Quality,
    clock: Clock,
) -> Result<Vec<u8>, NotWritten> {
    let exact = matches!(quality, Quality::Exact(..));
    let mut pixels = Pixels::import(bytes, size, channels, exact, clock)?;
    if exact || channels == 3 || bytes.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255) {
        return pixels.write(quality);
    }
    pixels.forget_solid();
    let colors = pixels.write(quality)?;
    let solid = parts::solid(bytes, size)?;
    parts::clear_file(size, &solid, &colors)
}

/// The library's own copy of the pixels.
struct Pixels {
    picture: WebPPicture,
    /// The library keeps its address.
    _clock: Box<Clock>,
}

impl Pixels {
    /// `exact` keeps every color as it is, which exact files are made from.
    fn import(bytes: &[u8], size: (u32, u32), channels: usize, exact: bool, clock: Clock) -> Result<Self, NotWritten> {
        let (width, height) = (length(size.0)?, length(size.1)?);
        let row = size.0 as usize * channels;
        if bytes.len() != row * size.1 as usize {
            return Err(NotWritten);
        }
        let row = c_int::try_from(row).map_err(|_| NotWritten)?;
        let mut clock = Box::new(clock);
        let mut picture = WebPPicture::new().map_err(|()| NotWritten)?;
        picture.use_argb = exact.into();
        picture.width = width;
        picture.height = height;
        picture.progress_hook = Some(go_on);
        picture.user_data = (&raw mut *clock).cast();
        let mut pixels = Self { picture, _clock: clock };
        // SAFETY: `bytes` holds `height` rows of `row` bytes, as checked above, and the library only reads them.
        let imported = unsafe {
            if channels == 3 {
                WebPPictureImportRGB(&raw mut pixels.picture, bytes.as_ptr(), row)
            } else {
                WebPPictureImportRGBA(&raw mut pixels.picture, bytes.as_ptr(), row)
            }
        };
        if imported == 0 { Err(NotWritten) } else { Ok(pixels) }
    }

    /// Leave out how solid the pixels are, after what can't be seen has got the colors that take the least room.
    fn forget_solid(&mut self) {
        // SAFETY: the picture is complete. The address is inside of a piece whose own address the library keeps
        // elsewhere, so that piece is freed all the same.
        unsafe { WebPCleanupTransparentArea(&raw mut self.picture) };
        self.picture.a = ptr::null_mut();
        self.picture.a_stride = 0;
        self.picture.colorspace = WebPEncCSP::WEBP_YUV420;
    }

    fn write(mut self, quality: Quality) -> Result<Vec<u8>, NotWritten> {
        let config = quality.config()?;
        let mut written = Written::new();
        self.picture.writer = Some(WebPMemoryWrite);
        self.picture.custom_ptr = (&raw mut *written.0).cast();
        // SAFETY: the picture holds its own copy of the pixels, and `written` lives until after the call.
        if unsafe { WebPEncode(&raw const config, &raw mut self.picture) } == 0 {
            return Err(NotWritten);
        }
        drop(self);
        Ok(written.bytes())
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        // SAFETY: the library made it, and frees only what it allocated itself.
        unsafe { WebPPictureFree(&raw mut self.picture) };
    }
}

/// Where the library writes a file. In a box, because the library keeps its address.
struct Written(Box<WebPMemoryWriter>);

impl Written {
    fn new() -> Self {
        let mut writer = std::mem::MaybeUninit::uninit();
        // SAFETY: the library fills in all of it.
        Self(Box::new(unsafe {
            WebPMemoryWriterInit(writer.as_mut_ptr());
            writer.assume_init()
        }))
    }

    fn bytes(&self) -> Vec<u8> {
        if self.0.mem.is_null() {
            return Vec::new();
        }
        // SAFETY: the library wrote `size` bytes at `mem`.
        unsafe { slice::from_raw_parts(self.0.mem, self.0.size) }.to_vec()
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        // SAFETY: the library allocated it, and an empty one is fine too.
        unsafe { WebPMemoryWriterClear(&raw mut *self.0) };
    }
}

fn length(length: u32) -> Result<c_int, NotWritten> {
    if length == 0 || length > LONGEST {
        return Err(NotWritten);
    }
    c_int::try_from(length).map_err(|_| NotWritten)
}
