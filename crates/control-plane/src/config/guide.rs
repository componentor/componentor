use laravel::config::Section;

/// The guide (record 0008, Decision 22) and the download page as it is once there is something to download, and the only place that knows where people download from.
#[derive(Debug, Section)]
pub struct Guide {
    /// Without this, the guide's addresses are like any other that doesn't exist, and the download page says that there's
    /// nothing yet. It also needs the two below, and
    /// `NEWEST_VERSION`, because its commands have them.
    #[env("GUIDE_OPEN", default = false)]
    pub is_open: bool,
    /// The address of the folder with the files that `release/build.sh` makes, without a slash at the end.
    #[env("DOWNLOADS_FROM", default = "")]
    pub downloads: String,
    /// The container image without its version, as it's written after `docker run`.
    #[env("IMAGE_FROM", default = "")]
    pub image: String,
}
