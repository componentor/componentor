//! How much memory a picture may take on this server. What a small server keeps on the disk, a larger one has in
//! memory, which is faster.
//!
//! Linux says how much there is, and how much of it is free. A container often has less than its computer, and each group
//! that it's in can have a limit of its own, so the smallest counts. Other systems aren't asked, and get as little as the
//! smallest server.

use std::fs;
use std::path::Path;
use std::time::Duration;

use componentor_pictures::LEAST_MEMORY;
use componentor_pictures::worker::BESIDES;

/// What stays free for everything else that the server does meanwhile.
const FOR_THE_REST: u64 = 60_000_000;
/// When less than this is free, the program that makes a picture is stopped. In a container, the system can stop
/// everything as soon as there is nothing left, and not only that program.
const TOO_LITTLE: u64 = 40_000_000;
/// How often that is looked at.
const EVERY: Duration = Duration::from_millis(150);
/// More makes nothing faster.
pub const MOST: u64 = 1_000_000_000;
/// With less, not even a small picture can be made.
const LEAST: u64 = 40_000_000;

/// How many bytes a picture may take now, besides what its program needs for itself. Never more than there is: a large
/// picture is kept on the disk then, and when there isn't enough even for that, whoever sent it is asked to try again
/// soon. `None` when it isn't worth a try.
pub fn for_a_picture() -> Option<u64> {
    from_free(free(Path::new("/")))
}

fn from_free(free: Option<u64>) -> Option<u64> {
    let Some(free) = free else { return Some(LEAST_MEMORY) };
    let most = free.saturating_sub(FOR_THE_REST + BESIDES);
    (most >= LEAST).then_some(most.min(MOST))
}

/// Ends when so little memory is free that nothing may take more. Never on a system that doesn't say it.
pub async fn runs_out() {
    runs_out_on(Path::new("/")).await;
}

async fn runs_out_on(root: &Path) {
    while free(root).is_some_and(|free| free >= TOO_LITTLE) {
        tokio::time::sleep(EVERY).await;
    }
    if free(root).is_none() {
        std::future::pending::<()>().await;
    }
}

/// How many bytes are free, or can be: what is only a copy of the disk goes away when it's needed.
fn free(root: &Path) -> Option<u64> {
    let of_computer = fs::read_to_string(root.join("proc/meminfo")).ok();
    let of_computer = of_computer.and_then(|text| number_after(&text, "MemAvailable:"));
    let groups = fs::read_to_string(root.join("proc/self/cgroup")).unwrap_or_default();
    let of_groups = groups.lines().filter_map(|line| {
        let mut parts = line.splitn(3, ':').skip(1);
        let (kinds, group) = (parts.next()?, parts.next()?);
        // Without a kind, it's the second version, which has one tree for everything.
        let (tree, names) = match kinds {
            "" => ("sys/fs/cgroup", NEW),
            kinds if kinds.split(',').any(|kind| kind == "memory") => ("sys/fs/cgroup/memory", OLD),
            _ => return None,
        };
        // A container can see its own group at the top, so every one on the way counts that is there.
        let group = Path::new(group.trim_start_matches('/'));
        let on_the_way = group.ancestors().map(|group| root.join(tree).join(group));
        on_the_way.filter_map(|group| free_in(&group, names)).min()
    });
    of_groups.chain(of_computer.map(|kilobytes| kilobytes * 1_024)).min()
}

