//! The cases about field groups, the values of fields, and what they point at (record 0002, decisions 4,
//! 7 and 9).

use std::collections::BTreeSet;

use componentor_core::content::{
    FieldGroup, MayEdit, Post, PostStatus, Relation, Term, field_group, fields, language, post, relation, user,
};
use componentor_core::ports::Storage;
use componentor_core::schema::{Field, Location, Problem};
use componentor_core::{ChangeSet, Error, Id, Kind, Record, Result, Scalar};
use serde_json::{Value as Json, json};

use crate::languages::{Site, tag};
use crate::{apply, page_saying, stored};

const ALL: MayEdit = MayEdit::EveryLanguage;

fn posts() -> Location {
    Location::PostType("post".into())
}

fn problems<T: std::fmt::Debug>(result: Result<T>) -> Vec<Problem> {
    match result {
        Err(Error::Fields(problems)) => problems,
        other => panic!("the fields should be wrong, not {other:?}"),
    }
}

impl<S: Storage> Site<'_, S> {
    async fn saving_group(&self, id: Id, edit: impl FnOnce(&mut FieldGroup)) -> Result<ChangeSet> {
        let (mut group, before) = field_group::load(self.storage, id).await?.expect("the group exists");
        edit(&mut group);
        let mut builder = self.world.builder();
        field_group::save(self.storage, &mut builder, &before, &group).await?;
        Ok(builder.build())
    }

    fn with(&self, slug: &str, values: &Json) -> Post {
        let mut post = self.world.post(slug, slug);
        post.fields = values.as_object().cloned().unwrap_or_default();
        post
    }
}

fn set(values: Json) -> impl FnOnce(&mut Post) {
    move |post| post.fields.extend(values.as_object().cloned().unwrap_or_default())
}

fn a_user<S: Storage>(site: &Site<'_, S>, login: &str, values: &Json) -> Record {
    Record::new(Kind::User, site.world.id())
        .with("login", Scalar::Text(login.into()))
        .with("email", Scalar::Text(format!("{login}@example.com")))
        .with("display_name", Scalar::Text(login.into()))
        .with("status", Scalar::Text("active".into()))
        .with("fields", Scalar::Json(values.clone()))
}

/// Posts, terms and users are checked on every way in, and get one form.
pub async fn values_are_checked_on_every_way_in<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.sort_by("category", true).await;
    let definitions = json!([
        { "name": "price", "label": "Price", "type": "number", "min": 0 },
        { "name": "steps", "label": "Steps", "type": "repeater", "fields": [
            { "name": "minutes", "label": "Minutes", "type": "number", "whole": true },
        ]},
    ]);
    for (name, location) in [
        ("posts", posts()),
        ("terms", Location::Taxonomy("category".into())),
        ("users", Location::Users),
    ] {
        site.define(name, location, definitions.clone()).await;
    }
    let good = json!({ "price": "12.50", "steps": [{ "minutes": 5.0 }] });
    let stored_form = json!({ "price": 12.5, "steps": [{ "minutes": 5 }] });
    let bad = json!({ "price": -1, "steps": [{}, { "minutes": 1.5 }], "prize": 1 });
    let expected = ["price", "steps.1.minutes", "prize"];
    let fields = |result: Vec<Problem>| {
        let fields: BTreeSet<_> = result.into_iter().map(|problem| problem.field).collect();
        assert_eq!(fields, expected.map(String::from).into());
    };

    let (bread, _) = site.create(site.with("bread", &good)).await;
    assert_eq!(json!(bread.fields), stored_form);
    fields(problems(site.creating(site.with("bad", &bad), None).await));
    fields(problems(site.saving(bread.id, set(bad.clone())).await));

    let values = |values: &Json| values.as_object().cloned().unwrap_or_default();
    let mut baking = site.term("category", "baking");
    baking.fields = values(&bad);
    fields(problems(site.creating_term(baking.clone()).await));
    baking.fields = values(&good);
    let baking = site.create_term(baking).await;
    assert_eq!(json!(site.get_term(baking).await.0.fields), stored_form);
    fields(problems(
        site.saving_term(baking, |term: &mut Term| term.fields = values(&bad))
            .await,
    ));

    let mut builder = site.world.builder();
    fields(problems(
        user::create(storage, &mut builder, a_user(&site, "bad", &bad)).await,
    ));
    let ada = user::create(storage, &mut builder, a_user(&site, "ada", &good))
        .await
        .unwrap();
    apply(storage, &builder.build()).await;
    let ada = stored(storage, Kind::User, ada.id).await;
    assert_eq!(ada.get("fields"), Some(&Scalar::Json(stored_form)));
    let mut builder = site.world.builder();
    let after = ada.clone().with("fields", Scalar::Json(bad));
    fields(problems(user::save(storage, &mut builder, &ada, after).await));

    // There is no way around it: a changeset refuses values that nobody checked.
    let mut raw = site.world.builder();
    assert!(
        raw.insert(site.with("raw", &json!({ "price": 1 })).to_record())
            .is_err()
    );
    let (_, before) = site.post(bread.id).await;
    let cheap = before.clone().with("fields", Scalar::Json(json!({ "price": 1 })));
    assert!(raw.update(&before, cheap).is_err());
    assert!(
        raw.update(&before, before.clone().with("title", Scalar::Text("Loaf".into())))
            .is_ok()
    );
}

