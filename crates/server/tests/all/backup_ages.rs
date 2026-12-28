//! Old copies and replaced sites go after 90 days, and only when nobody can need them (record 0010, decision 24).

use std::path::PathBuf;
use std::time::Duration;

use app::backup::in_use::keep_pictures;
use app::backup::upgrade::BeforeMigrating;
use app::backup::{aging, place};
use componentor_migrations::KeepCopy as _;
use componentor_migrations::testing::{connect, execute};
use laravel::db;
use laravel::testing::prelude::*;

use crate::backup::*;
use crate::backup_keeps::{side, succeeds, with_backup};
use crate::support::*;

/// Look at what is there after so much time, as the server does it.
///
/// A program that another test starts at that moment has the locks on this site's files too, until it runs. Then the
/// server would leave everything for the next day, and some tests count the days.
async fn after(time: Duration) -> laravel::Result<()> {
    let _shared = STARTING_PROGRAMS.read().await;
    let database = place::sqlite_file(&db::default_connection().unwrap()).unwrap();
    aging::clean_up_after(&database, time).await
}

/// The first look, which adds nothing.
pub async fn begin_to_count() {
    after(Duration::ZERO).await.unwrap();
}

/// Once a day.
pub async fn pass_days(app: &Application, days: usize) {
    for _ in 0..days {
        app.travel(1.day());
        after(Duration::from_hours(24)).await.unwrap();
    }
}

/// Change the site, copy it as before an upgrade, and finish that.
pub async fn upgrade(title: &str) {
    let db = db::default_connection().unwrap();
    retitle(title).await;
    let from = Some("0.1.0".parse().unwrap());
    BeforeMigrating.make(&db, from, &mut |_| {}).await.unwrap();
    BeforeMigrating.finished(&db).await.unwrap();
}

/// A site with three copies.
async fn with_copies() -> (Site, Vec<PathBuf>) {
    let site = Site::filled().await;
    let app = site.start();
    app.scope(async || {
        for title in ["One", "Two", "Three"] {
            upgrade(title).await;
        }
    })
    .await;
    drop(app);
    site.closed().await;
    let there = copies(&site.folder);
    assert_eq!(there.len(), 3);
    (site, there)
}

#[tokio::test]
async fn old_copies_go_after_90_days_but_never_the_newest() {
    if is_another_database() {
        return;
    }
    let (site, there) = with_copies().await;
    // What the name says is no reason.
    let old = there[0].with_file_name("before-migrating-000001-20010101-000000-from-0.1.0.tar");
    std::fs::rename(&there[0], &old).unwrap();
    let app = site.start();
    app.scope(async || {
        begin_to_count().await;
        pass_days(&app, 89).await;
        assert_eq!(copies(&site.folder).len(), 3);
        assert_eq!(logged("old_copy_deleted").await, 0);
        pass_days(&app, 1).await;
        assert_eq!(copies(&site.folder), [there[2].clone()]);
        assert_eq!(logged("old_copy_deleted").await, 2);
        pass_days(&app, 200).await;
        assert_eq!(copies(&site.folder), [there[2].clone()]);
        // One that came later has all of its own days.
        upgrade("Four").await;
        upgrade("Five").await;
        begin_to_count().await;
        pass_days(&app, 89).await;
        assert_eq!(copies(&site.folder).len(), 2);
        pass_days(&app, 1).await;
        assert_eq!(copies(&site.folder).len(), 1);
    })
    .await;
}

/// What the date is says nothing. Each start of a server looks once, and only the time that it runs counts.
#[tokio::test]
async fn a_wrong_clock_deletes_nothing() {
    if is_another_database() {
        return;
    }
    let (site, there) = with_copies().await;
    let ages = || {
        let text = std::fs::read(side(&site, ".ages")).unwrap();
        let ages: serde_json::Value = serde_json::from_slice(&text).unwrap();
        let ages = ages["of"].as_object().unwrap().values().cloned().collect::<Vec<_>>();
        assert_eq!(ages.len(), 3);
        ages.iter().map(|age| age["here"].as_u64().unwrap()).max().unwrap()
    };
    let began = std::time::Instant::now();
    // Two servers whose clocks differ by a day, one after the other, for longer than 90 days. And ten years at once.
    for days in (0..100).map(|number| number % 2).chain([3_650, -3_650]) {
        let app = site.start();
        app.travel(days.days());
        app.scope(async || {
            for _ in 0..2 {
                aging::clean_up(laravel::resolve().await.unwrap()).await.unwrap();
                aging::count(laravel::resolve().await.unwrap()).await.unwrap();
            }
        })
        .await;
        drop(app);
        site.closed().await;
        assert_eq!(copies(&site.folder), there, "{days}");
    }
    assert!(u128::from(ages()) <= began.elapsed().as_millis());
}

