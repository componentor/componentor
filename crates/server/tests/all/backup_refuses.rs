//! What a backup, a restore and a clean-up refuse, or go on with, when something isn't as it should be (record 0010,
//! decisions 19 to 23).

use std::path::{Path, PathBuf};
use std::process::Command;

use app::backup::archive::Archive;
use componentor_core::{Kind, Scalar};
use componentor_migrations::testing::{connect, execute};
use laravel::testing::MakesHttpRequests as _;

use crate::backup::*;
use crate::backup_keeps::*;
use crate::support::*;

fn sql(site: &Site, statement: &str) -> impl Future<Output = ()> {
    let (url, statement) = (site.url(), statement.to_owned());
    async move {
        let db = connect(&url);
        execute(&db, statement).await;
        db.close().await;
    }
}

/// The disk with the site is gone, and whoever starts the container makes a new one.
fn lose_everything(site: &Site) {
    for entry in std::fs::read_dir(&site.folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            std::fs::remove_dir_all(path).unwrap();
        } else {
            std::fs::remove_file(path).unwrap();
        }
    }
}

/// The same command runs every night, whatever has happened to the site.
#[tokio::test]
async fn an_empty_site_never_replaces_the_only_good_backup() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    let good = std::fs::read(&to).unwrap();
    let nightly = ["backup", to.to_str().unwrap(), "--overwrite"];
    let is_refused = async |site: &Site, why: &str| {
        let said = fails(site, &nightly).await;
        assert!(said.contains(why) && said.contains("wasn't replaced"), "{why}: {said}");
        assert_eq!(std::fs::read(&to).unwrap(), good, "{why}");
        // The new one is there too, and only once.
        let there = files_in(out.path());
        assert_eq!(there.len(), 2, "{there:?}");
        let new = there.iter().find(|path| **path != to).unwrap();
        assert!(said.contains(new.to_str().unwrap()), "{said}");
        Archive::check(std::fs::File::open(new).unwrap()).unwrap();
        new.clone()
    };

    let lost = site.copied().await;
    lose_everything(&lost);
    succeeds(&lost, &["migrate", "--force"]).await;
    is_refused(&lost, "another site").await;
    is_refused(&lost, "another site").await;
    std::fs::remove_file(is_refused(&lost, "another site").await).unwrap();
    // Someone sets it up again, with as much as there was. An older program wrote no number into its backups.
    lose_everything(&lost);
    lost.fill().await;
    let new = is_refused(&lost, "another site").await;
    std::fs::remove_file(new).unwrap();
    // Only the number is another one, such as that of a copy on another computer.
    let elsewhere = site.copied().await;
    std::fs::write(side(&elsewhere, ".id"), "0".repeat(32)).unwrap();
    let new = is_refused(&elsewhere, "another site").await;
    std::fs::remove_file(new).unwrap();

    for (why, statements) in [
        ("posts and pages", &["DELETE FROM posts"][..]),
        ("has pictures", &["DELETE FROM media", "DELETE FROM media_files"]),
    ] {
        let less = site.copied().await;
        for statement in statements {
            sql(&less, statement).await;
        }
        let new = is_refused(&less, why).await;
        std::fs::remove_file(new).unwrap();
    }
    // The database is there, but no file of any picture is.
    let bare = site.copied().await;
    std::fs::remove_dir_all(bare.folder.join("storage/app/private/media")).unwrap();
    let new = is_refused(&bare, "has pictures").await;
    std::fs::remove_file(new).unwrap();
    // One that has only the pictures doesn't take the place of one that has it all.
    let said = fails(&site, &["backup", to.to_str().unwrap(), "--overwrite", "--pictures"]).await;
    assert!(said.contains("only pictures"), "{said}");
    assert_eq!(std::fs::read(&to).unwrap(), good);
    std::fs::remove_file(files_in(out.path()).into_iter().find(|path| *path != to).unwrap()).unwrap();

    // Ordinary editing: another title.
    site.edit(Kind::Post, "title", &Scalar::Text("Other".into())).await;
    succeeds(&site, &nightly).await;
    assert_eq!(files_in(out.path()), std::slice::from_ref(&to));
    assert_ne!(std::fs::read(&to).unwrap(), good);
    std::fs::write(&to, &good).unwrap();
    succeeds(&lost, &["restore", to.to_str().unwrap(), "--force"]).await;
    assert_eq!(lost.content().await, before);
}

