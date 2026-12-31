//! New versions (record 0012): what a site believes, what it installs by itself, and what waits for a person. The
//! starter, which runs what is installed, is tested with real programs (tests/browser/updates).
#![cfg(unix)]

use std::fs::File;
use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use app::media::{Uploads, Whose};
use app::updates::programs::{About, Programs, State, Step, What, Why, this};
use app::updates::site::{Switch, choose};
use app::updates::source::{Heard, Source};
use app::updates::{self, Updates};
use async_trait::async_trait;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_migrations::Release;
use componentor_releases::making::{Draft, SecretKey};
use componentor_releases::{Download, Platform, Trust, sha256};
use flate2::Compression;
use flate2::write::GzEncoder;
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use tempfile::TempDir;

use super::support::*;

const PAGE: &str = "/dashboard/updates";

fn version(text: &str) -> Release {
    text.parse().unwrap()
}

/// A version of the same minor as this one, `patches` later.
fn later(patches: u32) -> String {
    let patch: u32 = this().to_string().rsplit('.').next().unwrap().parse().unwrap();
    format!("{}.{}", this().minor(), patch + patches)
}

/// GitHub, as it could be: with what we put there, or with something else.
#[derive(Debug, Default)]
struct Place {
    list: Mutex<Option<String>>,
    archive: Mutex<Vec<u8>>,
    /// Instead of the archive.
    trouble: Mutex<Option<Why>>,
    asked: AtomicUsize,
    fetched: AtomicUsize,
}

#[async_trait]
impl Source for Place {
    async fn list(&self) -> Result<String, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let list = self.list.lock().unwrap().clone();
        list.ok_or_else(|| "nobody is there".into())
    }

    async fn fetch(&self, _: Release, _: Platform, _: &Download, to: &mut File, heard: Heard<'_>) -> Result<(), Why> {
        self.fetched.fetch_add(1, Ordering::SeqCst);
        if let Some(why) = self.trouble.lock().unwrap().clone() {
            return Err(why);
        }
        heard(50);
        to.write_all(&self.archive.lock().unwrap()).unwrap();
        Ok(())
    }
}

/// One release that a site can hear about.
struct Out {
    version: String,
    database: Release,
    /// What the program itself says that it is.
    says: String,
    is_security: bool,
    /// The oldest version that it says can go on beside it.
    beside: Option<&'static str>,
}

impl Out {
    fn new(version: &str) -> Self {
        Self {
            version: version.to_owned(),
            database: About::this().database,
            says: version.to_owned(),
            is_security: true,
            beside: None,
        }
    }
}

struct World {
    key: SecretKey,
    place: Arc<Place>,
    folder: TempDir,
}

static STOPPED: AtomicUsize = AtomicUsize::new(0);