/// A person can have made one copy a link to another. Without that one, the newest copy would lead nowhere.
#[cfg(unix)]
#[tokio::test]
async fn what_a_link_leads_to_stays() {
    if is_another_database() {
        return;
    }
    let (site, there) = with_copies().await;
    std::fs::remove_file(&there[2]).unwrap();
    std::os::unix::fs::symlink(&there[0], &there[2]).unwrap();
    let app = site.start();
    app.scope(async || {
        begin_to_count().await;
        pass_days(&app, 120).await;
        assert_eq!(copies(&site.folder), [there[0].clone(), there[2].clone()]);
        // There is no more room for all of them, but this one is needed.
        for title in ["Four", "Five", "Six"] {
            upgrade(title).await;
        }
        assert!(copies(&site.folder).contains(&there[0]) || !there[2].is_symlink());
    })
    .await;
}

/// Somebody went back to a replaced site by making the database a link to it. So it's the site now.
#[cfg(unix)]
#[tokio::test]
async fn a_replaced_site_that_is_the_site_by_a_link_stays() {
    if is_another_database() {
        return;
    }
    let (site, _there) = with_copies().await;
    let itself = side(&site, ".replaced-20010101-000000");
    std::fs::rename(site.database(), &itself).unwrap();
    std::os::unix::fs::symlink(&itself, site.database()).unwrap();
    let app = site.start();
    app.scope(async || {
        begin_to_count().await;
        pass_days(&app, 120).await;
    })
    .await;
    drop(app);
    site.closed().await;
    succeeds(&site, &["restore:clean-up", "--force"]).await;
    assert!(itself.exists());
}

/// Each of these is a reason to delete nothing at all, or not that one. Without it, they go.
#[tokio::test]
async fn whatever_somebody_could_need_stays() {
    if is_another_database() {
        return;
    }
    let (whole, there) = with_copies().await;
    let names: Vec<_> = there.iter().map(|path| path.file_name().unwrap().to_owned()).collect();
    let finished = |site: &Site| site.folder.join("backups/.finished");
    for (what, stay) in [
        ("nothing", vec![2]),
        ("the site lacks a picture", vec![0, 1, 2]),
        ("the site has no entry", vec![0, 1, 2]),
        ("the copies are of another site", vec![0, 1, 2]),
        ("an upgrade isn't finished", vec![0, 1, 2]),
        ("nobody knows whether it's finished", vec![0, 1, 2]),
        ("a newer version began something", vec![0, 1, 2]),
        ("a migration is missing", vec![0, 1, 2]),
        ("a restore was stopped", vec![0, 1, 2]),
        ("somebody migrates", vec![0, 1, 2]),
        ("a backup is being made", vec![0, 1, 2]),
        ("the site is empty", vec![0, 1, 2]),
        ("the site is damaged", vec![0, 1, 2]),
        ("the newest copy is damaged", vec![1, 2]),
        ("the oldest copy is damaged", vec![0, 2]),
        ("no copy is good", vec![0, 1, 2]),
    ] {
        let site = whole.copied().await;
        let copy = |number: usize| site.folder.join("backups").join(&names[number]);
        let ruin = |number: usize| {
            let mut bytes = std::fs::read(copy(number)).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle..middle + 100].fill(0xff);
            std::fs::write(copy(number), bytes).unwrap();
        };
        let app = site.start();
        app.scope(async || {
            begin_to_count().await;
            pass_days(&app, 89).await;
            let db = db::default_connection().unwrap();
            let mut held = None;
            match what {
                "the site lacks a picture" => {
                    execute(&db, "DELETE FROM media WHERE id = (SELECT max(id) FROM media)".into()).await;
                    assert_eq!(db::table("media").count().await.unwrap(), 1);
                }
                "the site has no entry" => {
                    db::table("posts").delete().await.unwrap();
                }
                "the copies are of another site" => {
                    std::fs::write(side(&site, ".id"), "0".repeat(32)).unwrap();
                }
                "an upgrade isn't finished" => {
                    std::fs::write(finished(&site), names[1].to_str().unwrap().trim_end_matches(".tar")).unwrap();
                }
                "nobody knows whether it's finished" => std::fs::remove_file(finished(&site)).unwrap(),
                "a newer version began something" => {
                    execute(
                        &db,
                        "INSERT INTO migration_steps SELECT sequence, '2099_01_01_000000_later', release, usable_from, \
                         operations, finished, underway FROM migration_steps WHERE name = \
                         (SELECT max(name) FROM migration_steps)"
                            .into(),
                    )
                    .await;
                }
                "a migration is missing" => {
                    execute(
                        &db,
                        "DELETE FROM migration_steps WHERE name = \
                         (SELECT max(name) FROM migration_steps)"
                            .into(),
                    )
                    .await;
                }
                "a restore was stopped" => std::fs::write(side(&site, ".restoring"), "half").unwrap(),
                "somebody migrates" => {
                    let file = std::fs::File::create(side(&site, ".migrating")).unwrap();
                    file.lock().unwrap();
                    held = Some(file);
                }
                "a backup is being made" => held = keep_pictures(&site.database()).await.unwrap(),
                "the site is empty" => {
                    for table in ["users", "posts", "media"] {
                        db::table(table).delete().await.unwrap();
                    }
                }
                "the site is damaged" => std::fs::write(site.database(), "ruined").unwrap(),
                "the newest copy is damaged" => ruin(2),
                "the oldest copy is damaged" => ruin(0),
                "no copy is good" => (0..3).for_each(ruin),
                _ => {}
            }
            // An error is as good as staying, but only for a database that can't be read.
            app.travel(1.day());
            let done = after(Duration::from_hours(24)).await;
            assert!(done.is_ok() || what == "the site is damaged", "{what}: {done:?}");
            drop(held);
            let stay: Vec<_> = stay.into_iter().map(copy).collect();
            assert_eq!(copies(&site.folder), stay, "{what}");
        })
        .await;
    }
}