/// Backups from before they had the site's number in them are told apart by the people.
#[tokio::test]
async fn a_backup_without_a_number_is_known_by_its_people() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    let make = async |site: &Site| {
        let app = site.start();
        let made = app.scope(async || back_up(&to, true, &mut |_| {}).await.unwrap()).await;
        drop(app);
        site.closed().await;
        made.instead
    };
    assert!(make(&site).await.is_none());
    assert!(make(&site).await.is_none());
    let good = std::fs::read(&to).unwrap();
    assert!(make(&Site::filled().await).await.is_some());
    assert_eq!(std::fs::read(&to).unwrap(), good);
}

/// `--overwrite` is only for our own backups. A slip of the finger costs nobody a file.
#[tokio::test]
async fn only_a_backup_is_ever_overwritten() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let nowhere = out.path().join("nowhere");
    std::os::unix::fs::symlink(out.path().join("gone"), &nowhere).unwrap();
    for (name, content) in [(".env", "APP_KEY=mine"), ("notes.tar", "not a tar file")] {
        let file = out.path().join(name);
        std::fs::write(&file, content).unwrap();
        for more in [&[][..], &["--pictures"]] {
            let mut arguments = vec!["backup", file.to_str().unwrap(), "--overwrite"];
            arguments.extend(more);
            // Every night, so there must be a backup anyway. It gets one name, not a new one each time.
            for _ in 0..2 {
                let said = fails(&site, &arguments).await;
                assert!(said.contains("isn't a backup"), "{name}: {said}");
                assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
                let new = out.path().join(format!("{name}.new"));
                assert!(said.contains(new.to_str().unwrap()), "{name}: {said}");
                Archive::check(std::fs::File::open(&new).unwrap()).unwrap();
            }
            std::fs::remove_file(out.path().join(format!("{name}.new"))).unwrap();
        }
    }
    for other in ["/dev/null", nowhere.to_str().unwrap()] {
        let said = fails(&site, &["backup", other, "--overwrite"]).await;
        assert!(said.contains("isn't a backup"), "{other}: {said}");
    }
    // Nor one whose beginning is something else now. Nobody can tell that it was a backup.
    let good = std::fs::read(&to).unwrap();
    let mut other = good.clone();
    other[..512].fill(b'x');
    std::fs::write(&to, &other).unwrap();
    fails(&site, &["backup", to.to_str().unwrap(), "--overwrite"]).await;
    assert_eq!(std::fs::read(&to).unwrap(), other);
    std::fs::rename(out.path().join("site.tar.new"), &to).unwrap();
    // One that is damaged may have good parts, so it only gets another name.
    let mut damaged = std::fs::read(&to).unwrap();
    let half = damaged.len() / 2;
    damaged[half] ^= 1;
    std::fs::write(&to, &damaged).unwrap();
    let said = succeeds(&site, &["backup", to.to_str().unwrap(), "--overwrite"]).await;
    Archive::check(std::fs::File::open(&to).unwrap()).unwrap();
    let older = files_in(out.path())
        .into_iter()
        .find(|path| path.to_str().unwrap().contains(".older-"))
        .unwrap();
    assert!(said.contains(older.to_str().unwrap()), "{said}");
    assert_eq!(std::fs::read(older).unwrap(), damaged);
}

/// A site that somebody only tried is no reason to delete the pictures of the real one.
#[tokio::test]
async fn what_the_site_lacks_altogether_isn_t_deleted_without_a_person() {
    if is_another_database() {
        return;
    }
    let small = Site::new();
    small.run("migrate").await.assert_successful();
    let app = small.start();
    drop(ann(&app).await);
    drop(app);
    small.closed().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    succeeds(&small, &["backup", to.to_str().unwrap()]).await;

    let site = Site::filled().await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    let (beside, stored) = (site.beside(), site.stored());
    let said = fails(&site, &["restore:clean-up", "--force"]).await;
    assert!(
        said.contains("Nothing was deleted") && said.contains(&beside[0]),
        "{said}"
    );
    assert_eq!((site.beside(), site.stored()), (beside, stored));
}

