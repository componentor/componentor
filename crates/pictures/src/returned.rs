//! Memory goes back to the computer as soon as a picture is done.
//!
//! The usual allocator of Linux takes large pieces from the system, and gives them back when they are freed. But each
//! time it does, it raises the size from which it does so, up to 32 MB, and keeps smaller pieces for later. After a few
//! large pictures a server held 230 MB that nobody used, and the next picture came on top of it.
#![allow(unsafe_code)]

/// Pieces from this size on are always given back. A picture has few that are so large, so asking the system each time
/// costs nothing.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const LARGE: std::ffi::c_int = 256 * 1024;

/// It counts for the whole program from then on.
pub fn give_back_large_pieces() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: it only changes a number in the allocator, which has a lock for it.
        ONCE.call_once(|| unsafe {
            libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE);
        });
    }
}