/// It's the only one that could bring a site back, until there is a copy.
#[tokio::test]
async fn a_replaced_site_goes_when_the_site_has_all_of_it_and_a_copy() {
    if is_another_database() {
        return;
    }
    let (site, _out, to) = with_backup().await;
    let to = to.to_str().unwrap();
    succeeds(&site, &["restore", to, "--force"]).await;
    let before = site.content().await;
    let replaced = site.beside();
    assert_eq!(replaced.len(), 1);
    let app = site.start();
    app.scope(async || {
        begin_to_count().await;
        pass_days(&app, 100).await;
        assert_eq!(site.beside(), replaced, "nothing else could bring the site back");
        upgrade("A copy").await;
        pass_days(&app, 7).await;
        assert_eq!(site.beside(), [""; 0]);
        assert_eq!(logged("replaced_site_deleted").await, 1);
    })
    .await;
    drop(app);
    site.closed().await;
    assert_eq!(site.content().await.files, before.files);
}

#[tokio::test]
async fn a_replaced_site_with_more_stays_with_its_pictures() {
    if is_another_database() {
        return;
    }
    let (site, _out, to) = with_backup().await;
    let app = site.start();
    app.scope(async || {
        let db = db::default_connection().unwrap();
        let later = "INSERT INTO posts (id, version, clocks, type, status, title, slug, menu_order, fields, created_at, \
                     updated_at) VALUES ('00000000-0000-7000-8000-000000000001', 1, '{}', 'page', 'draft', 'Later', \
                     'later', 0, '{}', '2026-12-01 00:00:00', '2026-12-01 00:00:00')";
        execute(&db, later.into()).await;
    })
    .await;
    drop(app);
    site.closed().await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    let (replaced, stored) = (site.beside(), site.stored());
    let app = site.start();
    app.scope(async || {
        upgrade("A copy").await;
        begin_to_count().await;
        pass_days(&app, 120).await;
        assert_eq!((site.beside(), site.stored()), (replaced, stored));
        assert_eq!(logged("replaced_site_deleted").await, 0);
    })
    .await;
}

/// Its pictures would go with it, and an older replaced site may be the only one that knows them.
#[tokio::test]
async fn no_picture_goes_that_another_replaced_site_still_has() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let last = "(SELECT max(file_key) FROM media)";
    let [older, newer] = ["20010101-000000", "20010102-000000"].map(|time| side(&site, &format!(".replaced-{time}")));
    for path in [&older, &newer] {
        std::fs::copy(site.database(), path).unwrap();
    }
    let delete = format!("DELETE FROM media WHERE file_key = {last}");
    // The newer one was about to delete the picture for good. The site has never heard of it.
    let db = connect(&format!("sqlite://{}", newer.display()));
    let wait = format!(
        "INSERT INTO unused_files (file_key, unused_at, deleting) VALUES ({last}, '2026-12-01 00:00:00', false)"
    );
    execute(&db, wait).await;
    execute(&db, delete.clone()).await;
    db.close().await;
    let stored = site.stored();
    let app = site.start();
    app.scope(async || {
        execute(&db::default_connection().unwrap(), delete).await;
        upgrade("A copy").await;
        begin_to_count().await;
        pass_days(&app, 100).await;
        assert!(older.exists() && newer.exists());
        assert_eq!(site.stored(), stored);
        // Without that one, nobody has the picture any more.
        std::fs::remove_file(&older).unwrap();
        pass_days(&app, 7).await;
        assert!(!newer.exists());
        assert!(site.stored() < stored);
    })
    .await;
}
