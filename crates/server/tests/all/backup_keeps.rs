//! Nothing is deleted or overwritten before it's certain that what stays is good (record 0010, decisions 19 and 20).

use std::path::{Path, PathBuf};
use std::process::Command;

use app::backup::Step;
use app::backup::archive::Archive;
use app::backup::upgrade::{BeforeMigrating, KEPT};
use app::files::FilesOn;
use componentor_core::files::FileKey;
use componentor_core::ports::Files as _;
use componentor_migrations::testing::{connect, execute, rows};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::json;

use crate::backup::*;
use crate::backup_ages::{begin_to_count, pass_days, upgrade};
use crate::photos::photo;
use crate::support::*;

const DAY: std::time::Duration = std::time::Duration::from_hours(24);

/// A site, and a backup of it outside its folder.
pub async fn with_backup() -> (Site, tempfile::TempDir, PathBuf) {
    let site = Site::filled().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    (site, out, to)
}

/// What a real program says, which must have ended well.
pub async fn succeeds(site: &Site, arguments: &[&str]) -> String {
    let done = site.run_for_real(arguments).await;
    let said = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{arguments:?}: {said}");
    said.into_owned()
}

pub async fn fails(site: &Site, arguments: &[&str]) -> String {
    let done = site.run_for_real(arguments).await;
    let said = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
    assert!(!done.status.success(), "{arguments:?}: {said}");
    said.into_owned()
}

pub fn side(site: &Site, end: &str) -> PathBuf {
    site.folder.join(format!("database.sqlite{end}"))
}

pub fn originals(site: &Site) -> Vec<PathBuf> {
    let mut files = files_in(&site.folder.join("storage/app/private/media"));
    files.retain(|path| path.ends_with("original"));
    files
}

/// The database with what SQLite has beside it while somebody writes.
async fn with_a_log(site: &Site) -> [(&'static str, Vec<u8>); 3] {
    let db = connect(&site.url());
    execute(&db, "PRAGMA journal_mode = WAL".into()).await;
    execute(&db, "PRAGMA wal_autocheckpoint = 0".into()).await;
    execute(&db, "CREATE TABLE later (x)".into()).await;
    for _ in 0..50 {
        execute(&db, "INSERT INTO later VALUES (randomblob(3000))".into()).await;
    }
    let read = |end| std::fs::read(side(site, end)).unwrap();
    let found = [
        ("-wal", read("-wal")),
        ("-shm", read("-shm")),
        ("-journal", b"a journal".to_vec()),
    ];
    execute(&db, "DROP TABLE later".into()).await;
    db.close().await;
    found
}

/// The log of a database that is gone would spoil the restored one, and may be all that is left of the old one.
#[tokio::test]
async fn what_is_left_beside_a_lost_database_is_kept_and_harms_nothing() {
    if is_another_database() {
        return;
    }
    let (filled, _out, to) = with_backup().await;
    let before = filled.content().await;
    let left = with_a_log(&filled).await;
    let nonsense: &[u8] = b"this was a database once, and isn't any more";
    for there in [None, Some(&b""[..]), Some(nonsense)] {
        let site = filled.copied().await;
        std::fs::remove_file(site.database()).unwrap();
        if let Some(content) = there {
            std::fs::write(site.database(), content).unwrap();
        }
        for (end, content) in &left {
            std::fs::write(side(&site, end), content).unwrap();
        }
        let said = succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
        assert!(said.contains(".replaced-"), "{said}");
        let beside = site.beside();
        assert!(
            beside.iter().any(|name| said.contains(&format!("{name}`"))),
            "it names a file that is there: {said}"
        );
        for (end, content) in &left {
            let kept = beside.iter().find(|name| name.ends_with(end));
            let kept = kept.unwrap_or_else(|| panic!("{end} isn't in {beside:?}"));
            assert!(&std::fs::read(site.folder.join(kept)).unwrap() == content, "{end}");
        }
        succeeds(&site, &["migrate:status"]).await;
        assert_eq!(site.content().await, before);
        // They are listed and deleted like any other replaced site.
        delete_what_was_replaced(&site, &["can't be compared"]).await;
        assert_eq!(site.content().await, before);
    }
}

/// Without a site to compare with, every picture would seem to belong only to the replaced one.
#[tokio::test]
async fn a_replaced_site_is_only_deleted_when_there_is_another() {
    if is_another_database() {
        return;
    }
    let (site, _out, to) = with_backup().await;
    let app = site.start();
    app.scope(async || {
        let title = db::table("options").filter(db::col("name").eq("site_title"));
        title.update(db::values! { value: "\"Later\"" }).await.unwrap();
    })
    .await;
    drop(app);
    site.closed().await;
    let old = site.content().await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    let (beside, stored) = (site.beside(), site.stored());
    assert_eq!(beside.len(), 1);
    let good = std::fs::read(site.database()).unwrap();

    let refuses = async |what: &str| {
        let said = fails(&site, &["restore:clean-up", "--force"]).await;
        assert!(said.contains("othing was deleted"), "{what}: {said}");
        assert_eq!((site.beside(), site.stored()), (beside.clone(), stored), "{what}");
    };
    let remove = || {
        for end in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(side(&site, end));
        }
    };
    remove();
    refuses("missing").await;
    assert!(!site.database().exists(), "asking makes no database");
    std::fs::write(site.database(), "").unwrap();
    refuses("empty").await;
    std::fs::write(
        site.database(),
        "ruined, and longer than what every database begins with",
    )
    .unwrap();
    refuses("ruined").await;
    remove();
    succeeds(&site, &["migrate", "--force"]).await;
    refuses("new").await;
    remove();
    let db = connect(&site.url());
    older(&db).await;
    db.close().await;
    refuses("older, without a table of pictures").await;
    remove();
    let mut torn = good.clone();
    let middle = torn.len() / 2;
    torn[middle..middle + 16_384].fill(0xff);
    std::fs::write(site.database(), &torn).unwrap();
    refuses("damaged").await;

    // As the README says it, the old site comes back, with its pictures.
    remove();
    std::fs::rename(site.folder.join(&beside[0]), site.database()).unwrap();
    assert_eq!(site.content().await, old);
}