/// Only what changes gets a clock, a place in the log and a check.
pub async fn a_change_of_one_field_is_only_that<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let definitions = json!([{ "name": "price", "type": "number" }, { "name": "color", "type": "color" }]);
    site.define("details", posts(), definitions).await;
    let (bread, before) = site
        .create(site.with("bread", &json!({ "price": 1, "color": "#ABC" })))
        .await;
    let same = site
        .saving(bread.id, set(json!({ "price": 1.0, "color": "#aabbcc" })))
        .await
        .unwrap();
    assert!(same.is_empty(), "the same values, written differently");
    let change = site.saving(bread.id, set(json!({ "price": 2 }))).await.unwrap();
    assert_eq!(change.events[0].fields, ["fields.price"]);
    apply(storage, &change).await;
    let (_, after) = site.post(bread.id).await;
    assert!(after.clocks["fields.price"] > before.clocks["fields.price"]);
    assert_eq!(after.clocks["fields.color"], before.clocks["fields.color"]);
}

/// A draft may be unfinished. What visitors see may not.
pub async fn publishing_needs_what_is_required<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    let definitions = json!([
        { "name": "price", "type": "number", "required": true, "same_in_every_language": true },
        { "name": "size", "type": "select", "choices": ["s", "l"], "default": "s" },
    ]);
    let group = site.define("details", posts(), definitions).await;
    let (bread, _) = site.create(site.with("bread", &json!({}))).await;
    assert_eq!(json!(bread.fields), json!({ "size": "s" }));
    let publish = |post: &mut Post| post.status = PostStatus::Publish;
    let missing = problems(site.saving(bread.id, publish).await);
    assert_eq!(missing[0].to_string(), "`price` is required");
    let priced = site.saving(bread.id, |post| {
        publish(post);
        post.fields.insert("price".into(), json!(5));
    });
    apply(storage, &priced.await.unwrap()).await;

    // A draft in another language can't take the price from the page that visitors see.
    let (brod, _) = site.create(site.translation(&bread, "nb").await).await;
    assert_eq!(brod.fields["price"], json!(5));
    let emptied = site.saving(brod.id, |post| drop(post.fields.remove("price"))).await;
    assert_eq!(problems(emptied)[0].field, "price");

    // A new requirement doesn't stop other edits of what is published.
    let more = Field::read_new(&json!([{ "name": "color", "type": "color", "required": true }])).unwrap();
    apply(
        storage,
        &site
            .saving_group(group, |group| group.fields.extend(more))
            .await
            .unwrap(),
    )
    .await;
    apply(
        storage,
        &site.saving(bread.id, |post| post.title = "Loaf".into()).await.unwrap(),
    )
    .await;
}

