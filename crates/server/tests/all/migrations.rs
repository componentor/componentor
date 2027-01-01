//! The site's migrations. The rules they follow are tested in `crates/migrations`.

use app::migrations::SITE;
use componentor_core::content::{MayEdit, Menu, field_group, language, post};
use componentor_core::schema::Location;
use componentor_core::{ChangeSet, Record, Scalar};
use componentor_migrations::testing::{assert_goes_both_ways, connect, execute, rows, schema, with_database};
use componentor_migrations::{Migrator, Release};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use laravel::db::Connection;
use serde_json::{Value as Json, json};

#[tokio::test]
async fn every_migration_goes_both_ways() {
    with_database(async |url| assert_goes_both_ways(&connect(url), &SITE).await).await;
}

#[test]
fn every_migration_file_is_in_the_list() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/database/migrations");
    assert_eq!(SITE.unlisted(folder).unwrap(), [""; 0]);
}

/// Sites have run the migrations of a release that is out, and never run them again. So none of them may change, and none
/// may be added: that belongs to the next release. `released` has what each one had when its tag was made:
///
/// ```shell
/// cd crates/server/database/migrations && shasum -a 256 2*.rs laravel/*.rs
/// ```
///
/// Only the files that are new in the release are needed, so the list of one without any is empty. This fails when the
/// version is raised and the list of the one before is missing.
#[test]
fn no_migration_of_a_release_that_is_out_has_changed() {
    use sha2::{Digest as _, Sha256};
    use std::collections::BTreeSet;
    use std::path::Path;

    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let migrations = here.join("database/migrations");
    let list = std::fs::read_to_string(migrations.join("mod.rs")).unwrap();
    let this: Release = env!("CARGO_PKG_VERSION").parse().unwrap();
    let mut frozen = 0;
    for part in list.split("\" => [").collect::<Vec<_>>().windows(2) {
        let version: Release = part[0].rsplit('"').next().unwrap().parse().unwrap();
        if version >= this {
            continue;
        }
        frozen += 1;
        let listed: BTreeSet<_> = part[1]
            .split(']')
            .next()
            .unwrap()
            .split('"')
            .skip(1)
            .step_by(2)
            .collect();
        let released = here.join(format!("tests/all/released/{version}.sha256"));
        let released = std::fs::read_to_string(&released).unwrap_or_else(|error| {
            panic!(
                "{version} is out, so write down what its migrations are, in {}: {error}",
                released.display()
            )
        });
        let mut names = BTreeSet::new();
        for line in released.lines() {
            let (sha256, name) = line.split_once("  ").unwrap();
            let now: String = Sha256::digest(std::fs::read(migrations.join(name)).unwrap())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(
                now, sha256,
                "{name} has changed, and {version} is out. Write a new migration instead"
            );
            // The framework's own starts all of ours, and isn't in our list.
            if !name.starts_with("laravel/") {
                names.insert(name);
            }
        }
        assert_eq!(
            listed, names,
            "{version} is out. What is new belongs to a later release"
        );
    }
    assert!(frozen > 0);
}

/// Adds a post as the version before languages did, with its first revision.
async fn old_post(db: &Connection, world: &World, slug: &str) -> Record {
    let mut record = world.post("Old", slug).to_record();
    record.version = 1;
    let id = record.id;
    execute(
        db,
        format!(
            "INSERT INTO posts (id, version, clocks, type, status, title, slug, menu_order, fields, created_at, updated_at) \
             VALUES ('{id}', 1, '{{}}', 'post', 'publish', 'Old', '{slug}', 0, '{{}}', '2026-12-21 10:00:00', '2026-12-21 10:00:00')"
        ),
    )
    .await;
    record
}

