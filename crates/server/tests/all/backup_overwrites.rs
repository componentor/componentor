//! What `backup --overwrite` does with the backup that is there (record 0010, decision 19). It has one rule, so these
//! tests try it with everything that can happen to a site.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use app::backup::Step;
use app::backup::archive::{Archive, Holds};
use app::backup::upgrade::{BeforeMigrating, KEPT};
use componentor_core::{Kind, Scalar};
use componentor_migrations::testing::{connect, execute};
use laravel::db;
use laravel::testing::prelude::*;
use sha2::{Digest as _, Sha256};

use crate::backup::*;
use crate::backup_keeps::*;
use crate::photos::photo;
use crate::support::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The same numbers at every run, so that a sequence that fails can be tried again.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % most as u64).unwrap()
    }
}

/// A site that anything can happen to, and what is known about its pictures.
struct Trial {
    site: Site,
    /// What a new database is a copy of: one that nobody has set up, and those of two sites.
    databases: Vec<PathBuf>,
    out: tempfile::TempDir,
    /// The files that the site knows, and what they should be.
    now: BTreeMap<String, Vec<u8>>,
    /// What was in a backup that was made: the good files, and the entries, people and pictures.
    backed_up: BTreeSet<(String, String)>,
    /// The rows of databases that were in backups, by their checksum.
    known: BTreeMap<[u8; 32], Vec<(String, String)>>,
    made: usize,
    number: Option<String>,
}

impl Trial {
    fn media(&self) -> PathBuf {
        self.site.folder.join("storage/app/private")
    }

    async fn sql(&self, statement: String) {
        let db = connect(&self.site.url());
        execute(&db, statement).await;
        db.close().await;
    }