/// A definition changes or goes, and every value is still there.
pub async fn changing_a_definition_loses_nothing<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let definitions = json!([
        { "name": "price", "type": "text" },
        { "name": "color", "type": "color" },
        { "name": "more", "type": "relation", "to": "posts" },
    ]);
    let group = site.define("details", posts(), definitions).await;
    let (butter, _) = site.create(site.with("butter", &json!({}))).await;
    let values = json!({ "price": "cheap", "color": "#c0392b", "more": butter.id.to_string() });
    let (bread, record) = site.create(site.with("bread", &values)).await;

    let numbers = Field::read_new(&json!([{ "name": "price", "type": "number" }])).unwrap();
    let change = site
        .saving_group(group, |group| group.fields.clone_from(&numbers))
        .await
        .unwrap();
    assert_eq!(change.writes.len(), 1, "no post is written");
    apply(storage, &change).await;
    let (changed, _) = field_group::load(storage, group).await.unwrap().unwrap();
    assert_eq!(changed.schema_version, 2);
    assert_eq!(stored(storage, Kind::Post, bread.id).await, record);
    let schema = fields::of(storage, &posts()).await.unwrap();
    let mut left = schema.left_behind(&bread.fields);
    left.sort();
    assert_eq!(left, ["color", "more", "price"]);

    // An edit of something else keeps them, and what they point at. A change must fit.
    let title = |post: &mut Post| post.title = "Loaf".into();
    apply(storage, &site.saving(bread.id, title).await.unwrap()).await;
    apply(
        storage,
        &site
            .saving(bread.id, set(json!({ "content": page_saying("Knead.") })))
            .await
            .unwrap(),
    )
    .await;
    let (now, _) = site.post(bread.id).await;
    assert_eq!(
        json!(now.fields),
        json!({ "price": "cheap", "color": "#c0392b", "more": values["more"], "content": page_saying("Knead.") })
    );
    assert_eq!(
        relation::pointing_at(storage, Kind::Post, butter.id)
            .await
            .unwrap()
            .len(),
        1
    );
    problems(site.saving(bread.id, set(json!({ "price": "dear" }))).await);
    problems(site.saving(bread.id, set(json!({ "color": "#000000" }))).await);

    // Back in use, with the values it had.
    let color = Field::read_new(&json!([{ "name": "color", "type": "color" }])).unwrap();
    apply(
        storage,
        &site
            .saving_group(group, |group| group.fields.extend(color))
            .await
            .unwrap(),
    )
    .await;
    let schema = fields::of(storage, &posts()).await.unwrap();
    assert_eq!(schema.left_behind(&now.fields).len(), 2);

    // Taken away on purpose.
    let forget = site
        .saving(bread.id, |post| drop(post.fields.remove("more")))
        .await
        .unwrap();
    apply(storage, &forget).await;
    assert!(
        relation::pointing_at(storage, Kind::Post, butter.id)
            .await
            .unwrap()
            .is_empty()
    );

    let (_, before) = field_group::load(storage, group).await.unwrap().unwrap();
    let mut builder = site.world.builder();
    field_group::delete(&mut builder, &before).unwrap();
    apply(storage, &builder.build()).await;
    assert_eq!(site.post(bread.id).await.0.fields["price"], json!("cheap"));
}