impl World {
    fn new() -> Self {
        Self {
            key: SecretKey::make("test"),
            place: Arc::default(),
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn programs(&self) -> Programs {
        Programs::of(self.folder.path())
    }

    fn state(&self) -> State {
        self.programs().read().unwrap().unwrap_or_else(State::first)
    }

    fn updates(&self) -> Updates {
        let mut updates = Updates::new(
            Trust::new(vec![self.key.public()]),
            Arc::clone(&self.place) as Arc<dyn Source>,
            Ok(self.programs()),
        );
        updates.stop = Some(|| {
            STOPPED.fetch_add(1, Ordering::SeqCst);
        });
        updates.needs_mac_signature = false;
        updates.locks_of = Some(self.folder.path().join("database.sqlite"));
        updates
    }

    /// Put a release out there. Its program is a script that only says what it is.
    fn release(&self, out: &Out) {
        let archive = archive(out);
        let mut draft = Draft::default();
        let file = (archive.len() as u64, sha256(archive.as_slice()).unwrap());
        let files = Platform::ALL.map(|platform| (platform, file.0, file.1.clone()));
        let notes = "Faster.\n<script>alert(1)</script> & more";
        let from = (version("0.0.1"), out.database);
        draft
            .add(
                version(&out.version),
                "2027-01-15",
                (notes, Some("Raskere.")),
                out.is_security,
                from,
                &files,
            )
            .unwrap();
        *self.place.list.lock().unwrap() = Some(draft.sign(&self.key, "2027-01-15"));
        *self.place.archive.lock().unwrap() = archive;
    }

    /// Change the list that is out there.
    fn change(&self, change: impl FnOnce(&mut Draft)) {
        let trust = Trust::new(vec![self.key.public()]);
        let mut list = self.place.list.lock().unwrap();
        let mut draft = Draft::after(list.as_deref().unwrap(), &trust).unwrap();
        change(&mut draft);
        *list = Some(draft.sign(&self.key, "2027-01-16"));
    }

    /// A list with a number, from one of several keys.
    fn number(&self, key: &SecretKey, number: u64) {
        let list = format!(r#"{{"number":{number},"made":"2027-01-15","releases":[]}}"#);
        *self.place.list.lock().unwrap() = Some(key.sign(&list));
    }
}

fn archive(out: &Out) -> Vec<u8> {
    let about = serde_json::json!({
        "version": out.says, "database": out.database.to_string(), "usable_from": "0.0.0", "keys": 1,
        "beside": out.beside,
    });
    let script = format!("#!/bin/sh\n[ \"$1\" = about-this-program ] && echo '{about}'\n");
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_ustar();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    let path = format!("componentor-{}/componentor-server", out.version);
    archive.append_data(&mut header, path, script.as_bytes()).unwrap();
    archive.into_inner().unwrap().finish().unwrap()
}

async fn hear(app: &Application) -> Result<(), String> {
    app.resolve::<Updates>().await.ask().await.unwrap()
}

async fn patch(app: &Application) {
    updates::install_patch(app.resolve::<Updates>().await, app.resolve::<Uploads>().await)
        .await
        .unwrap();
}

async fn follow(app: &Application) {
    updates::follow(app.resolve::<Updates>().await, app.resolve::<Uploads>().await)
        .await
        .unwrap();
}

/// A site that has heard about a release, long after anybody changed something.
async fn site<'a>(app: &'a Application, world: &World, out: &Out) -> Browser<'a> {
    world.release(out);
    app.swap(world.updates());
    let ann = ann(app).await;
    hear(app).await.unwrap();
    app.travel(1.hour());
    ann
}

async fn versions_in_the_log(action: &str) -> Vec<Option<String>> {
    db::table("audit_log")
        .filter(col("action").eq(action))
        .pluck("provider")
        .await
        .unwrap()
}

#[laravel::test]
async fn only_what_our_key_has_signed_is_heard(app: Application) {
    let (ours, theirs) = (World::new(), World::new());
    ann(&app).await;
    app.swap(ours.updates());
    assert!(hear(&app).await.is_err(), "nobody is there");
    theirs.release(&Out::new("90.0.0"));
    *ours.place.list.lock().unwrap() = theirs.place.list.lock().unwrap().clone();
    assert!(hear(&app).await.unwrap_err().contains("signed"));
    assert!(app.resolve::<Updates>().await.status().await.unwrap().newest.is_none());

    ours.release(&Out::new("90.0.0"));
    hear(&app).await.unwrap();
    let newest = app.resolve::<Updates>().await.status().await.unwrap().newest;
    assert_eq!(newest.unwrap().version, version("90.0.0"));
    // Whoever gets into the database can't put another one there.
    let list = theirs.place.list.lock().unwrap().clone();
    db::table("updates").update(db::values! { list: list }).await.unwrap();
    assert!(app.resolve::<Updates>().await.status().await.unwrap().newest.is_none());
}

#[laravel::test]
async fn an_older_list_is_refused(app: Application) {
    let world = World::new();
    ann(&app).await;
    app.swap(world.updates());
    world.release(&Out::new("90.0.0"));
    let old = world.place.list.lock().unwrap().clone().unwrap();
    let mut draft = Draft::after(&old, &Trust::new(vec![world.key.public()])).unwrap();
    draft.remove(version("90.0.0"));
    let new = draft.sign(&world.key, "2027-02-15");
    *world.place.list.lock().unwrap() = Some(new);
    hear(&app).await.unwrap();
    *world.place.list.lock().unwrap() = Some(old);
    assert!(hear(&app).await.unwrap_err().contains("older"));
    assert!(app.resolve::<Updates>().await.status().await.unwrap().newest.is_none());
}

#[laravel::test]
async fn it_asks_four_times_a_day_after_the_setup_and_not_when_it_may_not(app: Application) {
    app.freeze_second();
    let world = World::new();
    world.release(&Out::new("90.0.0"));
    app.swap(world.updates());
    let due = async || {
        updates::ask_if_due(app.resolve::<Updates>().await).await.unwrap();
        world.place.asked.load(Ordering::SeqCst)
    };
    app.travel(3.days());
    assert_eq!(due().await, 0, "nobody has set it up");
    let ann = ann(&app).await;
    assert_eq!(due().await, 0, "it finds a time of its own");
    app.travel(1.hour());
    assert_eq!((due().await, due().await), (1, 1));
    app.travel(4.hours());
    assert_eq!(due().await, 1);
    app.travel(3.hours());
    assert_eq!(due().await, 2);
    let me = by(&ann).await;
    choose(me, Switch::Asks, false).await.unwrap();
    app.travel(3.days());
    assert_eq!(due().await, 2);
    // Turning it off also hides what was heard.
    assert!(!app.resolve::<Updates>().await.is_waiting().await.unwrap());

    let off = World::new();
    let mut updates = off.updates();
    updates.is_offered = false;
    app.swap(updates);
    choose(me, Switch::Asks, true).await.unwrap();
    app.travel(3.days());
    due().await;
    assert_eq!(off.place.asked.load(Ordering::SeqCst), 0);
}

async fn by(browser: &Browser<'_>) -> componentor_accounts::audit::By {
    let person: Option<laravel::str::Uuid> = db::table("users")
        .filter(col("email").eq(ANN.1))
        .value("id")
        .await
        .unwrap();
    componentor_accounts::audit::By {
        person: person.unwrap(),
        ip: browser.ip,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn of_several_servers_with_one_database_one_asks() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let world = World::new();
        world.release(&Out::new("90.0.0"));
        for app in [one, two] {
            app.swap(world.updates());
        }
        one.scope(async || hear(one).await).await.unwrap();
        for round in 1..=5 {
            let due = laravel::time::Timestamp::from_second(1_000_000_000).unwrap();
            one.scope(async || db::table("updates").update(db::values! { next_at: due }).await)
                .await
                .unwrap();
            let ask = async |app: &Application| app.scope(async || updates::site::take_turn().await.unwrap()).await;
            let (first, second) = tokio::join!(ask(one), ask(two));
            assert!(first ^ second, "round {round}");
        }
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_patch_installs_itself_when_nobody_has_written_for_a_while(app: Application) {
    let world = World::new();
    let out = Out::new(&later(1));
    let mut ann = site(&app, &world, &out).await;
    ann.sign_in().await;
    ann.write("page", "Bread", "Rye").await;
    patch(&app).await;
    assert_eq!(world.state().switch, None, "somebody is writing");
    app.travel(20.minutes());
    // Somebody is uploading a picture.
    let uploads: Arc<Uploads> = app.resolve::<Uploads>().await.into();
    let place = uploads.place(Whose::Person(by(&ann).await.person), 1).unwrap();
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    drop(place);
    // Somebody makes a backup.
    let backup = File::create(world.folder.path().join("database.sqlite.backing-up")).unwrap();
    backup.lock().unwrap();
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    drop(backup);
    let before = STOPPED.load(Ordering::SeqCst);
    patch(&app).await;
    let state = world.state();
    let switch = state.switch.clone().unwrap();
    assert_eq!((switch.from, switch.to), (this(), version(&out.version)));
    assert_eq!((switch.step, switch.by_hand), (Step::Planned, false));
    assert!(!switch.migrates && !switch.undo);
    assert!(STOPPED.load(Ordering::SeqCst) > before);
    assert_eq!(world.place.fetched.load(Ordering::SeqCst), 1);
    // Both are there, whole, and no new files are taken while it stops.
    for version in [this(), version(&out.version)] {
        assert!(world.programs().is_whole(&state, version));
    }
    assert!(uploads.place(Whose::Person(by(&ann).await.person), 1).is_none());
}

#[laravel::test]
async fn nothing_but_a_patch_installs_itself(app: Application) {
    let world = World::new();
    let mut changing = Out::new(&later(1));
    site(&app, &world, &Out::new("90.0.0")).await;
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    assert!(app.resolve::<Updates>().await.is_waiting().await.unwrap());

    // Nor a patch that says that it changes the database. No tool of ours would sign it.
    changing.database = version(&changing.version);
    let signed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| world.release(&changing)));
    assert!(signed.is_err());

    // Nor one that somebody has turned off.
    let world = World::new();
    world.release(&Out::new(&later(1)));
    app.swap(world.updates());
    hear(&app).await.ok();
    let ann = Browser::new(&app).await;
    choose(by(&ann).await, Switch::Patches, false).await.unwrap();
    patch(&app).await;
    assert_eq!(world.state().switch, None);
}

#[laravel::test]
async fn whatever_is_wrong_with_a_file_the_site_goes_on_and_says_why(app: Application) {
    let world = World::new();
    let out = Out::new(&later(1));
    let mut ann = site(&app, &world, &out).await;
    let full = Why::new(What::NoRoom, "No space left on device");
    let changed = {
        let mut other = world.place.archive.lock().unwrap().clone();
        let middle = other.len() / 2;
        other[middle] ^= 1;
        other
    };
    let right = world.place.archive.lock().unwrap().clone();
    let trouble = Some(Why::new(What::Download, "404"));
    for (archive, trouble, what) in [
        (changed, None, What::WrongFile),
        (right[..100].to_vec(), None, What::WrongFile),
        (right.clone(), trouble, What::Download),
        (right.clone(), Some(full), What::NoRoom),
    ] {
        *world.place.archive.lock().unwrap() = archive;
        *world.place.trouble.lock().unwrap() = trouble;
        app.travel(7.hours());
        patch(&app).await;
        // It isn't tried again at once.
        let fetched = world.place.fetched.load(Ordering::SeqCst);
        patch(&app).await;
        assert_eq!(world.place.fetched.load(Ordering::SeqCst), fetched);
        let last = world.state().last.unwrap();
        assert!(!last.worked);
        assert_eq!(last.why.unwrap().what, what);
        assert_eq!(world.state().switch, None);
        follow(&app).await;
        follow(&app).await;
    }
    assert_eq!(versions_in_the_log("update_failed").await.len(), 3);
    ann.sign_in().await;
    ann.get(PAGE).await.assert_see("isn’t enough room on the disk");
    *world.place.trouble.lock().unwrap() = None;
    app.travel(7.hours());
    patch(&app).await;
    assert!(world.state().switch.is_some());
}

#[laravel::test]
async fn a_program_that_is_something_else_than_the_list_says_is_not_used(app: Application) {
    let world = World::new();
    let mut out = Out::new(&later(1));
    out.says = later(2);
    site(&app, &world, &out).await;
    patch(&app).await;
    assert_eq!(world.state().last.unwrap().why.unwrap().what, What::WrongProgram);
    assert!(world.state().kept(version(&out.version)).is_none());
}

#[laravel::test]
async fn a_larger_version_waits_for_a_click_and_a_fresh_check(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    ann.sign_in().await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    app.travel(1.hour());
    bo.sign_in().await;
    bo.get(PAGE).await.assert_status(403);
    let form = [("version", "90.0.0")];
    bo.post(PAGE, &form).await.assert_status(403);
    bo.post("/dashboard/updates/choices", &[]).await.assert_status(403);
    bo.post("/dashboard/updates/look", &[]).await.assert_status(403);
    bo.get("/dashboard").await.assert_dont_see(PAGE);
    Browser::new(&app)
        .await
        .post(PAGE, &form)
        .await
        .assert_redirect_to("/dashboard/sign-in");

    ann.sign_in().await;
    let page = ann.get(PAGE).await;
    page.assert_see("Componentor 90.0.0 is out")
        .assert_see("Update to 90.0.0")
        .assert_see("Fixes a security problem");
    // Everybody sees the version under every page. Only those who can update get a link there.
    let end = format!("Version {}", env!("CARGO_PKG_VERSION"));
    bo.get("/dashboard/profile")
        .await
        .assert_see(&format!("<span>{end}</span>"));
    ann.get("/dashboard/profile")
        .await
        .assert_see(&format!("<a href=\"{PAGE}\">{end} · a new version is out</a>"));
    let html = page.text();
    assert!(!html.contains("<script>alert"), "notes are text");
    assert!(html.contains("a new version is out"), "the menu has a mark");
    ann.get("/dashboard").await.assert_see("Componentor 90.0.0 is out");
    app.travel(1.hour());
    ann.post(PAGE, &form)
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={PAGE}"));
    follow(&app).await;
    assert_eq!(world.state().switch, None);

    ann.sign_in().await;
    // Not one that the page didn't offer.
    for wrong in ["91.0.0", "0.0.1", "nonsense"] {
        ann.post(PAGE, &[("version", wrong)]).await.assert_redirect_to(PAGE);
        follow(&app).await;
        assert_eq!(world.state().switch, None);
    }
    ann.post(PAGE, &form).await.assert_redirect_to(PAGE);
    ann.get(PAGE).await.assert_see("data-changing");
    follow(&app).await;
    let switch = world.state().switch.unwrap();
    assert!(switch.by_hand);
    assert_eq!(switch.to, version("90.0.0"));
    // Once, however often the server looks.
    follow(&app).await;
    assert_eq!(world.place.fetched.load(Ordering::SeqCst), 1);
    assert_eq!(versions_in_the_log("update_started").await, [Some("90.0.0".to_owned())]);
}

#[laravel::test]
async fn what_came_of_it_is_on_the_page_and_in_the_log_once(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    ann.sign_in().await;
    ann.post(PAGE, &[("version", "90.0.0")]).await;
    follow(&app).await;
    // The starter found that it doesn't answer.
    world
        .programs()
        .change(|state| {
            state.switch.as_mut().unwrap().why = Some(Why::new(What::Silent, "<b>/up</b>"));
            state.finish(false, laravel::now().timestamp().as_second());
        })
        .unwrap();
    // It's another process now.
    app.swap(world.updates());
    follow(&app).await;
    follow(&app).await;
    assert_eq!(versions_in_the_log("update_failed").await, [Some("90.0.0".to_owned())]);
    let page = ann.get(PAGE).await;
    page.assert_see("Componentor 90.0.0 didn’t work here")
        .assert_see("The new version didn’t answer.");
    assert!(!page.text().contains("<b>/up</b>"));
    ann.get("/dashboard/log").await.assert_see("90.0.0");
}

/// What the page says when the server can't do it itself, in both languages.
#[laravel::test]
async fn a_server_that_can_not_do_it_says_what_to_do(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.1.0")).await;
    ann.sign_in().await;
    for language in ["en", "nb"] {
        ann.post("/dashboard/profile/look", &[("language", language), ("theme", "")])
            .await;
        for unable in updates::Unable::ALL {
            if unable == updates::Unable::Host {
                continue;
            }
            let mut updates = world.updates();
            updates.programs = Err(unable);
            app.swap(updates);
            let page = ann.get(PAGE).await;
            page.assert_ok()
                .assert_see("90.1.0")
                .assert_dont_see("<button class=\"button button-solid\"");
            if unable == updates::Unable::Container {
                page.assert_see("docker pull ghcr.io/componentor/componentor:90.1");
            }
            ann.post(PAGE, &[("version", "90.1.0")]).await.assert_redirect_to(PAGE);
            follow(&app).await;
        }
    }
    assert_eq!(world.place.fetched.load(Ordering::SeqCst), 0);
    ann.get(PAGE).await.assert_see("Raskere.");
}

fn with_a_host() -> Application {
    app::testing::configure()
        .with_env("COMPONENTOR_UPDATES_BY_HOST", "true")
        .create()
}

/// Where somebody runs the site for its owner, the page only says so, and the site asks nobody.
#[laravel::test(app = with_a_host)]
async fn a_host_does_it_for_the_site(app: Application) {
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    for (language, says) in [
        ("en", "updates the site for you"),
        ("nb", "oppdaterer nettstedet for deg"),
    ] {
        ann.post("/dashboard/profile/look", &[("language", language), ("theme", "")])
            .await;
        let page = ann.get(PAGE).await;
        page.assert_ok()
            .assert_see(says)
            .assert_dont_see("action=\"/dashboard/updates")
            .assert_dont_see("docker pull");
    }
    let updates = app.resolve::<Updates>().await;
    let status = updates.status().await.unwrap();
    assert_eq!((status.unable, status.is_offered), (Some(updates::Unable::Host), false));
    ann.post(PAGE, &[("version", "90.1.0")]).await.assert_redirect_to(PAGE);
    assert!(updates.status().await.unwrap().now.is_none());
}

/// Two servers with one folder: when one has written down a switch, the other one stops too.
#[laravel::test]
async fn another_server_with_the_same_folder_makes_way(app: Application) {
    let world = World::new();
    site(&app, &world, &Out::new(&later(1))).await;
    patch(&app).await;
    app.swap(world.updates());
    let before = STOPPED.load(Ordering::SeqCst);
    follow(&app).await;
    assert!(STOPPED.load(Ordering::SeqCst) > before);
    // And it doesn't begin with one of its own.
    patch(&app).await;
    assert_eq!(world.place.fetched.load(Ordering::SeqCst), 1);
}

static CHANGED: AtomicUsize = AtomicUsize::new(0);

/// With a starter that can do it, the server goes on, and people can go on with everything. Otherwise it stops.
async fn goes_on(app: &Application, database: Release, beside: Option<&'static str>, text: &str) -> bool {
    let world = World::new();
    let out = Out {
        database,
        beside,
        ..Out::new("90.0.0")
    };
    let mut ann = site(app, &world, &out).await;
    let mut updates = world.updates();
    updates.change = Some(|| {
        CHANGED.fetch_add(1, Ordering::SeqCst);
    });
    app.swap(updates);
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see(text)
        .assert_dont_see("from before 0.3.0");
    ann.post(PAGE, &[("version", "90.0.0")]).await;
    let before = CHANGED.load(Ordering::SeqCst);
    follow(app).await;
    let switch = world.state().switch.unwrap();
    assert!(!(switch.beside && switch.undo));
    assert_eq!(switch.migrates, database == version("90.0.0"));
    app.resolve::<Uploads>().await.open();
    assert!(!switch.beside || CHANGED.load(Ordering::SeqCst) > before);
    if switch.beside {
        // Until the starter begins with it, the version before the last one may still be sending something.
        ann.get(PAGE)
            .await
            .assert_see("What is under way finishes first")
            .assert_see("data-changing");
        let begun = |state: &mut State| state.switch.as_mut().unwrap().step = Step::Trying;
        world.programs().change(begun).unwrap();
    }
    ann.get(PAGE)
        .await
        .assert_see("Changing the version")
        .assert_see("data-changing");
    // It came to nothing. The page says so, and the button is there again.
    world
        .programs()
        .change(|state| {
            state.switch.as_mut().unwrap().why = Some(Why::new(What::Silent, ""));
            state.finish(false, laravel::now().timestamp().as_second());
        })
        .unwrap();
    follow(app).await;
    ann.get(PAGE)
        .await
        .assert_dont_see("data-changing")
        .assert_see("Update to 90.0.0");
    switch.beside
}

const STAYS: &str = "The site stays up meanwhile. If the new version";
const MAY_WAIT: &str = "visitors wait for a few seconds";

#[laravel::test]
async fn the_server_goes_on_when_the_database_stays_the_same(app: Application) {
    assert!(goes_on(&app, About::this().database, None, STAYS).await);
}

#[laravel::test]
async fn the_server_goes_on_when_the_new_version_can_change_the_database_under_it(app: Application) {
    assert!(goes_on(&app, version("90.0.0"), Some("0.0.1"), MAY_WAIT).await);
}

#[laravel::test]
async fn the_server_stops_when_the_new_version_needs_that(app: Application) {
    assert!(!goes_on(&app, version("90.0.0"), Some("90.0.0"), MAY_WAIT).await);
}

#[laravel::test]
async fn the_server_stops_when_the_new_version_does_not_say(app: Application) {
    assert!(!goes_on(&app, version("90.0.0"), None, MAY_WAIT).await);
}

/// Another server with this folder has changed the version. Until this one has followed, it starts nothing of its own.
#[laravel::test]
async fn a_server_that_is_behind_the_others_follows_them(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    let mut updates = world.updates();
    updates.change = Some(|| {
        CHANGED.fetch_add(1, Ordering::SeqCst);
    });
    app.swap(updates);
    ann.sign_in().await;
    ann.post(PAGE, &[("version", "90.0.0")]).await;
    follow(&app).await;
    world
        .programs()
        .change(|state| state.finish(true, laravel::now().timestamp().as_second()))
        .unwrap();
    // Whoever has the page open sees that it isn't over yet.
    ann.get(PAGE).await.assert_see("data-changing");
    ann.sign_in().await;
    ann.post(PAGE, &[("version", "90.0.0")]).await;
    let before = CHANGED.load(Ordering::SeqCst);
    follow(&app).await;
    patch(&app).await;
    assert!(CHANGED.load(Ordering::SeqCst) > before);
    assert_eq!(world.state().switch, None);
    assert_eq!(world.state().current, version("90.0.0"));
}

/// The program that somebody downloaded once never changes itself, so the page says how the gap goes away.
#[laravel::test]
async fn with_an_old_starter_the_page_says_that_the_site_is_gone_for_a_moment(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see("The site is gone for a few seconds")
        .assert_see("That one never updates itself.");
}

#[laravel::test]
async fn an_ai_tool_can_see_it_and_start_nothing(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    ann.sign_in().await;
    crate::tool::shelf(&app);
    let tool = crate::tool::Tool::connect(&mut ann, &crate::tool::EVERYTHING).await;
    let site = tool.call("get_site", serde_json::json!({})).await;
    assert_eq!(site["version"]["runs"], this().to_string());
    assert_eq!(site["version"]["newest"], "90.0.0");
    let form = [("version", "90.0.0")];
    let answer = app
        .post(PAGE)
        .form(form)
        .header("authorization", "Bearer something")
        .await;
    answer.assert_redirect_to("/dashboard/sign-in");
}

/// A patch installs itself where nobody has made a copy, so it may never change the database (record 0012, Decision 9).
#[test]
fn no_patch_changes_the_database() {
    let wrong: Vec<_> = app::migrations::SITE
        .patches_that_change_the_database()
        .map(|release| release.to_string())
        .collect();
    assert!(wrong.is_empty(), "these must be minor versions: {}", wrong.join(", "));
}

/// A server whose clock was wrong once asks again when the clock is right.
#[laravel::test]
async fn a_clock_that_was_wrong_once_does_not_stop_the_asking(app: Application) {
    let world = World::new();
    ann(&app).await;
    app.swap(world.updates());
    updates::ask_if_due(app.resolve::<Updates>().await).await.unwrap();
    let years_ahead = laravel::now().timestamp() + (24 * 3650).hours();
    db::table("updates")
        .update(db::values! { next_at: years_ahead })
        .await
        .unwrap();
    app.travel(3.days());
    updates::ask_if_due(app.resolve::<Updates>().await).await.unwrap();
    assert_eq!(world.place.asked.load(Ordering::SeqCst), 1);
}

async fn mark(app: &Application) -> Option<&'static str> {
    app.resolve::<Updates>().await.mark().await.unwrap()
}