/// A site whose database is damaged only in part is what a backup is for, too.
#[tokio::test]
async fn an_old_site_that_is_damaged_in_part_can_be_replaced() {
    if is_another_database() {
        return;
    }
    let (filled, _out, to) = with_backup().await;
    let before = filled.content().await;
    let page = async |site: &Site, table: &str| {
        let db = connect(&site.url());
        execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
        let root = db
            .query("SELECT rootpage FROM sqlite_schema WHERE name = ?")
            .bind(table.to_owned());
        let root = root.scalar::<i64>().await.unwrap().unwrap();
        let size = db.query("PRAGMA page_size").scalar::<i64>().await.unwrap().unwrap();
        db.close().await;
        let (root, size) = (usize::try_from(root).unwrap(), usize::try_from(size).unwrap());
        let mut bytes = std::fs::read(site.database()).unwrap();
        bytes[(root - 1) * size..root * size].fill(0xff);
        std::fs::write(site.database(), bytes).unwrap();
    };
    let schema =
        "PRAGMA writable_schema = ON; UPDATE sqlite_schema SET sql = 'CREATE TABLE nonsense(' WHERE name = 'media'";
    for damage in [
        "page media",
        "page users",
        "page unused_files",
        "page migration_steps",
        "UPDATE media SET file_key = 'no key' WHERE rowid = (SELECT min(rowid) FROM media)",
        "UPDATE media SET copies = 'no list'",
        "UPDATE media SET copies = '[{\"name\": \"../x\"}]'",
        "UPDATE media SET hash = x'ff00'",
        "UPDATE media SET stored_bytes = 'many'",
        schema,
    ] {
        let site = filled.copied().await;
        if let Some(table) = damage.strip_prefix("page ") {
            page(&site, table).await;
        } else {
            let db = connect(&site.url());
            for part in damage.split("; ") {
                execute(&db, part.into()).await;
            }
            db.close().await;
        }
        let done = site.run_for_real(&["restore", to.to_str().unwrap(), "--force"]).await;
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{damage}: {said}");
        assert_eq!(site.content().await, before, "{damage}");
        let kept = site.beside();
        assert!(
            kept.iter().any(|name| name.contains(".replaced-")),
            "{damage}: {kept:?}"
        );
    }
}