    async fn add(&mut self) {
        self.made += 1;
        let key = format!("{:0>43}", self.made);
        let original = format!("original {}", self.made).into_bytes();
        let copy = format!("copy {}", self.made).into_bytes();
        self.sql(format!(
            "INSERT INTO media (id, version, clocks, name, description, decorative, caption, file_key, mime_type, bytes, \
             stored_bytes, width, height, hash, copies, hidden, fields, created_at, updated_at) VALUES \
             (randomblob(16), 1, '{{}}', 'a', '', false, '', '{key}', 'image/png', {}, {}, 1, 1, '{}', \
             '[{{\"name\":\"w1.webp\",\"bytes\":{}}}]', '[]', '{{}}', '2026-12-01 00:00:00', '2026-12-01 00:00:00')",
            original.len(),
            original.len() + copy.len(),
            hex(&Sha256::digest(&original)),
            copy.len(),
        ))
        .await;
        let folder = self.media().join("media").join(&key);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, content) in [("original", original), ("w1.webp", copy)] {
            std::fs::write(folder.join(name), &content).unwrap();
            self.now.insert(format!("media/{key}/{name}"), content);
        }
    }

    /// An entry, a person, or something else that people make.
    async fn write(&mut self, dice: &mut Dice) {
        self.made += 1;
        let number = self.made;
        let times = "'2026-12-01 00:00:00', '2026-12-01 00:00:00'";
        let id = format!("00000000-0000-7000-8000-{number:012}");
        self.sql(match dice.below(4) {
            0 | 1 => format!(
                "INSERT INTO users (id, version, clocks, login, email, display_name, status, fields, created_at, \
                 updated_at) VALUES ('{id}', 1, '{{}}', 'p{number}', 'p{number}@example.com', 'P', 'active', '{{}}', \
                 {times})"
            ),
            2 => format!(
                "INSERT INTO terms (id, version, clocks, taxonomy, name, slug, description, position, fields, language, \
                 translation_group, created_at, updated_at) VALUES ('{id}', 1, '{{}}', 'category', 'a', 'a{number}', '', \
                 0, '{{}}', '{id}', '{id}', {times})"
            ),
            _ => format!(
                "INSERT INTO posts (id, version, clocks, type, status, title, slug, menu_order, fields, created_at, \
                 updated_at) VALUES ('{id}', 1, '{{}}', 'page', 'draft', 'a', 'a{number}', 0, '{{}}', {times})"
            ),
        })
        .await;
    }

    /// Delete one row, or all but one, as a program that went wrong might.
    async fn delete_rows(&self, dice: &mut Dice) {
        let table = ["posts", "users", "users", "terms"][dice.below(4)];
        let which = dice.below(4);
        self.sql(if dice.below(3) == 0 {
            format!("DELETE FROM {table} WHERE id NOT IN (SELECT id FROM {table} ORDER BY id LIMIT 1 OFFSET {which})")
        } else {
            format!("DELETE FROM {table} WHERE id IN (SELECT id FROM {table} ORDER BY id LIMIT 1 OFFSET {which})")
        })
        .await;
    }

    async fn any_edit(&self) {
        self.sql("UPDATE posts SET title = title || '!', status = 'trash'".into())
            .await;
    }

    fn any(&self, dice: &mut Dice) -> Option<String> {
        let names: Vec<_> = self.now.keys().collect();
        (!names.is_empty()).then(|| names[dice.below(names.len())].clone())
    }

    async fn delete(&mut self, dice: &mut Dice) {
        let Some(file) = self.any(dice) else { return };
        let key = file.split('/').nth(1).unwrap().to_owned();
        self.sql(format!("DELETE FROM media WHERE file_key = '{key}'")).await;
        let _ = std::fs::remove_dir_all(self.media().join("media").join(&key));
        self.now.retain(|file, _| !file.contains(&key));
    }

    fn damage(&self, dice: &mut Dice) {
        let Some(file) = self.any(dice) else { return };
        let path = self.media().join(&file);
        match dice.below(3) {
            0 => drop(std::fs::remove_file(path)),
            // Of the same size, which nothing notices in a copy.
            1 if path.exists() => {
                std::fs::write(path, self.now[&file].iter().map(|byte| byte ^ 1).collect::<Vec<_>>()).unwrap();
            }
            _ if path.exists() => std::fs::write(path, "").unwrap(),
            _ => {}
        }
    }

    /// The file with the number of the site isn't in the database, and often outlives it.
    fn lose_database(&mut self, dice: &mut Dice) {
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(self.site.folder.join(format!("database.sqlite{end}")));
        }
        let new = &self.databases[dice.below(self.databases.len())];
        std::fs::copy(new, self.site.database()).unwrap();
        self.now.clear();
    }

    fn lose_pictures(&self) {
        let _ = std::fs::remove_dir_all(self.media().join("media"));
    }

    async fn back_up(&mut self, holds: Holds, name: &str) {
        let app = self.site.start();
        let to = self.out.path().join(name);
        let made = app
            .scope(async || make_one(holds, self.number.clone(), &to, true, &mut |_| {}).await)
            .await;
        drop(app);
        self.site.closed().await;
        // Nothing here is a reason to have no backup.
        let made = made.unwrap();
        let at = made.instead.map_or(to, |instead| instead.at);
        let rows = self.rows_in(&at).await;
        self.backed_up.extend(rows);
        for (file, hash) in inside(&at) {
            if self
                .now
                .get(&file)
                .is_some_and(|good| hex(&Sha256::digest(good)) == hash)
            {
                self.backed_up.insert((file, hash));
            }
        }
    }

    /// What was once in a backup is in one of them now.
    async fn check(&mut self, what: &str) {
        let mut there = BTreeSet::new();
        for path in files_in(self.out.path()) {
            there.extend(inside(&path));
            there.extend(self.rows_in(&path).await);
        }
        let lost: Vec<_> = self.backed_up.difference(&there).collect();
        assert!(
            lost.is_empty(),
            "{what}: {lost:?} is in none of {:?}",
            files_in(self.out.path())
        );
    }
}