/// A patch waits for a quiet time, but not for ever: a day, or an hour when it fixes a security problem.
#[laravel::test]
async fn a_patch_does_not_wait_for_a_quiet_time_for_ever(app: Application) {
    let mut ann = ann(&app).await;
    for (is_security, least, most) in [(true, 50, 61), (false, 23 * 60, 24 * 60 + 1)] {
        app.travel(3.days());
        let world = World::new();
        let mut out = Out::new(&later(1));
        out.is_security = is_security;
        world.release(&out);
        app.swap(world.updates());
        // As a site that has heard nothing yet.
        db::table("updates").delete().await.unwrap();
        hear(&app).await.unwrap();
        let mut minutes = 0;
        for until in [0, least, most] {
            app.travel((until - minutes).minutes());
            minutes = until;
            ann.sign_in().await;
            ann.write("page", &format!("Bread {is_security} {until}"), "Rye").await;
            patch(&app).await;
            assert_eq!(
                world.state().switch.is_some(),
                until == most,
                "{is_security} after {until}"
            );
        }
        assert_eq!(mark(&app).await, None);
    }
}

/// Somebody's upload hangs all week. It isn't cut off, and a person hears about it.
#[laravel::test]
async fn a_patch_that_can_not_be_installed_for_days_is_shown(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new(&later(1))).await;
    let uploads: Arc<Uploads> = app.resolve::<Uploads>().await.into();
    let _place = uploads.place(Whose::Person(by(&ann).await.person), 1).unwrap();
    for day in 0..7 {
        patch(&app).await;
        assert_eq!(world.state().switch, None);
        assert_eq!(mark(&app).await.is_some(), day >= 2, "day {day}");
        app.travel(24.hours());
    }
    ann.sign_in().await;
    ann.get(PAGE).await.assert_see("it hasn’t been possible since");
    // Not when somebody has turned it off, and from the start when it's turned on again.
    choose(by(&ann).await, Switch::Patches, false).await.unwrap();
    assert_eq!(mark(&app).await, Some("update-waiting"));
    choose(by(&ann).await, Switch::Patches, true).await.unwrap();
    assert_eq!(mark(&app).await, None);
}