/// The database knows the checksum of every original, so it decides which of two files is the good one.
#[tokio::test]
async fn a_damaged_picture_is_named_and_never_replaces_a_good_one() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let files = originals(&site);
    let (one, other) = (&files[0], &files[1]);
    let good = std::fs::read(one).unwrap();
    let mut bad = good.clone();
    let half = bad.len() / 2;
    bad[half] ^= 0x20;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    let pictures = out.path().join("pictures.tar");
    let name = |path: &Path| {
        path.strip_prefix(site.folder.join("storage/app/private"))
            .unwrap()
            .display()
            .to_string()
    };

    // It's in the backup all the same, because it's all there is.
    std::fs::write(one, &bad).unwrap();
    std::fs::remove_file(other).unwrap();
    for backup in [
        format!("backup {}", to.display()),
        format!("backup {} --pictures", pictures.display()),
    ] {
        site.run(&backup)
            .await
            .assert_successful()
            .assert_error_output_contains("1 file of a picture is damaged")
            .assert_output_contains(&name(one))
            .assert_error_output_contains("1 file of a picture is missing")
            .assert_output_contains(&name(other));
    }
    std::fs::write(one, &good).unwrap();
    std::fs::write(other, &before.files[&name(other)]).unwrap();
    for restore in [
        format!("restore {} --force", to.display()),
        format!("restore {}", pictures.display()),
    ] {
        site.run(&restore).await.assert_successful();
        assert_eq!(site.content().await, before, "the good one stays");
    }

    // The other way around, the good one comes back, and the damaged one is kept.
    let copy = files_in(one.parent().unwrap())
        .into_iter()
        .find(|path| path != one)
        .unwrap();
    for (to, backup, restore) in [(&to, "", "--force"), (&pictures, "--pictures", "")] {
        site.run(&format!("backup {} --overwrite {backup}", to.display()))
            .await
            .assert_successful()
            .assert_error_output_missing("damaged");
        site.run("restore:clean-up --force").await.assert_successful();
        std::fs::write(one, &bad).unwrap();
        std::fs::write(&copy, "short").unwrap();
        site.run(&format!("restore {} {restore}", to.display()))
            .await
            .assert_successful()
            .assert_error_output_contains(".replaced-");
        assert_eq!(site.content().await, before);
        let kept: Vec<_> = site
            .beside()
            .into_iter()
            .filter(|name| name.ends_with(".files"))
            .flat_map(|name| files_in(&site.folder.join(name)))
            .map(|path| std::fs::read(path).unwrap())
            .collect();
        assert!(
            kept.contains(&bad) && kept.contains(&b"short".to_vec()),
            "{}",
            kept.len()
        );
    }
    // Also such a folder without a database is listed and deleted.
    site.run("restore:clean-up --force").await.assert_successful();
    assert_eq!(site.beside(), [""; 0]);
}

/// On SQLite each migration is saved by itself, so a failed upgrade can leave the database halfway.
#[tokio::test]
async fn an_upgrade_that_fails_again_and_again_keeps_the_first_copy() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    let db = connect(&site.url());
    older(&db).await;
    let before = rows(&db).await;
    // The last of three migrations can't make its table.
    execute(&db, "CREATE TABLE unused_files (x)".into()).await;
    let mut first = None;
    for number in 0..KEPT + 3 {
        site.run("migrate").await.assert_failed();
        let made = copies(&site.folder);
        assert!(made.len() <= KEPT, "{made:?}");
        let first = first.get_or_insert_with(|| made[0].clone());
        assert!(made.contains(first), "after {number}: {made:?}");
        // Something else is in it each time, so another copy is made. Not written by this version, which needs what the
        // migrations add.
        execute(&db, "UPDATE change_log_head SET seq = seq + 1".into()).await;
    }
    assert_eq!(copies(&site.folder).len(), KEPT);
    let first = first.unwrap();
    execute(&db, "DROP TABLE unused_files".into()).await;
    site.run("migrate").await.assert_successful();
    assert!(copies(&site.folder).contains(&first));
    db.close().await;
    let new = Site::new();
    unpack(
        &Archive::check(std::fs::File::open(&first).unwrap()).unwrap(),
        &new.database(),
    )
    .await;
    let db = connect(&new.url());
    assert_eq!(rows(&db).await["users"], before["users"]);
    db.close().await;
}

