use laravel::config::filesystems::{DiskConfig, Filesystems, LocalDisk};
use laravel::config::{self, Env};
use laravel::time::ToSpan;

/// Where files are (Decision 76): in `storage/app/private`, or with `FILESYSTEM_DISK=s3` in the S3-compatible
/// storage that the `AWS_` variables name.
///
/// The framework gives its disks web addresses of their own. Here they have none, because every file goes through
/// our own code, which decides who gets it and what it says about it.
#[config::section]
fn filesystems(env: &Env) -> Filesystems {
    let mut filesystems = Filesystems::from_env(env);
    filesystems.disks.remove("public");
    filesystems.add_disk("local", LocalDisk::new("storage/app/private"));
    if let Some(DiskConfig::S3(s3)) = filesystems.disks.remove("s3") {
        // Without a limit, a storage that stops answering would keep a picture in the works for ever.
        filesystems.add_disk("s3", s3.connect_timeout(5.seconds()).timeout(60.seconds()));
    }
    filesystems
}
