//! The cases. Each one states a promise of the [`Storage`] port.

use std::cmp::Reverse;

use componentor_core::content::{Post, PostStatus, post};
use componentor_core::ports::{ChangeQuery, Seq, Storage};
use componentor_core::record::{ColumnType, Scalar};
use componentor_core::{
    Actor, ActorKind, Comparison, Error, Filter, Kind, Operation, Query, Record, RevisionInfo, Target, Timestamp,
};
use serde_json::json;

use crate::{World, apply, stored};

fn text(value: &str) -> Scalar {
    Scalar::Text(value.to_owned())
}

/// A valid record of `kind`, with a different value in every column.
fn sample(world: &World, kind: Kind) -> Record {
    kind.columns()
        .iter()
        .enumerate()
        .fold(Record::new(kind, world.id()), |record, (index, column)| {
            let value = match column.ty {
                ColumnType::Id => Scalar::Id(world.id()),
                ColumnType::Text => Scalar::Text(format!("text {index}")),
                ColumnType::Int => Scalar::Int(i64::MAX - 1),
                ColumnType::Bool => Scalar::Bool(index % 2 == 0),
                ColumnType::Timestamp => Scalar::Timestamp(Timestamp::from_unix_millis(1_766_275_200_789)),
                ColumnType::Json => Scalar::Json(json!({ "name": column.name })),
                ColumnType::Language => text(["zh-Hant-TW", "nb"][index % 2]),
            };
            record.with(column.name, value)
        })
}

/// Every table exists with the columns the core describes, NULLs included.
pub async fn every_kind_round_trips<S: Storage>(storage: &S) {
    let world = World::default();
    for kind in Kind::ALL {
        let full = sample(&world, kind);
        let changes = world.changes(|builder| builder.insert(full).map(|_| ()));
        apply(storage, &changes).await;
        let written = &changes.writes[0].record;
        assert_eq!(&stored(storage, kind, written.id).await, written, "{kind}");

        let mut empty = written.clone();
        for column in kind.columns().iter().filter(|column| column.nullable) {
            empty.set(column.name, Scalar::Null);
        }
        let changes = world.changes(|builder| builder.update(written, empty.clone()).map(|_| ()));
        if let Some(write) = changes.writes.first() {
            apply(storage, &changes).await;
            assert_eq!(
                stored(storage, kind, written.id).await,
                write.record,
                "{kind} with NULLs"
            );
        }
    }
}

/// Loading an unknown id isn't an error.
pub async fn a_missing_record_is_none<S: Storage>(storage: &S) {
    let world = World::default();

    assert_eq!(storage.load(Kind::Post, world.id()).await, Ok(None));
    assert_eq!(post::load(storage, world.id()).await, Ok(None));
    assert!(storage.revisions(Kind::Post, world.id()).await.unwrap().is_empty());
}

/// The whole life of a post, through the core's typed view.
pub async fn a_post_is_created_read_updated_and_deleted<S: Storage>(storage: &S) {
    let world = World::default();
    let mut bread = world.post("Bread", "bread");
    bread.fields.insert("content".into(), json!("Knead."));
    world.insert(storage, bread.to_record()).await;

    let (read, before) = post::load(storage, bread.id).await.unwrap().unwrap();
    assert_eq!(read, bread);
    assert_eq!(before.version, 1);

    world.pass(1_000);
    let mut published = read;
    published.status = PostStatus::Publish;
    published.published_at = Some(Timestamp::from_unix_millis(1_766_275_201_123));
    let after = published.write_into(before.clone());
    apply(
        storage,
        &world.changes(|builder| builder.update(&before, after).map(|_| ())),
    )
    .await;

    let (read, current) = post::load(storage, bread.id).await.unwrap().unwrap();
    assert_eq!(read, published);
    assert_eq!(current.version, 2);
    assert_eq!(current.created_at, before.created_at);
    assert!(current.updated_at > before.updated_at);
    assert!(current.clocks["status"] > before.clocks["status"]);
    assert_eq!(current.clocks["title"], before.clocks["title"]);

    apply(storage, &world.changes(|builder| builder.delete(&current).map(|_| ()))).await;
    assert_eq!(storage.load(Kind::Post, bread.id).await, Ok(None));
}

/// Text, numbers and nested documents come back as they went in.
pub async fn values_survive_exactly<S: Storage>(storage: &S) {
    let world = World::default();
    let mut post = world.post("Smørbrød 🥪 \"quoted\" \\ 'single' ", "smorbrod");
    post.menu_order = i64::MIN;
    let fields = json!({
        "content": "line one\nline two\t🥪",
        "big": i64::MAX,
        "decimal": 12.5,
        "small": 0.1,
        "yes": true,
        "nothing": null,
        "empty_list": [],
        "ingredients": [{ "name": "Flour", "grams": 500 }, { "name": "Water", "grams": 350 }],
    });
    post.fields = fields.as_object().cloned().unwrap_or_default();
    world.insert(storage, post.to_record()).await;

    assert_eq!(post::load(storage, post.id).await.unwrap().unwrap().0, post);

    let option = Record::new(Kind::Option, world.id())
        .with("name", text("nothing"))
        .with("value", Scalar::Json(json!(null)))
        .with("autoload", Scalar::Bool(false))
        .with("secret", Scalar::Bool(true))
        .with("source", text("core"));
    let read = world.insert(storage, option.clone()).await;
    assert_eq!(read.values, option.values, "a JSON null is a value, not NULL");
}