/// A site from before languages: its posts get the main language and a group each, and nothing is lost
/// on the way back and forward again, whatever happened in between (record 0004, decision 11).
#[tokio::test]
async fn posts_from_before_languages_get_the_main_language_and_a_group_each() {
    with_database(async |url| {
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let world = World::default();
        let quiet = &mut |_: &str| {};
        let sequence = SITE.with_a_release_from("2026_12_22_200000_create_languages_table");
        let old: Release = "0.1.0".parse().unwrap();
        let split = Migrator::new(db.clone(), sequence);

        split.forward(Some(old), quiet).await.unwrap();
        // Nothing checked slugs before, so there can be two of the same. That must not stop the upgrade.
        let (one, two) = (old_post(&db, &world, "same").await, old_post(&db, &world, "same").await);
        let before = (schema(&db).await, rows(&db).await);

        // The real sequence, on a database that has run release 0.1.0 as it was.
        let ran = Migrator::new(db.clone(), &SITE).forward(None, quiet).await.unwrap();
        assert_eq!(ran.migrations.len(), 40);
        assert_eq!(language::main(&storage).await.unwrap().as_str(), "en");
        let languages = language::list(&storage).await.unwrap();
        assert_eq!(languages.len(), 1);
        assert!(languages[0].visible);
        for id in [one.id, two.id] {
            let (post, _) = post::load(&storage, id).await.unwrap().unwrap();
            assert_eq!((post.language.as_str(), post.translation_group), ("en", id));
        }

        // People add a language and translate.
        let mut builder = world.builder();
        let nb = language::Language::new(world.id(), "nb".parse().unwrap(), "Norsk");
        language::add(&storage, &mut builder, &nb).await.unwrap();
        apply(&storage, &builder.build()).await;
        let (original, _) = post::load(&storage, one.id).await.unwrap().unwrap();
        let mut translated = post::translation_of(&storage, &original, world.id(), &nb.tag)
            .await
            .unwrap();
        translated.slug = "samme".into();
        world.insert(&storage, translated.to_record()).await;
        let after = (schema(&db).await, rows(&db).await);

        split.back(old, quiet).await.unwrap();
        assert_eq!(schema(&db).await, before.0);
        let posts = rows(&db).await["posts"].len();
        assert_eq!(posts, 3, "the translation is an ordinary post to the older version");

        split.forward(None, quiet).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), after);

        // What the older version adds meanwhile gets the main language of now.
        let norwegian = "UPDATE options SET value = '\"nb\"' WHERE name = 'main_language'";
        execute(&db, norwegian.into()).await;
        split.back(old, quiet).await.unwrap();
        let three = old_post(&db, &world, "new").await;
        split.forward(None, quiet).await.unwrap();
        let (post, _) = post::load(&storage, three.id).await.unwrap().unwrap();
        assert_eq!((post.language.as_str(), post.translation_group), ("nb", three.id));
        let (post, _) = post::load(&storage, one.id).await.unwrap().unwrap();
        assert_eq!(post.language.as_str(), "en", "the others keep theirs");
    })
    .await;
}

fn post_type(world: &World, name: &str, settings: Json) -> Record {
    Record::new(componentor_core::Kind::PostType, world.id())
        .with("name", Scalar::Text(name.into()))
        .with("labels", Scalar::Json(json!({ "plural": name })))
        .with("settings", Scalar::Json(settings))
        .with("source", Scalar::Text("core".into()))
        .with("schema_version", Scalar::Int(1))
}

/// Write what an older version wrote. It knew less about history than there are columns for today, and history
/// isn't what this is about, so there is none.
async fn write_as_before(storage: &LaravelStore, mut changes: ChangeSet) {
    changes.revisions.clear();
    changes.events.clear();
    apply(storage, &changes).await;
}