/// Nobody new gets a version that was withdrawn, and whoever has it hears why and goes on to the next patch.
#[laravel::test]
async fn a_version_that_was_withdrawn(app: Application) {
    // One that would come by itself.
    let world = World::new();
    let bad = version(&later(1));
    let mut ann = site(&app, &world, &Out::new(&later(1))).await;
    world.change(|draft| draft.withdraw(bad, "2027-01-16", "Loses pictures.", None).unwrap());
    hear(&app).await.unwrap();
    patch(&app).await;
    assert_eq!((world.state().switch, mark(&app).await), (None, None));
    let wish = updates::Wish {
        id: laravel::str::uuid7(),
        by_hand: true,
        waits: false,
        copy_exists: true,
    };
    let uploads = app.resolve::<Uploads>().await;
    let gone = app.resolve::<Updates>().await.go(bad, wish, &uploads).await.unwrap();
    assert!(matches!(gone, updates::Gone::Failed(why) if why.what == What::Withdrawn));

    // The one that runs, and nothing newer.
    let world = World::new();
    world.release(&Out::new(&this().to_string()));
    let why = ("Loses <b>pictures</b>.", Some("Mister bilder."));
    world.change(|draft| draft.withdraw(this(), "2027-01-16", why.0, why.1).unwrap());
    app.swap(world.updates());
    db::table("updates").delete().await.unwrap();
    hear(&app).await.unwrap();
    ann.sign_in().await;
    assert_eq!(mark(&app).await, Some("update-withdrawn-mark"));
    let page = ann.get(PAGE).await;
    page.assert_see(&format!("We have withdrawn Componentor {}", this()))
        .assert_see("this version was withdrawn")
        .assert_see("no newer version without this yet");
    assert!(!page.text().contains("<b>pictures</b>"));

    // Then there is one. It counts as urgent, although it fixes no security problem.
    let archive = archive(&Out::new(&later(1)));
    let file = (archive.len() as u64, sha256(archive.as_slice()).unwrap());
    *world.place.archive.lock().unwrap() = archive;
    world.change(|draft| {
        let files = Platform::ALL.map(|platform| (platform, file.0, file.1.clone()));
        let from = (version("0.0.1"), About::this().database);
        draft
            .add(bad, "2027-01-17", ("Keeps them.", None), false, from, &files)
            .unwrap();
    });
    hear(&app).await.unwrap();
    ann.get(PAGE).await.assert_see("is without this. It installs itself");
    ann.write("page", "Bread", "Rye").await;
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    app.travel(61.minutes());
    ann.sign_in().await;
    ann.write("page", "More bread", "Rye").await;
    patch(&app).await;
    assert_eq!(world.state().switch.unwrap().to, bad);
}