/// The files that say how much a group may have, how much it has, and what of that is a copy of the disk.
struct Names {
    most: &'static str,
    used: &'static str,
    copies: [&'static str; 2],
}

const NEW: &Names = &Names {
    most: "memory.max",
    used: "memory.current",
    copies: ["active_file", "inactive_file"],
};
const OLD: &Names = &Names {
    most: "memory.limit_in_bytes",
    used: "memory.usage_in_bytes",
    copies: ["total_active_file", "total_inactive_file"],
};

fn free_in(group: &Path, names: &Names) -> Option<u64> {
    let read = |name| fs::read_to_string(group.join(name)).ok();
    // Without a limit, it's a word or a number that no computer has.
    let most: u64 = read(names.most)?.trim().parse().ok()?;
    let used: u64 = read(names.used)?.trim().parse().ok()?;
    let about = read("memory.stat").unwrap_or_default();
    let copies = names.copies.iter().filter_map(|name| number_after(&about, name)).sum();
    Some(most.saturating_sub(used.saturating_sub(copies)))
}

/// The number in the line that begins with `name`.
fn number_after(text: &str, name: &str) -> Option<u64> {
    let mut lines = text.lines().map(str::split_whitespace);
    lines.find_map(|mut words| (words.next() == Some(name)).then(|| words.next()?.parse().ok())?)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use componentor_pictures::LEAST_MEMORY;

    use super::{MOST, free, from_free, runs_out_on};

    /// A computer that is made of these files.
    fn free_on(files: &[(&str, &str)]) -> Option<u64> {
        let root = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        free(root.path())
    }

    const COMPUTER: (&str, &str) = (
        "proc/meminfo",
        "MemTotal:       8000000 kB\nMemFree:         100000 kB\nMemAvailable:    4000000 kB\n",
    );

    #[test]
    fn a_container_has_what_its_groups_have() {
        let new = [
            COMPUTER,
            ("proc/self/cgroup", "0::/\n"),
            ("sys/fs/cgroup/memory.max", "536870912\n"),
            ("sys/fs/cgroup/memory.current", "100000000\n"),
            (
                "sys/fs/cgroup/memory.stat",
                "anon 50000000\nactive_file 10000000\ninactive_file 30000000\n",
            ),
        ];
        assert_eq!(free_on(&new), Some(536_870_912 - 60_000_000));
        // The older way, seen from the inside: the group has a name that isn't there.
        let old = [
            COMPUTER,
            (
                "proc/self/cgroup",
                "5:cpu,cpuacct:/docker/abc\n4:memory:/docker/abc\n1:name=systemd:/docker/abc\n",
            ),
            ("sys/fs/cgroup/memory/memory.limit_in_bytes", "1073741824\n"),
            ("sys/fs/cgroup/memory/memory.usage_in_bytes", "90000000\n"),
            (
                "sys/fs/cgroup/memory/memory.stat",
                "inactive_file 1\ntotal_active_file 0\ntotal_inactive_file 20000000\n",
            ),
        ];
        assert_eq!(free_on(&old), Some(1_073_741_824 - 70_000_000));
    }

    #[test]
    fn the_smallest_limit_on_the_way_counts() {
        let files = [
            COMPUTER,
            ("proc/self/cgroup", "0::/system.slice/site.service\n"),
            ("sys/fs/cgroup/system.slice/memory.max", "2000000000\n"),
            ("sys/fs/cgroup/system.slice/memory.current", "1500000000\n"),
            ("sys/fs/cgroup/system.slice/site.service/memory.max", "max\n"),
            ("sys/fs/cgroup/system.slice/site.service/memory.current", "60000000\n"),
        ];
        assert_eq!(free_on(&files), Some(500_000_000));
        let group = ("proc/self/cgroup", "0::/\n");
        let none = ("sys/fs/cgroup/memory.max", "max\n");
        assert_eq!(free_on(&[COMPUTER, group, none]), Some(4_096_000_000));
        assert_eq!(free_on(&[]), None);
    }

    /// It was rounded up to what the largest photo needs. With 330 MB in use of 512, a container that ends as a whole when
    /// its memory is full took the site with it.
    #[test]
    fn a_picture_never_gets_more_than_there_is() {
        assert_eq!(from_free(None), Some(LEAST_MEMORY));
        // With 512 MB and a server that has just begun.
        assert_eq!(from_free(Some(480_000_000)), Some(360_000_000));
        assert_eq!(from_free(Some(536_870_912 - 330_000_000)), Some(86_870_912));
        assert_eq!(from_free(Some(150_000_000)), None);
        assert_eq!(from_free(Some(0)), None);
        assert_eq!(from_free(Some(64_000_000_000)), Some(MOST));
    }

    #[tokio::test(start_paused = true)]
    async fn it_is_said_when_memory_runs_out() {
        let root = tempfile::tempdir().unwrap();
        let has = |free: u64| {
            fs::create_dir_all(root.path().join("proc")).unwrap();
            fs::write(root.path().join("proc/meminfo"), format!("MemAvailable: {free} kB\n")).unwrap();
        };
        let second = std::time::Duration::from_secs(1);
        has(100_000);
        assert!(tokio::time::timeout(second, runs_out_on(root.path())).await.is_err());
        has(30_000);
        assert!(tokio::time::timeout(second, runs_out_on(root.path())).await.is_ok());
        // A system that says nothing.
        let nothing = root.path().join("nothing");
        assert!(tokio::time::timeout(second, runs_out_on(&nothing)).await.is_err());
    }
}
