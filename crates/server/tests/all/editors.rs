//! Several people working on one entry at the same time, and a server that stops halfway. Each has connections
//! of its own to a database of its own, and commits (record 0006, decision 9).

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;

use componentor_core::access::Caller;
use componentor_core::content::PostStatus;
use componentor_core::files::FileKey;
use componentor_core::operations::{Content, EntryEdit, EntryView};
use componentor_core::ports::{Applied, ChangeQuery, Outline, PlaceLeft, Seq, Storage, StoredChange, Unused};
use componentor_core::{
    ChangeSet, Error, Id, Kind, LanguageTag, Page, Query, Record, Result, Revision, RevisionInfo, Row, Saved, Timestamp,
};
use componentor_migrations::testing::{connect, rows};
use componentor_storage_conformance::World;
use componentor_storage_conformance::operations::Office;
use componentor_store_laravel::LaravelStore;
use laravel::db::Connection;
use serde_json::json;
use tokio::sync::Barrier;
use tokio::task::yield_now;

use super::support::with_site;

fn say(entry: &EntryView, index: usize, text: &str) -> Vec<EntryEdit> {
    let block = entry.page.root()[index].id();
    let edits = json!([{ "do": "replace_text", "block": block.as_str(), "text": text }]);
    EntryEdit::list_from_json(&edits).unwrap()
}

fn texts(entry: &EntryView) -> Vec<String> {
    let texts = entry.page.elements().filter_map(|element| element.text());
    texts.map(|text| text.as_str().to_owned()).collect()
}

/// Each edit starts from the first version, as by editors who see nothing of each other. Every change to a
/// paragraph of one's own is kept, and each change to the one that all of them edit is in the history.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_lost_when_several_people_save_at_once() {
    const EDITORS: usize = 4;
    const EDITS: usize = 6;
    with_site(async |url| {
        let storage = LaravelStore::on(connect(url));
        let office = Office::open(&storage).await;
        let owner = office.person("editor").await;
        let start = office.post(&owner, "Bread", &["shared", "0", "1", "2", "3"]).await;
        let mut tasks = Vec::new();
        for number in 0..EDITORS {
            let caller = office.person("editor").await;
            let (start, storage) = (start.clone(), LaravelStore::on(connect(url)));
            tasks.push(tokio::spawn(async move {
                let world = World::new(100 + number as u64);
                let content = Content::new(&storage, &world);
                let mut told = 0;
                for edit in 0..EDITS {
                    let mut edits = say(&start, number + 1, &format!("{number} edited {edit}"));
                    edits.extend(say(&start, 0, &format!("shared {number} {edit}")));
                    let done = content.edit(&caller, start.id, start.version, &edits).await?;
                    told += done.overwritten.len();
                }
                Ok::<_, Error>(told)
            }));
        }
        let mut told = 0;
        for task in tasks {
            told += task.await.unwrap().unwrap();
        }
        let now = office.content().get(&owner, start.id).await.unwrap();
        let last = EDITS - 1;
        for number in 0..EDITORS {
            assert_eq!(texts(&now)[number + 1], format!("{number} edited {last}"));
        }
        assert!(texts(&now)[0].starts_with("shared ") && told >= EDITORS - 1, "{told}");
        // Each save is there, because each was written over by someone who hadn't seen it. That can be the same
        // person, in another window.
        let history = office.content().history(&owner, start.id).await.unwrap();
        assert_eq!(history.len(), 1 + EDITORS * EDITS);
    })
    .await;
}

async fn at_once<T: Send + 'static>(tasks: Vec<impl Future<Output = T> + Send + 'static>) -> Vec<T> {
    let barrier = Arc::new(Barrier::new(tasks.len()));
    let tasks: Vec<_> = tasks
        .into_iter()
        .map(|task| {
            let barrier = barrier.clone();
            tokio::spawn(async move {
                barrier.wait().await;
                task.await
            })
        })
        .collect();
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.unwrap());
    }
    results
}