/// Whoever steals a key can use up its numbers, and no more than those.
#[laravel::test]
async fn a_stolen_key_blocks_nothing_once_the_next_one_is_used(app: Application) {
    let world = World::new();
    ann(&app).await;
    let (stolen, next, after) = (SecretKey::make("1"), SecretKey::make("2"), SecretKey::make("3"));
    let knows = |keys: &[&SecretKey]| {
        let mut updates = world.updates();
        updates.trust = Trust::new(keys.iter().map(|key| key.public()).collect());
        app.swap(updates);
    };
    knows(&[&stolen, &next]);
    world.number(&stolen, 7);
    hear(&app).await.unwrap();
    world.number(&stolen, 1008);
    assert!(hear(&app).await.unwrap_err().contains("too high"));
    world.number(&stolen, 1007);
    hear(&app).await.unwrap();
    // Ours, with the next key and a number of its own.
    world.number(&next, 9);
    hear(&app).await.unwrap();
    for number in [1007, 1008, 2000] {
        world.number(&stolen, number);
        assert!(hear(&app).await.is_err(), "{number}");
    }
    world.number(&next, 8);
    assert!(hear(&app).await.is_err());
    world.number(&next, 10);
    hear(&app).await.unwrap();
    // The next program doesn't know the stolen one any more, and what it said is forgotten.
    knows(&[&next, &after]);
    world.number(&next, 11);
    hear(&app).await.unwrap();
    let numbers: Option<String> = db::table("updates").value("numbers").await.unwrap();
    assert_eq!(numbers.unwrap(), r#"{"2":11}"#);
}

/// componentor.com knows a version that the list doesn't have: somebody may be holding back the list.
#[laravel::test]
async fn a_list_that_is_held_back_is_shown(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new(&later(1))).await;
    assert_eq!(mark(&app).await, None);
    let row = db::values! { allowed: true, newest: "90.0.0" };
    if db::table("contact").update(row.clone()).await.unwrap() == 0 {
        db::table("contact")
            .insert(db::values! { id: 1, allowed: true, newest: "90.0.0", next_at: laravel::now().timestamp() })
            .await
            .unwrap();
    }
    // The list was heard before that, so it says nothing yet.
    assert_eq!(mark(&app).await, None);
    hear(&app).await.unwrap();
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see("Componentor 90.0.0 is out, but this site doesn’t get to see it");
    world.release(&Out::new("90.0.0"));
    world.change(|_| ());
    hear(&app).await.unwrap();
    ann.get(PAGE).await.assert_dont_see("doesn’t get to see it");
}