/// `--overwrite` is for an earlier backup, and not for what the site needs to run.
#[tokio::test]
async fn a_backup_never_replaces_what_the_site_uses() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    let before = site.content().await;
    let kept = site.folder.join(&site.beside()[0]);
    let picture = originals(&site).remove(0);
    let link = out.path().join("link");
    std::os::unix::fs::symlink(&site.folder, &link).unwrap();
    let file = out.path().join("file.tar");
    std::os::unix::fs::symlink(site.database(), &file).unwrap();
    let hard = out.path().join("hard.tar");
    std::fs::hard_link(site.database(), &hard).unwrap();
    let mut targets = vec![
        site.database(),
        site.folder.join("storage/../database.sqlite"),
        link.join("database.sqlite"),
        file,
        hard,
        kept,
        picture.clone(),
        picture.with_file_name("new.tar"),
        site.folder.join("storage/site.tar"),
        site.folder.join("storage/app/private/site.tar"),
        link.join("storage/app/private/media/site.tar"),
    ];
    for end in [
        "-wal",
        "-shm",
        "-journal",
        ".in-use",
        ".backing-up",
        ".migrating",
        ".restoring",
        ".ages",
        ".counting",
        ".replaced-x",
    ] {
        targets.push(side(&site, end));
    }
    // Where names are the same in small and large letters.
    if site.folder.join("DATABASE.SQLITE").exists() {
        targets.push(site.folder.join("DATABASE.SQLITE"));
        targets.push(site.folder.join("Database.sqlite-WAL"));
        targets.push(site.folder.join("STORAGE/site.tar"));
    }
    for target in targets {
        for pictures in ["", " --pictures"] {
            site.run(&format!("backup {} --overwrite{pictures}", target.display()))
                .await
                .assert_failed()
                .assert_error_output_contains("belongs to the site");
        }
    }
    assert_eq!(site.content().await, before);
    // Its own folders for backups are fine and get made, and so is any other place that is there.
    assert!(!site.folder.join("storage/backups").exists());
    for fine in [
        "storage/backups/site.tar",
        "backups/site.tar",
        "site.tar",
        "database.sqlite.tar",
    ] {
        let to = site.folder.join(fine);
        for _ in 0..2 {
            site.run(&format!("backup {} --overwrite", to.display()))
                .await
                .assert_successful();
        }
        Archive::check(std::fs::File::open(&to).unwrap()).unwrap();
    }
    // Such as where a disk would be, if it was connected.
    let gone = site.folder.join("disk/site.tar");
    site.run(&format!("backup {}", gone.display()))
        .await
        .assert_failed()
        .assert_error_output_contains(&format!("There's no folder `{}`", site.folder.join("disk").display()));
    assert!(!site.folder.join("disk").exists());
}