/// The same with its history, as versions up to 0.2 wrote it.
async fn write_as_0_2(db: &Connection, storage: &LaravelStore, mut changes: ChangeSet) {
    use laravel::db::{Values, col};
    use laravel::str::Uuid;
    let uuid = |id: componentor_core::Id| Uuid::from_bytes(*id.as_bytes());
    let (events, superseded) = (
        std::mem::take(&mut changes.events),
        std::mem::take(&mut changes.superseded),
    );
    apply(storage, &changes).await;
    for (kind, id, number) in superseded {
        let its = db.table("revisions").filter(col("entity_kind").eq(kind.as_str()));
        let its = its.filter(col("entity_id").eq(uuid(id)));
        let one = its.filter(col("number").eq(i64::try_from(number).unwrap()));
        assert_eq!(one.delete().await.unwrap(), 1);
    }
    for event in events {
        execute(db, "UPDATE change_log_head SET seq = seq + 1".into()).await;
        let head = db.table("change_log_head").pluck::<i64>("seq").await.unwrap();
        let at = laravel::time::Timestamp::from_millisecond(event.created_at.unix_millis()).unwrap();
        let row = Values::new()
            .set("seq", head[0])
            .set("id", uuid(event.id))
            .set("hlc", event.hlc.to_string())
            .set("entity_kind", event.kind.as_str())
            .set("entity_id", uuid(event.entity_id))
            .set("operation", event.operation.as_str())
            .set("fields", json!(event.fields))
            .set("revision", i64::try_from(event.revision).unwrap())
            .set("actor_kind", event.actor.kind.as_str())
            .set("actor_id", event.actor.id)
            .set("acts_for", event.actor.acts_for.map(uuid))
            .set("tool", event.actor.tool)
            .set("action", event.action)
            .set("origin", event.origin)
            .set("operation_id", uuid(event.operation_id))
            .set("created_at", at);
        db.table("changes").insert(row).await.unwrap();
    }
}

async fn insert_as_before(storage: &LaravelStore, world: &World, record: Record) -> Record {
    let (kind, id) = (record.kind, record.id);
    let changes = world.changes(|builder| builder.insert(record).map(|_| ()));
    write_as_before(storage, changes).await;
    componentor_storage_conformance::stored(storage, kind, id).await
}

