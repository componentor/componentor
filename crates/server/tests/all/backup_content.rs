//! What a site lacks of an earlier one: also when it has it in another version (record 0010, decision 19).

use std::path::{Path, PathBuf};

use app::backup::content::{Content, Differences, LEFT_OUT, PROOFS};
use componentor_core::Kind;
use componentor_migrations::is_aside;
use componentor_migrations::testing::{connect, execute, fill, schema};
use laravel::db;
use serde_json::json;

use crate::backup::*;
use crate::backup_ages::{begin_to_count, pass_days, upgrade};
use crate::backup_keeps::{fails, succeeds, with_backup};
use crate::support::*;

/// Whoever adds a table must say here or there whether people would miss what is in it.
#[tokio::test]
async fn every_table_is_compared_or_left_out_for_a_reason() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let db = connect(&site.url());
    let mut there: Vec<_> = schema(&db).await.into_keys().collect();
    db.close().await;
    there.retain(|table| !is_aside(table));
    let compared = Kind::ALL.iter().map(|kind| kind.table());
    let mut known: Vec<_> = compared
        .chain(PROOFS.iter().chain(&LEFT_OUT).map(|(table, _)| *table))
        .collect();
    known.sort_unstable();
    there.sort();
    // `schema` doesn't have those of the program itself.
    let own: Vec<_> = known
        .iter()
        .filter(|table| !there.iter().any(|one| one == *table))
        .collect();
    assert!(
        own.iter().all(|table| table.starts_with("migration")),
        "{own:?} aren't there"
    );
    let new: Vec<_> = there.iter().filter(|table| !known.contains(&table.as_str())).collect();
    assert!(
        new.is_empty(),
        "{new:?} are neither compared nor in `LEFT_OUT` of `backup/content.rs`"
    );
    known.dedup();
    assert_eq!(
        known.len(),
        Kind::ALL.len() + PROOFS.len() + LEFT_OUT.len(),
        "one is in both"
    );
}

/// What the site at `site` lacks of the one in `earlier`.
async fn lacks(site: &Path, earlier: &Path) -> Differences {
    let mut both = Vec::new();
    for path in [site, earlier] {
        let db = connect(&format!("sqlite://{}", path.display()));
        both.push(Content::of_earlier(&db).await.unwrap());
        db.close().await;
    }
    both[0].lacks(&both[1])
}

/// The names of what is missing, and of what is there in another version.
fn said(missing: &Differences) -> (usize, usize, usize) {
    let of = |all: &mut dyn Iterator<Item = (usize, (&str, &str))>| all.map(|(number, _)| number).sum::<usize>();
    (of(&mut missing.gone()), of(&mut missing.other()), missing.history)
}

