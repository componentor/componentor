//! Whether the site's files last longer than the container that it runs in.
//!
//! A container has a disk of its own that is gone with it: after an upgrade, or when the computer that it was on
//! stops. Everything works until then, so whoever forgot the volume finds out when the site is lost. That is why the
//! site says so from the start, in its log, in the setup and to administrators.

use std::path::{Path, PathBuf};

/// The image sets this, because some of the disks that containers get look like any other.
const IN_IMAGE: &str = "COMPONENTOR_IN_CONTAINER";

/// The site's folders that are lost with the container. None on any other computer, and with volumes.
#[derive(Debug, Clone, Default)]
pub struct Lasting {
    pub lost: Vec<PathBuf>,
}

impl Lasting {
    #[must_use]
    pub fn of(folders: &[PathBuf]) -> Self {
        // Only Linux has this file, and only there do containers run.
        let Ok(mounts) = std::fs::read_to_string("/proc/self/mountinfo") else {
            return Self::default();
        };
        let in_image = std::env::var_os(IN_IMAGE).is_some();
        let real = |folder: &PathBuf| folder.canonicalize().unwrap_or_else(|_| folder.clone());
        let mut lost: Vec<_> = folders
            .iter()
            .map(real)
            .filter(|folder| is_lost(&mounts, folder, in_image))
            .collect();
        // Not both a folder and one inside it.
        let all = lost.clone();
        lost.retain(|folder| !all.iter().any(|other| other != folder && folder.starts_with(other)));
        lost.dedup();
        Self { lost }
    }

    /// What to do, for whoever reads the log.
    #[must_use]
    pub fn warning(&self) -> Option<String> {
        let first = self.lost.first()?;
        let all: Vec<_> = self
            .lost
            .iter()
            .map(|folder| format!("`{}`", folder.display()))
            .collect();
        Some(format!(
            "NOTHING ON THIS SITE WILL LAST. Its content is in {} inside the container, and is gone when the container \
             is. Start it with a volume there, such as `-v componentor:{}`.",
            all.join(" and "),
            first.display(),
        ))
    }
}

/// Whether `folder` is on a disk that goes away, by what Linux says is mounted where (`man 5 proc_pid_mountinfo`).
fn is_lost(mounts: &str, folder: &Path, in_image: bool) -> bool {
    // The one that is deepest, and the last of several at the same place, is what the folder is on.
    let on = mounts
        .lines()
        .filter_map(Mount::read)
        .filter(|mount| folder.starts_with(&mount.at))
        .max_by_key(|mount| mount.at.components().count());
    on.is_some_and(|on| {
        let is_containers = matches!(on.kind, "overlay" | "aufs" | "tmpfs" | "ramfs");
        // Kubernetes deletes such a folder with the pod, although it's on a real disk.
        let is_pods = on.root.contains("kubernetes.io~empty-dir");
        is_containers || is_pods || (in_image && on.at == Path::new("/"))
    })
}

struct Mount<'a> {
    /// The folder on the disk itself.
    root: &'a str,
    at: PathBuf,
    kind: &'a str,
}

impl<'a> Mount<'a> {
    fn read(line: &'a str) -> Option<Self> {
        let (place, disk) = line.split_once(" - ")?;
        let mut place = place.split(' ').skip(3);
        let root = place.next()?;
        // Linux writes a space as \040, and three other signs in the same way.
        let at = place
            .next()?
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\134", "\\");
        Some(Self {
            root,
            at: at.into(),
            kind: disk.split(' ').next()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCKER: &str = "\
700 600 0:80 / / rw,relatime master:1 - overlay overlay rw,lowerdir=/a,upperdir=/b
701 700 0:83 / /proc rw,nosuid - proc proc rw
702 700 0:84 / /dev rw,nosuid - tmpfs tmpfs rw,size=65536k";

    fn lost(more: &str, folder: &str, in_image: bool) -> bool {
        is_lost(&format!("{DOCKER}\n{more}"), Path::new(folder), in_image)
    }

    #[test]
    fn a_container_without_a_volume_loses_everything() {
        assert!(lost("", "/app/storage", true));
        assert!(lost("", "/app/storage", false));
        // A volume somewhere else, or with nearly the same name, is no help.
        assert!(lost("9 700 8:1 /x /data rw - ext4 /dev/sda1 rw", "/app/storage", true));
        assert!(lost(
            "9 700 8:1 /x /app/stor rw - ext4 /dev/sda1 rw",
            "/app/storage",
            true
        ));
        assert!(lost(
            "9 700 0:9 / /app/storage rw - tmpfs tmpfs rw",
            "/app/storage",
            true
        ));
    }

    #[test]
    fn a_volume_lasts() {
        for volume in [
            "9 700 8:1 /var/lib/docker/volumes/componentor/_data /app/storage rw,relatime master:1 - ext4 /dev/sda1 rw",
            "9 700 0:42 /home/ann/site /app/storage rw - virtiofs mac rw",
            "9 700 0:42 / /app rw - nfs4 server:/x rw",
        ] {
            assert!(!lost(volume, "/app/storage", true), "{volume}");
            assert!(!lost(volume, "/app/storage/app", true), "{volume}");
        }
        let with_space = r"9 700 8:1 /x /my\040site rw - ext4 /dev/sda1 rw";
        assert!(!lost(with_space, "/my site/storage", true));
    }

    #[test]
    fn a_folder_that_kubernetes_deletes_with_the_pod_does_not_last() {
        let folder = "9 700 8:1 /var/lib/kubelet/pods/1-2/volumes/kubernetes.io~empty-dir/storage /app/storage rw - \
                      ext4 /dev/sda1 rw";
        assert!(lost(folder, "/app/storage", true));
        assert!(!lost(&folder.replace("empty-dir", "csi"), "/app/storage", true));
    }

    #[test]
    fn an_ordinary_computer_keeps_its_files() {
        let mounts = "1 0 8:1 / / rw,relatime - ext4 /dev/sda1 rw\n2 1 0:30 / /tmp rw - tmpfs tmpfs rw";
        assert!(!is_lost(mounts, Path::new("/home/ann/Componentor/storage"), false));
        assert!(is_lost(mounts, Path::new("/tmp/site"), false));
        // A container that doesn't use layers looks like this too, but its image says what it is.
        assert!(is_lost(mounts, Path::new("/app/storage"), true));
        assert!(!is_lost("nonsense\n\n - ", Path::new("/app/storage"), true));
    }
}