/// Two writers read the same version, and the second one is refused.
pub async fn a_stale_update_is_a_conflict_and_writes_nothing<S: Storage>(storage: &S) {
    let world = World::default();
    let read = world.insert(storage, world.post("Draft", "draft").to_record()).await;
    let ours = read.clone().with("title", text("Ours"));
    let theirs = read.clone().with("title", text("Theirs"));
    apply(
        storage,
        &world.changes(|builder| builder.update(&read, ours).map(|_| ())),
    )
    .await;
    let before = storage.changes_after(Seq::START, 100).await.unwrap();

    let error = storage
        .apply(&world.changes(|builder| builder.update(&read, theirs).map(|_| ())))
        .await
        .unwrap_err();

    assert_eq!(
        error,
        Error::Conflict {
            kind: "post",
            id: read.id.to_string()
        }
    );
    let current = stored(storage, Kind::Post, read.id).await;
    assert_eq!(current.get("title"), Some(&text("Ours")));
    assert_eq!(storage.revisions(Kind::Post, read.id).await.unwrap().len(), 2);
    assert_eq!(storage.changes_after(Seq::START, 100).await.unwrap(), before);
}

/// A delete must have seen the latest version, and a row can't be deleted twice.
pub async fn a_stale_delete_is_a_conflict<S: Storage>(storage: &S) {
    let world = World::default();
    let old = world.insert(storage, world.post("Draft", "draft").to_record()).await;
    let new = old.clone().with("title", text("New"));
    apply(storage, &world.changes(|builder| builder.update(&old, new).map(|_| ()))).await;

    let stale = world.changes(|builder| builder.delete(&old).map(|_| ()));
    assert!(matches!(storage.apply(&stale).await, Err(Error::Conflict { .. })));

    let current = stored(storage, Kind::Post, old.id).await;
    apply(storage, &world.changes(|builder| builder.delete(&current).map(|_| ()))).await;
    let again = world.changes(|builder| builder.delete(&current).map(|_| ()));
    assert!(matches!(storage.apply(&again).await, Err(Error::Conflict { .. })));
}

/// An insert never replaces a row, and never reuses the id of a deleted one.
pub async fn a_taken_id_is_a_conflict<S: Storage>(storage: &S) {
    let world = World::default();
    let first = world.insert(storage, world.post("First", "first").to_record()).await;
    let mut second = world.post("Second", "second");
    second.id = first.id;
    let insert = || world.changes(|builder| builder.insert(second.to_record()).map(|_| ()));

    assert!(matches!(storage.apply(&insert()).await, Err(Error::Conflict { .. })));
    assert_eq!(stored(storage, Kind::Post, first.id).await, first);

    apply(storage, &world.changes(|builder| builder.delete(&first).map(|_| ()))).await;
    assert!(matches!(storage.apply(&insert()).await, Err(Error::Conflict { .. })));
    assert_eq!(storage.load(Kind::Post, first.id).await, Ok(None));
}

/// A clash on a unique value other than the id is told apart from a conflict, because retrying
/// doesn't help.
pub async fn a_taken_unique_value_is_a_duplicate<S: Storage>(storage: &S) {
    let world = World::default();
    let role = |name: &str| {
        Record::new(Kind::Role, world.id())
            .with("name", text(name))
            .with("label", text(name))
    };
    world.insert(storage, role("editor")).await;
    let author = world.insert(storage, role("author")).await;

    let insert = world.changes(|builder| builder.insert(role("editor")).map(|_| ()));
    assert!(matches!(
        storage.apply(&insert).await,
        Err(Error::Duplicate { kind: "role", .. })
    ));
    let renamed = author.clone().with("name", text("editor"));
    let update = world.changes(|builder| builder.update(&author, renamed).map(|_| ()));
    assert!(matches!(
        storage.apply(&update).await,
        Err(Error::Duplicate { kind: "role", .. })
    ));
    assert_eq!(stored(storage, Kind::Role, author.id).await, author);
}