impl Trial {
    /// The table and the ID of everything that people made, in the database of a backup.
    async fn rows_in(&mut self, backup: &Path) -> Vec<(String, String)> {
        let archive = Archive::check(std::fs::File::open(backup).unwrap()).unwrap();
        let Some(database) = &archive.database else {
            return Vec::new();
        };
        if let Some(known) = self.known.get(&database.hash) {
            return known.clone();
        }
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("database.sqlite");
        unpack(&archive, &file).await;
        let db = connect(&format!("sqlite://{}?mode=ro", file.display()));
        let mut found = Vec::new();
        for table in ["users", "posts", "terms", "media", "languages", "roles"] {
            let query = db::AssertSqlSafe(format!("SELECT hex(id) FROM {table}"));
            let ids: Vec<String> = db.query(query).select_as().await.unwrap();
            found.extend(ids.into_iter().map(|id| (table.to_owned(), id)));
        }
        db.close().await;
        self.known.insert(database.hash, found.clone());
        found
    }
}

/// Every file of a picture in a backup, with its checksum.
fn inside(backup: &Path) -> Vec<(String, String)> {
    let archive = Archive::check(std::fs::File::open(backup).unwrap()).unwrap();
    let pictures = archive.pictures.iter();
    pictures
        .map(|picture| (picture.path.to_string(), hex(&picture.entry.hash)))
        .collect()
}

/// Whatever happens to a site, an entry, a person or a good file of a picture that was once in a backup stays in one.
/// That goes further than anybody needs, because it holds for what was deleted on purpose too.
#[tokio::test]
async fn no_sequence_of_accidents_and_backups_loses_anything() {
    if is_another_database() {
        return;
    }
    let empty = Site::new();
    empty.run("migrate").await.assert_successful();
    let (one, other) = (Site::filled().await, Site::filled().await);
    for site in [&one, &other] {
        let db = connect(&site.url());
        execute(&db, "DELETE FROM media".into()).await;
        execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
        db.close().await;
    }
    empty.closed().await;
    let databases: Vec<_> = [&one, &other, &empty].map(Site::database).into();
    let sequences: u64 = std::env::var("SEQUENCES").map_or(16, |number| number.parse().unwrap());
    for seed in 1..=sequences {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let site = Site::new();
        std::fs::copy(&databases[0], site.database()).unwrap();
        let mut trial = Trial {
            site,
            databases: databases.clone(),
            out: tempfile::tempdir().unwrap(),
            now: BTreeMap::new(),
            backed_up: BTreeSet::new(),
            known: BTreeMap::new(),
            made: 0,
            number: (dice.below(3) > 0).then(|| "1".repeat(32)),
        };
        let mut done = Vec::new();
        for _ in 0..2 {
            trial.add().await;
        }
        for _ in 0..24 {
            let what = dice.below(28);
            done.push(what);
            match what {
                0..=2 => trial.add().await,
                3 => trial.delete(&mut dice).await,
                4 | 5 => trial.damage(&mut dice),
                6 => trial.lose_database(&mut dice),
                7 => trial.lose_pictures(),
                8 => {
                    trial.lose_pictures();
                    trial.lose_database(&mut dice);
                    // A new disk may give the site another number, if it has any.
                    trial.number = (dice.below(2) == 0).then(|| "2".repeat(32));
                }
                9..=12 => trial.back_up(Holds::Site, "site.tar").await,
                13..=14 => trial.back_up(Holds::Pictures, "pictures.tar").await,
                16..=20 => trial.write(&mut dice).await,
                21..=26 => trial.delete_rows(&mut dice).await,
                27 => trial.any_edit().await,
                // Somebody uses one name for both.
                _ => trial.back_up(Holds::Pictures, "site.tar").await,
            }
            trial.check(&format!("sequence {seed}, {done:?}")).await;
        }
    }
}