/// Without updates, a site stays as open as it is. So whoever turns them off confirms who they are.
#[laravel::test]
async fn turning_patches_off_takes_a_fresh_check(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new("90.0.0")).await;
    ann.sign_in().await;
    app.travel(1.hour());
    let choices = "/dashboard/updates/choices";
    let confirm = format!("/dashboard/confirm?next={PAGE}");
    for form in [&[("asks", "on")][..], &[("patches", "on")]] {
        ann.post(choices, form).await.assert_redirect_to(&confirm);
    }
    // Nothing is turned off by this.
    ann.post(choices, &[("asks", "on"), ("patches", "on")])
        .await
        .assert_redirect_to(PAGE);
    let status = app.resolve::<Updates>().await.status().await.unwrap();
    assert!(status.asks && status.patches);
    ann.sign_in().await;
    ann.post(choices, &[("asks", "on")]).await.assert_redirect_to(PAGE);
    assert!(!app.resolve::<Updates>().await.status().await.unwrap().patches);
    // Turning it on takes none.
    app.travel(1.hour());
    ann.post(choices, &[("asks", "on"), ("patches", "on")])
        .await
        .assert_redirect_to(PAGE);
    assert!(app.resolve::<Updates>().await.status().await.unwrap().patches);
}

/// A version that worked at first and then ended again and again is on the page, and isn't installed again.
#[laravel::test]
async fn a_version_that_was_left_after_its_trial_is_shown_and_stays_away(app: Application) {
    let world = World::new();
    let mut ann = site(&app, &world, &Out::new(&later(1))).await;
    patch(&app).await;
    world
        .programs()
        .change(|state| {
            state.switch.as_mut().unwrap().why = Some(Why::new(What::Unsteady, "exit status: 101"));
            state.finish(false, laravel::now().timestamp().as_second());
        })
        .unwrap();
    app.swap(world.updates());
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    assert_eq!(mark(&app).await, Some("update-waiting"));
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see("It worked at first, and then ended with an error three times.")
        .assert_see("exit status: 101");
}

/// One that couldn't reach the database, although the version before could, may be good. So it isn't given up.
#[laravel::test]
async fn a_patch_that_something_outside_it_stopped_tries_again_a_day_later(app: Application) {
    let world = World::new();
    let version = later(1);
    let mut ann = site(&app, &world, &Out::new(&version)).await;
    patch(&app).await;
    world
        .programs()
        .change(|state| {
            state.switch.as_mut().unwrap().why = Some(Why::new(What::Elsewhere, "exit status: 75"));
            state.finish(false, laravel::now().timestamp().as_second());
        })
        .unwrap();
    app.swap(world.updates());
    patch(&app).await;
    app.travel(23.hours());
    patch(&app).await;
    assert_eq!(world.state().switch, None);
    // It installs itself, so nobody has to do anything.
    assert_eq!(mark(&app).await, None);
    ann.sign_in().await;
    ann.get(PAGE)
        .await
        .assert_see("the version before could. A small update tries again by itself");
    app.travel(2.hours());
    patch(&app).await;
    assert_eq!(world.state().switch.unwrap().to.to_string(), version);
}
