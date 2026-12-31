//! Backing up, restoring and upgrading a site (record 0010).
//!
//! A SQLite site in these tests is a folder of its own, as on a server. Whoever stops it drops the app, and starts
//! another one with the same folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use app::backup::archive::{About, Archive, Holds, Writer};
use app::backup::in_use::{Alone, Deleting, InUse, deleting};
use app::backup::make::{self, Made, Wanted};
use app::backup::restore::Staged;
use app::backup::stored::{self, Pictures};
use app::backup::upgrade::{BeforeMigrating, KEPT};
use app::backup::{Step, place};
use app::files::FilesOn;
use app::migrations::SITE;
use componentor_accounts::testing::CleanEnd;
use componentor_core::ports::{Files as _, Storage as _};
use componentor_core::{Actor, Kind, Query, Scalar};
use componentor_migrations::testing::{connect, execute, rows, with_database};
use componentor_migrations::{Migrator, Release};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, Connection, DatabaseManager, Driver, col};
use laravel::testing::TestCommandResult;
use laravel::testing::prelude::*;
use serde_json::json;
use tempfile::TempDir;

use crate::dashboard::save_codes;
use crate::photos::{drawing, film, photo};
use crate::support::*;

const KEY: &str = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const OTHER_KEY: &str = "base64:HxwdHBsaGRgXFhUUExIREA8ODQwLCgkIBwYFBAMCAQA=";
/// Made for each site, or only meant for a while. `contact` belongs to the place where a site
/// runs, and a restore keeps it that way (see contact.rs).
const NOT_CONTENT: [&str; 8] = [
    "sessions",
    "links",
    "connections",
    "connection_tokens",
    "audit_log",
    "unused_files",
    "rate_limits",
    "contact",
];

/// These tests bring a SQLite database of their own, so once is enough.
pub fn is_another_database() -> bool {
    std::env::var("DATABASE_URL").is_ok_and(|url| !url.starts_with("sqlite"))
}

pub struct Site {
    pub folder: PathBuf,
    pub settings: Vec<(String, String)>,
    _own: Option<TempDir>,
}

/// What people would miss: every row, and every file of a picture.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Content {
    pub rows: BTreeMap<String, Vec<Vec<Option<String>>>>,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Site {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self {
            _own: Some(folder),
            ..Self::at(PathBuf::new())
        }
        .in_its_own_folder()
    }

    pub fn in_its_own_folder(mut self) -> Self {
        self.folder = self._own.as_ref().unwrap().path().canonicalize().unwrap();
        self
    }

    pub fn at(folder: PathBuf) -> Self {
        Self {
            folder,
            settings: vec![("APP_KEY".into(), KEY.into())],
            _own: None,
        }
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.settings.retain(|(known, _)| known != name);
        self.settings.push((name.into(), value.into()));
        self
    }

    /// The same site, copied while it's stopped.
    pub async fn copied(&self) -> Self {
        let mut copy = Self::new();
        copy.settings.clone_from(&self.settings);
        let mut copying = Command::new("cp");
        copying.arg("-R").arg(self.folder.join(".")).arg(&copy.folder);
        assert!(run_program(&mut copying).await.status.success());
        copy
    }

    pub fn database(&self) -> PathBuf {
        self.folder.join("database.sqlite")
    }

    pub fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.database().display())
    }

    pub fn start(&self) -> Application {
        app::testing::make_copies();
        let app = app::configure().for_testing(&self.folder).with_envs([
            ("APP_URL", "http://localhost"),
            ("DB_CONNECTION", "default"),
            ("DATABASE_URL", self.url().as_str()),
            ("CACHE_STORE", "memory"),
        ]);
        let settings = self
            .settings
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()));
        // A site that is stopped has closed its database.
        let app = app.with_providers(|providers| {
            providers.add(CleanEnd);
        });
        app.with_envs(settings).create()
    }

    /// Run a command in the real program. In a test's own, no command begins before the app is there.
    pub async fn run_for_real(&self, arguments: &[&str]) -> std::process::Output {
        self.run_for_real_with(arguments, std::process::Stdio::null()).await
    }

    pub async fn run_for_real_with(&self, arguments: &[&str], sent: std::process::Stdio) -> std::process::Output {
        run_program_with(&mut self.program(arguments), sent).await
    }

    /// The real program with this site.
    pub fn program(&self, arguments: &[&str]) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_componentor-server"));
        program
            .args(arguments)
            .current_dir(&self.folder)
            .envs([
                ("APP_ENV", "production"),
                ("APP_URL", "http://localhost"),
                ("DB_CONNECTION", "default"),
                ("CACHE_STORE", "memory"),
            ])
            .env("APP_BASE_PATH", &self.folder)
            .env("DATABASE_URL", self.url())
            .envs(self.settings.iter().cloned());
        program
    }

    pub async fn run(&self, command: &str) -> TestCommandResult {
        let _shared = STARTING_PROGRAMS.read().await;
        self.start().command(command).await
    }

    /// With Ann, two pictures and a page.
    pub async fn filled() -> Self {
        let site = Self::new();
        site.fill().await;
        site
    }

    pub async fn fill(&self) {
        self.run("migrate").await.assert_successful();
        let app = self.start();
        let mut ann = ann(&app).await;
        save_codes(&mut ann).await;
        ann.post("/dashboard/profile/password", &[("password", PASSWORD)])
            .await
            .assert_redirect_to("/dashboard/profile");
        ann.upload("sea.png", photo(400, 300, 1)).await;
        ann.upload("film.gif", film(2)).await;
        ann.write("page", "Hello", "First").await;
        drop(ann);
        drop(app);
        self.closed().await;
    }

    /// [`edit`] it while no app runs.
    pub async fn edit(&self, kind: Kind, column: &'static str, value: &Scalar) {
        let app = self.start();
        app.scope(async || edit(kind, column, value).await).await;
        drop(app);
        self.closed().await;
    }

    /// Wait until an app that was dropped has let go. What it does in the background may take a moment more.
    pub async fn closed(&self) {
        let path = self.folder.join("database.sqlite.in-use");
        // One of the tests has a pipe there, which nobody can lock, and which waits for a reader when it's opened.
        if path.exists() && !path.is_file() {
            return;
        }
        let open = || std::fs::File::create(&path).unwrap();
        let lock = open();
        while lock.try_lock().is_err() {
            tokio::task::yield_now().await;
        }
        drop(lock);
        // A program that another test started in that moment has this lock too, until it runs.
        let next = open();
        while next.try_lock_shared().is_err() {
            tokio::task::yield_now().await;
        }
    }

    pub async fn content(&self) -> Content {
        let app = self.start();
        let files = app
            .scope(async || {
                let pictures = Pictures::of(&db::default_connection().unwrap()).await.unwrap();
                let storage = FilesOn::chosen().unwrap();
                let mut files = BTreeMap::new();
                for path in pictures.paths() {
                    files.insert(path.to_string(), storage.read(path, u64::MAX).await.unwrap());
                }
                files
            })
            .await;
        let db = connect(&self.url());
        let mut rows = rows(&db).await;
        db.close().await;
        drop(app);
        self.closed().await;
        rows.retain(|table, _| !NOT_CONTENT.contains(&table.as_str()));
        Content { rows, files }
    }

    /// The names of the files beside the database that matter.
    pub fn beside(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(&self.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_str().unwrap().to_owned())
            .filter(|name| name.starts_with("database.sqlite."))
            .filter(|name| {
                ![".in-use", ".backing-up", ".migrating", ".id", ".ages", ".counting"]
                    .iter()
                    .any(|end| name.ends_with(end))
            })
            .collect();
        names.sort();
        names
    }

    /// Every file in the storage, whether the site knows it or not.
    pub fn stored(&self) -> usize {
        files_in(&self.folder.join("storage/app/private/media")).len()
    }
}