/// Someone who stops a backup gets no hidden file with everyone's data in it.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_backup_that_is_told_to_stop_leaves_nothing() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    for signal in ["-INT", "-TERM"] {
        let out = tempfile::tempdir().unwrap();
        let to = tar(&out);
        // It waits for whoever deletes pictures, after it made its file.
        let deleting = std::fs::File::create(side(&site, ".backing-up")).unwrap();
        deleting.lock_shared().unwrap();
        let mut program = Command::new(env!("CARGO_BIN_EXE_componentor-server"));
        program
            .args(["backup", to.to_str().unwrap()])
            .current_dir(&site.folder)
            .env("APP_BASE_PATH", &site.folder)
            .env("DB_CONNECTION", "default")
            .env("DATABASE_URL", site.url())
            .envs(site.settings.iter().cloned())
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let mut program = start_program(&mut program).await;
        while files_in(out.path()).is_empty() {
            assert!(program.try_wait().unwrap().is_none(), "it ended by itself");
            tokio::task::yield_now().await;
        }
        let stop = run_program(Command::new("kill").args([signal, &program.id().to_string()])).await;
        assert!(stop.status.success());
        let done = tokio::task::spawn_blocking(move || program.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(!done.status.success(), "{said}");
        assert!(said.contains("there is no backup"), "{said}");
        assert!(files_in(out.path()).is_empty());
        drop(deleting);
    }
    // One that was killed can't clean up. The next one says where it is.
    let out = tempfile::tempdir().unwrap();
    let left = out.path().join(".older.tar.partial");
    std::fs::write(&left, "half").unwrap();
    site.run(&format!("backup {}", tar(&out).display()))
        .await
        .assert_successful()
        .assert_output_contains(left.to_str().unwrap());
    assert!(left.exists(), "it's not certain that it's ours");
}

/// What SQLite makes of a schema counts, not how it's written.
#[tokio::test]
async fn code_in_a_backup_is_found_however_it_s_written() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    let row = |kind: &str, sql: &str| {
        format!(
            "PRAGMA writable_schema = ON; INSERT INTO sqlite_schema (type, name, tbl_name, rootpage, sql) \
             VALUES ('{kind}', 'odd', 'odd', 0, '{sql}')"
        )
    };
    let mut found = 0;
    let trigger = "TRIGGER odd AFTER INSERT ON users BEGIN DELETE FROM posts WHERE 1/0; END";
    for change in [
        row("table", "CREATE  VIRTUAL TABLE odd USING fts5(x)"),
        row("table", "create virtual table odd using fts5(x)"),
        row("table", "CREATE/**/VIRTUAL/**/TABLE odd USING fts5(x)"),
        row("table", &format!("CREATE {trigger}")),
        row("index", &format!("CREATE\t{trigger}")),
        row("table", "CREATE VIEW odd AS SELECT * FROM users"),
        "CREATE VIRTUAL TABLE odd USING fts5(x)".into(),
    ] {
        let other = Site::new();
        other.run("migrate").await.assert_successful();
        let db = connect(&other.url());
        execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
        for part in change.splitn(2, "; ") {
            execute(&db, part.into()).await;
        }
        db.close().await;
        backup_with(&to, &std::fs::read(other.database()).unwrap(), "0.1.0");
        let said = site.run(&format!("restore {} --force", to.display())).await;
        said.assert_failed().assert_error_output_contains("othing was changed");
        let said = said.error_output();
        // SQLite itself finds some that make no sense.
        assert!(
            said.contains("never puts there") || said.contains("malformed"),
            "{said}"
        );
        found += usize::from(said.contains("never puts there"));
        assert_eq!(site.content().await, before, "{change}");
    }
    assert!(found >= 4, "only {found}");
}

/// Sizes in a database can be anything after damage, or in a backup from a stranger.
#[tokio::test]
async fn sizes_that_can_t_be_true_stop_a_backup_without_a_crash() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let db = connect(&site.url());
    execute(&db, format!("UPDATE media SET stored_bytes = {}", i64::MAX)).await;
    db.close().await;
    let out = tempfile::tempdir().unwrap();
    for more in ["", " --pictures"] {
        site.run(&format!("backup {}{more}", tar(&out).display()))
            .await
            .assert_failed()
            .assert_error_output_contains("isn't enough room");
    }
}

/// On such a disk nobody can tell whether the site runs. The program says so, and leaves it to the person.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_disk_without_locks_works_with_a_warning() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    for end in [".in-use", ".backing-up"] {
        let _ = std::fs::remove_file(side(&site, end));
        // macOS can't lock these.
        assert!(
            run_program(Command::new("mkfifo").arg(side(&site, end)))
                .await
                .status
                .success()
        );
    }
    let said = succeeds(&site, &["backup", out.path().join("other.tar").to_str().unwrap()]).await;
    assert!(said.contains("can't lock files"), "{said}");
    let said = succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    assert!(said.contains("can't lock files"), "{said}");
    assert_eq!(site.content().await, before);
    succeeds(&site, &["restore:clean-up", "--force"]).await;
    assert!(!site.beside().iter().any(|name| name.contains("replaced")));
    let app = site.start();
    app.scope(async || app::media::clean_up().await.unwrap()).await;
}