/// Which fields are the same in every language moves from the post type's settings to definitions, and back
/// (record 0004, "As built"). No value changes on the way.
#[tokio::test]
async fn shared_fields_move_to_definitions_and_back() {
    with_database(async |url| {
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let world = World::default();
        let quiet = &mut |_: &str| {};
        let sequence = SITE.with_a_release_from("2026_12_22_210000_create_taxonomies_table");
        let old: Release = "0.1.0".parse().unwrap();
        let split = Migrator::new(db.clone(), sequence);
        split.forward(Some(old), quiet).await.unwrap();

        let shared = json!(["price", "sold_out", "note", "steps", "mixed", "never_used"]);
        let recipe = post_type(
            &world,
            "recipe",
            json!({ "archive": true, "same_in_every_language": shared }),
        );
        let recipe = insert_as_before(&storage, &world, recipe).await;
        let page = insert_as_before(&storage, &world, post_type(&world, "page", json!({ "archive": false }))).await;
        insert_as_before(
            &storage,
            &world,
            post_type(&world, "Odd Name", json!({ "same_in_every_language": ["content"] })),
        )
        .await;
        insert_as_before(
            &storage,
            &world,
            post_type(&world, "odd", json!({ "same_in_every_language": "price" })),
        )
        .await;
        let mut ids = Vec::new();
        for (number, fields) in [
            json!({ "price": 5, "sold_out": true, "note": "a", "steps": "a", "mixed": 1, "own": [1] }),
            json!({ "price": 0.5, "note": null, "steps": "a\nb", "mixed": "x" }),
        ]
        .into_iter()
        .enumerate()
        {
            let mut post = world.post("Bread", &format!("bread-{number}"));
            post.post_type = "recipe".into();
            post.fields = fields.as_object().unwrap().clone();
            ids.push(insert_as_before(&storage, &world, post.to_record()).await.id);
        }
        let english = language::Language::new(world.id(), "en".parse().unwrap(), "English");
        let mut builder = world.builder();
        language::start(&storage, &mut builder, english).await.unwrap();
        write_as_before(&storage, builder.build()).await;
        let before = (schema(&db).await, rows(&db).await);

        split.forward(None, quiet).await.unwrap();
        let after = (schema(&db).await, rows(&db).await);
        assert_eq!(after.1["posts"], before.1["posts"], "no value changes");
        let settings = componentor_storage_conformance::stored(&storage, recipe.kind, recipe.id).await;
        assert_eq!(
            settings.get("settings"),
            Some(&Scalar::Json(json!({ "archive": true })))
        );
        let groups = field_group::list(&storage).await.unwrap();
        assert_eq!(groups.len(), 2);
        let group = groups.iter().find(|group| group.id == recipe.id).unwrap();
        assert_eq!(group.name, "same-in-every-language-recipe");
        assert_eq!(group.locations, [Location::PostType("recipe".into())]);
        let types: Vec<_> = group
            .fields
            .iter()
            .map(|field| (field.name.as_str(), field.ty.name()))
            .collect();
        let expected = [
            ("price", "number"),
            ("sold_out", "true_false"),
            ("note", "text"),
            ("steps", "text"),
            ("mixed", "text"),
            ("never_used", "text"),
        ];
        assert_eq!(types, expected);
        assert!(group.fields.iter().all(|field| field.same_in_every_language));

        // The core takes over from here: an edit keeps what it doesn't touch, and the group can be saved.
        let (mut post, record) = post::load(&storage, ids[0]).await.unwrap().unwrap();
        post.fields.insert("price".into(), json!("7"));
        let mut builder = world.builder();
        let saved = post::save(&storage, &mut builder, &MayEdit::EveryLanguage, &record, &post, None).await;
        saved.unwrap();
        let fields = builder.build().writes[0].record.fields().cloned();
        let expected = json!({ "price": 7, "sold_out": true, "note": "a", "steps": "a", "mixed": 1, "own": [1] });
        assert_eq!(fields.map(Json::Object), Some(expected));
        let (mut group, record) = field_group::load(&storage, recipe.id).await.unwrap().unwrap();
        group.title = "Shared".into();
        let mut builder = world.builder();
        field_group::save(&storage, &mut builder, &record, &group)
            .await
            .unwrap();

        split.back(old, quiet).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), before, "exactly as it was");
        split.forward(None, quiet).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), after);

        // The older version changes the setting meanwhile.
        split.back(old, quiet).await.unwrap();
        for (post_type, names) in [(&recipe, json!(["price", "size"])), (&page, json!(["author"]))] {
            let settings = json!({ "same_in_every_language": names });
            let now = componentor_storage_conformance::stored(&storage, post_type.kind, post_type.id).await;
            let after = now.clone().with("settings", Scalar::Json(settings));
            let changes = world.changes(|builder| builder.update(&now, after).map(|_| ()));
            write_as_before(&storage, changes).await;
        }
        split.forward(None, quiet).await.unwrap();
        let shared = async |name: &str| {
            let fields = componentor_core::content::fields::of(&storage, &Location::PostType(name.into())).await;
            fields.unwrap().shared().map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(shared("recipe").await, ["price", "size"]);
        assert_eq!(shared("page").await, ["author"]);
        let (group, _) = field_group::load(&storage, recipe.id).await.unwrap().unwrap();
        assert_eq!(group.fields.len(), 7, "the others are still defined");
    })
    .await;
}

