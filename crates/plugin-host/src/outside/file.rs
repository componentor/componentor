//! Which file is started as a plugin's program.

use std::io;
use std::path::PathBuf;

/// The file to start: the server itself.
///
/// On a Mac, a signed server needs one exception from Apple's rules for that, `release/mac-exceptions.plist`.
///
/// # Errors
///
/// When the system doesn't say where this program is.
pub fn program() -> io::Result<PathBuf> {
    // This one is there also after a newer server has taken its place on the disk.
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe()
}
