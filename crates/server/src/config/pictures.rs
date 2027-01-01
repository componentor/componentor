use std::path::PathBuf;

use componentor_pictures::Limits;
use laravel::config::{Section, config};

use crate::media::MOST_MEMORY_FOR_A_PICTURE;

/// What a picture may be (record 0009, Decision 15).
#[derive(Debug, Clone, Section)]
pub struct Pictures {
    #[env("PICTURE_MAX_MEGABYTES", default = 25)]
    pub megabytes: u32,
    /// Width times height, in millions.
    #[env("PICTURE_MAX_MEGAPIXELS", default = 50)]
    pub megapixels: u32,
    /// The same for a moving picture, all the pictures in it together.
    #[env("PICTURE_MAX_MOVING_MEGAPIXELS", default = 100)]
    pub moving_megapixels: u32,
    /// The same for a video that is to be behind something. It's short and without much detail, or visitors on a phone wait.
    #[env("VIDEO_MAX_MEGABYTES", default = 50)]
    pub video_megabytes: u32,
    /// What all pictures of the site may take together, with their copies. No limit when it's left out.
    #[env("PICTURE_TOTAL_MAX_MEGABYTES")]
    pub total_megabytes: Option<u32>,
    /// The most memory that one picture may take while its copies are made. It's never more than what is free then,
    /// whatever this says.
    #[env("PICTURE_MEMORY_MEGABYTES")]
    pub memory_megabytes: Option<u32>,
    /// Where large pictures are kept for a moment if they don't fit in memory. In the server's own storage when it's
    /// left out. It must be on a disk.
    #[env("PICTURE_WORK_FOLDER")]
    pub work_folder: Option<PathBuf>,
}

impl Pictures {
    #[must_use]
    pub fn limits(&self) -> Limits {
        Limits {
            bytes: self.largest(),
            pixels: u64::from(self.megapixels) * 1_000_000,
            motion: u64::from(self.moving_megapixels) * 1_000_000,
            memory: self
                .memory_megabytes
                .map_or(MOST_MEMORY_FOR_A_PICTURE, |most| u64::from(most) * 1_000_000),
            folder: Some(self.folder()),
            ..Limits::default()
        }
    }

    /// The most bytes that a file can have.
    #[must_use]
    pub fn largest(&self) -> u64 {
        u64::from(self.megabytes) << 20
    }

    /// The same for a video.
    #[must_use]
    pub fn largest_video(&self) -> u64 {
        u64::from(self.video_megabytes) << 20
    }

    fn folder(&self) -> PathBuf {
        let own = || config().app.storage_path("app");
        let folder = self.work_folder.clone().unwrap_or_else(own);
        // The program that uses it may begin somewhere else.
        std::path::absolute(&folder).unwrap_or(folder)
    }

    /// How many bytes all pictures may take together, if there's a limit.
    #[must_use]
    pub fn room(&self) -> Option<u64> {
        self.total_megabytes.map(|most| u64::from(most) << 20)
    }
}