/// Every column of every table, and the history.
#[tokio::test]
async fn a_change_in_any_column_is_noticed() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let db = connect(&site.url());
    fill(&db, 10).await;
    execute(&db, "PRAGMA journal_mode = DELETE".into()).await;
    db.close().await;
    let other = site.folder.join("other.sqlite");
    let changed = async |statement: String| {
        std::fs::copy(site.database(), &other).unwrap();
        let db = connect(&format!("sqlite://{}", other.display()));
        execute(&db, statement).await;
        db.close().await;
        (
            said(&lacks(&site.database(), &other).await),
            said(&lacks(&other, &site.database()).await),
        )
    };
    let nothing = (0, 0, 0);
    assert_eq!(changed("PRAGMA user_version = 1".into()).await, (nothing, nothing));
    for kind in Kind::ALL {
        let table = kind.table();
        let one = format!("WHERE rowid = (SELECT max(rowid) FROM {table})");
        let columns = ["clocks", "created_at", "updated_at"].into_iter();
        for column in columns.chain(kind.columns().iter().map(|column| column.name)) {
            let set = format!("UPDATE {table} SET {column} = coalesce({column}, '') || 'x' {one}");
            // `restore` changes these two itself, and a picture gets into the trash with a new version.
            let is_ours = matches!((table, column), ("media_files", "created_at") | ("media", "trashed_at"));
            let expected = if is_ours && column == "created_at" {
                (nothing, nothing)
            } else {
                ((0, 1, 0), (0, 1, 0))
            };
            assert_eq!(changed(set).await, expected, "{table}.{column}");
        }
        let newer = format!("UPDATE {table} SET version = version + 1 {one}");
        assert_eq!(changed(newer).await.0, (0, 1, 0), "{table}");
        let less = format!("DELETE FROM {table} {one}");
        assert_eq!(changed(less).await, (nothing, (1, 0, 0)), "{table}");
    }
    for text in ["revisions SET snapshot", "changes SET fields"] {
        let table = text.split(' ').next().unwrap();
        let one = format!("UPDATE {text} = '' WHERE rowid = (SELECT min(rowid) FROM {table})");
        let (site, other) = changed(one).await;
        assert!(site.2 > 0 && other.2 > 0, "{text}: {site:?} {other:?}");
    }
    for table in ["changes", "revisions"] {
        let one = format!("WHERE rowid = (SELECT max(rowid) FROM {table})");
        assert_eq!(
            changed(format!("DELETE FROM {table} {one}")).await,
            (nothing, (0, 0, 1)),
            "{table}"
        );
        let another = format!("UPDATE {table} SET hlc = 'x' {one}");
        assert_eq!(changed(another).await, ((0, 0, 1), (0, 0, 1)), "{table}");
    }
    for (table, column) in PROOFS {
        let one = format!("WHERE rowid = (SELECT min(rowid) FROM {table})");
        let another = format!("UPDATE {table} SET {column} = 'x' {one}");
        assert_eq!(changed(another).await, ((1, 0, 0), (1, 0, 0)), "{table}");
        assert_eq!(
            changed(format!("DELETE FROM {table} {one}")).await,
            (nothing, (1, 0, 0)),
            "{table}"
        );
    }
    for used in [
        "UPDATE passkeys SET credential = 'x', counter = 7, name = 'x', last_used_at = '2027-01-01 00:00:00'",
        "UPDATE passwords SET hash = 'x', last_used_at = '2027-01-01 00:00:00'",
        "UPDATE second_steps SET app_last_code = 7, app_last_used_at = '2027-01-01 00:00:00'",
        "DELETE FROM recovery_codes",
    ] {
        assert_eq!(changed(used.into()).await, (nothing, nothing), "{used}");
    }
    // Nobody but the plugin knows what is in its tables, so each row counts.
    let made = "CREATE TABLE plugin_shop_things AS SELECT id FROM users LIMIT 1";
    assert_eq!(changed(made.into()).await, ((1, 0, 0), nothing));
    // What the program doesn't know could be anything.
    let db = connect(&format!("sqlite://{}", other.display()));
    execute(&db, "CREATE TABLE of_a_plugin (id)".into()).await;
    Content::of_earlier(&db).await.unwrap();
    execute(&db, "INSERT INTO of_a_plugin VALUES (1)".into()).await;
    let error = Content::of_earlier(&db).await.unwrap_err().to_string();
    assert!(error.contains("of_a_plugin"), "{error}");
    db.close().await;
}

/// Edit, save again in the same sitting, publish, and delete what belongs to it. None of that is a
/// loss, or no old copy would ever go.
#[tokio::test]
async fn whatever_people_edit_in_the_dashboard_is_no_loss() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let mut before: Vec<PathBuf> = Vec::new();
    let app = site.start();
    let mut ann = ann(&app).await;
    let mut entry = ann.write("post", "Bread", "Flour").await;
    let id = entry["id"].as_str().unwrap().to_owned();
    let mut keep = async |name: &str| {
        let to = site.folder.join(format!("{name}.sqlite"));
        app.scope(async || {
            let into = format!("VACUUM INTO '{}'", to.display());
            execute(&db::default_connection().unwrap(), into).await;
        })
        .await;
        before.push(to);
    };
    keep("written").await;
    entry = ann.act(&entry, "publish").await;
    keep("published").await;
    for title in ["Brea", "Brea an", "Bread and butter"] {
        let edits = json!([{ "do": "set_title", "title": title }]);
        let body = json!({ "version": entry["version"], "edits": edits });
        entry = ann.api(&format!("/entries/{id}/edits"), body).await["entry"].clone();
        keep(title).await;
    }
    ann.act(&entry, "publish").await;
    keep("again").await;
    ann.act(&entry, "trash").await;
    drop(ann);
    drop(app);
    site.closed().await;
    for earlier in &before {
        let missing = lacks(&site.database(), earlier).await;
        assert_eq!(said(&missing), (0, 0, 0), "{earlier:?}: {missing:?}");
    }
    // Somebody's program blanks every version of the working copies, or every text there is.
    for statement in [
        "UPDATE revisions SET snapshot = '' WHERE entity_kind = 'draft'",
        "DELETE FROM revisions WHERE entity_kind = 'draft'",
        "UPDATE posts SET title = '', fields = '{}', version = version + 1",
    ] {
        let blank = site.folder.join("blank.sqlite");
        std::fs::copy(before.last().unwrap(), &blank).unwrap();
        let db = connect(&format!("sqlite://{}", blank.display()));
        execute(&db, statement.into()).await;
        db.close().await;
        let missing = lacks(&blank, &before[4]).await;
        assert_ne!(said(&missing), (0, 0, 0), "{statement}");
    }
    // The other way round, each has less than what came after it.
    for two in before.windows(2) {
        let (gone, other, history) = said(&lacks(&two[0], &two[1]).await);
        assert!(gone + other > 0 && history > 0, "{two:?}");
    }
}