/// Permissions that are wrong, or a bad place on the disk, cost one picture and not the backup.
#[cfg(unix)]
#[tokio::test]
async fn one_picture_that_can_t_be_read_stops_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    let one = originals(&site).remove(0);
    let allow = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(&one, 0o000);
    if std::fs::read(&one).is_ok() {
        // Whoever runs this may read everything.
        return;
    }
    let name = one.strip_prefix(site.folder.join("storage/app/private")).unwrap();
    let said = succeeds(&site, &["backup", to.to_str().unwrap(), "--overwrite"]).await;
    assert!(said.contains("1 file of a picture is unreadable"), "{said}");
    assert!(said.contains(name.to_str().unwrap()), "{said}");
    let archive = Archive::check(std::fs::File::open(&to).unwrap()).unwrap();
    assert_eq!(archive.pictures.len(), before.files.len() - 1, "nothing is made up");
    // The older one has it.
    let older = files_in(out.path()).into_iter().find(|path| *path != to).unwrap();
    let pictures = out.path().join("pictures.tar");
    std::fs::copy(&older, &pictures).unwrap();
    succeeds(&site, &["restore", older.to_str().unwrap(), "--force"]).await;
    assert_eq!(site.content().await, before);
    // Also where it can't be put back, such as in a folder that nobody may write in.
    let folder = one.parent().unwrap();
    allow(&one, 0o000);
    allow(folder, 0o500);
    let said = succeeds(&site, &["restore", older.to_str().unwrap(), "--force"]).await;
    allow(folder, 0o700);
    assert!(
        said.contains("1 file of a picture is") && said.contains(name.to_str().unwrap()),
        "{said}"
    );
    allow(&one, 0o600);
    assert_eq!(site.content().await, before);

    // The storage itself, or all that is in it, is another matter.
    let good = std::fs::read(&older).unwrap();
    let media = site.folder.join("storage/app/private/media");
    let folders: Vec<PathBuf> = std::fs::read_dir(&media)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    for closed in [vec![media], folders] {
        for folder in &closed {
            allow(folder, 0o000);
        }
        let new = out.path().join("new.tar");
        let backup = site.run_for_real(&["backup", new.to_str().unwrap()]).await;
        let restore = site
            .run_for_real(&["restore", older.to_str().unwrap(), "--force"])
            .await;
        for folder in &closed {
            allow(folder, 0o700);
        }
        for done in [backup, restore] {
            let said = String::from_utf8_lossy(&done.stderr).into_owned();
            assert!(
                !done.status.success() && said.contains("storage for pictures can't be read"),
                "{said}"
            );
        }
        assert!(!new.exists());
        assert_eq!(site.content().await, before);
    }
    assert_eq!(std::fs::read(&older).unwrap(), good);
}

/// A program of our own that is another version, or `sqlite3`, has no lock of ours. SQLite's own locks tell.
#[tokio::test]
async fn a_damaged_database_that_somebody_has_open_is_never_replaced() {
    if is_another_database() {
        return;
    }
    let (filled, _out, to) = with_backup().await;
    let before = filled.content().await;
    let site = filled.copied().await;
    ruin_an_index(&site).await;
    let ruined = std::fs::read(site.database()).unwrap();
    let other = connect(&site.url());
    other
        .query("SELECT count(*) FROM options")
        .scalar::<i64>()
        .await
        .unwrap();
    let restore = ["restore", to.to_str().unwrap(), "--force"];
    let said = fails(&site, &restore).await;
    assert!(said.contains("The site is running"), "{said}");
    assert_eq!(site.beside(), [""; 0]);
    other.close().await;
    assert_eq!(std::fs::read(site.database()).unwrap(), ruined);
    succeeds(&site, &restore).await;
    assert_eq!(site.content().await, before);
}