/// Someone who restores an old backup must get as long as ever to look into the trash.
#[tokio::test]
async fn the_trash_of_an_old_backup_gets_its_30_days_again() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let app = site.start();
    let mut ann = ann(&app).await;
    ann.upload("kept.png", photo(60, 60, 1)).await;
    let trashed = ann.upload("trashed.png", photo(60, 60, 2)).await;
    ann.api(&format!("/media/{}/trash", trashed["id"].as_str().unwrap()), json!({}))
        .await;
    app.scope(async || {
        let long_ago = laravel::now().timestamp() - DAY * 60;
        let old = db::table("media").filter(db::col("trashed_at").is_not_null());
        old.update(db::values! { trashed_at: long_ago }).await.unwrap();
        // An earlier file of the first picture, and an upload that was under way.
        for (table, column) in [("media_files", "created_at"), ("unused_files", "unused_at")] {
            let key = FileKey::parse(&table[..1].repeat(43)).unwrap();
            let storage = FilesOn::chosen().unwrap();
            storage
                .write(&key.file("original").unwrap(), b"early".to_vec())
                .await
                .unwrap();
            if table == "media_files" {
                db::default_connection()
                    .unwrap()
                    .query(
                        "INSERT INTO media_files SELECT '019b4b1e-0000-7000-8000-000000000009', 1, '{}', id, ?, \
                     mime_type, 5, 5, 1, 1, hash, '[]', '[]', created_at, updated_at FROM media LIMIT 1",
                    )
                    .bind(key.as_str().to_owned())
                    .statement()
                    .await
                    .unwrap();
            } else {
                let row = db::values! { file_key: key.as_str().to_owned(), unused_at: long_ago, deleting: false };
                db::table(table).insert(row).await.unwrap();
            }
            db::table(table)
                .update(db::Values::new().set(column, long_ago))
                .await
                .unwrap();
        }
    })
    .await;
    drop(ann);
    drop(app);
    site.closed().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    site.run(&format!("restore {} --force", to.display()))
        .await
        .assert_successful();
    let app = site.start();
    app.scope(async || {
        app::media::clean_up().await.unwrap();
        for (table, rows) in [("media", 2), ("media_files", 1), ("unused_files", 1)] {
            assert_eq!(count(table).await, rows, "{table}");
        }
        app.travel(31.days());
        app::media::clean_up().await.unwrap();
        for (table, rows) in [("media", 1), ("media_files", 0), ("unused_files", 0)] {
            assert_eq!(count(table).await, rows, "{table} after 31 days");
        }
    })
    .await;
}