/// Of many new records, the one that can't be there is named, and none of them is.
pub async fn one_of_many_that_is_taken_is_named<S: Storage>(storage: &S) {
    let world = World::default();
    let role = |name: &str| {
        Record::new(Kind::Role, world.id())
            .with("name", text(name))
            .with("label", text(name))
    };
    let editor = world.insert(storage, role("editor")).await;
    let mut taken = role("taken");
    taken.id = editor.id;
    let same_name = role("editor");
    for (wrong, is_the_id) in [(taken, true), (same_name, false)] {
        let around = [role("one"), role("two"), wrong.clone(), role("three")];
        let changes = world.changes(|builder| {
            for record in &around {
                builder.insert(record.clone())?;
            }
            Ok(())
        });
        let named = match storage.apply(&changes).await {
            Err(Error::Conflict { kind: "role", id }) if is_the_id => id,
            Err(Error::Duplicate { kind: "role", id }) if !is_the_id => id,
            other => panic!("{other:?}"),
        };
        assert_eq!(named, wrong.id.to_string());
        let left = storage.query(&Query::new(Kind::Role)).await.unwrap().records;
        assert_eq!(left, std::slice::from_ref(&editor));
    }

    // Without it, all of them are there, also when there are more than fit in one question.
    let many: Vec<_> = (0..1_200).map(|number| role(&format!("role-{number}"))).collect();
    let changes = world.changes(|builder| {
        for record in &many {
            builder.insert(record.clone())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;
    assert_eq!(storage.count(&Query::new(Kind::Role)).await, Ok(1_201));
    for write in [
        &changes.writes[0],
        &changes.writes[499],
        &changes.writes[500],
        &changes.writes[1_199],
    ] {
        assert_eq!(stored(storage, Kind::Role, write.record.id).await, write.record);
    }
}

/// One transaction: when the last write fails, the first ones are gone too.
pub async fn a_failing_write_undoes_the_whole_changeset<S: Storage>(storage: &S) {
    let world = World::default();
    let old = world.insert(storage, world.post("Old", "old").to_record()).await;
    let new = old.clone().with("title", text("New"));
    apply(
        storage,
        &world.changes(|builder| builder.update(&old, new.clone()).map(|_| ())),
    )
    .await;
    let log = storage.changes_after(Seq::START, 100).await.unwrap();

    let extra = world.post("Extra", "extra");
    let changes = world.changes(|builder| {
        builder.insert(extra.to_record())?;
        builder.update(&old, new.clone().with("title", text("Newer")))?;
        Ok(())
    });
    assert!(matches!(storage.apply(&changes).await, Err(Error::Conflict { .. })));

    assert_eq!(storage.load(Kind::Post, extra.id).await, Ok(None));
    assert!(storage.revisions(Kind::Post, extra.id).await.unwrap().is_empty());
    assert_eq!(storage.changes_after(Seq::START, 100).await.unwrap(), log);
}

/// Events are stored as built, in order, and "after N" is exactly what follows N.
pub async fn the_change_log_is_ordered_and_read_by_position<S: Storage>(storage: &S) {
    let world = World::default();
    assert!(storage.changes_after(Seq::START, 10).await.unwrap().is_empty());

    let first = world.changes(|builder| {
        builder.insert(world.post("One", "one").to_record())?;
        builder.insert(world.post("Two", "two").to_record())?;
        Ok(())
    });
    let first_applied = apply(storage, &first).await;
    let one = first.writes[0].record.clone();
    let second = world.changes(|builder| builder.delete(&one).map(|_| ()));
    let second_applied = apply(storage, &second).await;

    let log = storage.changes_after(Seq::START, 10).await.unwrap();
    let seqs: Vec<_> = log.iter().map(|change| change.seq).collect();
    assert_eq!(seqs, [first_applied.seqs, second_applied.seqs].concat());
    assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]));
    let events: Vec<_> = log.iter().map(|change| change.event.clone()).collect();
    assert_eq!(events, [first.events, second.events].concat());
    assert_eq!(events[2].operation, Operation::Delete, "a tombstone");
    assert_ne!(events[0].operation_id, events[2].operation_id);

    assert_eq!(storage.changes_after(seqs[0], 10).await.unwrap(), log[1..]);
    assert_eq!(storage.changes_after(Seq::START, 2).await.unwrap(), log[..2]);
    assert!(storage.changes_after(seqs[2], 10).await.unwrap().is_empty());

    let nothing = world.changes(|_| Ok(()));
    assert!(apply(storage, &nothing).await.seqs.is_empty());
}

/// Insert, update and delete each leave a snapshot that reads back as the record.
pub async fn every_write_keeps_a_revision<S: Storage>(storage: &S) {
    let world = World::default();
    let first = world.insert(storage, world.post("First", "post").to_record()).await;
    let edited = first.clone().with("title", text("Second"));
    let update = world.changes(|builder| builder.update(&first, edited).map(|_| ()));
    apply(storage, &update).await;
    let second = stored(storage, Kind::Post, first.id).await;
    apply(storage, &world.changes(|builder| builder.delete(&second).map(|_| ()))).await;

    let revisions = storage.revisions(Kind::Post, first.id).await.unwrap();

    let summary: Vec<_> = revisions
        .iter()
        .map(|revision| (revision.number, revision.operation))
        .collect();
    assert_eq!(
        summary,
        [(1, Operation::Insert), (2, Operation::Update), (3, Operation::Delete)]
    );
    assert_eq!(revisions[1], update.revisions[0]);
    let snapshots: Vec<_> = revisions
        .iter()
        .map(|revision| Record::from_snapshot(&revision.snapshot).unwrap())
        .collect();
    assert_eq!(snapshots, [first, second.clone(), second]);
}