/// Damage that nobody notices until all of the database is read.
async fn ruin_an_index(site: &Site) {
    let db = connect(&site.url());
    execute(&db, "PRAGMA wal_checkpoint(TRUNCATE)".into()).await;
    let page = db
        .query("SELECT rootpage FROM sqlite_schema WHERE type = 'index' AND name = 'media_hash_index'")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap();
    db.close().await;
    let mut bytes = std::fs::read(site.database()).unwrap();
    let page = usize::try_from(page).unwrap();
    bytes[(page - 1) * 4096..page * 4096].fill(0xff);
    std::fs::write(site.database(), bytes).unwrap();
}

/// A library that makes the system refuse some locks, as shared disks do, and the setting that loads it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub async fn without(what: &str, folder: &Path) -> (&'static str, String) {
    const SOURCE: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <sys/file.h>
#if defined(__APPLE__)
#define REPLACE(new, old) __attribute__((used, section("__DATA,__interpose"))) \
    static struct { const void *new_one, *old_one; } replaced_##old = { (void *)new, (void *)old }
#ifdef FLOCK
static int none(int file, int how) { errno = ENOTSUP; return -1; }
REPLACE(none, flock);
#endif
#ifdef ASKING
/* SQLite asks for one byte at a time itself, and needs the answer. */
static int never(int file, int what, ...) {
    va_list more;
    va_start(more, what);
    long argument = va_arg(more, long);
    va_end(more);
    if (what == F_GETLK && ((struct flock *)argument)->l_len == 512) { errno = ENOTSUP; return -1; }
    return fcntl(file, what, argument);
}
REPLACE(never, fcntl);
#endif
#else
int flock(int file, int how) { errno = ENOTSUP; return -1; }
#endif
"#;
    let (source, library) = (folder.join("without.c"), folder.join(format!("{what}.so")));
    std::fs::write(&source, SOURCE).unwrap();
    let mut compiling = Command::new("cc");
    compiling
        .args(["-shared", "-fPIC", &format!("-D{what}"), "-o"])
        .args([&library, &source]);
    let compiled = run_program(&mut compiling).await;
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let setting = if cfg!(target_os = "macos") {
        "DYLD_INSERT_LIBRARIES"
    } else {
        "LD_PRELOAD"
    };
    (setting, library.to_str().unwrap().to_owned())
}

/// All of our locks fail there: that of the program, of a backup, and of migrating.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[tokio::test]
async fn on_a_disk_that_can_t_lock_files_everything_works() {
    if is_another_database() {
        return;
    }
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    let (setting, library) = without("FLOCK", out.path()).await;
    let site = Site::filled().await;
    let before = site.content().await;
    let site = site.with(setting, &library);
    let warns = |said: &str| {
        assert!(
            said.contains("can't lock files") || said.contains("can't lock files"),
            "{said}"
        )
    };
    warns(&succeeds(&site, &["migrate", "--force"]).await);
    warns(&succeeds(&site, &["backup", to.to_str().unwrap()]).await);
    warns(&succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await);
    succeeds(&site, &["restore:clean-up", "--force"]).await;
    // An older one, which must be migrated on the way.
    let old = Site::new().with(setting, &library);
    let db = connect(&old.url());
    older(&db).await;
    db.close().await;
    succeeds(&old, &["migrate", "--force", "--copy-exists"]).await;
    assert_eq!(site.content().await, before);
}

/// When not even SQLite's locks say anything, only a person can know that nobody has a damaged database open.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_damaged_database_needs_a_person_where_nobody_can_tell_who_has_it_open() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    let (setting, library) = without("ASKING", out.path()).await;
    let site = site.with(setting, &library);
    // A whole one tells by itself.
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    succeeds(&site, &["restore:clean-up", "--force"]).await;
    ruin_an_index(&site).await;
    let ruined = std::fs::read(site.database()).unwrap();
    let said = fails(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    assert!(said.contains("without `--force`"), "{said}");
    let said = fails(&site, &["restore", to.to_str().unwrap()]).await;
    assert!(
        said.contains("has it open") && said.contains("Nothing was changed"),
        "{said}"
    );
    assert_eq!(std::fs::read(site.database()).unwrap(), ruined);
    let site = site.with(setting, "");
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    assert_eq!(site.content().await, before);
}