/// On every database: after everything was lost, the number of the site may still be there, or it never had one.
#[laravel::test]
async fn pictures_alone_never_replace_those_of_a_site_that_was_lost(app: Application) {
    super::media::keep_files_apart();
    let mut ann = ann(&app).await;
    for seed in 1..=3 {
        ann.upload("sea.png", photo(400, 300, seed)).await;
    }
    let out = tempfile::tempdir().unwrap();
    let to = out.path().join("pictures.tar");
    let nightly = format!("backup {} --pictures --overwrite", to.display());
    app.command(&nightly).await.assert_successful();
    app.command(&nightly).await.assert_successful();
    assert_eq!(files_in(out.path()), std::slice::from_ref(&to));
    let good = std::fs::read(&to).unwrap();

    // One is deleted on purpose, so the earlier backup has more. It's kept, once.
    let rows = db::table("media").order_by(db::col("id"));
    let ids: Vec<laravel::str::Uuid> = rows.pluck("id").await.unwrap();
    db::table("media")
        .filter(db::col("id").eq(ids[0]))
        .delete()
        .await
        .unwrap();
    app.command(&nightly)
        .await
        .assert_successful()
        .assert_error_output_contains("that the new one doesn't have")
        .assert_output_contains("deleted on purpose")
        .assert_output_contains(".older-");
    app.command(&nightly).await.assert_successful();
    let there = files_in(out.path());
    assert_eq!(there.len(), 2, "{there:?}");
    let older = there.iter().find(|path| **path != to).unwrap();
    assert_eq!(std::fs::read(older).unwrap(), good);

    // Now all of them are gone, and the site goes on with a new one.
    let good = std::fs::read(&to).unwrap();
    db::table("media").delete().await.unwrap();
    ann.upload("new.png", photo(400, 300, 9)).await;
    for _ in 0..2 {
        app.command(&nightly)
            .await
            .assert_failed()
            .assert_error_output_contains("lost everything")
            .assert_output_contains("pictures.tar.new");
        assert_eq!(std::fs::read(&to).unwrap(), good);
        assert_eq!(files_in(out.path()).len(), 3);
    }
}

/// Whatever is left of the earlier file, tonight's backup is made.
#[tokio::test]
async fn a_file_that_can_t_be_read_never_stops_a_backup() {
    if is_another_database() {
        return;
    }
    let (site, out, to) = with_backup().await;
    let whole = std::fs::read(&to).unwrap();
    let mut without_start = whole.clone();
    without_start[..512].fill(0);
    let mut changed = whole.clone();
    changed[600] ^= 1;
    for (what, left) in [
        ("empty", Vec::new()),
        ("only zeros", vec![0; whole.len()]),
        ("a few bytes", whole[..100].to_vec()),
        ("half", whole[..whole.len() / 2].to_vec()),
        ("without its start", without_start),
        ("changed", changed),
    ] {
        for more in [&[][..], &["--pictures"]] {
            for path in files_in(out.path()) {
                std::fs::remove_file(path).unwrap();
            }
            std::fs::write(&to, &left).unwrap();
            let mut arguments = vec!["backup", to.to_str().unwrap(), "--overwrite"];
            arguments.extend(more);
            let said = succeeds(&site, &arguments).await;
            Archive::check(std::fs::File::open(&to).unwrap()).unwrap();
            let there = files_in(out.path());
            assert_eq!(there.len(), 2, "{what}: {there:?}");
            let older = there.iter().find(|path| **path != to).unwrap();
            assert_eq!(std::fs::read(older).unwrap(), left, "{what}");
            assert!(said.contains(older.to_str().unwrap()), "{what}: {said}");
            assert!(said.contains("elete it"), "{what}: {said}");
        }
    }
}

/// The new name beside an earlier backup is protected just as that one.
#[tokio::test]
async fn the_one_beside_it_has_the_same_protection() {
    if is_another_database() {
        return;
    }
    let (_first, out, to) = with_backup().await;
    let site = Site::filled().await;
    let new = out.path().join("site.tar.new");
    let nightly = ["backup", to.to_str().unwrap(), "--overwrite"];
    fails(&site, &nightly).await;
    let good = std::fs::read(&new).unwrap();
    std::fs::write(originals(&site).remove(0), "").unwrap();
    let said = fails(&site, &nightly).await;
    let older = files_in(out.path())
        .into_iter()
        .find(|path| path.to_str().unwrap().contains(".new.older-"))
        .unwrap();
    assert_eq!(std::fs::read(&older).unwrap(), good);
    assert!(said.contains(older.to_str().unwrap()), "{said}");
    fails(&site, &nightly).await;
    assert_eq!(files_in(out.path()).len(), 3, "and only once");
}

const TIMES: &str = "'2026-12-01 00:00:00', '2026-12-01 00:00:00'";

