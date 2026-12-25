//! Who can change a program. Whoever can do that is whoever runs it, so root never runs one that somebody else can change
//! (record 0012, Decision 23).

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use nix::unistd::{Uid, User};

const ROOT: u32 = 0;
/// Others than the owner may write.
const OTHERS_WRITE: u32 = 0o022;
/// In such a folder, such as `/tmp`, everybody may write, but only the owner of a file may replace it.
const STICKY: u32 = 0o1000;

/// A file or folder that somebody else can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Others {
    pub path: PathBuf,
    /// The number of the user who has it.
    pub owner: u32,
}

/// What somebody else than root can change of a program, if root runs this one. The program needn't be there yet.
#[must_use]
pub fn against_root(program: &Path) -> Option<Others> {
    if !rustix::process::geteuid().is_root() {
        return None;
    }
    // A folder that can't be looked at is no better.
    others(program, ROOT).unwrap_or_else(|_| {
        Some(Others {
            path: program.to_owned(),
            owner: ROOT,
        })
    })
}

/// The first part of a path that somebody else than `own` or root can change: the file, or a folder that it's in.
fn others(program: &Path, own: u32) -> io::Result<Option<Others>> {
    let mut there = program;
    // What isn't there yet is made by whoever may write in the folder above.
    let whole = loop {
        match fs::canonicalize(there) {
            Ok(whole) => break whole,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                there = there.parent().ok_or(error)?;
            }
            Err(error) => return Err(error),
        }
    };
    let mut parts: Vec<_> = whole.ancestors().collect();
    parts.reverse();
    for part in parts {
        let about = fs::symlink_metadata(part)?;
        let is_sticky = about.is_dir() && about.mode() & STICKY != 0;
        let is_ours = about.uid() == own || about.uid() == ROOT;
        if !is_ours || (about.mode() & OTHERS_WRITE != 0 && !is_sticky) {
            return Ok(Some(Others {
                path: part.to_owned(),
                owner: about.uid(),
            }));
        }
    }
    Ok(None)
}

impl Others {
    /// What is wrong, and what to do, for a person.
    #[must_use]
    pub fn say(&self, started: &Path) -> String {
        let path = self.path.display();
        if self.owner == ROOT {
            return format!(
                "Others than root can write in `{path}`, so root doesn't run the programs there. Take that right away \
                 from them, or run this as the user that the site belongs to."
            );
        }
        let known = User::from_uid(Uid::from_raw(self.owner)).ok().flatten();
        let name = known.map_or_else(|| format!("#{}", self.owner), |user| user.name);
        format!(
            "`{path}` belongs to the user {name}, so root doesn't run the programs there. Run this as {name} instead, \
             such as with `sudo -u '{name}' {} …`.",
            started.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    #[test]
    fn every_folder_above_a_program_counts() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let own = fs::metadata(&folder).unwrap().uid();
        let inside = folder.join("programs/0.1.1");
        fs::create_dir_all(&inside).unwrap();
        let program = inside.join("componentor-server");
        fs::write(&program, "").unwrap();
        let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        for path in [&folder.join("programs"), &inside] {
            mode(path, 0o755);
        }
        mode(&program, 0o700);
        assert_eq!(others(&program, own).unwrap(), None);
        // Also before it's there.
        assert_eq!(
            others(&folder.join("programs/0.1.2/componentor-server"), own).unwrap(),
            None
        );
        for (path, right, wrong) in [
            (&program, 0o700, 0o722),
            (&inside, 0o755, 0o775),
            (&folder.join("programs"), 0o755, 0o777),
        ] {
            mode(path, wrong);
            let found = others(&program, own).unwrap().unwrap();
            assert_eq!((&found.path, found.owner), (path, own));
            mode(path, right);
        }
        // As in /tmp.
        mode(&folder.join("programs"), 0o1777);
        assert_eq!(others(&program, own).unwrap(), None);
        // Somebody else has it.
        if own != ROOT {
            let found = others(&program, own + 1).unwrap().unwrap();
            assert_eq!(found.owner, own);
            assert!(found.say(Path::new("/opt/componentor-server")).contains("sudo -u"));
        }
    }
}
