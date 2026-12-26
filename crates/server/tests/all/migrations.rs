//! The site's migrations. The rules they follow are tested in `crates/migrations`.

use app::migrations::SITE;
use componentor_core::content::{MayEdit, field_group, language, post};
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
        assert_eq!(ran.migrations.len(), 26);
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