/// Five more people, five more entries, one of them in the trash, and five more categories.
async fn with_more(site: &Site) {
    let db = connect(&site.url());
    for number in 1..=5 {
        let id = format!("00000000-0000-7000-8000-{number:012}");
        let status = if number == 1 { "trash" } else { "draft" };
        for statement in [
            format!(
                "INSERT INTO users (id, version, clocks, login, email, display_name, status, fields, created_at, \
                 updated_at) VALUES ('{id}', 1, '{{}}', 'p{number}', 'p{number}@example.com', 'P', 'active', '{{}}', \
                 {TIMES})"
            ),
            format!(
                "INSERT INTO posts (id, version, clocks, type, status, title, slug, menu_order, fields, created_at, \
                 updated_at, language, translation_group) VALUES ('{id}', 1, '{{}}', 'page', '{status}', 'a', \
                 'a{number}', 0, '{{}}', {TIMES}, 'en', '{id}')"
            ),
            format!(
                "INSERT INTO terms (id, version, clocks, taxonomy, name, slug, description, position, fields, language, \
                 translation_group, created_at, updated_at) VALUES ('{id}', 1, '{{}}', 'category', 'a', 'a{number}', '', \
                 0, '{{}}', '{id}', '{id}', {TIMES})"
            ),
        ] {
            execute(&db, statement).await;
        }
    }
    db.close().await;
}

/// What a site can lose, and how the command calls it.
const LOSSES: [(&str, &str); 6] = [
    ("DELETE FROM posts WHERE id LIKE '00000000-%'", "has 5 entries that"),
    ("DELETE FROM posts WHERE status = 'trash'", "has 1 entry that"),
    ("DELETE FROM users WHERE id LIKE '00000000-%'", "has 5 people that"),
    ("DELETE FROM terms WHERE slug = 'a1'", "has 1 category or tag that"),
    (
        "DELETE FROM languages WHERE id IN (SELECT id FROM languages LIMIT 1)",
        "has 1 language that",
    ),
    (
        "DELETE FROM media WHERE id IN (SELECT id FROM media LIMIT 1)",
        "1 picture",
    ),
];

/// A site that lost a part of what it had is still this site, so the new backup gets the name. The earlier one is kept.
#[tokio::test]
async fn a_site_that_shrank_never_takes_the_place_of_a_backup_with_more() {
    if is_another_database() {
        return;
    }
    let whole = Site::filled().await;
    with_more(&whole).await;
    let out = tempfile::tempdir().unwrap();
    let first = out.path().join("first.tar");
    succeeds(&whole, &["backup", first.to_str().unwrap()]).await;
    let good = std::fs::read(&first).unwrap();
    for (number, (loss, says)) in LOSSES.into_iter().enumerate() {
        let site = whole.copied().await;
        let folder = out.path().join(number.to_string());
        std::fs::create_dir(&folder).unwrap();
        let to = folder.join("site.tar");
        std::fs::write(&to, &good).unwrap();
        let nightly = ["backup", to.to_str().unwrap(), "--overwrite"];
        // Another title isn't a loss.
        site.edit(Kind::Post, "title", &Scalar::Text("Other".into())).await;
        succeeds(&site, &nightly).await;
        assert_eq!(files_in(&folder), std::slice::from_ref(&to), "{loss}");
        std::fs::write(&to, &good).unwrap();

        let db = connect(&site.url());
        execute(&db, loss.into()).await;
        db.close().await;
        let said = succeeds(&site, &nightly).await;
        assert!(said.contains(says), "{loss}: {said}");
        assert!(said.contains("1 earlier backup is kept"), "{loss}: {said}");
        let there = files_in(&folder);
        assert_eq!(there.len(), 2, "{loss}: {there:?}");
        let older = there.iter().find(|path| **path != to).unwrap();
        assert_eq!(std::fs::read(older).unwrap(), good, "{loss}");
        // The next night has all that this one has. People are still told what lies there.
        let said = succeeds(&site, &nightly).await;
        assert!(said.contains("1 earlier backup is kept"), "{loss}: {said}");
        assert_eq!(files_in(&folder), there, "{loss}");
    }
}