/// Change everything of a kind as people do: with a new version, and a line in the history.
pub async fn edit(kind: Kind, column: &'static str, value: &Scalar) {
    let storage = LaravelStore::new();
    let found = storage.query(&Query::new(kind).limit(100)).await.unwrap().records;
    assert!(!found.is_empty(), "{kind}");
    let mut changes = app::changes::by(Actor::system()).unwrap();
    for record in found {
        changes
            .update(&record, record.clone().with(column, value.clone()))
            .unwrap();
    }
    storage.apply(&changes.build()).await.unwrap();
}

/// Give the site another title, which is an ordinary change.
pub async fn retitle(title: &str) {
    let storage = LaravelStore::new();
    let query = Query::new(Kind::Option).column_eq("name", Scalar::Text("site_title".into()));
    let before = storage.query(&query.limit(1)).await.unwrap().records.pop().unwrap();
    let mut changes = app::changes::by(Actor::system()).unwrap();
    let after = before.clone().with("value", Scalar::Json(title.into()));
    changes.update(&before, after).unwrap();
    storage.apply(&changes.build()).await.unwrap();
}

pub fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_in(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}

pub fn tar(folder: &TempDir) -> PathBuf {
    folder.path().join("site.tar")
}

#[laravel::test]
async fn a_site_comes_back_with_its_pictures(_app: Application) {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let app = site.start();
    let mut ann = ann(&app).await;
    save_codes(&mut ann).await;
    ann.post("/dashboard/profile/password", &[("password", PASSWORD)]).await;
    let sea = ann.upload("sea.png", photo(400, 300, 1)).await;
    ann.upload("film.gif", film(2)).await;
    ann.upload("line.svg", drawing("<circle cx=\"5\" cy=\"5\" r=\"4\"/>"))
        .await;
    ann.write("page", "Hello", "First").await;
    let device = ann.device.clone();
    let earlier = ann.cookie.clone();

    // While the site runs.
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    let said = app.command(&format!("backup {}", to.display())).await;
    said.assert_successful()
        .assert_output_contains(to.to_str().unwrap())
        .assert_error_output_contains("APP_KEY");
    assert!(!said.error_output().contains(&KEY[7..]));
    assert_eq!(files_in(out.path()), std::slice::from_ref(&to), "nothing else is left");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let bytes = std::fs::read(&to).unwrap();
    assert!(
        !bytes.windows(20).any(|part| part == &KEY.as_bytes()[7..27]),
        "the key isn't in it"
    );

    // It's running, so nothing happens.
    site.run(&format!("restore {} --force", to.display()))
        .await
        .assert_failed()
        .assert_error_output_contains("The site is running");
    // Going on after that: a picture is deleted for good, one is added, and somebody writes.
    let id = sea["id"].as_str().unwrap();
    ann.api(&format!("/media/{id}/trash"), json!({})).await;
    ann.post("/dashboard/profile/password", &[("password", "a newer few words")])
        .await;
    ann.write("page", "Later", "Second").await;
    ann.upload("new.png", photo(200, 200, 9)).await;
    drop(ann);
    drop(app);
    site.closed().await;
    let after = site.content().await;
    let stored = site.stored();

    // Nobody can answer here, so it needs the flag.
    site.run(&format!("restore {}", to.display()))
        .await
        .assert_failed()
        .assert_error_output_contains("--force");
    assert_eq!(site.content().await, after);
    assert_eq!(site.beside(), [""; 0]);

    site.run(&format!("restore {} --force", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("The site is restored")
        .assert_error_output_contains("restore:clean-up");
    let restored = site.content().await;
    assert_eq!(restored.rows["posts"].len(), after.rows["posts"].len() - 1);
    assert_eq!(restored.rows["media"].len(), 3);
    let beside = site.beside();
    assert!(
        beside.len() == 1 && beside[0].starts_with("database.sqlite.replaced-"),
        "{beside:?}"
    );
    assert_eq!(site.stored(), stored, "what only the old site has is still there");

    // The old session is over, and Ann's passkey works.
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.cookie = earlier;
    assert_eq!(ann.who().await, None);
    ann.cookie = None;
    ann.device = device;
    ann.sign_in().await;
    assert_eq!(ann.who().await.as_deref(), Some("Ann Berg"));
    // And so does the password that she had then.
    ann.another().sign_in_with(ANN.1, PASSWORD).await;
    let log = ann.get("/dashboard/log").await.text();
    assert!(
        log.contains("The server") && log.contains("Restored the site from a backup"),
        "{log}"
    );
    app.scope(async || assert!(count("recovery_codes").await > 0)).await;

    app.command("restore:clean-up").await.assert_failed();
    drop(ann);
    drop(app);
    site.closed().await;
    delete_what_was_replaced(&site, &["1 entry", "1 picture that only it had"]).await;
    assert!(site.stored() < stored);
    site.run("restore:clean-up --force").await.assert_successful();
    let now = site.content().await;
    assert_eq!(now.files, restored.files);

    // The same backup makes a site where there was none.
    let empty = Site::new();
    empty
        .run(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("The site is restored");
    let there = empty.content().await;
    assert_eq!(there.files, restored.files);
    for table in [
        "posts",
        "media",
        "revisions",
        "users",
        "passkeys",
        "passwords",
        "recovery_codes",
        "options",
    ] {
        assert_eq!(there.rows[table], restored.rows[table], "{table}");
    }
    assert_eq!(empty.beside(), [""; 0]);
}

/// What a command does, without its console: the tests stop it wherever they want.
pub async fn back_up(to: &Path, overwrite: bool, say: &mut (dyn FnMut(Step<'_>) + Send)) -> laravel::Result<Made> {
    make_one(Holds::Site, None, to, overwrite, say).await
}

/// Delete what a restore replaced, where the site doesn't have all of it. Nothing but a person can say so.
pub async fn delete_what_was_replaced(site: &Site, says: &[&str]) {
    let there = (site.beside(), site.stored());
    site.run("restore:clean-up --force")
        .await
        .assert_failed()
        .assert_error_output_contains("Nothing was deleted");
    assert_eq!((site.beside(), site.stored()), there);
    let app = site.start();
    let shared = STARTING_PROGRAMS.read().await;
    let done = app
        .command("restore:clean-up")
        .expects_confirmation("Delete these for good, with the pictures that only they have?", true)
        .await;
    done.assert_successful();
    for says in says {
        done.assert_error_output_contains(says);
    }
    drop((done, app, shared));
    site.closed().await;
    assert_eq!(site.beside(), [""; 0]);
}

/// The same for either kind of backup, from the site with this number.
pub async fn make_one(
    holds: Holds,
    number: Option<String>,
    to: &Path,
    overwrite: bool,
    say: &mut (dyn FnMut(Step<'_>) + Send),
) -> laravel::Result<Made> {
    let db = db::default_connection()?;
    let database = place::sqlite_file(&db).unwrap();
    let manager = laravel::resolve::<DatabaseManager>().await?;
    let wanted = Wanted {
        db: &db,
        manager: &manager,
        files: Some(&FilesOn::chosen()?),
        about: make::about(holds, "0.1.0".into())?.from_site(number),
        database: (holds == Holds::Site).then_some(database.as_path()),
        to,
        overwrite,
    };
    make::make(wanted, say).await
}

/// The lock of a site that nobody else uses. On a busy machine it's sometimes free only a moment after its last user
/// is gone. A real restore would refuse then, and work the second time.
async fn alone(own: &InUse, database: &Path) -> std::fs::File {
    loop {
        match own.alone(database).unwrap() {
            Alone::Yes(lock) => return lock,
            Alone::No => tokio::task::yield_now().await,
            Alone::NobodyKnows => panic!("this disk can't lock files"),
        }
    }
}

pub async fn put_back(from: &Path, say: &mut (dyn FnMut(Step<'_>) + Send)) -> laravel::Result<()> {
    let _shared = STARTING_PROGRAMS.read().await;
    let db = db::default_connection()?;
    let database = place::sqlite_file(&db).unwrap();
    let manager = laravel::resolve::<DatabaseManager>().await?;
    let own = laravel::resolve::<InUse>().await?;
    let _alone = alone(&own, &database).await;
    db.close().await;
    let archive = Archive::check(std::fs::File::open(from)?)?;
    let entry = archive.database.as_ref().unwrap();
    let files = FilesOn::chosen()?;
    let staged = Staged::prepare(&archive, entry, &files, &manager, &database, true, say).await?;
    staged.put(say).await?;
    Ok(())
}

/// Each backup is one moment of the site, whoever writes meanwhile, and no picture in it lacks its files.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_backup_during_heavy_writing_is_whole() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let writer = connect(&site.url());
    // What is written together must be in a backup together.
    execute(&writer, "CREATE TABLE pairs (number INTEGER, half INTEGER)".into()).await;
    let out = tempfile::tempdir().unwrap();
    let (stop, stopped) = tokio::sync::watch::channel(false);

    let writing = tokio::spawn({
        let (writer, stopped) = (writer.clone(), stopped.clone());
        async move {
            let mut number = 0;
            while !*stopped.borrow() {
                number += 1;
                let both = writer.transaction(async |_| {
                    for half in 0..2 {
                        writer
                            .query("INSERT INTO pairs VALUES (?, ?)")
                            .bind(number)
                            .bind(half)
                            .statement()
                            .await?;
                    }
                    Ok(())
                });
                both.await.unwrap();
            }
            number
        }
    });
    let backups = 5;
    let uploads = async {
        let mut ann = Browser::new(&app).await;
        let link = app.scope(async || {
            use app::people::links::{self, About, Purpose};
            let person = app::people::with_email(ANN.1).await.unwrap();
            let about = About {
                person,
                ..About::default()
            };
            links::make(Purpose::SignIn, about).await.unwrap().1
        });
        ann.open(&link.await).await;
        ann.post("/dashboard/sign-in/link", &[]).await;
        let mut number = 0;
        while !*stopped.borrow() {
            number += 1;
            let picture = ann.upload("x.png", photo(64, 64, number)).await;
            // Deleted for good, as after 30 days in the trash.
            let id = picture["id"].as_str().unwrap();
            ann.api(&format!("/media/{id}/trash"), json!({})).await;
            app.scope(async || {
                let long_ago = laravel::now().timestamp() - std::time::Duration::from_hours(24 * 40);
                let trashed = db::table("media").filter(col("trashed_at").is_not_null());
                trashed.update(db::values! { trashed_at: long_ago }).await.unwrap();
                app::media::clean_up().await.unwrap();
            })
            .await;
        }
    };
    let backing_up = async {
        for number in 0..backups {
            let to = out.path().join(format!("{number}.tar"));
            let made = app
                .scope(async || back_up(&to, false, &mut |_| {}).await)
                .await
                .unwrap();
            assert_eq!(made.missing, []);
            tokio::task::yield_now().await;
        }
        stop.send_replace(true);
    };
    tokio::join!(uploads, backing_up);
    assert!(writing.await.unwrap() > 0);
    writer.close().await;
    drop(app);

    let mut last = 0;
    for number in 0..backups {
        let new = Site::new();
        let from = out.path().join(format!("{number}.tar"));
        new.run(&format!("restore {}", from.display()))
            .await
            .assert_successful();
        // Reads every file of every picture.
        new.content().await;
        let db = connect(&new.url());
        let torn = "SELECT count(*) FROM (SELECT 1 FROM pairs GROUP BY number HAVING count(*) <> 2) AS torn";
        assert_eq!(db.query(torn).scalar::<i64>().await.unwrap(), Some(0));
        let pairs = db
            .query("SELECT count(*) FROM pairs")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap();
        db.close().await;
        assert!(pairs >= last, "a later backup has more");
        last = pairs;
    }
}

const STOP_AT: &str = "TEST_STOP_AT";
const STOP_IN: &str = "TEST_STOP_IN";

/// Run a test again in a program of its own, which ends itself at one step as if the power was cut. Returns whether
/// it came so far.
pub async fn stops_at(test: &str, step: usize, folder: &Path) -> bool {
    let mut again = Command::new(std::env::current_exe().unwrap());
    again
        .args(["--exact", test, "--nocapture"])
        .env(STOP_AT, step.to_string())
        .env(STOP_IN, folder);
    let done = run_program(&mut again).await;
    if done.status.success() {
        return false;
    }
    let said = String::from_utf8_lossy(&done.stderr);
    assert_eq!(done.status.code(), None, "it was to be stopped, not to fail: {said}");
    true
}

/// In the program that is to be stopped: the folder, and what counts the steps.
pub fn stopping() -> Option<(PathBuf, impl FnMut() + Send)> {
    let mut left: usize = std::env::var(STOP_AT).ok()?.parse().unwrap();
    let folder = PathBuf::from(std::env::var_os(STOP_IN).unwrap());
    let count = move || {
        if left == 0 {
            // No destructor runs, and nothing is written any more.
            std::process::abort();
        }
        left -= 1;
    };
    Some((folder, count))
}

#[cfg(unix)]
#[tokio::test]
async fn a_backup_that_is_stopped_anywhere_leaves_no_broken_one() {
    if is_another_database() {
        return;
    }
    if let Some((folder, mut step)) = stopping() {
        let app = Site::at(folder.clone()).start();
        app.scope(async || back_up(&folder.join("backups/site.tar"), true, &mut |_| step()).await)
            .await
            .unwrap();
        return;
    }
    let site = Site::filled().await;
    let content = site.content().await;
    let folder = site.folder.join("backups");
    let to = folder.join("site.tar");
    std::fs::create_dir(&folder).unwrap();
    let test = "backup::a_backup_that_is_stopped_anywhere_leaves_no_broken_one";
    let mut step = 0;
    while stops_at(test, step, &site.folder).await {
        if let Ok(file) = std::fs::File::open(&to) {
            Archive::check(file).unwrap();
        }
        step += 1;
    }
    assert!(step > 8, "only {step} steps");
    assert_eq!(site.content().await, content);
    // The next one takes away what is left of those that stopped, also under another name.
    assert!(!stops_at(test, usize::MAX, &site.folder).await);
    std::fs::write(folder.join(".other.tar.partial"), "half").unwrap();
    std::fs::write(folder.join(".other.tar.partial.sqlite"), "half").unwrap();
    site.run("backup").await.assert_successful();
    let left = files_in(&folder);
    assert_eq!(left.len(), 2, "{left:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_restore_that_is_stopped_anywhere_leaves_the_old_site_or_the_new_one() {
    if is_another_database() {
        return;
    }
    if let Some((folder, mut step)) = stopping() {
        let app = Site::at(folder.clone()).start();
        app.scope(async || put_back(&folder.join("site.tar"), &mut |_| step()).await)
            .await
            .unwrap();
        return;
    }
    // Two sites that have nothing in common.
    let (old, new) = (Site::filled().await, Site::new());
    new.run("migrate").await.assert_successful();
    let app = new.start();
    let mut browser = ann(&app).await;
    browser.upload("one.png", photo(100, 100, 5)).await;
    browser.upload("two.png", photo(100, 100, 6)).await;
    drop(browser);
    let to = old.folder.join("site.tar");
    app.command(&format!("backup {}", to.display()))
        .await
        .assert_successful();
    drop(app);
    let (before, after) = (old.content().await, new.content().await);
    assert_ne!(before, after);

    let test = "backup::a_restore_that_is_stopped_anywhere_leaves_the_old_site_or_the_new_one";
    let (mut step, mut were_old, mut were_new) = (0, 0, 0);
    loop {
        let site = old.copied().await;
        if !stops_at(test, step, &site.folder).await {
            assert_eq!(site.content().await, after);
            break;
        }
        step += 1;
        let found = site.content().await;
        if found == before {
            were_old += 1;
            // Its own clean-up knows every file that was put there for nothing.
            let app = site.start();
            app.scope(async || {
                let long_ago = laravel::now().timestamp() - std::time::Duration::from_hours(1);
                let waiting = db::table("unused_files");
                waiting.update(db::values! { unused_at: long_ago }).await.unwrap();
                app::media::clean_up().await.unwrap();
            })
            .await;
            assert_eq!(site.stored(), before.files.len(), "stopped at {step}");
        } else {
            assert!(found == after, "a mix after step {step}");
            were_new += 1;
        }
        // Doing it again works, whatever is left.
        site.run(&format!("restore {} --force", to.display()))
            .await
            .assert_successful();
        assert_eq!(site.content().await, after, "stopped at {step}");
        delete_what_was_replaced(&site, &["another site"]).await;
        assert_eq!(site.stored(), after.files.len(), "stopped at {step}");
    }
    assert!(were_old > 8 && were_new > 0, "{were_old} old, {were_new} new");
}

/// A release that begins with this migration, so that the content before it is that of an older version.
const NEXT: &str = "2026_12_23_110000_create_media_table";

/// A database as an older version left it, with somebody in it.
pub async fn older(db: &Connection) {
    let first: Release = "0.1.0".parse().unwrap();
    let split = SITE.with_a_release_from(NEXT);
    let migrator = Migrator::new(db.clone(), split);
    migrator.forward(Some(first), &mut |_| {}).await.unwrap();
    execute(
        db,
        "INSERT INTO users (id, version, clocks, login, email, display_name, status, fields, created_at, updated_at) \
         VALUES ('019b4b1e-0000-7000-8000-000000000001', 1, '{}', 'ann', 'ann@example.com', 'Ann', 'active', '{}', \
         '2026-12-21 10:00:00', '2026-12-21 10:00:00')"
            .into(),
    )
    .await;
}

pub fn copies(folder: &Path) -> Vec<PathBuf> {
    let mut copies = files_in(&folder.join("backups"));
    copies.retain(|path| path.extension().is_some_and(|end| end == "tar"));
    copies
}

#[cfg(unix)]
#[tokio::test]
async fn an_upgrade_that_is_stopped_anywhere_can_go_on_and_has_a_copy() {
    if is_another_database() {
        return;
    }
    if let Some((folder, mut step)) = stopping() {
        let app = Site::at(folder).start();
        app.scope(async || {
            let db = db::default_connection().unwrap();
            let migrator = Migrator::new(db, &SITE).keeping(&BeforeMigrating, false);
            migrator.forward(None, &mut |_| step()).await.unwrap();
        })
        .await;
        return;
    }
    let site = Site::new();
    let db = connect(&site.url());
    older(&db).await;
    let before = rows(&db).await;
    db.close().await;
    let whole = site.copied().await;
    whole.run("migrate").await.assert_successful();
    let after = whole.content().await;

    let test = "backup::an_upgrade_that_is_stopped_anywhere_can_go_on_and_has_a_copy";
    let mut step = 0;
    // A step comes when something is about to happen. The first says where the copy is.
    loop {
        let site = site.copied().await;
        if !stops_at(test, step, &site.folder).await {
            break;
        }
        step += 1;
        let first = copies(&site.folder);
        assert_eq!(first.len(), 1);
        site.run("migrate").await.assert_successful();
        assert_eq!(site.content().await, after);
        // The copy from before the first try is still there, with everything as it was.
        assert!(copies(&site.folder).contains(&first[0]));
        let archive = Archive::check(std::fs::File::open(&first[0]).unwrap()).unwrap();
        assert_eq!(
            (archive.about.holds, archive.about.version.as_str()),
            (Holds::Database, "0.1.0")
        );
        let new = Site::new();
        unpack(&archive, &new.database()).await;
        let db = connect(&new.url());
        assert_eq!(rows(&db).await, before);
    }
    let mut migrations = 0;
    let counted = site.copied().await;
    Migrator::new(connect(&counted.url()), &SITE)
        .forward(None, &mut |_| migrations += 1)
        .await
        .unwrap();
    assert!(migrations > 0);
    assert_eq!(step, 1 + migrations, "the copy, and every migration");
}

pub async fn unpack(archive: &Archive, to: &Path) {
    use futures_util::TryStreamExt as _;
    let pieces: Vec<_> = archive
        .read(archive.database.as_ref().unwrap())
        .try_collect()
        .await
        .unwrap();
    std::fs::write(to, pieces.concat()).unwrap();
}

/// On every database: an older site with somebody in it is upgraded, and nothing begins without a copy.
#[tokio::test]
async fn an_older_site_is_upgraded_only_with_a_copy() {
    with_database(async |url| {
        let folder = tempfile::tempdir().unwrap();
        let db = connect(url);
        older(&db).await;
        let users = rows(&db).await["users"].clone();
        let start = |more: &[(&str, &str)]| {
            app::configure()
                .for_testing(folder.path())
                .with_envs([
                    ("APP_ENV", "production"),
                    ("APP_KEY", KEY),
                    ("DB_CONNECTION", "default"),
                    ("DATABASE_URL", url),
                ])
                .with_envs(more.iter().copied())
                .create()
        };
        let has_run = async || db.schema().has_table("media").await.unwrap();
        if db.driver() == Driver::Sqlite {
            start(&[])
                .command("migrate --force")
                .await
                .assert_successful()
                .assert_error_output_contains("The database as it was is in");
            let made = copies(Path::new(url.strip_prefix("sqlite://").unwrap()).parent().unwrap());
            assert_eq!(made.len(), 1);
            let archive = Archive::check(std::fs::File::open(&made[0]).unwrap()).unwrap();
            assert_eq!(archive.about.version, "0.1.0");
        } else {
            // Nobody answers, so it stops and says what to do.
            start(&[])
                .command("migrate --force")
                .await
                .assert_failed()
                .assert_error_output_contains("DATABASE_COPY_EXISTS=true")
                .assert_error_output_contains("--copy-exists");
            assert!(!has_run().await);
            let question = "Do you have a copy of the database as it is now?";
            start(&[])
                .command("migrate --force")
                .expects_confirmation(question, false)
                .await
                .assert_failed();
            assert!(!has_run().await);
            start(&[("DATABASE_COPY_EXISTS", "true")])
                .command("migrate --force")
                .await
                .assert_successful();
        }
        assert!(has_run().await);
        assert_eq!(rows(&db).await["users"], users);
        // On the way back too.
        let back = start(&[]).command("migrate:back 0.0.1 --force").await;
        if db.driver() == Driver::Sqlite {
            back.assert_successful();
        } else {
            back.assert_failed().assert_error_output_contains("--copy-exists");
            start(&[])
                .command("migrate:back 0.0.1 --force --copy-exists")
                .await
                .assert_successful();
        }
        assert!(!has_run().await);
        db.close().await;
    })
    .await;
}

/// A new site has nothing to copy, and must not stop anywhere to ask.
#[tokio::test]
async fn a_new_site_needs_no_copy() {
    with_database(async |url| {
        let folder = tempfile::tempdir().unwrap();
        let app = app::configure()
            .for_testing(folder.path())
            .with_envs([
                ("APP_ENV", "production"),
                ("DB_CONNECTION", "default"),
                ("DATABASE_URL", url),
            ])
            .create();
        app.command("migrate --force")
            .await
            .assert_successful()
            .assert_error_output_missing("copy");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_copies_of_the_app_that_upgrade_at_once_make_one_copy() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    let db = connect(&site.url());
    older(&db).await;
    let upgrade = || {
        let app = site.start();
        async move {
            app.command("migrate").await.assert_successful();
        }
    };
    tokio::join!(upgrade(), upgrade(), upgrade());
    assert_eq!(copies(&site.folder).len(), 1);
    assert_eq!(rows(&db).await["users"].len(), 1);
}

#[tokio::test]
async fn only_the_newest_copies_are_kept() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    app.freeze_second();
    app.scope(async || {
        use componentor_migrations::KeepCopy as _;
        let db = db::default_connection().unwrap();
        let from: Option<Release> = Some("0.1.0".parse().unwrap());
        let mut said = Vec::new();
        let mut seen = BTreeSet::new();
        for number in 0..KEPT + 2 {
            // Again without a change in between: the same copy will do.
            for _ in 0..2 {
                let mut say = |line: &str| said.push(line.to_owned());
                BeforeMigrating.make(&db, from, &mut say).await.unwrap();
            }
            seen.extend(copies(&site.folder));
            assert_eq!(seen.len(), number + 1, "{said:#?}");
            retitle(&number.to_string()).await;
            app.travel(1.second());
        }
        assert!(said[1].contains("hasn't changed"), "{said:#?}");
        assert_eq!(copies(&site.folder).len(), KEPT);
        assert!(
            said.last()
                .unwrap()
                .contains(copies(&site.folder).last().unwrap().to_str().unwrap())
        );
    })
    .await;
}

const FULL: &str = "TEST_WITH_A_FULL_DISK_FOR_BACKUPS";

/// As in the tests of files: a program that may not write large files sees the same as on a full disk.
#[cfg(unix)]
#[tokio::test]
async fn a_full_disk_leaves_everything_as_it_was() {
    if is_another_database() {
        return;
    }
    if std::env::var_os(FULL).is_none() {
        let site = large_site().await;
        let mut again = Command::new("sh");
        again
            .args(["-c", "trap '' XFSZ; ulimit -f 16384; exec \"$0\" \"$@\""])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "--nocapture",
                "backup::a_full_disk_leaves_everything_as_it_was",
            ])
            .env(FULL, "1")
            .env("TEST_LARGE_SITE", &site.folder);
        let again = run_program(&mut again).await;
        let said = String::from_utf8_lossy(&again.stdout) + String::from_utf8_lossy(&again.stderr);
        assert!(again.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let site = Site::at(PathBuf::from(std::env::var_os("TEST_LARGE_SITE").unwrap()));
    let before = site.content().await;
    let inside = files_in(&site.folder);
    let to = site.folder.join("new.tar");
    site.run(&format!("backup {}", to.display()))
        .await
        .assert_failed()
        .assert_error_output_contains("so there is no");
    assert!(!to.exists());
    let from = site.folder.join("large.tar");
    site.run(&format!("restore {} --force", from.display()))
        .await
        .assert_failed()
        .assert_error_output_contains("Nothing was changed");
    // An upgrade: the copy can't be made, so nothing is migrated.
    let app = site.start();
    app.scope(async || {
        use componentor_migrations::KeepCopy as _;
        let db = db::default_connection().unwrap();
        let made = BeforeMigrating
            .make(&db, Some("0.1.0".parse().unwrap()), &mut |_| {})
            .await;
        let error = format!("{:#}", made.unwrap_err());
        assert!(error.contains("--copy-exists"), "{error}");
    })
    .await;
    drop(app);
    assert_eq!(site.content().await, before);
    let left: Vec<_> = files_in(&site.folder)
        .into_iter()
        .filter(|path| !inside.contains(path) && !path.to_str().unwrap().ends_with(".backing-up"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A site whose database is larger than what `ulimit` allows, with a backup of it.
#[cfg(unix)]
async fn large_site() -> Site {
    let site = Site::filled().await;
    let db = connect(&site.url());
    execute(&db, "CREATE TABLE large (content BLOB)".into()).await;
    for _ in 0..24 {
        execute(&db, "INSERT INTO large VALUES (randomblob(1000000))".into()).await;
    }
    db.close().await;
    let to = site.folder.join("large.tar");
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    site
}

#[test]
fn room_is_asked_for_before_anything_is_written() {
    let folder = tempfile::tempdir().unwrap();
    assert!(place::need_room(folder.path(), 1).is_ok());
    let error = place::need_room(&folder.path().join("later"), u64::MAX).unwrap_err();
    assert!(error.to_string().contains("isn't enough room"), "{error}");
}

/// What a newer version writes down, which this one can't work with.
const NEWER: &str = "INSERT INTO migration_steps (sequence, name, release, usable_from, operations, finished, underway) \
                     VALUES ('site', '2030_01_01_000000_new', '9.0.0', '9.0.0', 1, 1, false)";

/// A backup with any database in it. Its checksums are right: whoever makes one on purpose does that too.
pub fn backup_with(to: &Path, database: &[u8], version: &str) {
    let text = |text: &str| text.to_owned();
    let about = About::new(
        Holds::Database,
        text(version),
        text(version),
        text("2026-12-23T10:00:00Z"),
        None,
    );
    let mut writer = Writer::new(Vec::new(), &about, 0).unwrap();
    let mut file = writer.database(database.len() as u64).unwrap();
    file.write(database).unwrap();
    file.end().unwrap();
    std::fs::write(to, writer.finish().unwrap()).unwrap();
}

#[tokio::test]
async fn a_damaged_or_hostile_backup_changes_nothing() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let whole = std::fs::read(&to).unwrap();
    let stored = site.stored();
    let refused = async |expected: &str| {
        let said = site.run(&format!("restore {} --force", to.display())).await;
        said.assert_failed();
        assert!(
            said.error_output().contains(expected),
            "{expected}: {}",
            said.error_output()
        );
        assert!(
            said.error_output().contains("othing was changed"),
            "{}",
            said.error_output()
        );
        assert_eq!(site.content().await, before, "{expected}");
        assert_eq!(site.beside(), [""; 0], "{expected}");
        assert_eq!(site.stored(), stored, "{expected}");
    };
    for at in [10_000, whole.len() / 2, whole.len() - 2_000] {
        let mut damaged = whole.clone();
        damaged[at] ^= 0x40;
        std::fs::write(&to, damaged).unwrap();
        refused("is damaged").await;
    }
    std::fs::write(&to, &whole[..whole.len() - 4_096]).unwrap();
    refused("is damaged").await;
    std::fs::write(&to, "hello").unwrap();
    refused("isn't a backup").await;

    // Everything about these is right but the database.
    let made = |change: &'static str| async {
        let other = Site::new();
        other.run("migrate").await.assert_successful();
        let db = connect(&other.url());
        execute(&db, change.into()).await;
        execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
        db.close().await;
        std::fs::read(other.database()).unwrap()
    };
    backup_with(&to, b"this is no database, and never was one", "0.1.0");
    refused("can't be used").await;
    let mut torn = made("CREATE TABLE x (y)").await;
    let half = torn.len() / 2;
    torn[half..half + 8_192].fill(0xff);
    backup_with(&to, &torn, "0.1.0");
    refused("othing was changed").await;
    let trigger = "CREATE TRIGGER t AFTER INSERT ON users BEGIN DELETE FROM posts; END";
    backup_with(&to, &made(trigger).await, "0.1.0");
    refused("trigger t").await;
    backup_with(&to, &made("CREATE VIEW v AS SELECT * FROM users").await, "0.1.0");
    refused("view v").await;
    let empty = tempfile::tempdir().unwrap();
    let db = connect(&format!("sqlite://{}?mode=rwc", empty.path().join("x").display()));
    execute(&db, "CREATE TABLE x (y)".into()).await;
    execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
    db.close().await;
    backup_with(&to, &std::fs::read(empty.path().join("x")).unwrap(), "0.1.0");
    refused("isn't that of a Componentor site").await;

    // A newer version, said by the backup or only known from its database.
    let database = made("CREATE TABLE x (y)").await;
    backup_with(&to, &database, "99.0.0");
    refused("from version 99.0.0").await;
    backup_with(&to, &database, "one");
    refused("from version one").await;
    let newer = made(NEWER).await;
    backup_with(&to, &newer, "0.1.0");
    let said = site.run(&format!("restore {} --force", to.display())).await;
    said.assert_failed().assert_error_output_contains("version 9.0.0");
    assert_eq!(site.content().await, before);
}

/// So whoever copies the file of a site that has stopped has all of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_that_stops_leaves_everything_in_one_file() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    for _ in 0..20 {
        let app = site.start();
        app.scope(async || {
            let read = async || db::table("posts").count().await.unwrap();
            // Several connections, which all close when it stops.
            futures_util::future::join_all((0..8).map(|_| read())).await;
            db::table("posts").delete().await.unwrap();
        })
        .await;
        drop(app);
        site.closed().await;
        for end in ["-wal", "-shm"] {
            assert!(!site.folder.join(format!("database.sqlite{end}")).exists(), "{end}");
        }
    }
}

/// Two versions of a site stop at the same moment when somebody stops it right after an update. Of two that close the
/// database at once, neither would be the last, so each waits for the other.
#[tokio::test]
async fn programs_close_the_database_one_after_another() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let migrate = ["migrate", "--force"];
    site.run_for_real(&migrate).await;
    // As if another one were closing it.
    let other = std::fs::File::open(site.database().parent().unwrap()).unwrap();
    other.lock().unwrap();
    let mut one = std::pin::pin!(site.run_for_real(&migrate));
    let waits = tokio::time::timeout(std::time::Duration::from_secs(8), &mut one).await;
    assert!(waits.is_err(), "it has ended before the other one was done");
    drop(other);
    let done = one.await;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    for end in ["-wal", "-shm"] {
        assert!(!site.folder.join(format!("database.sqlite{end}")).exists(), "{end}");
    }
}

/// A site whose own database is beyond reading is what a backup is for.
#[tokio::test]
async fn a_site_with_a_ruined_database_can_be_restored() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    std::fs::write(
        site.database(),
        "ruined, and not empty, so that it's no database at all",
    )
    .unwrap();
    std::fs::write(site.folder.join("database.sqlite-wal"), "an old log").unwrap();
    let picture = files_in(&site.folder.join("storage/app/private/media")).remove(0);
    std::fs::write(&picture, "ruined too").unwrap();

    let done = site.run_for_real(&["restore", to.to_str().unwrap(), "--force"]).await;
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}");
    assert!(said.contains("1 file of pictures put back"), "{said}");
    assert_eq!(site.content().await, before);
    let kept = site.beside();
    assert_eq!(kept.len(), 3, "the database, its log and the picture: {kept:?}");
    delete_what_was_replaced(&site, &["can't be compared with the site", "is damaged"]).await;
    assert_eq!(site.content().await.files, before.files);
}

/// After going back to an older version without `migrate:back`: nothing starts, but a backup still helps.
#[tokio::test]
async fn a_site_that_is_too_new_for_the_program_can_be_restored() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let db = connect(&site.url());
    execute(&db, NEWER.into()).await;
    db.close().await;

    let refused = site.run_for_real(&["backup"]).await;
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && said.contains("Start a newer version"),
        "{said}"
    );
    let done = site.run_for_real(&["restore", to.to_str().unwrap(), "--force"]).await;
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    assert_eq!(site.content().await, before);
}

#[tokio::test]
async fn another_key_costs_only_the_recovery_codes() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.content().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let restore = format!("restore {}", to.display());

    let other = Site::new().with("APP_KEY", OTHER_KEY);
    other
        .run(&restore)
        .await
        .assert_successful()
        .assert_error_output_contains("another APP_KEY");
    assert!(!before.rows["recovery_codes"].is_empty());
    let mut after = other.content().await;
    assert_eq!(after.rows["recovery_codes"], [[None; 0]; 0]);
    after
        .rows
        .insert("recovery_codes".into(), before.rows["recovery_codes"].clone());
    assert_eq!(after, before, "everything else is there");

    // While a key is being replaced, the old one still counts.
    let changing = Site::new().with("APP_KEY", OTHER_KEY).with("APP_PREVIOUS_KEYS", KEY);
    changing
        .run(&restore)
        .await
        .assert_successful()
        .assert_error_output_missing("another APP_KEY");
    assert_eq!(changing.content().await, before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_site_can_move_between_the_disk_and_s3() {
    if is_another_database() {
        return;
    }
    let (disk, folder) = super::files::s3().await;
    let in_s3 = |site: Site| {
        site.with("FILESYSTEM_DISK", "s3")
            .with("AWS_BUCKET", "pictures")
            .with("AWS_DEFAULT_REGION", "eu-north-1")
            .with("AWS_ACCESS_KEY_ID", "the-key")
            .with("AWS_SECRET_ACCESS_KEY", "the-secret")
            .with("AWS_ENDPOINT", disk.endpoint.as_deref().unwrap())
            .with("AWS_USE_PATH_STYLE_ENDPOINT", "true")
    };
    let out = tempfile::tempdir().unwrap();
    let site = Site::filled().await;
    let before = site.content().await;
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();

    let there = in_s3(Site::new());
    there
        .run(&format!("restore {}", to.display()))
        .await
        .assert_successful();
    assert_eq!(there.content().await, before);
    assert_eq!(there.stored(), 0, "nothing is on the disk");
    let in_bucket = || {
        files_in(folder.path())
            .iter()
            .filter(|path| path.to_str().unwrap().contains("/media/"))
            .count()
    };
    assert!(in_bucket() >= before.files.len());

    // And back. One file is gone from S3 by then, which the backup says and survives.
    let again = out.path().join("again.tar");
    there
        .run(&format!("backup {}", again.display()))
        .await
        .assert_successful();
    let back = Site::new();
    back.run(&format!("restore {}", again.display()))
        .await
        .assert_successful();
    assert_eq!(back.content().await, before);

    let gone = before.files.keys().next().unwrap();
    std::fs::remove_file(folder.path().join("pictures").join(gone)).unwrap();
    let without = out.path().join("without.tar");
    there
        .run(&format!("backup {}", without.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("1 file of a picture is missing")
        .assert_output_contains(gone);
    let less = Site::new();
    less.run(&format!("restore {}", without.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("1 file of a picture is missing");
    // Into the site that lacks it, the older backup puts it back.
    there
        .run(&format!("restore {} --force", again.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("1 file of pictures put back");
    assert_eq!(there.content().await, before);
}

/// Made by an older version, with less in its database.
#[tokio::test]
async fn an_older_backup_is_brought_up_to_date() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    let db = connect(&site.url());
    older(&db).await;
    let users = rows(&db).await["users"].clone();
    db.close().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let new = Site::new();
    new.run(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains(NEXT);
    let content = new.content().await;
    assert_eq!(content.rows["users"], users);
    assert!(content.rows.contains_key("media"));
}

#[tokio::test]
async fn nothing_starts_while_a_backup_is_restored() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    app.scope(async || {
        let _shared = STARTING_PROGRAMS.read().await;
        let own = laravel::resolve::<InUse>().await.unwrap();
        let _alone = alone(&own, &site.database()).await;
        let other = InUse::default();
        let error = other.begin(&site.database()).unwrap_err();
        assert!(error.to_string().contains("being restored"), "{error}");
    })
    .await;
    drop(app);
    site.closed().await;

    // An older version, or another program, doesn't say that it's there. SQLite still knows.
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let stranger = connect(&site.url());
    stranger.query("SELECT 1 FROM users").select().await.unwrap();
    let app = site.start();
    let error = app.scope(async || put_back(&to, &mut |_| {}).await).await.unwrap_err();
    assert!(error.to_string().contains("The site is running"), "{error:#}");
    stranger.close().await;
}

#[tokio::test]
async fn a_backup_replaces_nothing_by_itself() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    std::fs::write(&to, "mine").unwrap();
    let command = format!("backup {}", to.display());
    site.run(&command).await.assert_failed();
    assert_eq!(std::fs::read(&to).unwrap(), b"mine");
    std::fs::remove_file(&to).unwrap();
    site.run(&command).await.assert_successful();
    site.run(&command).await.assert_failed();
    site.run(&format!("{command} --overwrite")).await.assert_successful();
    assert!(Archive::check(std::fs::File::open(&to).unwrap()).is_ok());
    // Not even one that somebody makes in the last moment.
    std::fs::remove_file(&to).unwrap();
    let app = site.start();
    let error = app.scope(async || {
        let say = &mut |step: Step<'_>| {
            if step == Step::Checked {
                std::fs::write(&to, "mine").unwrap();
            }
        };
        back_up(&to, false, say).await.unwrap_err()
    });
    assert!(error.await.to_string().contains("left alone"));
    assert_eq!(std::fs::read(&to).unwrap(), b"mine");
    assert_eq!(files_in(out.path()), [to]);
}

/// While a backup reads the pictures, none is deleted. The next clean-up does it.
#[tokio::test]
async fn pictures_wait_with_going_away_until_the_backup_has_them() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let out = tempfile::tempdir().unwrap();
    app.scope(async || {
        let _shared = STARTING_PROGRAMS.read().await;
        // Two who delete don't stand in each other's way.
        let both = (deleting().unwrap(), deleting().unwrap());
        assert!(matches!(both, (Deleting::Allowed(Some(_)), Deleting::Allowed(Some(_)))));
        drop(both);
        let mut were_kept = 0;
        let say = &mut |step: Step<'_>| {
            if matches!(step, Step::DatabaseCopied | Step::Picture { .. }) {
                assert!(matches!(deleting().unwrap(), Deleting::NotNow));
                were_kept += 1;
            }
        };
        back_up(&tar(&out), false, say).await.unwrap();
        assert!(were_kept > 2);
        assert!(matches!(deleting().unwrap(), Deleting::Allowed(Some(_))));
    })
    .await;
}

/// On every database: the pictures alone, for sites whose database has a tool of its own.
#[laravel::test]
async fn the_pictures_can_be_backed_up_alone(app: Application) {
    super::media::keep_files_apart();
    let mut ann = ann(&app).await;
    ann.upload("sea.png", photo(400, 300, 1)).await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    if db::default_connection().unwrap().driver() != Driver::Sqlite {
        app.command("backup")
            .await
            .assert_failed()
            .assert_output_contains("backup pictures.tar --pictures")
            .assert_output_contains("dump");
    }
    app.command(&format!("backup {} --pictures", to.display()))
        .await
        .assert_successful();
    let archive = Archive::check(std::fs::File::open(&to).unwrap()).unwrap();
    assert_eq!(
        (archive.about.holds, archive.database.is_none()),
        (Holds::Pictures, true)
    );
    let files = FilesOn::chosen().unwrap();
    let lost = &archive.pictures[0].path;
    let content = files.read(lost, u64::MAX).await.unwrap();
    files.delete(lost).await.unwrap();

    app.command(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("1 file restored");
    assert_eq!(files.read(lost, u64::MAX).await.unwrap(), content);
    // Files that no picture has stay out.
    db::table("media").delete().await.unwrap();
    app.command(&format!("restore {}", to.display()))
        .await
        .assert_successful()
        .assert_error_output_contains("left out");
}

/// After the database was restored with a tool of its own, somebody must be able to end what came back with it.
#[laravel::test]
async fn everyone_can_be_signed_out_at_once(app: Application) {
    let mut ann = ann(&app).await;
    save_codes(&mut ann).await;
    ann.invite("bo@example.com", "editor").await;
    app.command("logout").await.assert_successful();
    assert_eq!(ann.who().await, None);
    for table in ["sessions", "links", "connections", "connection_tokens"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
    assert!(count("recovery_codes").await > 0 && count("passkeys").await > 0);
    assert_eq!(logged("everyone_signed_out").await, 1);
    let _ = stored::has_content(&db::default_connection().unwrap()).await.unwrap();
    ann.cookie = None;
    ann.sign_in().await;
}