/// Version 0.2.0 stops at a change of something it doesn't know. So the history of menus waits beside the menus, and
/// everything is as it was after the next update (record 0013, Decision 16). It's what a real site has: a menu that was
/// changed and published, its places, and people who go on working in 0.2.0 before they update again. Twice.
#[tokio::test]
async fn menus_with_everything_wait_while_people_work_in_the_old_version() {
    with_database(async |url| {
        use componentor_core::content::menu::{Goes, MenuItem, Placement, Shows};
        use componentor_core::ports::Storage as _;
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let world = World::default();
        let quiet = &mut |_: &str| {};
        let migrator = Migrator::new(db.clone(), &SITE);
        migrator.forward(None, quiet).await.unwrap();
        let post = world.insert(&storage, world.post("Bread", "bread").to_record()).await;
        let mut menu = Menu {
            id: world.id(),
            name: "Hoved \u{1F35E} 'x' \"y\" \\".into(),
            items: vec![MenuItem {
                id: world.id(),
                to: Goes::Address("/a?b='c'&d=%20".into()),
                names: [("nb".parse().unwrap(), "Br\u{f8}d <b> \u{1F35E}".to_owned())].into(),
                extras: componentor_core::content::menu::Extras::default(),
                items: Vec::new(),
            }],
            live: Vec::new(),
            published_at: None,
            trashed_at: None,
        };
        let first = world.insert(&storage, menu.to_record()).await;
        menu.live = menu.items.clone();
        menu.published_at = Some(componentor_core::Timestamp::from_unix_millis(1_700_000_000_123));
        let after = menu.write_into(first.clone());
        apply(
            &storage,
            &world.changes(|builder| builder.update(&first, after).map(|_| ())),
        )
        .await;
        for (location, language) in [("header", None), ("header", Some("nb")), ("footer", None)] {
            let placement = Placement {
                id: world.id(),
                location: location.into(),
                language: language.map(|tag| tag.parse().unwrap()),
                shows: Shows::Menu(menu.id),
            };
            world.insert(&storage, placement.to_record()).await;
        }
        let menus = async || {
            let mut all = rows(&db).await;
            let is_ours = |row: &Vec<Option<String>>| {
                let kind = |value: &String| ["menu", "menu_location"].contains(&value.trim_matches('\''));
                row.iter().flatten().any(kind)
            };
            all.retain(|table, _| ["menus", "menu_locations", "changes", "revisions"].contains(&table.as_str()));
            for table in ["changes", "revisions"] {
                all.get_mut(table).unwrap().retain(is_ours);
            }
            all
        };
        let before = menus().await;
        let whole = (schema(&db).await, rows(&db).await);
        migrator.back("0.2.0".parse().unwrap(), quiet).await.unwrap();
        migrator.forward(None, quiet).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), whole);
        assert_eq!((before["changes"].len(), before["revisions"].len()), (5, 5));
        let mut post = post;
        for round in 0..2 {
            migrator.back("0.2.0".parse().unwrap(), quiet).await.unwrap();
            // Nothing in the history is about anything that 0.2.0 doesn't know.
            let there = menus().await;
            assert!(
                there["changes"].is_empty() && there["revisions"].is_empty(),
                "{there:?}"
            );
            // People go on, and the history gets longer.
            let title = Scalar::Text(format!("Bread {round}"));
            let after = post.clone().with("title", title);
            let update = world.changes(|builder| builder.update(&post, after).map(|_| ()));
            write_as_0_2(&db, &storage, update).await;
            post = storage
                .load(componentor_core::Kind::Post, post.id)
                .await
                .unwrap()
                .unwrap();
            let new = world.post("New", &format!("new-{round}")).to_record();
            let insert = world.changes(|builder| builder.insert(new).map(|_| ()));
            write_as_0_2(&db, &storage, insert).await;
            migrator.forward(None, quiet).await.unwrap();
            assert_eq!(menus().await, before, "round {round}");
        }
        let kept = storage
            .revision(componentor_core::Kind::Menu, menu.id, 1)
            .await
            .unwrap()
            .unwrap();
        assert!(
            Menu::from_record(&Record::from_snapshot(&kept.snapshot).unwrap())
                .unwrap()
                .live
                .is_empty()
        );
        let found = storage
            .load(componentor_core::Kind::Menu, menu.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(Menu::from_record(&found).unwrap(), menu);
        // And the log goes on after what was there.
        let after = componentor_core::Scalar::Text("Later".into());
        apply(
            &storage,
            &world.changes(|builder| builder.update(&found, found.clone().with("name", after)).map(|_| ())),
        )
        .await;
        assert_eq!(
            storage
                .changes_after(componentor_core::ports::Seq(0), 100)
                .await
                .unwrap()
                .len(),
            11
        );
    })
    .await;
}