/// The same for a site that `restore` replaced: only a person can say that something goes which the site doesn't have.
#[tokio::test]
async fn a_replaced_site_with_more_is_never_deleted_without_a_person() {
    if is_another_database() {
        return;
    }
    let whole = Site::filled().await;
    with_more(&whole).await;
    let out = tempfile::tempdir().unwrap();
    for (number, (loss, says)) in LOSSES.into_iter().enumerate() {
        let to = out.path().join(format!("{number}.tar"));
        let less = whole.copied().await;
        let db = connect(&less.url());
        execute(&db, loss.into()).await;
        db.close().await;
        succeeds(&less, &["backup", to.to_str().unwrap()]).await;
        let site = whole.copied().await;
        succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
        delete_what_was_replaced(&site, &[says]).await;
    }
    // One that has nothing more goes without asking.
    let to = out.path().join("all.tar");
    succeeds(&whole, &["backup", to.to_str().unwrap()]).await;
    succeeds(&whole, &["restore", to.to_str().unwrap(), "--force"]).await;
    succeeds(&whole, &["restore:clean-up", "--force"]).await;
    assert_eq!(whole.beside(), [""; 0]);
}

/// Change something, so that another copy is made, and make it.
async fn copy_before_upgrade(number: usize) -> String {
    use componentor_migrations::KeepCopy as _;
    let db = db::default_connection().unwrap();
    retitle(&number.to_string()).await;
    let mut said = String::new();
    BeforeMigrating
        .make(&db, Some("0.1.0".parse().unwrap()), &mut |line| said += line)
        .await
        .unwrap();
    said
}

/// The copy from before the first try is the good one, also when the clock says that later ones are older.
#[tokio::test]
async fn a_clock_that_is_set_back_costs_no_copy() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    // One of an older version, which had only the time in its name.
    let app = site.start();
    app.freeze_second();
    app.scope(async || {
        use componentor_migrations::KeepCopy as _;
        copy_before_upgrade(0).await;
        let legacy = site
            .folder
            .join("backups/before-migrating-20261223-100000-from-0.1.0.tar");
        std::fs::rename(&copies(&site.folder)[0], &legacy).unwrap();
        BeforeMigrating
            .finished(&db::default_connection().unwrap())
            .await
            .unwrap();
        copy_before_upgrade(1).await;
        let first = copies(&site.folder).into_iter().find(|path| *path != legacy).unwrap();
        let good = std::fs::read(&first).unwrap();
        app.travel(-(48.hours()));
        let mut last = first.clone();
        for number in 2..KEPT + 4 {
            copy_before_upgrade(number).await;
            let mut there = copies(&site.folder);
            there.retain(|path| *path != legacy);
            assert_eq!(std::fs::read(&first).ok().as_ref(), Some(&good), "{number}: {there:?}");
            assert!(there.len() <= KEPT, "{there:?}");
            assert!(there.last().unwrap() > &last, "the newest is the last one: {there:?}");
            last = there.last().unwrap().clone();
        }
        assert!(!legacy.exists());
    })
    .await;
}

/// A new site after a lost database has upgrades of its own. They push out nothing of the lost one.
#[tokio::test]
async fn the_copies_of_a_lost_site_are_never_deleted() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    app.scope(async || copy_before_upgrade(0).await).await;
    drop(app);
    site.closed().await;
    let lost = copies(&site.folder).remove(0);
    let good = std::fs::read(&lost).unwrap();
    // The number of the site isn't in the database, and is still there.
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(side(&site, end));
    }
    std::fs::remove_dir_all(site.folder.join("storage")).unwrap();
    site.fill().await;
    let app = site.start();
    app.scope(async || {
        use componentor_migrations::KeepCopy as _;
        let mut first = None;
        for number in 1..KEPT + 3 {
            let said = copy_before_upgrade(number).await;
            let there = copies(&site.folder);
            assert_eq!(std::fs::read(&lost).ok().as_ref(), Some(&good), "{number}: {there:?}");
            // Its own first one is protected too, though the lost site's is older.
            let first = first.get_or_insert_with(|| there.last().unwrap().clone());
            assert!(there.contains(first), "{number}: {there:?}");
            assert!(there.len() <= KEPT + 1, "{there:?}");
            assert_eq!(said.contains("1 copy older than"), number >= KEPT, "{number}: {said}");
        }
        // What the site had before somebody deleted it goes only with a person.
        db::table("posts").delete().await.unwrap();
        ann_writes_again().await;
        BeforeMigrating
            .finished(&db::default_connection().unwrap())
            .await
            .unwrap();
        let before = copies(&site.folder);
        for number in 10..12 + KEPT {
            copy_before_upgrade(number).await;
        }
        let there = copies(&site.folder);
        assert!(before.iter().all(|path| there.contains(path)), "{before:?} {there:?}");
    })
    .await;
}

