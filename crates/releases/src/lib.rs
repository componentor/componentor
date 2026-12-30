//! The signed list of releases, and what is in their archives (record 0012).
//!
//! | Module | What it does |
//! |---|---|
//! | `keys` | which keys count, and whether a signature is right |
//! | `list` | the list: what is in it, and which release a site can go to |
//! | `archive` | unpacks the program from an archive, and nothing that we didn't put there |
//! | `making` | keys and signatures, for `release/sign-release.sh` and tests |
//!
//! It asks nobody for anything and knows no site. The server does that.

mod archive;
mod keys;
mod list;
#[cfg(feature = "sign")]
pub mod making;

pub use archive::{PROGRAM, unpack};
pub use keys::{PluginSignature, PublicKey, Trust};
pub use list::{Download, List, MOST_BYTES, Platform, Published, Refused, Withdrawn};

/// What a file has, as 64 hexadecimal digits.
///
/// # Errors
///
/// Fails when the file can't be read.
pub fn sha256(mut file: impl std::io::Read) -> std::io::Result<String> {
    use std::fmt::Write as _;

    let mut digest = aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256);
    let mut piece = vec![0; 64 * 1024];
    loop {
        let read = match file.read(&mut piece) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        digest.update(&piece[..read]);
    }
    let mut hex = String::with_capacity(64);
    for byte in digest.finish().as_ref() {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}
