//! On other systems, nothing is ever kept on the disk. Pictures that don't fit in memory have smaller copies there.

use std::path::Path;

/// Nothing watches over the memory either.
pub const fn limit(_: u64) {}

/// There is never one.
pub enum Place {}

impl Place {
    pub const fn new(_: &Path, _: u64) -> Option<Self> {
        None
    }

    pub fn work<T>(self, _: u64, _: impl FnOnce() -> T) -> T {
        match self {}
    }
}