/// No entry has two fields with one name, whoever defines them.
pub async fn field_groups_do_not_share_names<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let price = json!([{ "name": "price", "type": "number" }]);
    let group = |name: &str, location: Location| {
        let mut group = FieldGroup::new(site.world.id(), name, "Fields");
        group.locations = vec![location];
        group.fields = Field::read_new(&price).unwrap();
        group
    };
    let creating = async |group: FieldGroup| {
        let mut builder = site.world.builder();
        field_group::create(storage, &mut builder, group).await?;
        Ok::<_, Error>(builder.build())
    };
    let one = creating(group("one", posts())).await.unwrap();
    let two = creating(group("two", posts())).await.unwrap();
    assert!(
        matches!(site.only_the_first(&one, &two).await, Error::Conflict { .. }),
        "at once"
    );
    let error = creating(group("two", posts())).await.unwrap_err().to_string();
    assert_eq!(
        error,
        "the post type `post` has a field `price` already, from the field group `one`"
    );
    apply(storage, &creating(group("users", Location::Users)).await.unwrap()).await;
    let twice = creating(group("one", Location::PostType("page".into()))).await.unwrap();
    assert!(matches!(
        storage.apply(&twice).await,
        Err(Error::Duplicate {
            kind: "field_group",
            ..
        })
    ));

    let id = one.writes[0].record.id;
    assert!(
        site.saving_group(id, |group| group.locations.push(Location::Users))
            .await
            .is_err()
    );
    assert!(
        site.saving_group(id, |group| group.name = "other".into())
            .await
            .is_err()
    );
    assert!(
        site.saving_group(id, |group| group.fields.push(group.fields[0].clone()))
            .await
            .is_err()
    );
    let title = site
        .saving_group(id, |group| group.title = "Money".into())
        .await
        .unwrap();
    assert_eq!(title.writes[0].record.get("schema_version"), Some(&Scalar::Int(1)));

    // What a newer version wrote is read, and not lost by saving it here.
    let before = stored(storage, Kind::FieldGroup, id).await;
    let newer = json!([{ "name": "price", "label": "price", "type": "number", "unit": "kr" }]);
    let after = before.clone().with("definitions", Scalar::Json(newer));
    apply(
        storage,
        &site.world.changes(|builder| builder.update(&before, after).map(|_| ())),
    )
    .await;
    let error = site
        .saving_group(id, |group| group.title = "Money".into())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("newer version"), "{error}");
    site.create(site.with("bread", &json!({ "price": 5 }))).await;
}