const NEWER_TEXT: &str = "The only one that has this text";

/// Somebody edits a page, and then goes back to an old backup. The text is only in the replaced site.
#[tokio::test]
async fn a_newer_text_in_a_replaced_site_is_never_deleted_without_a_person() {
    if is_another_database() {
        return;
    }
    let (site, _out, to) = with_backup().await;
    site.edit(Kind::Post, "title", &componentor_core::Scalar::Text(NEWER_TEXT.into()))
        .await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    // Going on with that page makes no difference, though its version is later then.
    for title in [None, Some("Something else"), Some("And again")] {
        if let Some(title) = title {
            site.edit(Kind::Post, "title", &componentor_core::Scalar::Text(title.into()))
                .await;
        }
        let said = fails(&site, &["restore:clean-up", "--force"]).await;
        assert!(said.contains("a newer or another version of 1 entry"), "{said}");
    }
    let replaced = site.beside();
    assert_eq!(replaced.len(), 1);
    let app = site.start();
    app.scope(async || {
        upgrade("A copy").await;
        begin_to_count().await;
        pass_days(&app, 120).await;
        assert_eq!(logged("replaced_site_deleted").await, 0);
    })
    .await;
    assert_eq!(site.beside(), replaced);
    let bytes = std::fs::read(site.folder.join(&replaced[0])).unwrap();
    assert!(
        bytes
            .windows(NEWER_TEXT.len())
            .any(|part| part == NEWER_TEXT.as_bytes())
    );
}

/// The same without a history, as a program that writes into the database itself would do it.
#[tokio::test]
async fn other_titles_versions_and_dates_are_noticed_without_a_history_too() {
    if is_another_database() {
        return;
    }
    let (site, _out, to) = with_backup().await;
    let db = connect(&site.url());
    let all = "UPDATE posts SET title = 'Other', version = version + 1, updated_at = '2027-01-01 00:00:00'";
    execute(&db, all.into()).await;
    db.close().await;
    succeeds(&site, &["restore", to.to_str().unwrap(), "--force"]).await;
    let replaced = site.beside();
    let said = fails(&site, &["restore:clean-up", "--force"]).await;
    assert!(
        said.contains("a newer or another version of 1 entry that") || said.contains("version of 1 entry"),
        "{said}"
    );
    assert_eq!(site.beside(), replaced);
}

/// Whatever blanked the texts, the only backup that still has them isn't replaced.
#[tokio::test]
async fn a_site_with_blanked_texts_never_takes_the_place_of_its_backup() {
    if is_another_database() {
        return;
    }
    let (whole, out, to) = with_backup().await;
    let good = std::fs::read(&to).unwrap();
    for (statement, says) in [
        ("UPDATE revisions SET snapshot = ''", "in its history"),
        (
            "UPDATE posts SET title = '', fields = '{}', version = version + 1",
            "version of 1 entry",
        ),
    ] {
        let site = whole.copied().await;
        let db = connect(&site.url());
        execute(&db, statement.into()).await;
        db.close().await;
        let said = succeeds(&site, &["backup", to.to_str().unwrap(), "--overwrite"]).await;
        assert!(said.contains(says), "{said}");
        let older = files_in(out.path()).into_iter().find(|path| *path != to).unwrap();
        assert_eq!(std::fs::read(&older).unwrap(), good, "{statement}");
        std::fs::rename(older, &to).unwrap();
    }
}