/// Another entry than there was, so that the site isn't an empty one.
async fn ann_writes_again() {
    let db = db::default_connection().unwrap();
    execute(
        &db,
        format!(
            "INSERT INTO posts (id, version, clocks, type, status, title, slug, menu_order, fields, created_at, \
             updated_at) VALUES ('00000000-0000-7000-8000-000000000001', 1, '{{}}', 'page', 'draft', 'a', 'a', 0, \
             '{{}}', {TIMES})"
        ),
    )
    .await;
}

const WITHOUT_LOCKS: &str = "TEST_TWO_BACKUPS_WITHOUT_LOCKS";

/// On a disk without locks, nothing tells one run that another one writes the same backup. One that is killed must not
/// spoil what the other has checked already.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[tokio::test]
async fn two_backups_at_once_never_share_a_file() {
    use std::future::Future as _;
    use std::sync::atomic::Ordering::Relaxed;
    if is_another_database() {
        return;
    }
    if let Some(folder) = std::env::var_os(WITHOUT_LOCKS) {
        let folder = PathBuf::from(folder);
        let app = Site::at(folder.clone()).start();
        let to = folder.join("out/site.tar");
        app.scope(async || {
            let mut is_begun = false;
            back_up(&to, true, &mut |step| {
                if step != Step::Checked {
                    return;
                }
                // Another one begins now, and is killed before it has written anything.
                let begun = std::sync::atomic::AtomicBool::new(false);
                let mut say = |step: Step<'_>| {
                    begun.fetch_or(step == Step::Begun, Relaxed);
                };
                let mut other = Box::pin(back_up(&to, true, &mut say));
                let mut context = std::task::Context::from_waker(std::task::Waker::noop());
                while !begun.load(Relaxed) {
                    assert!(other.as_mut().poll(&mut context).is_pending());
                }
                std::mem::forget(other);
                is_begun = true;
            })
            .await
            .unwrap();
            assert!(is_begun);
        })
        .await;
        return;
    }
    let (site, out, to) = with_backup().await;
    let folder = site.folder.join("out");
    std::fs::create_dir(&folder).unwrap();
    std::fs::copy(&to, folder.join("site.tar")).unwrap();
    let (setting, library) = crate::backup_refuses::without("FLOCK", out.path()).await;
    let mut again = std::process::Command::new(std::env::current_exe().unwrap());
    again
        .args([
            "--exact",
            "backup_overwrites::two_backups_at_once_never_share_a_file",
            "--nocapture",
        ])
        .env(WITHOUT_LOCKS, &site.folder)
        .env(setting, &library);
    let done = run_program(&mut again).await;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    Archive::check(std::fs::File::open(folder.join("site.tar")).unwrap()).unwrap();

    // What the killed one left is taken away by the next, but only where a lock tells that nobody has it.
    let left = || files_in(&folder).len() - 1;
    assert!(left() > 0);
    let nightly = ["backup", "out/site.tar", "--overwrite"];
    let without = site.copied().await.with(setting, &library);
    let said = without.run_for_real(&nightly).await;
    let said = String::from_utf8_lossy(&said.stdout) + String::from_utf8_lossy(&said.stderr);
    assert!(said.contains("nobody can tell whether another backup"), "{said}");
    assert!(files_in(&without.folder.join("out")).len() > 1);
    succeeds(&site, &nightly).await;
    assert_eq!(left(), 0, "{:?}", files_in(&folder));
}