/// What was saved before the upgrade shows as sittings too, also what 0.2 saved after going back. The rows of the log stay
/// as they were (record 0006, decision 19).
#[tokio::test]
async fn the_log_from_before_has_the_sittings_of_the_history() {
    with_database(async |url| {
        use componentor_core::Kind;
        use componentor_core::ports::{ChangeQuery, Seq, Storage as _};
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let world = World::default();
        let quiet = &mut |_: &str| {};
        let migrator = Migrator::new(db.clone(), &SITE);
        let old: Release = "0.2.0".parse().unwrap();
        migrator.forward(Some(old), quiet).await.unwrap();

        let post = world.post("Bread", "bread");
        let write = async |changes| write_as_0_2(&db, &storage, changes).await;
        write(world.changes(|builder| builder.insert(post.to_record()).map(|_| ()))).await;
        let new = |title: &str| {
            Record::new(Kind::Draft, post.id)
                .with("base_version", Scalar::Int(1))
                .with("title", Scalar::Text(title.into()))
                .with("slug", Scalar::Text("bread".into()))
                .with("parent_id", Scalar::Null)
                .with("fields", Scalar::Json(json!({})))
        };
        // Whether each save takes the place of the one before.
        let save = async |saves: &[bool]| {
            for supersedes in saves {
                let title = format!("Bread {}", world.id());
                let before = storage.load(Kind::Draft, post.id).await.unwrap();
                write(world.changes(|builder| {
                    builder.does(post.id, "edit");
                    let Some(before) = &before else {
                        return builder.insert(new(&title)).map(|_| ());
                    };
                    let after = before.clone().with("title", Scalar::Text(title.clone()));
                    builder.update(before, after)?;
                    if *supersedes {
                        builder.supersede(Kind::Draft, post.id, before.version);
                    }
                    Ok(())
                }))
                .await;
            }
        };
        let lines = async || {
            let query = ChangeQuery {
                standing: true,
                limit: 500,
                ..ChangeQuery::default()
            };
            let found = storage.changes(&query).await.unwrap();
            let drafts = found.iter().filter(|one| one.event.kind == Kind::Draft);
            drafts.map(|one| one.event.revision).collect::<Vec<_>>()
        };
        let history = async || {
            let infos = storage.history(Kind::Draft, post.id).await.unwrap();
            infos.iter().map(|info| info.number).collect::<Vec<_>>()
        };
        save(&[false, true, true, false, false, true]).await;
        migrator.forward(None, quiet).await.unwrap();
        assert_eq!(lines().await, [3, 4, 6]);
        assert_eq!(lines().await, history().await);
        let whole = (schema(&db).await, rows(&db).await);
        // Nothing is lost on the way, and what 0.2 saves meanwhile is marked too. The line that was the last one isn't any more.
        migrator.back(old, quiet).await.unwrap();
        migrator.forward(None, quiet).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), whole);
        migrator.back(old, quiet).await.unwrap();
        save(&[true, true, false, true]).await;
        migrator.forward(None, quiet).await.unwrap();
        assert_eq!(lines().await, [3, 4, 8, 10]);
        assert_eq!(lines().await, history().await);
        // Today's version goes on with the last of them.
        let before = storage.load(Kind::Draft, post.id).await.unwrap().unwrap();
        let next = world.changes(|builder| {
            builder.does(post.id, "edit");
            builder.update(&before, before.clone().with("title", Scalar::Text("Last".into())))?;
            builder.supersede(Kind::Draft, post.id, before.version);
            Ok(())
        });
        apply(&storage, &next).await;
        assert_eq!(lines().await, [3, 4, 8, 11]);
        let all = storage.changes_after(Seq::START, 100).await.unwrap();
        assert_eq!(all.len(), 12);
        assert_eq!(all[11].sitting, all[10].event.operation_id);
    })
    .await;
}