/// What points at an entry is known, also when the entry is in the trash or gone.
pub async fn what_points_at_an_entry_is_known<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    site.sort_by("category", true).await;
    let definitions = json!([
        { "name": "related", "type": "relation", "to": "posts", "only": ["post"], "multiple": true,
          "same_in_every_language": true },
        { "name": "topic", "type": "relation", "to": "terms", "only": ["category"] },
        { "name": "steps", "type": "repeater", "fields": [{ "name": "by", "type": "relation", "to": "users" }] },
    ]);
    site.define("links", posts(), definitions).await;
    let (butter, _) = site.create(site.with("butter", &json!({}))).await;
    let (jam, _) = site.create(site.with("jam", &json!({}))).await;
    let baking = site.create_term(site.term("category", "baking")).await;
    let mut builder = site.world.builder();
    let ada = user::create(storage, &mut builder, a_user(&site, "ada", &json!({})))
        .await
        .unwrap()
        .id;
    apply(storage, &builder.build()).await;

    let text = |id: Id| id.to_string();
    let values = json!({
        "related": [text(butter.id), text(jam.id)],
        "topic": text(baking),
        "steps": [{ "by": text(ada) }, {}, { "by": text(ada) }],
    });
    let (bread, _) = site.create(site.with("bread", &values)).await;
    let pointing = async |kind: Kind, id: Id| {
        let found: Vec<Relation> = relation::pointing_at(storage, kind, id).await.unwrap();
        found
            .into_iter()
            .map(|one| (one.from_id, one.field, one.position))
            .collect::<Vec<_>>()
    };
    assert_eq!(pointing(Kind::Post, butter.id).await, [(bread.id, "related".into(), 0)]);
    assert_eq!(pointing(Kind::Post, jam.id).await, [(bread.id, "related".into(), 1)]);
    assert_eq!(pointing(Kind::Term, baking).await, [(bread.id, "topic".into(), 0)]);
    assert_eq!(
        pointing(Kind::User, ada).await,
        [(bread.id, "steps.by".into(), 0)],
        "once, though it's there twice"
    );

    // Every language version points for itself.
    let (brod, _) = site.create(site.translation(&bread, "nb").await).await;
    assert_eq!(pointing(Kind::Post, jam.id).await.len(), 2);
    let swap = json!({ "related": [text(jam.id), text(butter.id)] });
    let change = site.saving(brod.id, set(swap)).await.unwrap();
    assert!(
        change
            .writes
            .iter()
            .all(|write| write.operation == componentor_core::Operation::Update)
    );
    apply(storage, &change).await;
    assert!(
        pointing(Kind::Post, jam.id)
            .await
            .iter()
            .all(|(_, _, position)| *position == 0)
    );

    // Only something that exists and is of the right kind.
    let mut page = site.with("page", &json!({}));
    page.post_type = "page".into();
    let (page, _) = site.create(page).await;
    for (values, message) in [
        (json!({ "related": [text(site.world.id())] }), "which doesn't exist"),
        (
            json!({ "related": [text(page.id)] }),
            "points at a post of `page`, and it takes only `post`",
        ),
        (json!({ "topic": text(butter.id) }), "which doesn't exist"),
        (
            json!({ "steps": [{}, { "by": text(butter.id) }] }),
            "which doesn't exist",
        ),
    ] {
        let found = problems(site.saving(bread.id, set(values)).await);
        assert!(found[0].message.ends_with(message), "{}", found[0]);
    }

    // In the trash, and then gone.
    let trash = site
        .saving(butter.id, |post| post.status = PostStatus::Trash)
        .await
        .unwrap();
    apply(storage, &trash).await;
    assert_eq!(pointing(Kind::Post, butter.id).await.len(), 2);
    let (_, before) = site.post(butter.id).await;
    let mut builder = site.world.builder();
    post::delete(storage, &mut builder, &ALL, &before).await.unwrap();
    apply(storage, &builder.build()).await;
    assert_eq!(pointing(Kind::Post, butter.id).await.len(), 2, "both still point at it");
    // It can stay while the rest of the list changes, and can't come back once it's out.
    apply(
        storage,
        &site
            .saving(bread.id, set(json!({ "related": [text(butter.id)] })))
            .await
            .unwrap(),
    )
    .await;
    apply(
        storage,
        &site.saving(bread.id, set(json!({ "related": [] }))).await.unwrap(),
    )
    .await;
    assert!(pointing(Kind::Post, butter.id).await.is_empty());
    assert!(
        site.saving(bread.id, set(json!({ "related": [text(butter.id)] })))
            .await
            .is_err()
    );

    // What an entry points at goes with it.
    let (_, before) = site.post(bread.id).await;
    let mut builder = site.world.builder();
    post::delete(storage, &mut builder, &ALL, &before).await.unwrap();
    apply(storage, &builder.build()).await;
    assert!(pointing(Kind::Term, baking).await.is_empty());
    assert!(
        relation::pointing_from(storage, Kind::Post, bread.id)
            .await
            .unwrap()
            .is_empty()
    );

    // Deleting a language only moves posts to the trash, with everything they have.
    let (_, before) = language::find(storage, &tag("nb")).await.unwrap().unwrap();
    let mut builder = site.world.builder();
    language::delete(storage, &mut builder, &ALL, &before).await.unwrap();
    apply(storage, &builder.build()).await;
    assert_eq!(site.post(brod.id).await.0.status, PostStatus::Trash);
}

