use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write as _};
use std::path::{Component, Path};

use componentor_migrations::Release;
use flate2::read::GzDecoder;
use tar::{Archive, EntryType};

/// The name of the program in an archive.
pub const PROGRAM: &str = "componentor-server";

const MOST_FILES: usize = 5_000;
const MOST_BYTES: u64 = 1024 * 1024 * 1024;
const DEEPEST: usize = 6;

/// Unpack the archive of `version` into `folder`, which must be there and empty. The program is in it as [`PROGRAM`].
///
/// The checksum has said that the archive is ours. This looks at it as if it weren't: only folders and plain files,
/// with plain names, inside one folder with the name we expect.
///
/// # Errors
///
/// Fails when there is anything else in it, when it has no program, or when it can't be written.
pub fn unpack(archive: impl Read, version: Release, folder: &Path) -> io::Result<()> {
    let top = format!("componentor-{version}");
    let mut left = MOST_BYTES;
    let mut has_program = false;
    // A little that unpacks to a lot stops here too, wherever it is in the archive.
    let mut archive = Archive::new(GzDecoder::new(archive).take(MOST_BYTES + 64 * 1024 * 1024));
    for (at, entry) in archive.entries()?.enumerate() {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let kind = entry.header().entry_type();
        let mut parts = path.components();
        let is_ours = parts.next() == Some(Component::Normal(top.as_ref()));
        let inside = parts.as_path().to_owned();
        let is_plain = inside.components().count() <= DEEPEST
            && inside
                .components()
                .all(|part| matches!(part, Component::Normal(name) if name.to_str().is_some_and(is_plain_name)));
        let is_known = matches!(kind, EntryType::Directory | EntryType::Regular);
        if at >= MOST_FILES || !is_ours || !is_plain || !is_known {
            return Err(unexpected("something in it isn't as we pack it"));
        }
        let to = folder.join(&inside);
        if kind == EntryType::Directory {
            fs::create_dir_all(&to)?;
            continue;
        }
        if inside.as_os_str().is_empty() {
            return Err(unexpected("its folder is a file"));
        }
        left = left
            .checked_sub(entry.size())
            .ok_or_else(|| unexpected("it's too large"))?;
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let is_program = inside == Path::new(PROGRAM);
        has_program |= is_program;
        let mut file = create(&to, is_program)?;
        io::copy(&mut entry, &mut file)?;
        file.flush()?;
        file.sync_all()?;
    }
    if has_program {
        Ok(())
    } else {
        Err(unexpected("there's no program in it"))
    }
}

/// A new file for this user only. It fails when there's one already, so nothing is written twice or through a link.
fn create(at: &Path, is_program: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, if is_program { 0o700 } else { 0o600 });
    #[cfg(not(unix))]
    let _ = is_program;
    options.open(at)
}

fn is_plain_name(name: &str) -> bool {
    !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+".contains(&byte))
}

fn unexpected(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tar::{Builder, Header};

    use super::*;

    /// Names are written straight into the header, because the library refuses to pack the bad ones.
    fn packed(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
        let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, kind, content) in entries {
            let mut header = Header::new_ustar();
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_entry_type(*kind);
            header.set_size(content.len() as u64);
            header.set_mode(0o777);
            if *kind == EntryType::Symlink {
                header.set_link_name("/etc").unwrap();
            }
            header.set_cksum();
            builder.append(&header, *content).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    const GOOD: (&str, EntryType, &[u8]) = ("componentor-0.1.1/componentor-server", EntryType::Regular, b"program");

    fn unpacked(archive: &[u8]) -> io::Result<tempfile::TempDir> {
        let folder = tempfile::tempdir()?;
        unpack(archive, "0.1.1".parse().unwrap(), folder.path())?;
        Ok(folder)
    }

    #[test]
    fn the_program_and_what_is_beside_it_are_unpacked() {
        let archive = packed(&[
            ("componentor-0.1.1/", EntryType::Directory, b""),
            GOOD,
            ("componentor-0.1.1/licenses/others.txt", EntryType::Regular, b"text"),
        ]);
        let folder = unpacked(&archive).unwrap();
        assert_eq!(fs::read(folder.path().join(PROGRAM)).unwrap(), b"program");
        assert_eq!(fs::read(folder.path().join("licenses/others.txt")).unwrap(), b"text");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |name: &str| fs::metadata(folder.path().join(name)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(PROGRAM) & 0o077, 0);
            assert_eq!(mode("licenses/others.txt") & 0o177, 0);
        }
    }

    #[test]
    fn nothing_else_is_unpacked() {
        for bad in [
            ("componentor-0.1.1/../evil", EntryType::Regular, &b"x"[..]),
            ("/componentor-0.1.1/evil", EntryType::Regular, b"x"),
            ("evil", EntryType::Regular, b"x"),
            ("componentor-0.1.2/componentor-server", EntryType::Regular, b"x"),
            ("componentor-0.1.1/link", EntryType::Symlink, b""),
            ("componentor-0.1.1/link", EntryType::Link, b""),
            ("componentor-0.1.1/pipe", EntryType::Fifo, b""),
            ("componentor-0.1.1/.hidden", EntryType::Regular, b"x"),
            ("componentor-0.1.1/a b", EntryType::Regular, b"x"),
            ("componentor-0.1.1/a/b/c/d/e/f/g", EntryType::Regular, b"x"),
            // Twice the same.
            GOOD,
        ] {
            assert!(unpacked(&packed(&[GOOD, bad])).is_err(), "{}", bad.0);
        }
        assert!(unpacked(&packed(&[("componentor-0.1.1/README.txt", EntryType::Regular, b"x")])).is_err());
    }

    #[test]
    fn half_an_archive_fails() {
        let archive = packed(&[GOOD]);
        assert!(unpacked(&archive[..archive.len() / 2]).is_err());
        assert!(unpacked(b"not an archive").is_err());
    }
}