/// Trying a backup somewhere else, with the same settings, must not cost the real site its pictures.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_site_with_the_same_bucket_deletes_nothing_in_it() {
    if is_another_database() {
        return;
    }
    let (disk, _folder) = super::files::s3().await;
    let in_s3 = || {
        Site::new()
            .with("FILESYSTEM_DISK", "s3")
            .with("AWS_BUCKET", "pictures")
            .with("AWS_DEFAULT_REGION", "eu-north-1")
            .with("AWS_ACCESS_KEY_ID", "the-key")
            .with("AWS_SECRET_ACCESS_KEY", "the-secret")
            .with("AWS_ENDPOINT", disk.endpoint.as_deref().unwrap())
            .with("AWS_USE_PATH_STYLE_ENDPOINT", "true")
    };
    let (real, trial) = (in_s3(), in_s3());
    real.fill().await;
    let before = real.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    real.run(&format!("backup {}", to.display())).await.assert_successful();
    let trash_all = async |site: &Site| {
        let app = site.start();
        app.scope(async || {
            let long_ago = laravel::now().timestamp() - DAY * 40;
            db::table("media")
                .update(db::values! { trashed_at: long_ago })
                .await
                .unwrap();
            app::media::clean_up().await.unwrap();
        })
        .await;
    };
    trial
        .run(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("another site");
    trash_all(&trial).await;
    assert_eq!(real.content().await, before);
    // Nor what only a site had that the trial replaced.
    trial
        .run(&format!("restore {} --force", to.display()))
        .await
        .assert_successful();
    trial
        .run("restore:clean-up --force")
        .await
        .assert_failed()
        .assert_error_output_contains("another site");
    let app = trial.start();
    app.scope(async || {
        upgrade("A copy").await;
        begin_to_count().await;
        pass_days(&app, 100).await;
        assert_eq!(trial.beside().len(), 1, "not by itself either");
    })
    .await;
    drop(app);
    trial.closed().await;
    assert_eq!(real.content().await, before);

    // The real site is gone for good, and this one takes its place.
    trial.run("pictures:take-over").await.assert_failed();
    trial.run("pictures:take-over --force").await.assert_successful();
    delete_what_was_replaced(&trial, &["version of 2 pictures"]).await;
    trash_all(&real).await;
    let now = trial.content().await.files;
    assert_eq!(now, before.files, "now the other one deletes nothing");
    trash_all(&trial).await;
    assert_eq!(trial.content().await.files.len(), 0);
}

/// The copies that are kept are counted from the last upgrade that was finished.
#[tokio::test]
async fn after_an_upgrade_its_copies_make_room_for_later_ones() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    app.scope(async || {
        use componentor_migrations::KeepCopy as _;
        let db = db::default_connection().unwrap();
        let mut last = Vec::new();
        for number in 0..KEPT + 2 {
            retitle(&number.to_string()).await;
            BeforeMigrating
                .make(&db, Some("0.1.0".parse().unwrap()), &mut |_| {})
                .await
                .unwrap();
            BeforeMigrating.finished(&db).await.unwrap();
            last = copies(&site.folder);
        }
        assert_eq!(last.len(), KEPT);
    })
    .await;
}

/// The last check is at the final place, as whoever starts the site opens it. Until then the old one can come back.
#[tokio::test]
async fn a_restored_database_that_can_t_be_read_at_its_place_gives_way_to_the_old_one() {
    if is_another_database() {
        return;
    }
    let (filled, _out, to) = with_backup().await;
    let before = filled.content().await;
    let left = with_a_log(&filled).await;
    for there in ["site", "damaged", "missing"] {
        let site = filled.copied().await;
        let app = site.start();
        let beside = || ["-wal", "-shm", "-journal"].map(|end| std::fs::read(side(&site, end)).ok());
        let mut were = beside();
        let error = app.scope(async || {
            // Not before: whoever opens a damaged database lets SQLite delete some of these.
            db::default_connection().unwrap().close().await;
            if there != "site" {
                for (end, content) in &left {
                    std::fs::write(side(&site, end), content).unwrap();
                }
                std::fs::write(
                    site.database(),
                    "ruined, and longer than what every database begins with",
                )
                .unwrap();
            }
            if there == "missing" {
                std::fs::remove_file(site.database()).unwrap();
            }
            were = beside();
            let say = &mut |step: Step<'_>| {
                if step == Step::InPlace {
                    let mut bytes = std::fs::read(site.database()).unwrap();
                    let half = bytes.len() / 2;
                    bytes[half..half + 16_384].fill(0xff);
                    std::fs::write(site.database(), bytes).unwrap();
                }
            };
            put_back(&to, say).await.unwrap_err()
        });
        let error = format!("{:#}", error.await);
        assert!(error.contains("The site is as it was"), "{there}: {error}");
        drop(app);
        site.closed().await;
        assert_eq!(site.beside(), [""; 0], "{there}");
        if there == "site" {
            assert_eq!(site.content().await, before);
        } else {
            assert!(were[2].is_some());
            let now = beside();
            let same: Vec<_> = now.iter().zip(&were).map(|(now, then)| now == then).collect();
            assert_eq!(same, [true; 3], "{there}");
            assert_eq!(site.database().exists(), there == "damaged");
        }
    }
}