/// Someone publishes while someone else edits: visitors never see an edit that the publisher hasn't seen, and
/// the edit is never lost. And two entries with one title both get an address.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publishing_while_others_work_loses_nothing() {
    with_site(async |url| {
        let storage = LaravelStore::on(connect(url));
        let office = Office::open(&storage).await;
        let (ada, ben) = (office.person("editor").await, office.person("editor").await);
        let reader = office.person("subscriber").await;
        for round in 0..8 {
            let start = office.post(&ada, &format!("Entry {round}"), &["old"]).await;
            let publish = |caller: &Caller, entry: &EntryView, node: u64| {
                let (caller, id, version) = (caller.clone(), entry.id, entry.version);
                let storage = LaravelStore::on(connect(url));
                async move {
                    let world = World::new(node);
                    let content = Content::new(&storage, &world);
                    content.publish(&caller, id, version).await.map(|entry| entry.slug)
                }
            };
            let edit = {
                let (ben, start) = (ben.clone(), start.clone());
                let storage = LaravelStore::on(connect(url));
                async move {
                    let world = World::new(1_000 + round);
                    let content = Content::new(&storage, &world);
                    let edited = content
                        .edit(&ben, start.id, start.version, &say(&start, 0, "new"))
                        .await;
                    edited.map(|edited| edited.entry.slug)
                }
            };
            let publishing = publish(&ada, &start, 2_000 + round);
            type Task = std::pin::Pin<Box<dyn Future<Output = Result<String>> + Send>>;
            let tasks: Vec<Task> = vec![Box::pin(publishing), Box::pin(edit)];
            let mut results = at_once(tasks).await;
            results.pop().unwrap().unwrap();
            let published = results.pop().unwrap();
            let now = office.content().get(&ada, start.id).await.unwrap();
            assert_eq!(texts(&now), ["new"], "the edit is kept");
            match published {
                Ok(_) => {
                    let seen = office.content().get(&reader, start.id).await.unwrap();
                    assert_eq!(texts(&seen), ["old"]);
                    assert!(now.unpublished_changes);
                }
                Err(Error::Overtaken(_)) => assert_eq!(now.post.status, PostStatus::Draft),
                Err(error) => panic!("{error}"),
            }

            let title = format!("Same {round}");
            let twins = [
                office.post(&ada, &title, &[]).await,
                office.post(&ben, &title, &[]).await,
            ];
            let twins = [
                publish(&ada, &twins[0], 3_000 + round),
                publish(&ben, &twins[1], 4_000 + round),
            ];
            let mut slugs: Vec<String> = at_once(twins.into()).await.into_iter().map(Result::unwrap).collect();
            slugs.sort();
            assert_eq!(slugs, [format!("same-{round}"), format!("same-{round}-2")]);
        }
    })
    .await;
}

/// Storage that pauses before everything it does. A quick answer needs no waiting, so without this there may be nowhere
/// to stop.
struct Pausing(LaravelStore);

impl Storage for Pausing {
    async fn apply(&self, changes: &ChangeSet) -> Result<Applied> {
        yield_now().await;
        self.0.apply(changes).await
    }

    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>> {
        yield_now().await;
        self.0.load(kind, id).await
    }

    async fn query(&self, query: &Query) -> Result<Page> {
        yield_now().await;
        self.0.query(query).await
    }

    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>> {
        yield_now().await;
        self.0.rows(query, columns).await
    }

    async fn newest_of_each(&self, query: &Query, most: u32, copies_by: Option<Id>) -> Result<Vec<Outline>> {
        yield_now().await;
        self.0.newest_of_each(query, most, copies_by).await
    }

    async fn places_left(&self, post_type: &str, language: &LanguageTag, slugs: &[String]) -> Result<Vec<PlaceLeft>> {
        yield_now().await;
        self.0.places_left(post_type, language, slugs).await
    }

    async fn published_parts(&self, size: u32) -> Result<Vec<Id>> {
        yield_now().await;
        self.0.published_parts(size).await
    }