/// Whatever values are accepted, the database gives back the same (record 0002, decision 19). The index of
/// relations agrees with them too.
pub async fn accepted_values_read_back_the_same<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let definitions = json!([
        { "name": "text", "type": "text", "multiline": true },
        { "name": "number", "type": "number" },
        { "name": "numbers", "type": "repeater", "fields": [{ "name": "n", "type": "number" }] },
        { "name": "day", "type": "date" },
        { "name": "at", "type": "date", "time": true },
        { "name": "yes", "type": "true_false" },
        { "name": "link", "type": "link" },
        { "name": "posts", "type": "relation", "to": "posts", "multiple": true },
        { "name": "parts", "type": "flexible_content", "layouts": [
            { "name": "deep", "fields": [{ "name": "group", "type": "group", "fields": [
                { "name": "post", "type": "relation", "to": "posts" },
                { "name": "text", "type": "text" },
            ]}]},
        ]},
    ]);
    site.define("all", posts(), definitions).await;
    let mut targets = Vec::new();
    for number in 0..4 {
        targets.push(
            site.create(site.with(&format!("t{number}"), &json!({})))
                .await
                .0
                .id
                .to_string(),
        );
    }
    let text = |site: &Site<'_, S>| {
        const PIECES: [&str; 16] = [
            "a",
            " ",
            "é",
            "🥪",
            "\"",
            "\\",
            "\n",
            "\t",
            "\u{1}",
            "\u{7f}",
            "\u{2028}",
            "</script>",
            "%",
            "'",
            "\u{feff}",
            "e\u{301}",
        ];
        (0..site.pick(12))
            .map(|_| PIECES[site.pick(PIECES.len())])
            .collect::<String>()
    };
    let number = |site: &Site<'_, S>| {
        #[allow(clippy::cast_precision_loss)] // Any number will do.
        let (a, b) = (site.pick(1_000_003) as f64, site.pick(999_983) as f64 + 1.0);
        let number = match site.pick(5) {
            0 => a,
            1 => a / b,
            2 => -a * b / 7.0,
            3 => a / 1e12,
            _ => 9_007_199_254_740_991.0 - a / 8.0,
        };
        json!(number)
    };
    let mut accepted = 0;
    for step in 0..60 {
        let target = |site: &Site<'_, S>| targets[site.pick(4)].clone();
        let mut values = json!({
            "text": text(&site),
            "number": number(&site),
            "numbers": (0..site.pick(20)).map(|_| json!({ "n": number(&site) })).collect::<Vec<_>>(),
            "day": format!("{:04}-{:02}-{:02}", site.pick(10_000), 1 + site.pick(12), 1 + site.pick(28)),
            "at": format!("2026-02-{:02}T{:02}:59:07.5-03:30", 1 + site.pick(28), site.pick(24)),
            "yes": site.pick(2) == 0,
            "link": { "url": format!("https://example.com/{}", site.pick(99)), "text": "é \"" },
            "parts": [{ "layout": "deep", "group": { "post": target(&site), "text": text(&site).replace('\n', "") } }],
        });
        let first = site.pick(4);
        values["posts"] = (first..first + site.pick(4))
            .map(|index| json!(targets[index % 4]))
            .collect();
        let post = site.with(&format!("step-{step}"), &values);
        let id = post.id;
        let mut builder = site.world.builder();
        let created = post::create(storage, &mut builder, &ALL, post, None).await.unwrap();
        apply(storage, &builder.build()).await;
        let (read, record) = site.post(id).await;
        assert_eq!(read, created, "step {step}");
        assert!(site.saving(id, |_| ()).await.unwrap().is_empty());
        let revisions = storage.revisions(Kind::Post, id).await.unwrap();
        assert_eq!(Record::from_snapshot(&revisions[0].snapshot).unwrap(), record);
        let schema = fields::of(storage, &posts()).await.unwrap();
        assert!(schema.left_behind(&read.fields).is_empty(), "it still fits");
        let expected: BTreeSet<_> = schema
            .pointers(&read.fields)
            .into_iter()
            .map(|one| (one.field, one.id))
            .collect();
        let index = relation::pointing_from(storage, Kind::Post, id).await.unwrap();
        assert_eq!(index.len(), expected.len());
        assert!(index.into_iter().all(|one| expected.contains(&(one.field, one.to_id))));
        accepted += 1;
    }
    assert_eq!(accepted, 60);
}