/// With one bucket for two sites, the first that says so may delete. So people must know when nobody has.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_storage_that_is_nobody_s_is_spoken_about() {
    if is_another_database() {
        return;
    }
    let (disk, _folder) = super::files::s3().await;
    let in_s3 = |site: Site| {
        site.with("FILESYSTEM_DISK", "s3")
            .with("AWS_BUCKET", "pictures")
            .with("AWS_DEFAULT_REGION", "eu-north-1")
            .with("AWS_ACCESS_KEY_ID", "the-key")
            .with("AWS_SECRET_ACCESS_KEY", "the-secret")
            .with("AWS_ENDPOINT", disk.endpoint.as_deref().unwrap())
            .with("AWS_USE_PATH_STYLE_ENDPOINT", "true")
    };
    let (site, out, to) = with_backup().await;
    let there = in_s3(Site::new());
    there
        .run(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("doesn't say which site it belongs to");
    // What can't be written down is said, and the backup is made all the same.
    std::fs::write(side(&there, ".id"), "changed").unwrap();
    there
        .run(&format!("backup {}", out.path().join("other.tar").display()))
        .await
        .assert_successful()
        .assert_error_output_contains("Nobody knows now that the pictures belong to this site");
    std::fs::remove_file(side(&there, ".id")).unwrap();
    there
        .run(&format!("backup {}", out.path().join("again.tar").display()))
        .await
        .assert_successful()
        .assert_error_output_missing("Nobody knows");
    there
        .run(&format!("restore {} --force", to.display()))
        .await
        .assert_successful()
        .assert_error_output_missing("which site it belongs to");
    drop(site);
}

/// As with `docker run -i ... restore - < site.tar`, for a file that the container can't read.
#[tokio::test]
async fn a_backup_can_be_sent_to_the_program() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    let send = async |site: &Site, file: &Path, arguments: &[&str]| {
        let file = std::fs::File::open(file).unwrap();
        let done = site.run_for_real_with(arguments, file.into()).await;
        let said = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
        let left = files_in(&site.folder);
        assert!(
            !left.iter().any(|path| path.to_str().unwrap().contains("receiving")),
            "{left:?}"
        );
        (done.status.success(), said.into_owned())
    };

    // On a new server there is nothing to ask about.
    let new = Site::new();
    let (worked, said) = send(&new, &to, &["restore", "-"]).await;
    assert!(worked, "{said}");
    assert_eq!(new.content().await.files, before.files);
    assert_eq!(new.content().await.rows["posts"], before.rows["posts"]);

    // Nobody can answer, so it takes the flag, and all is checked as in any other backup.
    sql(&site, "UPDATE posts SET title = 'Other'").await;
    let changed = site.content().await;
    let good = std::fs::read(&to).unwrap();
    let mut spoiled = good.clone();
    let middle = good.len() / 2;
    spoiled[middle] ^= 1;
    let bad = out.path().join("bad.tar");
    for (bytes, arguments, says) in [
        (&good[..], &["restore", "-"][..], "add `--force`"),
        (&good[..good.len() / 2], &["restore", "-", "--force"], "damaged"),
        (&spoiled, &["restore", "-", "--force"], "damaged"),
        (&[b'x'; 300_000], &["restore", "-", "--force"], "isn't a backup"),
        (b"", &["restore", "-", "--force"], "isn't a backup"),
    ] {
        std::fs::write(&bad, bytes).unwrap();
        let (worked, said) = send(&site, &bad, arguments).await;
        assert!(
            !worked && said.contains(says) && said.contains("Nothing was changed"),
            "{says}: {said}"
        );
        assert_eq!(site.content().await, changed, "{says}");
    }
    let running = site.start();
    let _ = running.get("/up").await;
    let (worked, said) = send(&site, &to, &["restore", "-", "--force"]).await;
    assert!(!worked && said.contains("The site is running"), "{said}");
    drop(running);
    site.closed().await;
    let (worked, said) = send(&site, &to, &["restore", "-", "--force"]).await;
    assert!(worked, "{said}");
    assert_eq!(site.content().await.rows["posts"], before.rows["posts"]);

    #[cfg(unix)]
    if !rustix::process::getuid().is_root() {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o000)).unwrap();
        let said = fails(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
        assert!(said.contains("restore - < site.tar"), "{said}");
    }
}