/// A backup that is made every night under the same name would otherwise replace the last good picture by a damaged
/// one.
#[tokio::test]
async fn an_older_backup_with_a_good_picture_is_never_overwritten() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let before = site.content().await;
    let nightly = format!("backup {} --overwrite", to.display());
    site.run(&nightly).await.assert_successful();
    assert_eq!(files_in(out.path()).len(), 1);
    let (one, other) = (originals(&site).remove(0), originals(&site).remove(1));
    std::fs::write(&one, "ruined").unwrap();
    std::fs::remove_file(&other).unwrap();
    site.run(&nightly)
        .await
        .assert_successful()
        .assert_error_output_contains("2 good files of pictures that the new one doesn't have");
    let there = files_in(out.path());
    assert_eq!(there.len(), 2, "{there:?}");
    // The next one replaces one that is no better.
    site.run(&nightly).await.assert_successful();
    assert_eq!(files_in(out.path()), there);
    let older = there.iter().find(|path| **path != to).unwrap();
    site.run(&format!("restore {} --force", older.display()))
        .await
        .assert_successful();
    assert_eq!(site.content().await, before);
}

/// The log of a lost database is somewhere at every moment, and a second try works.
#[cfg(unix)]
#[tokio::test]
async fn what_is_left_of_a_lost_database_survives_a_stop_anywhere() {
    if is_another_database() {
        return;
    }
    if let Some((folder, mut step)) = stopping() {
        let app = Site::at(folder.clone()).start();
        app.scope(async || {
            db::default_connection().unwrap().close().await;
            std::fs::remove_file(folder.join("database.sqlite")).unwrap();
            for end in ["-wal", "-journal"] {
                std::fs::write(folder.join(format!("database.sqlite{end}")), format!("the last{end}")).unwrap();
            }
            put_back(&folder.join("site.tar"), &mut |_| step()).await
        })
        .await
        .unwrap();
        return;
    }
    let (filled, _out, to) = with_backup().await;
    let after = filled.content().await;
    std::fs::copy(&to, filled.folder.join("site.tar")).unwrap();
    let test = "backup_keeps::what_is_left_of_a_lost_database_survives_a_stop_anywhere";
    let mut step = 0;
    loop {
        let site = filled.copied().await;
        let was_stopped = stops_at(test, step, &site.folder).await;
        let is_kept = |end: &str| {
            let mut entries = std::fs::read_dir(&site.folder).unwrap();
            entries.any(|entry| {
                let path = entry.unwrap().path();
                path.is_file() && std::fs::read(path).unwrap() == format!("the last{end}").as_bytes()
            })
        };
        assert!(is_kept("-wal") && is_kept("-journal"), "stopped at {step}");
        succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
        assert!(
            is_kept("-wal") && is_kept("-journal"),
            "stopped at {step}, and restored"
        );
        assert_eq!(site.content().await, after, "stopped at {step}");
        if !was_stopped {
            break;
        }
        step += 1;
    }
    assert!(step > 6, "only {step} steps");
}

/// A restore that was killed leaves a database with everyone's data. The next program that starts removes it, unless a
/// restore is going on.
#[tokio::test]
async fn what_a_killed_restore_left_goes_at_the_next_start() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let left = [".restoring", ".restoring-wal", ".restoring-journal"].map(|end| side(&site, end));
    let leave = || {
        left.iter()
            .for_each(|path| std::fs::write(path, "everyone's data").unwrap())
    };
    leave();
    let restoring = std::fs::File::create(side(&site, ".in-use")).unwrap();
    restoring.lock().unwrap();
    let said = fails(&site, &["migrate:status"]).await;
    assert!(said.contains("is being restored"), "{said}");
    assert!(left.iter().all(|path| path.exists()));
    drop(restoring);
    succeeds(&site, &["migrate:status"]).await;
    assert!(!left.iter().any(|path| path.exists()));
    // Also when another server runs already.
    let app = site.start();
    leave();
    succeeds(&site, &["migrate:status"]).await;
    assert!(!left.iter().any(|path| path.exists()));
    drop(app);
}