/// Icon sets are newer than 0.3.0. They wait with their history while people work there, and are the same afterwards.
#[tokio::test]
async fn icon_sets_wait_while_people_work_in_the_old_version() {
    with_database(async |url| {
        use componentor_core::Kind;
        use componentor_core::content::relation::pointing_from;
        use componentor_core::content::{IconSet, OwnIcon, Relation};
        use componentor_core::ports::Storage as _;
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let world = World::default();
        let quiet = &mut |_: &str| {};
        let migrator = Migrator::new(db.clone(), &SITE);
        migrator.forward(None, quiet).await.unwrap();
        let mut post = world.insert(&storage, world.post("Bread", "bread").to_record()).await;
        let set = IconSet {
            id: world.id(),
            name: "Skilt \u{1F35E} 'x' \"y\" \\".into(),
            count: 1,
        };
        world.insert(&storage, set.to_record()).await;
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M1 1h9v9z"/></svg>"#;
        let icon = OwnIcon {
            id: world.id(),
            set: set.id,
            name: "Br\u{f8}d".into(),
            drawing: app::icons::read(svg.as_bytes()).ok(),
        };
        world.insert(&storage, icon.to_record()).await;
        // What a page has of it is in an index, which the old version has to be able to read. One icon is deleted by now.
        let gone = OwnIcon {
            id: world.id(),
            name: "Gone".into(),
            ..icon.clone()
        };
        let record = world.insert(&storage, gone.to_record()).await;
        apply(&storage, &world.changes(|builder| builder.delete(&record).map(|_| ()))).await;
        for (to_kind, to_id) in [(Kind::Icon, icon.id), (Kind::Icon, gone.id), (Kind::Media, world.id())] {
            let points = Relation {
                id: world.id(),
                from_kind: Kind::Post,
                from_id: post.id,
                field: "content".into(),
                to_kind,
                to_id,
                position: 0,
            };
            world.insert(&storage, points.to_record()).await;
        }
        let page = post.id;
        let kinds = async || {
            let all = pointing_from(&storage, Kind::Post, page).await.unwrap();
            all.iter().filter(|one| one.to_kind == Kind::Icon).count()
        };
        let icons = async || {
            let mut all = rows(&db).await;
            let is_ours = |row: &Vec<Option<String>>| {
                let kind = |value: &String| ["icon_set", "icon"].contains(&value.trim_matches('\''));
                row.iter().flatten().any(kind)
            };
            all.retain(|table, _| ["icon_sets", "icons", "changes", "revisions"].contains(&table.as_str()));
            for table in ["changes", "revisions"] {
                all.get_mut(table).unwrap().retain(is_ours);
            }
            all
        };
        let before = icons().await;
        assert_eq!((before["changes"].len(), before["revisions"].len()), (4, 4));
        assert_eq!(kinds().await, 2);
        for round in 0..2 {
            migrator.back("0.3.0".parse().unwrap(), quiet).await.unwrap();
            let there = icons().await;
            assert!(
                there["changes"].is_empty() && there["revisions"].is_empty(),
                "{there:?}"
            );
            assert_eq!(kinds().await, 0);
            let after = post.clone().with("title", Scalar::Text(format!("Bread {round}")));
            let update = world.changes(|builder| builder.update(&post, after).map(|_| ()));
            apply(&storage, &update).await;
            let kept = storage.load(componentor_core::Kind::Post, post.id).await;
            post = kept.unwrap().unwrap();
            migrator.forward(None, quiet).await.unwrap();
            assert_eq!((&icons().await, kinds().await), (&before, 2), "round {round}");
        }
        let found = storage.load(componentor_core::Kind::Icon, icon.id).await;
        assert_eq!(OwnIcon::from_record(&found.unwrap().unwrap()).unwrap(), icon);
    })
    .await;
}