/// The database orders ids the way the core does: by creation time.
pub async fn ids_sort_by_creation_time_in_the_database<S: Storage>(storage: &S) {
    let world = World::default();
    let mut created = Vec::new();
    for index in 0..20 {
        created.push(world.post("Post", &format!("post-{index}")));
        world.pass(1);
    }
    let ids: Vec<_> = created.iter().map(|post| post.id).collect();
    let changes = world.changes(|builder| {
        for post in created.iter().rev() {
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;

    let page = storage.query(&Query::new(Kind::Post)).await.unwrap();

    assert_eq!(page.records.iter().map(|record| record.id).collect::<Vec<_>>(), ids);
}

/// Paging with ties, in both directions, misses nothing and repeats nothing.
pub async fn pages_cover_every_record_once<S: Storage>(storage: &S) {
    read_in_pages(storage, "short").await;
}

/// Some databases sort whole rows, and have only so much room for that.
pub async fn pages_of_very_long_records_are_in_order<S: Storage>(storage: &S) {
    read_in_pages(storage, &"long ".repeat(100_000)).await;
}

async fn read_in_pages<S: Storage>(storage: &S, note: &str) {
    let world = World::default();
    let changes = world.changes(|builder| {
        for index in 0..11_i64 {
            let mut post = world.post(if index % 2 == 0 { "Even" } else { "Odd" }, &format!("post-{index}"));
            post.menu_order = index / 4;
            post.fields = json!({ "note": note }).as_object().cloned().unwrap();
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;
    let mut expected: Vec<_> = changes.writes.iter().map(|write| write.record.clone()).collect();
    expected.sort_by_key(|record| {
        let Some(Scalar::Int(order)) = record.get("menu_order") else {
            unreachable!()
        };
        let odd = record.get("title") == Some(&text("Odd"));
        // The id goes the way of the key before it.
        (odd, Reverse(*order), Reverse(record.id))
    });

    for limit in [1, 3, 11, 12] {
        let mut query = Query::new(Kind::Post)
            .order_by("title", false)
            .order_by("menu_order", true)
            .limit(limit);
        let mut read = Vec::new();
        loop {
            let page = storage.query(&query).await.unwrap();
            assert!(page.records.len() <= limit as usize);
            read.extend(page.records);
            let Some(next) = page.next else { break };
            query = query.after(next);
        }
        assert!(read == expected, "in pages of {limit}");
    }
}

/// The columns that are asked for say what the whole record does, in the query's order and within its limit.
pub async fn some_columns_are_read_without_the_rest<S: Storage>(storage: &S) {
    let world = World::default();
    let changes = world.changes(|builder| {
        for (order, slug) in ["a", "b", "c"].into_iter().enumerate() {
            let mut post = world.post(&slug.repeat(3), slug);
            post.menu_order = -i64::try_from(order).unwrap();
            post.published_at = (slug != "b").then(|| Timestamp::from_unix_millis(1_000));
            post.fields = json!({ "price": 9 }).as_object().cloned().unwrap();
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;
    let query = Query::new(Kind::Post).order_by("menu_order", false).limit(2);
    let whole = storage.query(&query).await.unwrap().records;
    let all: Vec<&str> = Kind::Post.columns().iter().map(|column| column.name).collect();
    let mut some = vec![all.as_slice(), &["title"], &["published_at", "parent_id"], &[]];
    while let Some(columns) = some.pop() {
        let rows = storage.rows(&query, columns).await.unwrap();
        assert_eq!(rows.len(), 2);
        for (row, record) in rows.iter().zip(&whole) {
            assert_eq!(row.id, record.id);
            let mut expected = record.values.clone();
            expected.retain(|name, _| columns.contains(&name.as_str()));
            assert_eq!(row.values, expected);
        }
    }
    for wrong in ["price", "title; x", ""] {
        let refused = storage.rows(&query, &[wrong]).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{wrong}: {refused:?}");
    }
    let refused = storage.rows(&query.limit(0), &["title"]).await;
    assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
}

/// Some databases sort rows with everything in them, and in a memory that a single page doesn't fit in.
pub async fn what_is_large_is_read_in_order<S: Storage>(storage: &S) {
    let world = World::default();
    let changes = world.changes(|builder| {
        for (order, slug) in ["a", "b", "c"].into_iter().enumerate() {
            let mut post = world.post(slug, slug);
            post.menu_order = -i64::try_from(order).unwrap();
            post.fields = json!({ "long": slug.repeat(700_000) }).as_object().cloned().unwrap();
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;
    let query = Query::new(Kind::Post).order_by("menu_order", false);
    for limit in [1, 2, 9] {
        let page = storage.query(&query.clone().limit(limit)).await.unwrap();
        let slugs: Vec<_> = page.records.iter().map(|record| record.get("slug").cloned()).collect();
        let expected = ["c", "b", "a"].map(|slug| Some(Scalar::Text(slug.into())));
        assert_eq!(slugs, expected[..slugs.len()]);
    }
    let first = storage.query(&query).await.unwrap().records.remove(0);
    let renamed = first.clone().with("title", Scalar::Text("New".into()));
    let changes = world.changes(|builder| builder.update(&first, renamed).map(|_| ()));
    apply(storage, &changes).await;
    assert_eq!(storage.revisions(Kind::Post, first.id).await.unwrap().len(), 2);
    let numbered = storage.revisions_numbered(Kind::Post, first.id, &[2, 1]).await.unwrap();
    assert_eq!(numbered.iter().map(|one| one.number).collect::<Vec<_>>(), [1, 2]);
}

/// Some databases refuse JSON with many levels, or can't look into it. A hundred is the most that every one takes, and
/// the history has three around what is written.
pub async fn what_is_deep_is_kept_and_found<S: Storage>(storage: &S) {
    let world = World::default();
    let deep = |word: &str| (0..97).fold(json!(word), |inside, _| json!([inside]));
    let mut post = world.post("Deep", "deep");
    post.fields = json!({ "x": deep("first") }).as_object().cloned().unwrap();
    let before = world.insert(storage, post.to_record()).await;
    post.fields = json!({ "x": deep("second") }).as_object().cloned().unwrap();
    let after = post.write_into(before.clone());
    let changes = world.changes(|builder| builder.update(&before, after).map(|_| ()));
    apply(storage, &changes).await;
    let now = stored(storage, Kind::Post, post.id).await;
    assert_eq!(now.get("fields"), Some(&Scalar::Json(json!({ "x": deep("second") }))));
    let listed = storage
        .query(&Query::new(Kind::Post).order_by("title", false))
        .await
        .unwrap();
    assert_eq!(listed.records, [now]);
    for (word, found) in [("second", 1), ("first", 0)] {
        let query = Query::new(Kind::Post).filter(Filter::MayContain {
            column: "fields".into(),
            text: word.into(),
        });
        assert_eq!(storage.query(&query).await.unwrap().records.len(), found, "{word}");
    }
    let revisions = storage.revisions(Kind::Post, post.id).await.unwrap();
    assert_eq!(Record::from_snapshot(&revisions[0].snapshot).unwrap(), before);
}

/// Every comparison means the same on every database, for columns and for typed fields.
pub async fn filters_on_columns_and_fields<S: Storage>(storage: &S) {
    let world = World::default();
    let changes = world.changes(|builder| {
        for (slug, status, fields) in [
            (
                "a",
                PostStatus::Publish,
                json!({ "price": 9, "color": "red", "sale": true }),
            ),
            (
                "b",
                PostStatus::Publish,
                json!({ "price": 129, "color": "blue", "sale": false }),
            ),
            ("c", PostStatus::Draft, json!({ "price": 1000, "color": null })),
            ("d", PostStatus::Draft, json!({})),
        ] {
            let mut post = world.post(slug, slug);
            post.status = status;
            post.fields = fields.as_object().cloned().unwrap_or_default();
            post.published_at = (slug == "a").then(|| Timestamp::from_unix_millis(1_000));
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(storage, &changes).await;

    let column = |name: &str| Target::Column(name.to_owned());
    let field = |name: &str| Target::Field(name.to_owned());
    let compare = |target, comparison, value| Filter::Compare {
        target,
        comparison,
        value,
    };
    let int = Scalar::Int;
    use Comparison::{Eq, Ge, Gt, Le, Lt, Ne};
    let cases = [
        (compare(column("status"), Eq, text("publish")), "ab"),
        (compare(column("status"), Ne, text("publish")), "cd"),
        (compare(column("slug"), Gt, text("b")), "cd"),
        (Filter::IsNull(column("published_at")), "bcd"),
        (Filter::IsNotNull(column("published_at")), "a"),
        (
            Filter::In {
                target: column("slug"),
                values: vec![text("a"), text("d"), text("z")],
            },
            "ad",
        ),
        (
            Filter::In {
                target: column("slug"),
                values: vec![],
            },
            "",
        ),
        (compare(field("price"), Eq, int(129)), "b"),
        (compare(field("price"), Ne, int(129)), "ac"),
        // As text, "1000" and "129" would sort before "9".
        (compare(field("price"), Lt, int(129)), "a"),
        (compare(field("price"), Le, int(129)), "ab"),
        (compare(field("price"), Gt, int(129)), "c"),
        (compare(field("price"), Ge, int(129)), "bc"),
        (compare(field("color"), Eq, text("red")), "a"),
        (compare(field("color"), Eq, text("RED")), ""),
        (compare(field("color"), Lt, text("red")), "b"),
        (compare(field("sale"), Eq, Scalar::Bool(true)), "a"),
        (compare(field("sale"), Eq, Scalar::Bool(false)), "b"),
        (Filter::IsNull(field("color")), "cd"),
        (Filter::IsNotNull(field("color")), "ab"),
        (
            Filter::In {
                target: field("price"),
                values: vec![int(9), int(1000)],
            },
            "ac",
        ),
    ];
    let mut wrong = Vec::new();
    for (filter, expected) in cases {
        let page = storage.query(&Query::new(Kind::Post).filter(filter.clone())).await;
        let found = page.map(|page| {
            page.records
                .iter()
                .map(|record| Post::from_record(record).unwrap().slug)
                .collect::<Vec<_>>()
        });
        let mut found = found.map_err(|error| error.to_string());
        if let Ok(slugs) = &mut found {
            slugs.sort();
        }
        if found.as_ref().map(|slugs| slugs.concat()) != Ok(expected.to_owned()) {
            wrong.push(format!("{filter:?}: expected {expected:?}, found {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let both = Query::new(Kind::Post)
        .column_eq("status", text("publish"))
        .field_eq("price", int(9));
    assert_eq!(storage.query(&both).await.unwrap().records.len(), 1, "filters combine");
    let invalid = Query::new(Kind::Post).column_eq("nope", int(1));
    assert!(matches!(storage.query(&invalid).await, Err(Error::Invalid(_))));
}

/// Case and accents matter, in filters and in unique values, whatever the database's default.
pub async fn text_compares_exactly<S: Storage>(storage: &S) {
    let world = World::default();
    for name in ["editor", "Editor", "éditor"] {
        let role = Record::new(Kind::Role, world.id())
            .with("name", text(name))
            .with("label", text("Editor"));
        world.insert(storage, role).await;
    }

    let page = storage
        .query(&Query::new(Kind::Role).column_eq("name", text("editor")))
        .await
        .unwrap();

    assert_eq!(page.records.len(), 1);
}

/// An import can write thousands of rows in one changeset.
pub async fn large_changesets_are_written_whole<S: Storage>(storage: &S) {
    const ROWS: usize = 2_500;
    let world = World::default();
    let changes = world.changes(|builder| {
        for index in 0..ROWS {
            builder.insert(
                Record::new(Kind::Role, world.id())
                    .with("name", Scalar::Text(format!("role-{index}")))
                    .with("label", text("Role")),
            )?;
        }
        Ok(())
    });

    let applied = apply(storage, &changes).await;

    assert_eq!(applied.seqs.len(), ROWS);
    let log = storage.changes_after(Seq::START, 10_000).await.unwrap();
    assert_eq!(
        log.iter().map(|change| change.event.entity_id).collect::<Vec<_>>(),
        changes.writes.iter().map(|write| write.record.id).collect::<Vec<_>>()
    );
}

fn option(world: &World, name: &str) -> Record {
    Record::new(Kind::Option, world.id())
        .with("name", text(name))
        .with("value", Scalar::Json(json!(name)))
        .with("autoload", Scalar::Bool(false))
        .with("secret", Scalar::Bool(false))
        .with("source", text("core"))
}

/// The list of revisions says the same as the revisions, and one is found by its number. Every part of who
/// made a change is kept.
pub async fn history_is_read_without_snapshots_and_by_number<S: Storage>(storage: &S) {
    let world = World::default();
    let first = option(&world, "one");
    let mut builder = world.builder_for(Actor::ai("connection-1", world.id()).through("Claude"));
    builder.does(first.id, "create");
    builder.insert(first.clone()).unwrap();
    let changes = builder.build();
    apply(storage, &changes).await;
    let before = stored(storage, Kind::Option, first.id).await;
    let after = before.clone().with("name", text("two"));
    let changes = [
        changes,
        world.changes(|builder| builder.update(&before, after).map(|_| ())),
    ];
    apply(storage, &changes[1]).await;

    let revisions = storage.revisions(Kind::Option, first.id).await.unwrap();
    assert_eq!(
        revisions,
        [&changes[0], &changes[1]].map(|changes| changes.revisions[0].clone())
    );
    assert_eq!(revisions[0].action.as_deref(), Some("create"));
    assert_eq!(revisions[0].actor.tool.as_deref(), Some("Claude"));
    let history = storage.history(Kind::Option, first.id).await.unwrap();
    assert_eq!(history.len(), 2);
    for (info, revision) in history.iter().zip(&revisions) {
        let same = RevisionInfo {
            kind: revision.kind,
            number: revision.number,
            operation: revision.operation,
            actor: revision.actor.clone(),
            action: revision.action.clone(),
            operation_id: revision.operation_id,
            hlc: revision.hlc,
            created_at: revision.created_at,
        };
        assert_eq!(*info, same);
        let one = storage.revision(Kind::Option, first.id, revision.number).await.unwrap();
        assert_eq!(one.as_ref(), Some(revision));
    }
    assert_eq!(storage.revision(Kind::Option, first.id, 3).await, Ok(None));
    assert_eq!(storage.revision(Kind::Post, first.id, 1).await, Ok(None));
}

/// Revisions are read by their numbers, whatever order those are in, and those that aren't kept are left out.
pub async fn revisions_are_read_several_at_once<S: Storage>(storage: &S) {
    let world = World::default();
    let one = world.insert(storage, option(&world, "one")).await;
    let other = world.insert(storage, option(&world, "other")).await;
    for id in [one.id, other.id] {
        for version in 1..6 {
            let before = stored(storage, Kind::Option, id).await;
            let after = before.clone().with("value", Scalar::Json(json!(version)));
            let changes = world.changes(|builder| {
                builder.update(&before, after)?;
                if version == 3 {
                    builder.supersede(Kind::Option, id, 3);
                }
                Ok(())
            });
            apply(storage, &changes).await;
        }
    }
    let all = storage.revisions(Kind::Option, one.id).await.unwrap();
    assert_eq!(all.iter().map(|one| one.number).collect::<Vec<_>>(), [1, 2, 4, 5, 6]);
    for numbers in [&[][..], &[4], &[3], &[6, 1, 3, 4], &[2, 2, 99], &[1, 2, 3, 4, 5, 6]] {
        let read = storage.revisions_numbered(Kind::Option, one.id, numbers).await.unwrap();
        let expected: Vec<_> = all
            .iter()
            .filter(|one| numbers.contains(&one.number))
            .cloned()
            .collect();
        assert_eq!(read, expected, "{numbers:?}");
    }
    let nothing = storage.revisions_numbered(Kind::Post, one.id, &[1, 2]).await;
    assert_eq!(nothing, Ok(vec![]));
}

/// A revision that another takes the place of goes in the same transaction, and a row that comes back goes on
/// with its numbers.
pub async fn a_superseded_revision_is_gone<S: Storage>(storage: &S) {
    let world = World::default();
    let one = world.insert(storage, option(&world, "one")).await;
    let other = world.insert(storage, option(&world, "other")).await;
    let update = |before: &Record, name: &str| {
        let after = before.clone().with("name", text(name));
        world.changes(|builder| {
            builder.update(before, after)?;
            builder.supersede(Kind::Option, before.id, before.version);
            Ok(())
        })
    };
    let numbers = async |id| {
        let history = storage.history(Kind::Option, id).await.unwrap();
        history.iter().map(|info| info.number).collect::<Vec<_>>()
    };
    let refused = storage.apply(&update(&one, "other")).await;
    assert!(matches!(refused, Err(Error::Duplicate { .. })));
    assert_eq!(numbers(one.id).await, [1], "nothing was written, so nothing is gone");

    apply(storage, &update(&one, "two")).await;
    assert_eq!((numbers(one.id).await, numbers(other.id).await), (vec![2], vec![1]));

    let now = stored(storage, Kind::Option, one.id).await;
    apply(storage, &world.changes(|builder| builder.delete(&now).map(|_| ()))).await;
    let back = world.changes(|builder| builder.insert_after(now, 3).map(|_| ()));
    apply(storage, &back).await;
    assert_eq!(stored(storage, Kind::Option, one.id).await.version, 4);
    assert_eq!(numbers(one.id).await, [2, 3, 4]);
}

/// The log keeps a change that another takes the place of, and says so. The one that does knows how the sitting began.
pub async fn the_log_knows_what_was_superseded<S: Storage>(storage: &S) {
    let world = World::default();
    let one = world.insert(storage, option(&world, "one")).await;
    let other = world.insert(storage, option(&world, "other")).await;
    let update = async |supersedes: bool, name: &str| {
        let before = stored(storage, Kind::Option, one.id).await;
        let beside = stored(storage, Kind::Option, other.id).await;
        let changes = world.changes(|builder| {
            builder.update(&before, before.clone().with("name", text(name)))?;
            // Written in the same action, and not superseded.
            builder.update(&beside, beside.clone().with("name", text(&format!("beside {name}"))))?;
            if supersedes {
                builder.supersede(Kind::Option, one.id, before.version);
            }
            Ok(())
        });
        apply(storage, &changes).await;
        changes.operation_id
    };
    let of = async |id, standing| {
        let query = ChangeQuery {
            entities: Some(vec![id]),
            standing,
            limit: 100,
            ..ChangeQuery::default()
        };
        let found = storage.changes(&query).await.unwrap();
        let found = found
            .iter()
            .map(|one| (one.event.revision, one.event.operation_id, one.sitting));
        found.collect::<Vec<_>>()
    };
    let made = of(one.id, true).await[0].1;
    let first = update(false, "a").await;
    let second = update(true, "b").await;
    let third = update(true, "c").await;
    let fourth = update(false, "d").await;
    assert_eq!(
        of(one.id, false).await,
        [
            (1, made, made),
            (2, first, first),
            (3, second, first),
            (4, third, first),
            (5, fourth, fourth)
        ]
    );
    assert_eq!(
        of(one.id, true).await,
        [(1, made, made), (4, third, first), (5, fourth, fourth)]
    );
    assert_eq!(of(other.id, true).await, of(other.id, false).await);
    assert_eq!(of(other.id, true).await.len(), 5);
    // A page of them has as many as it was asked for, however many are in between, in both directions.
    let page = async |newest_first| {
        let query = ChangeQuery {
            entities: Some(vec![one.id]),
            standing: true,
            newest_first,
            limit: 2,
            ..ChangeQuery::default()
        };
        let found = storage.changes(&query).await.unwrap();
        found.iter().map(|one| one.event.revision).collect::<Vec<_>>()
    };
    assert_eq!((page(true).await, page(false).await), (vec![5, 4], vec![1, 4]));
    // Whoever follows the log hears every one.
    let followed = storage.changes_after(Seq::START, 100).await.unwrap();
    let mut followed: Vec<_> = followed
        .iter()
        .filter(|change| change.event.entity_id == one.id)
        .collect();
    followed.sort_by_key(|change| change.seq);
    let followed: Vec<_> = followed
        .iter()
        .map(|change| (change.event.revision, change.sitting))
        .collect();
    assert_eq!(followed, [(1, made), (2, first), (3, first), (4, first), (5, fourth)]);
}

/// Changes are found by exactly who made them, or by the action they were part of, in either direction.
pub async fn the_log_is_read_by_actor_and_by_action<S: Storage>(storage: &S) {
    let world = World::default();
    let (ada, ben) = (world.id(), world.id());
    let actors = [
        Actor::system(),
        Actor::user(ada),
        Actor::user(ada).through("dashboard"),
        Actor::user(ada).through("importer"),
        Actor::user(ben).through("dashboard"),
        Actor::ai("connection-1", ada).through("Claude"),
        Actor::ai("connection-1", ben).through("Claude"),
        Actor::ai("connection-2", ada).through("Claude"),
    ];
    let mut actions = Vec::new();
    for round in 0..3 {
        for (index, actor) in actors.iter().enumerate() {
            let mut builder = world.builder_for(actor.clone());
            for part in 0..2 {
                builder
                    .insert(option(&world, &format!("{round}-{index}-{part}")))
                    .unwrap();
            }
            let changes = builder.build();
            apply(storage, &changes).await;
            actions.push(changes.operation_id);
        }
    }
    let log = storage.changes_after(Seq::START, 1_000).await.unwrap();
    assert_eq!(log.len(), 48);
    for actor in &actors {
        let mut expected: Vec<_> = log
            .iter()
            .filter(|change| change.event.actor == *actor)
            .cloned()
            .collect();
        assert_eq!(expected.len(), 6);
        let mut query = ChangeQuery {
            actor: Some(actor.clone()),
            limit: 100,
            ..ChangeQuery::default()
        };
        assert_eq!(storage.changes(&query).await.unwrap(), expected);
        query.after = Some(expected[0].seq);
        query.before = Some(expected[5].seq);
        assert_eq!(storage.changes(&query).await.unwrap(), expected[1..5]);
        query.newest_first = true;
        query.limit = 3;
        expected.reverse();
        assert_eq!(storage.changes(&query).await.unwrap(), expected[1..4]);
    }
    let query = ChangeQuery {
        operation_id: Some(actions[4]),
        limit: 100,
        ..ChangeQuery::default()
    };
    assert_eq!(storage.changes(&query).await.unwrap(), log[8..10]);
}

/// What the Event log asks for: whose, of what, by an AI tool or not, and since when.
pub async fn the_log_is_read_by_who_what_and_when<S: Storage>(storage: &S) {
    let world = World::default();
    let (ada, ben) = (world.id(), world.id());
    let mut rows = Vec::new();
    for (index, actor) in [
        Actor::user(ada).through("dashboard"),
        Actor::ai("connection-1", ada).through("Claude"),
        Actor::ai("connection-2", ben).through("Claude"),
        Actor::user(ben),
        Actor::system(),
    ]
    .into_iter()
    .enumerate()
    {
        world.pass(1_000);
        let mut builder = world.builder_for(actor);
        for part in 0..2 {
            let row = option(&world, &format!("{index}-{part}"));
            rows.push(row.id);
            if part == 0 {
                builder.does(row.id, "edit");
            }
            builder.insert(row).unwrap();
        }
        apply(storage, &builder.build()).await;
    }
    let log = storage.changes_after(Seq::START, 100).await.unwrap();
    let ask = async |query: ChangeQuery| -> Vec<usize> {
        let query = ChangeQuery { limit: 100, ..query };
        let found = storage.changes(&query).await.unwrap();
        let place = |change| log.iter().position(|one| one == change).unwrap();
        found.iter().map(place).collect()
    };
    let all = ChangeQuery::default;
    let user = |user| ChangeQuery { user, ..all() };
    assert_eq!(ask(user(Some(ada))).await, [0, 1, 2, 3]);
    assert_eq!(ask(user(Some(ben))).await, [4, 5, 6, 7]);
    let named = ChangeQuery { named: true, ..all() };
    assert_eq!(ask(named.clone()).await, [0, 2, 4, 6, 8]);
    let ai = Some(ActorKind::McpClient);
    let by_ai = ChangeQuery {
        actor_kind: ai,
        named: true,
        newest_first: true,
        ..all()
    };
    assert_eq!(ask(by_ai).await, [4, 2]);
    let entities = |entities: &[_]| ChangeQuery {
        entities: Some(entities.to_vec()),
        ..all()
    };
    assert_eq!(ask(entities(&[rows[7], rows[2], world.id()])).await, [2, 7]);
    assert_eq!(ask(entities(&[])).await, [] as [usize; 0]);
    let since = |at: usize| ChangeQuery {
        since: Some(log[at].event.created_at),
        ..named.clone()
    };
    assert_eq!(ask(since(5)).await, [6, 8]);
}

/// The filters that lists of entries need. A part of a text may find too much, and never too little.
pub async fn filters_on_drafts_and_parts_of_texts<S: Storage>(storage: &S) {
    let world = World::default();
    let mut ids = Vec::new();
    for (index, title) in ["Fresh BREAD", "100% rye_bread", "Blåbær", "BLÅBÆR og brød", "a\\b"]
        .iter()
        .enumerate()
    {
        ids.push(
            world
                .insert(storage, world.post(title, &format!("p-{index}")).to_record())
                .await
                .id,
        );
    }
    let draft = |index: usize, title: &str| {
        Record::new(Kind::Draft, ids[index])
            .with("base_version", Scalar::Int(1))
            .with("title", text(title))
            .with("slug", text(""))
            .with("parent_id", Scalar::Null)
            .with("fields", Scalar::Json(json!({})))
    };
    for record in [draft(0, "Stale"), draft(3, "Cake")] {
        world.insert(storage, record).await;
    }
    let contains = |part: &str| Filter::MayContain {
        column: "title".into(),
        text: part.into(),
    };
    let find = async |filter: Filter| {
        let found = storage
            .query(&Query::new(Kind::Post).filter(filter))
            .await
            .unwrap()
            .records;
        let index = |record: &Record| ids.iter().position(|id| *id == record.id).unwrap();
        found.iter().map(index).collect::<Vec<_>>()
    };
    assert_eq!(find(contains("bread")).await, [0, 1]);
    assert_eq!(find(contains("READ")).await, [0, 1]);
    assert_eq!(find(contains("nothing")).await, [0; 0]);
    for (part, must) in [
        ("blåbær", vec![2, 3]),
        ("0% r", vec![1]),
        ("a\\b", vec![4]),
        ("RYE_", vec![1]),
    ] {
        let found = find(contains(part)).await;
        assert!(must.iter().all(|index| found.contains(index)), "{part}: {found:?}");
        assert!(!found.contains(&0), "{part}: {found:?}");
    }
    assert_eq!(find(Filter::HasDraft(None)).await, [0, 3]);
    assert_eq!(find(Filter::HasDraft(Some(Box::new(contains("cake"))))).await, [3]);
    let either = Filter::Any(vec![
        contains("rye"),
        Filter::HasDraft(Some(Box::new(contains("stale")))),
    ]);
    assert_eq!(find(either).await, [0, 1]);
    assert_eq!(find(Filter::Any(vec![])).await, [0; 0]);
}