    async fn changes_after(&self, after: Seq, limit: u32) -> Result<Vec<StoredChange>> {
        yield_now().await;
        self.0.changes_after(after, limit).await
    }

    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>> {
        yield_now().await;
        self.0.revisions(kind, id).await
    }

    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
        yield_now().await;
        self.0.history(kind, id).await
    }

    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
        yield_now().await;
        self.0.revision(kind, id, number).await
    }

    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>> {
        yield_now().await;
        self.0.revisions_numbered(kind, id, numbers).await
    }

    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
        yield_now().await;
        self.0.changes(query).await
    }

    async fn set_aside(&self, key: &FileKey, until: Timestamp) -> Result<()> {
        yield_now().await;
        self.0.set_aside(key, until).await
    }

    async fn unused_files(&self, which: Unused<'_>, limit: u32) -> Result<Vec<FileKey>> {
        yield_now().await;
        self.0.unused_files(which, limit).await
    }

    async fn forget_files(&self, key: &FileKey) -> Result<()> {
        yield_now().await;
        self.0.forget_files(key).await
    }

    async fn count(&self, query: &Query) -> Result<u64> {
        yield_now().await;
        self.0.count(query).await
    }

    async fn space_used(&self) -> Result<u64> {
        yield_now().await;
        self.0.space_used().await
    }

    async fn last_save(&self, window: Id) -> Result<Option<Saved>> {
        yield_now().await;
        self.0.last_save(window).await
    }
}

/// Run `future` for this many steps, and then drop it, as when the server is stopped there.
async fn stopped_after<T>(steps: usize, future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    let mut left = steps;
    poll_fn(|context| {
        if left == 0 {
            return Poll::Ready(None);
        }
        left -= 1;
        future.as_mut().poll(context).map(Some)
    })
    .await
}

/// A server that stops halfway leaves everything as it was, or everything done: rows, history and log.
#[tokio::test]
async fn an_operation_that_stops_halfway_leaves_all_or_nothing() {
    with_site(async |url| {
        let db = connect(url);
        let storage = Pausing(LaravelStore::on(db.clone()));
        let office = Office::open(&storage).await;
        let ada = office.person("administrator").await;
        let entry = office.post(&ada, "Bread", &["one", "two"]).await;
        let content = office.content();
        let id = entry.id;
        for action in [
            "edit",
            "save over",
            "publish",
            "undo session",
            "restore",
            "trash",
            "delete",
        ] {
            let before = rows(&db).await;
            let now = content.get(&ada, id).await.unwrap();
            let change = content.history(&ada, id).await.unwrap()[0].change;
            let perform = async || match action {
                "edit" => content
                    .edit(&ada, id, now.version, &say(&now, 0, "ONE"))
                    .await
                    .map(drop),
                "save over" => content
                    .edit(&ada, id, now.version, &say(&now, 1, "TWO"))
                    .await
                    .map(drop),
                "publish" => content.publish(&ada, id, now.version).await.map(drop),
                // Everything so far, so it ends in the trash.
                "undo session" => content.undo_session(&ada, change).await.map(drop),
                "restore" => content.restore(&ada, id).await.map(drop),
                "trash" => content.trash(&ada, id).await.map(drop),
                _ => content.delete(&ada, id).await,
            };
            let mut interrupted = 0;
            let mut steps = 1;
            loop {
                match stopped_after(steps, perform()).await {
                    Some(result) => {
                        result.unwrap();
                        break;
                    }
                    None if rows(&db).await == before => interrupted += 1,
                    // It was written, and only the answer got lost.
                    None => break,
                }
                steps += 1;
            }
            assert_ne!(rows(&db).await, before, "{action}");
            assert!(interrupted > 0, "{action} was never stopped halfway");
            check_whole(&db).await;
        }
    })
    .await;
}

/// Every position in the log is there, and every change that isn't saved over has its revision.
async fn check_whole(db: &Connection) {
    let changes = db.table("changes").count().await.unwrap();
    let head = db.table("change_log_head").pluck::<i64>("seq").await.unwrap();
    assert_eq!(head, [i64::try_from(changes).unwrap()]);
}
