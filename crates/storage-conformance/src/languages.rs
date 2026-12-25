//! The cases about languages (record 0004, decisions 4 to 11). They go through the core's own
//! operations, whose rules hold only if the adapter checks a changeset's guards.
//!
//! "At once" here means that both changesets are built before either is written, in both orders. An
//! adapter's own tests also write them at the same time, for which [`races`](crate::races) helps.

use std::collections::BTreeMap;

use componentor_core::content::translation::{self, Author, Source};
use componentor_core::content::{FieldGroup, Language, MayEdit, Post, PostStatus, field_group, language, post, text};
use componentor_core::ports::{Seq, Storage};
use componentor_core::record::Scalar;
use componentor_core::schema::{Field, Location};
use componentor_core::{Actor, ChangeSet, Error, Id, Kind, LanguageTag, Operation, Record, Result};
use serde_json::{Value as Json, json};

use crate::{World, apply, page_saying, stored};

const ALL: MayEdit = MayEdit::EveryLanguage;

pub(crate) fn tag(text: &str) -> LanguageTag {
    text.parse().expect("the test's language tag is valid")
}

/// A site with English as its main language.
pub(crate) struct Site<'a, S> {
    pub storage: &'a S,
    pub world: World,
}

impl<'a, S: Storage> Site<'a, S> {
    pub async fn start(storage: &'a S) -> Self {
        let site = Self {
            storage,
            world: World::default(),
        };
        let english = Language::new(site.world.id(), tag("en"), "English");
        let mut builder = site.world.builder();
        language::start(storage, &mut builder, english)
            .await
            .expect("a site starts");
        apply(storage, &builder.build()).await;
        site
    }

    /// Add languages that visitors can see.
    pub async fn speak(&self, tags: &[&str]) {
        for name in tags {
            let mut new = Language::new(self.world.id(), tag(name), name);
            new.visible = true;
            let mut builder = self.world.builder();
            language::add(self.storage, &mut builder, &new)
                .await
                .expect("a language is added");
            apply(self.storage, &builder.build()).await;
        }
    }

    /// Define fields of posts that are the same in every language: the price is a number, and any other
    /// is text. Each call adds a field group.
    pub async fn share(&self, fields: &[&str]) {
        let definitions = fields.iter().map(|name| {
            let ty = if *name == "price" { "number" } else { "text" };
            json!({ "name": name, "type": ty, "same_in_every_language": true })
        });
        let name = format!("shared-{}", fields.join("-"));
        self.define(&name, Location::PostType("post".into()), definitions.collect())
            .await;
    }

    /// Add a field group for the entries at `location`.
    pub async fn define(&self, name: &str, location: Location, definitions: Json) -> Id {
        let mut group = FieldGroup::new(self.world.id(), name, "Fields");
        group.locations = vec![location];
        group.fields = Field::read_new(&definitions).expect("the definitions are valid");
        let id = group.id;
        let mut builder = self.world.builder();
        field_group::create(self.storage, &mut builder, group)
            .await
            .expect("the group is valid");
        apply(self.storage, &builder.build()).await;
        id
    }

    /// A number below `count`, different each time and the same in every run.
    pub fn pick(&self, count: usize) -> usize {
        let bytes = self.world.id().as_bytes()[8..16].try_into().expect("eight bytes");
        let number = u64::from_be_bytes(bytes) % 1_000_000_007;
        usize::try_from(number).expect("it's small") % count
    }

    pub async fn creating(&self, post: Post, source: Option<&Source<'_>>) -> Result<ChangeSet> {
        let mut builder = self.world.builder();
        post::create(self.storage, &mut builder, &ALL, post, source).await?;
        Ok(builder.build())
    }

    pub async fn create(&self, post: Post) -> (Post, Record) {
        let id = post.id;
        let changes = self.creating(post, None).await.expect("the post is valid");
        apply(self.storage, &changes).await;
        self.post(id).await
    }

    /// An empty draft of `original` in another language, not written yet.
    pub async fn translation(&self, original: &Post, language: &str) -> Post {
        post::translation_of(self.storage, original, self.world.id(), &tag(language))
            .await
            .expect("the original is there")
    }

    pub async fn post(&self, id: Id) -> (Post, Record) {
        let post = post::load(self.storage, id).await.expect("the post loads");
        post.expect("the post exists")
    }

    pub async fn saving(&self, id: Id, edit: impl FnOnce(&mut Post)) -> Result<ChangeSet> {
        self.saving_as(Actor::system(), &ALL, id, edit).await
    }

    async fn saving_as(&self, actor: Actor, may: &MayEdit, id: Id, edit: impl FnOnce(&mut Post)) -> Result<ChangeSet> {
        let (mut post, before) = self.post(id).await;
        edit(&mut post);
        let mut builder = self.world.builder_for(actor);
        post::save(self.storage, &mut builder, may, &before, &post, None).await?;
        Ok(builder.build())
    }

    async fn save(&self, id: Id, edit: impl FnOnce(&mut Post)) {
        let changes = self.saving(id, edit).await.expect("the post is valid");
        apply(self.storage, &changes).await;
    }

    async fn language(&self, name: &str) -> (Language, Record) {
        let found = language::find(self.storage, &tag(name))
            .await
            .expect("the language loads");
        found.expect("the language exists")
    }

    async fn saving_language(&self, name: &str, edit: impl FnOnce(&mut Language)) -> Result<ChangeSet> {
        let (mut language, before) = self.language(name).await;
        edit(&mut language);
        let mut builder = self.world.builder();
        language::save(self.storage, &mut builder, &before, &language).await?;
        Ok(builder.build())
    }

    async fn choosing_main(&self, name: &str) -> Result<ChangeSet> {
        let mut builder = self.world.builder();
        language::set_main(self.storage, &mut builder, &tag(name)).await?;
        Ok(builder.build())
    }

    async fn deleting_language(&self, name: &str) -> Result<ChangeSet> {
        let (_, before) = self.language(name).await;
        let mut builder = self.world.builder();
        language::delete(self.storage, &mut builder, &ALL, &before).await?;
        Ok(builder.build())
    }

    /// The first is written and the second is refused, without a trace.
    pub async fn only_the_first(&self, first: &ChangeSet, second: &ChangeSet) -> Error {
        apply(self.storage, first).await;
        let log = self
            .storage
            .changes_after(Seq::START, 1_000)
            .await
            .expect("the log reads");
        let error = self.storage.apply(second).await.expect_err("the second is refused");
        let after = self.storage.changes_after(Seq::START, 1_000).await;
        assert_eq!(after, Ok(log), "a refused changeset leaves nothing");
        error
    }
}

fn fields(value: &Json) -> serde_json::Map<String, Json> {
    value.as_object().cloned().unwrap_or_default()
}

/// With one language, nobody ever has to name it.
pub async fn a_site_starts_with_one_language<S: Storage>(storage: &S) {
    let world = World::default();
    assert!(matches!(language::main(storage).await, Err(Error::Invalid(_))));

    let mut starts = Vec::new();
    for name in ["nb", "en"] {
        let mut builder = world.builder();
        let first = Language::new(world.id(), tag(name), name);
        language::start(storage, &mut builder, first).await.unwrap();
        starts.push(builder.build());
    }
    apply(storage, &starts[0]).await;
    assert!(
        matches!(storage.apply(&starts[1]).await, Err(Error::Duplicate { .. })),
        "two setups at once"
    );
    let again = language::start(
        storage,
        &mut world.builder(),
        Language::new(world.id(), tag("de"), "de"),
    )
    .await;
    assert!(matches!(again, Err(Error::Invalid(_))));

    let main = language::main(storage).await.unwrap();
    assert_eq!(main, tag("nb"));
    let languages = language::list(storage).await.unwrap();
    assert_eq!(languages.len(), 1);
    assert!(languages[0].visible, "visitors see the first language");

    let mut builder = world.builder();
    let hello = Post::draft(world.id(), &main, "post", "Hei", "hei");
    post::create(storage, &mut builder, &ALL, hello.clone(), None)
        .await
        .unwrap();
    apply(storage, &builder.build()).await;
    assert_eq!(post::load(storage, hello.id).await.unwrap().unwrap().0, hello);
}

/// Another language becomes the main one, and no other row changes.
pub async fn the_main_language_changes_without_moving_content<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let (_, before) = site.create(site.world.post("Hello", "hello")).await;
    let mut nb = Language::new(site.world.id(), tag("nb"), "Norsk");
    nb.fallback = Some(tag("en"));
    let mut builder = site.world.builder();
    language::add(storage, &mut builder, &nb).await.unwrap();
    apply(storage, &builder.build()).await;

    assert!(site.choosing_main("nb").await.is_err(), "visitors can't see it yet");
    assert!(site.choosing_main("de").await.is_err(), "the site doesn't have it");
    apply(
        storage,
        &site.saving_language("nb", |nb| nb.visible = true).await.unwrap(),
    )
    .await;

    let change = site.choosing_main("nb").await.unwrap();
    assert_eq!(change.writes.len(), 1);
    apply(storage, &change).await;
    assert_eq!(language::main(storage).await, Ok(tag("nb")));
    assert_eq!(stored(storage, Kind::Post, before.id).await, before);

    assert!(
        site.saving_language("nb", |nb| nb.visible = false).await.is_err(),
        "the main one stays visible"
    );
    assert!(site.deleting_language("nb").await.is_err(), "and stays");
    let renamed = site.saving_language("nb", |nb| nb.tag = tag("nn")).await;
    assert!(renamed.is_err(), "content refers to the tag");
    assert!(
        site.saving_language("nb", |nb| nb.fallback = Some(tag("de")))
            .await
            .is_err()
    );
}

/// The main language is never a hidden one, whoever comes first.
pub async fn choosing_and_hiding_a_language_at_once_is_a_conflict<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb", "de"]).await;

    let choose = site.choosing_main("nb").await.unwrap();
    let hide = site.saving_language("nb", |nb| nb.visible = false).await.unwrap();
    assert!(matches!(
        site.only_the_first(&choose, &hide).await,
        Error::Conflict { .. }
    ));

    let choose = site.choosing_main("de").await.unwrap();
    let hide = site.saving_language("de", |de| de.visible = false).await.unwrap();
    assert!(matches!(
        site.only_the_first(&hide, &choose).await,
        Error::Conflict { .. }
    ));
    assert_eq!(language::main(storage).await, Ok(tag("nb")));
}

/// Tags and parts of addresses each belong to one language.
pub async fn languages_do_not_share_tags_or_addresses<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    for (name, path) in [("en", "english"), ("nb", "en")] {
        let mut new = Language::new(site.world.id(), tag(name), name);
        new.path = path.into();
        let mut builder = site.world.builder();
        language::add(storage, &mut builder, &new).await.unwrap();
        let refused = storage.apply(&builder.build()).await;
        assert!(
            matches!(refused, Err(Error::Duplicate { kind: "language", .. })),
            "{name} at {path}"
        );
    }
}

/// Deleting a language puts its entries in the trash, also one that is being written.
pub async fn deleting_a_language_trashes_its_entries<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    let mut de = Language::new(site.world.id(), tag("de"), "Deutsch");
    de.fallback = Some(tag("nb"));
    let mut builder = site.world.builder();
    language::add(storage, &mut builder, &de).await.unwrap();
    apply(storage, &builder.build()).await;
    let (hello, _) = site.create(site.world.post("Hello", "hello")).await;
    let mut hei = site.translation(&hello, "nb").await;
    hei.status = PostStatus::Publish;
    let (hei, _) = site.create(hei).await;
    let hallo = site
        .translation(&site.create(site.world.post("Two", "two")).await.0, "nb")
        .await;

    // A post that is written first stops the delete, which hasn't seen it.
    let delete = site.deleting_language("nb").await.unwrap();
    let create = site.creating(hallo.clone(), None).await.unwrap();
    assert!(matches!(
        site.only_the_first(&create, &delete).await,
        Error::Conflict { .. }
    ));

    let (_, norwegian) = site.language("nb").await;
    let english = MayEdit::Only([tag("en")].into());
    let mut builder = site.world.builder();
    let refused = language::delete(storage, &mut builder, &english, &norwegian).await;
    assert!(matches!(refused, Err(Error::NotAllowed(_))));

    // The other way round, the post is refused.
    let late = site.creating(Post::draft(site.world.id(), &tag("nb"), "post", "Sen", "sen"), None);
    let late = late.await.unwrap();
    let delete = site.deleting_language("nb").await.unwrap();
    assert!(matches!(
        site.only_the_first(&delete, &late).await,
        Error::Conflict { .. }
    ));

    assert_eq!(language::find(storage, &tag("nb")).await, Ok(None));
    assert_eq!(site.language("de").await.0.fallback, None);
    for id in [hei.id, hallo.id] {
        let (post, _) = site.post(id).await;
        assert_eq!((post.status, post.language), (PostStatus::Trash, tag("nb")));
    }
    assert_eq!(site.post(hello.id).await.0, hello);

    let restore = |post: &mut Post| post.status = PostStatus::Draft;
    assert!(site.saving(hei.id, restore).await.is_err(), "its language is gone");
    site.speak(&["nb"]).await;
    site.save(hei.id, restore).await;
    assert_eq!(site.post(hei.id).await.0.translation_group, hello.translation_group);
}

/// Two people translate the same page into the same language at once.
pub async fn a_group_has_one_post_per_language<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb", "de"]).await;
    let (hello, _) = site.create(site.world.post("Hello", "hello")).await;
    let mut both = Vec::new();
    for slug in ["hei", "hallo"] {
        let mut post = site.translation(&hello, "nb").await;
        post.slug = slug.into();
        both.push(site.creating(post, None).await.unwrap());
    }
    let error = site.only_the_first(&both[0], &both[1]).await;
    assert!(matches!(error, Error::Duplicate { kind: "post", .. }), "{error}");

    let hei = both[0].writes[0].record.id;
    let relabel = site.saving(hei, |post| post.language = tag("en")).await.unwrap();
    assert!(matches!(storage.apply(&relabel).await, Err(Error::Duplicate { .. })));
    site.save(hei, |post| post.language = tag("de")).await;

    let versions = post::versions(storage, hello.translation_group).await.unwrap();
    let mut languages: Vec<_> = versions.iter().map(|(post, _)| post.language.to_string()).collect();
    languages.sort();
    assert_eq!(languages, ["de", "en"]);

    assert!(
        site.saving(hei, |post| post.language = tag("fr")).await.is_err(),
        "the site doesn't have it"
    );
    assert!(site.saving(hei, |post| post.translation_group = post.id).await.is_err());
    assert!(site.saving(hei, |post| post.post_type = "page".into()).await.is_err());
    let mut page = site.translation(&hello, "nb").await;
    page.post_type = "page".into();
    assert!(site.creating(page, None).await.is_err());

    // The type changes while a version of the old type is added, in both orders.
    let to_page = |post: &mut Post| post.post_type = "page".into();
    for page_first in [true, false] {
        let slug = if page_first { "one" } else { "two" };
        let (alone, _) = site.create(site.world.post(slug, slug)).await;
        let page = site.saving(alone.id, to_page).await.unwrap();
        let add = site.creating(site.translation(&alone, "nb").await, None).await.unwrap();
        let (first, second) = if page_first { (&page, &add) } else { (&add, &page) };
        assert!(matches!(
            site.only_the_first(first, second).await,
            Error::Conflict { .. }
        ));
    }

    // The original can go, and the others still belong together.
    let (_, before) = site.post(hello.id).await;
    let mut builder = site.world.builder();
    post::delete(storage, &mut builder, &ALL, &before).await.unwrap();
    apply(storage, &builder.build()).await;
    let left = post::versions(storage, hello.translation_group).await.unwrap();
    assert_eq!(left.len(), 1);
}

/// A slug belongs to one post in its type, parent and language, also at the top where there is no
/// parent, and whoever writes it.
pub async fn a_slug_is_unique_in_its_place<S: Storage>(storage: &S) {
    let world = World::default();
    let parent = world.insert(storage, world.post("Parent", "parent").to_record()).await;
    let post = |edit: fn(&mut Post)| {
        let mut post = world.post("About", "about");
        edit(&mut post);
        post.to_record()
    };
    let insert = |record: Record| world.changes(|builder| builder.insert(record).map(|_| ()));

    let first = world.insert(storage, post(|_| ())).await;
    let below = |record: Record| record.with("parent_id", Scalar::Id(parent.id));
    let under = world.insert(storage, below(post(|_| ()))).await;
    world.insert(storage, post(|post| post.language = tag("nb"))).await;
    world.insert(storage, post(|post| post.post_type = "page".into())).await;
    for _ in 0..2 {
        world.insert(storage, post(|post| post.slug = String::new())).await;
    }
    world.insert(storage, post(|post| post.slug = "About".into())).await;

    for taken in [
        post(|_| ()),
        below(post(|_| ())),
        post(|post| post.language = tag("nb")),
    ] {
        let refused = storage.apply(&insert(taken)).await;
        assert!(
            matches!(refused, Err(Error::Duplicate { kind: "post", .. })),
            "{refused:?}"
        );
    }
    let up = under.clone().with("parent_id", Scalar::Null);
    let moved = world.changes(|builder| builder.update(&under, up).map(|_| ()));
    assert!(matches!(storage.apply(&moved).await, Err(Error::Duplicate { .. })));

    // Two posts can trade slugs, because only the result counts.
    let other = world.insert(storage, post(|post| post.slug = "contact".into())).await;
    let trade = world.changes(|builder| {
        builder.update(&first, first.clone().with("slug", Scalar::Text("contact".into())))?;
        builder.update(&other, other.clone().with("slug", Scalar::Text("about".into())))?;
        Ok(())
    });
    apply(storage, &trade).await;

    // Two people take a free one at once.
    let both = [(); 2].map(|()| insert(post(|post| post.slug = "free".into())));
    apply(storage, &both[0]).await;
    assert!(matches!(storage.apply(&both[1]).await, Err(Error::Duplicate { .. })));
    let twice = world.changes(|builder| {
        builder.insert(post(|post| post.slug = "twice".into()))?;
        builder.insert(post(|post| post.slug = "twice".into()))?;
        Ok(())
    });
    assert!(
        matches!(storage.apply(&twice).await, Err(Error::Duplicate { .. })),
        "in one changeset"
    );
}

/// Moving an entry to the trash frees its slug. When it comes back it takes its slug again, or the first
/// free number after it, and never the address of another.
pub async fn the_trash_frees_a_slug<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    let new = async |slug: &str| site.create(site.world.post("About", slug)).await.0.id;
    let slug = async |id: Id| site.post(id).await.0.slug;
    let trash = async |id: Id| site.save(id, |post| post.status = PostStatus::Trash).await;
    // What `save` returns is what is stored.
    let restore = async |id: Id| {
        let (mut post, before) = site.post(id).await;
        post.status = PostStatus::Publish;
        let mut builder = site.world.builder();
        let saved = post::save(storage, &mut builder, &ALL, &before, &post, None)
            .await
            .unwrap();
        apply(storage, &builder.build()).await;
        assert_eq!(saved, site.post(id).await.0);
        saved.slug
    };

    // Nobody took it meanwhile.
    let first = new("about").await;
    trash(first).await;
    assert_eq!(slug(first).await, "about", "it remembers its slug");
    assert_eq!(restore(first).await, "about");

    // Any number of them can be in the trash with one slug.
    let mut old = Vec::new();
    trash(first).await;
    for _ in 0..3 {
        let id = new("about").await;
        trash(id).await;
        old.push(id);
    }
    let owner = new("about").await;
    let taken = new("about-3").await;
    assert_eq!(restore(first).await, "about-2");
    assert_eq!(restore(old[0]).await, "about-4", "the first that is free");
    assert_eq!(
        (slug(owner).await, slug(taken).await),
        ("about".into(), "about-3".into())
    );
    // Taking the number away again is an ordinary edit.
    trash(owner).await;
    site.save(first, |post| post.slug = "about".into()).await;

    // A slug that someone chooses is refused as always, also on the way out of the trash.
    let choose = |post: &mut Post| {
        post.status = PostStatus::Draft;
        post.slug = "about-3".into();
    };
    let chosen = site.saving(old[1], choose).await.unwrap();
    assert!(matches!(storage.apply(&chosen).await, Err(Error::Duplicate { .. })));
    // In the trash it's only a text.
    site.save(old[1], |post| post.slug = "about-3".into()).await;
    site.save(old[1], |post| post.slug = "about".into()).await;

    // Another place has slugs of its own.
    let parent = new("parent").await;
    let below = |post: &mut Post| {
        post.status = PostStatus::Draft;
        post.parent_id = Some(parent);
    };
    site.save(old[1], below).await;
    assert_eq!(slug(old[1]).await, "about");

    // Two are restored in one changeset, and two by two people at once.
    let mut builder = site.world.builder();
    for id in [owner, old[2]] {
        let (mut post, before) = site.post(id).await;
        post.status = PostStatus::Draft;
        post::save(storage, &mut builder, &ALL, &before, &post, None)
            .await
            .unwrap();
    }
    apply(storage, &builder.build()).await;
    assert_eq!(
        (slug(owner).await, slug(old[2]).await),
        ("about-2".into(), "about-5".into())
    );
    for id in [owner, old[2]] {
        trash(id).await;
        site.save(id, |post| post.slug = "about".into()).await;
    }
    let draft = |post: &mut Post| post.status = PostStatus::Draft;
    let one = site.saving(owner, draft).await.unwrap();
    let two = site.saving(old[2], draft).await.unwrap();
    let error = site.only_the_first(&one, &two).await;
    assert!(matches!(error, Error::Duplicate { .. }), "{error}");
    assert_ne!(restore(old[2]).await, slug(owner).await, "trying again works");

    // One is restored while someone else takes its slug, in either order.
    for restore_first in [true, false] {
        let name = if restore_first { "sooner" } else { "later" };
        let old = new(name).await;
        trash(old).await;
        let back = site.saving(old, draft).await.unwrap();
        let other = site.creating(site.world.post("New", name), None).await.unwrap();
        let (first, second) = if restore_first {
            (&back, &other)
        } else {
            (&other, &back)
        };
        let error = site.only_the_first(first, second).await;
        assert!(matches!(error, Error::Duplicate { .. }), "{error}");
    }

    // A long slug, and more of them than one look finds.
    let long = "a".repeat(200);
    let one = new(&long).await;
    trash(one).await;
    new(&long).await;
    assert_eq!(restore(one).await, format!("{}-2", "a".repeat(198)));
    let one = new("many").await;
    trash(one).await;
    let many = site.world.changes(|builder| {
        for number in 1..=60 {
            let slug = if number == 1 {
                "many".to_owned()
            } else {
                format!("many-{number}")
            };
            builder.insert(site.world.post("Many", &slug).to_record())?;
        }
        Ok(())
    });
    apply(storage, &many).await;
    assert_eq!(restore(one).await, "many-61");

    // It keeps its place in its group, so a new version in its language has to wait for it.
    let hei = site
        .create(site.translation(&site.post(parent).await.0, "nb").await)
        .await
        .0;
    trash(hei.id).await;
    let again = site.translation(&site.post(parent).await.0, "nb").await;
    let refused = site.creating(again, None).await.unwrap_err().to_string();
    assert!(refused.contains("is in the trash"), "{refused}");
}

/// A field that is the same in every language changes in every version, or in none.
pub async fn shared_fields_change_everywhere_or_nowhere<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb", "de", "fr"]).await;
    site.share(&["price", "color"]).await;
    let mut bread = site.world.post("Bread", "bread");
    bread.fields = fields(&json!({ "price": 10, "color": "brown", "content": page_saying("Bread.") }));
    let (bread, _) = site.create(bread).await;
    let mut brod = site.translation(&bread, "nb").await;
    brod.fields = fields(&json!({ "price": 99, "content": page_saying("Brød.") }));
    let (brod, _) = site.create(brod).await;
    assert_eq!(
        json!(brod.fields),
        json!({ "price": 10, "color": "brown", "content": page_saying("Brød.") })
    );
    let (brot, _) = site.create(site.translation(&bread, "de").await).await;

    let edit = |post: &mut Post| {
        post.fields.insert("price".into(), json!(12));
        post.fields.remove("color");
        post.fields.insert("content".into(), page_saying("Ferskt brød."));
    };
    let changes = site.saving(brod.id, edit).await.unwrap();
    assert_eq!(changes.writes.len(), 3);
    apply(storage, &changes).await;
    for (id, expected) in [
        (bread.id, json!({ "price": 12, "content": page_saying("Bread.") })),
        (brod.id, json!({ "price": 12, "content": page_saying("Ferskt brød.") })),
        (brot.id, json!({ "price": 12 })),
    ] {
        let (post, _) = site.post(id).await;
        assert_eq!(json!(post.fields), expected);
        let revisions = storage.revisions(Kind::Post, id).await.unwrap();
        assert_eq!(
            revisions.last().unwrap().operation_id,
            changes.operation_id,
            "each has its history"
        );
    }
    let log = storage.changes_after(Seq::START, 1_000).await.unwrap();
    let shared: Vec<_> = log
        .iter()
        .filter(|change| change.event.operation_id == changes.operation_id)
        .collect();
    assert_eq!(shared.len(), 3, "and its change in the log");
    let changed_here = &shared
        .iter()
        .find(|change| change.event.entity_id == bread.id)
        .unwrap()
        .event;
    assert_eq!(changed_here.fields, ["fields.color", "fields.price"]);

    // Only what is one's own needs no permission for the others.
    let norwegian = MayEdit::Only([tag("nb")].into());
    let price = |amount: i64| move |post: &mut Post| drop(post.fields.insert("price".into(), json!(amount)));
    let user = || Actor::user(site.world.id());
    let refused = site.saving_as(user(), &norwegian, brod.id, price(1)).await;
    assert!(matches!(refused, Err(Error::NotAllowed(_))));
    let refused = site
        .saving_as(user(), &norwegian, bread.id, |post| post.title = "B".into())
        .await;
    assert!(matches!(refused, Err(Error::NotAllowed(_))));
    let own = site
        .saving_as(user(), &norwegian, brod.id, |post| post.title = "Brød".into())
        .await;
    assert_eq!(own.unwrap().writes.len(), 1);

    // Two people change the price, each from another version.
    let (one, two) = (
        site.saving(bread.id, price(20)).await.unwrap(),
        site.saving(brot.id, price(30)).await.unwrap(),
    );
    assert!(matches!(site.only_the_first(&one, &two).await, Error::Conflict { .. }));

    // One adds a language while the other changes the price, in both orders.
    let french = site.translation(&bread, "fr").await;
    let (save, add) = (
        site.saving(brod.id, price(40)).await.unwrap(),
        site.creating(french.clone(), None).await.unwrap(),
    );
    assert!(matches!(site.only_the_first(&save, &add).await, Error::Conflict { .. }));
    let (save, add) = (
        site.saving(brod.id, price(50)).await.unwrap(),
        site.creating(french, None).await.unwrap(),
    );
    assert!(matches!(site.only_the_first(&add, &save).await, Error::Conflict { .. }));

    let versions = post::versions(storage, bread.translation_group).await.unwrap();
    assert_eq!(versions.len(), 4);
    assert!(
        versions.iter().all(|(post, _)| post.fields["price"] == json!(40)),
        "{versions:?}"
    );
}

/// The definitions can't change between reading them and writing the post.
pub async fn a_changed_field_group_stops_a_save_that_read_the_old_one<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let (bread, _) = site.create(site.world.post("Bread", "bread")).await;
    let title = |post: &mut Post| post.title = "Loaf".into();
    let save = site.saving(bread.id, title).await.unwrap();
    let id = site
        .define(
            "prices",
            Location::PostType("post".into()),
            json!([{ "name": "price", "type": "number" }]),
        )
        .await;
    assert!(
        matches!(storage.apply(&save).await, Err(Error::Conflict { .. })),
        "a new group"
    );

    let save = site.saving(bread.id, title).await.unwrap();
    let (mut group, before) = field_group::load(storage, id).await.unwrap().unwrap();
    group.fields[0].same_in_every_language = true;
    let mut builder = site.world.builder();
    field_group::save(storage, &mut builder, &before, &group).await.unwrap();
    apply(storage, &builder.build()).await;
    assert!(
        matches!(storage.apply(&save).await, Err(Error::Conflict { .. })),
        "a changed one"
    );
}

/// The site's title, a user's bio and a post type's name each have a text per language.
pub async fn texts_of_other_things_are_kept_per_language<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb", "de"]).await;
    let post_type = Record::new(Kind::PostType, site.world.id())
        .with("name", Scalar::Text("post".into()))
        .with("labels", Scalar::Json(json!({ "plural": "Posts" })))
        .with("settings", Scalar::Json(json!({})))
        .with("source", Scalar::Text("core".into()))
        .with("schema_version", Scalar::Int(1));
    let post_type = site.world.insert(storage, post_type).await;
    let option = |name: &str, secret| {
        Record::new(Kind::Option, site.world.id())
            .with("name", Scalar::Text(name.into()))
            .with("value", Scalar::Json(json!("Bread")))
            .with("autoload", Scalar::Bool(true))
            .with("secret", Scalar::Bool(secret))
            .with("source", Scalar::Text("core".into()))
    };
    let title = site.world.insert(storage, option("site_title", false)).await;
    let key = site.world.insert(storage, option("key", true)).await;
    let user = Record::new(Kind::User, site.world.id())
        .with("login", Scalar::Text("ada".into()))
        .with("email", Scalar::Text("ada@example.com".into()))
        .with("display_name", Scalar::Text("Ada".into()))
        .with("status", Scalar::Text("active".into()))
        .with("fields", Scalar::Json(json!({ "bio": "Baker" })));
    let user = site.world.insert(storage, user).await;

    let saving = async |may: &MayEdit, owner: &Record, field: &str, language: &str, words: &str| {
        let mut builder = site.world.builder();
        text::save(storage, &mut builder, may, owner, field, &tag(language), words).await?;
        Ok::<_, Error>(builder.build())
    };
    for (owner, field, words) in [
        (&title, "value", "Brød"),
        (&user, "fields.bio", "Baker på norsk"),
        (&post_type, "labels.plural", "Innlegg"),
    ] {
        apply(storage, &saving(&ALL, owner, field, "nb", words).await.unwrap()).await;
        let texts = text::of(storage, owner.kind, owner.id).await.unwrap();
        assert_eq!(texts.len(), 1);
        let (found, record) = &texts[0];
        assert_eq!((found.field.as_str(), found.text.as_str()), (field, words));
        let source = translation::of(storage, Kind::TextTranslation, record.id)
            .await
            .unwrap();
        assert_eq!(
            (source[0].original_id, source[0].original_version),
            (owner.id, owner.version)
        );
    }

    let (one, two) = (
        saving(&ALL, &title, "value", "de", "Brot").await.unwrap(),
        saving(&ALL, &title, "value", "de", "Brote").await.unwrap(),
    );
    assert!(matches!(site.only_the_first(&one, &two).await, Error::Duplicate { .. }));

    // The original changes, so its texts are out of date until someone looks at them.
    let renamed = title.clone().with("value", Scalar::Json(json!("Loaves")));
    apply(
        storage,
        &site
            .world
            .changes(|builder| builder.update(&title, renamed).map(|_| ())),
    )
    .await;
    let title = stored(storage, Kind::Option, title.id).await;
    let text = async || {
        let texts = text::of(storage, Kind::Option, title.id).await.unwrap();
        texts.into_iter().find(|(text, _)| text.language == tag("nb")).unwrap()
    };
    let (_, norwegian) = text().await;
    assert_eq!(translation::out_of_date(storage, &norwegian).await.unwrap(), ["text"]);
    apply(storage, &saving(&ALL, &title, "value", "nb", "Brød").await.unwrap()).await;
    let (_, norwegian) = text().await;
    assert!(
        translation::out_of_date(storage, &norwegian).await.unwrap().is_empty(),
        "still right"
    );

    let german = MayEdit::Only([tag("de")].into());
    assert!(matches!(
        saving(&german, &title, "value", "nb", "x").await,
        Err(Error::NotAllowed(_))
    ));
    assert!(
        saving(&ALL, &title, "value", "fr", "x").await.is_err(),
        "the site doesn't have it"
    );
    assert!(
        saving(&ALL, &key, "value", "nb", "x").await.is_err(),
        "a secret stays secret"
    );

    let mut builder = site.world.builder();
    assert!(text::delete(storage, &mut builder, &german, &norwegian).await.is_err());
    text::delete(storage, &mut builder, &ALL, &norwegian).await.unwrap();
    apply(storage, &builder.build()).await;
    assert_eq!(text::of(storage, Kind::Option, title.id).await.unwrap().len(), 1);
    assert!(
        translation::of(storage, Kind::TextTranslation, norwegian.id)
            .await
            .unwrap()
            .is_empty()
    );
}

/// Each part knows its original, who wrote it and who approved it, however it's edited afterwards.
pub async fn translations_remember_where_they_came_from<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    let mut hello = site.world.post("Hello", "hello");
    hello.fields = fields(&json!({ "content": page_saying("Hi there.") }));
    let (hello, original) = site.create(hello).await;
    let mut hei = site.translation(&hello, "nb").await;
    hei.title = "Hei".into();
    hei.fields = fields(&json!({ "content": page_saying("Hei der.") }));
    let source = Source {
        original: &original,
        parts: &["title", "fields.content"],
        written_by: Author::Ai,
        approved_by: None,
    };
    let nowhere = Source {
        parts: &["fields.price"],
        ..source.clone()
    };
    assert!(site.creating(hei.clone(), Some(&nowhere)).await.is_err());
    apply(storage, &site.creating(hei.clone(), Some(&source)).await.unwrap()).await;

    let parts = async || {
        let found = translation::of(storage, Kind::Post, hei.id).await.unwrap();
        let found = found
            .into_iter()
            .map(|one| (one.part, (one.original_version, one.written_by, one.approved_by)));
        found.collect::<BTreeMap<_, _>>()
    };
    let by_ai = (1, Author::Ai, None);
    assert_eq!(
        parts().await,
        [("title".into(), by_ai), ("fields.content".into(), by_ai)].into()
    );

    let editor = site.world.id();
    let approving = async |parts: &[&str], editor: Id| {
        let mut builder = site.world.builder();
        let (_, record) = site.post(hei.id).await;
        translation::approve(storage, &mut builder, &record, parts, editor).await?;
        Ok::<_, Error>(builder.build())
    };
    assert!(approving(&["slug"], editor).await.is_err(), "nobody translated it");
    apply(storage, &approving(&["title", "fields.content"], editor).await.unwrap()).await;
    assert_eq!(parts().await["title"], (1, Author::Ai, Some(editor)));

    // A person edits one part. Its approval was of the old text.
    let user = Actor::user(site.world.id());
    let edit = site
        .saving_as(user, &ALL, hei.id, |post| post.title = "Heisann".into())
        .await
        .unwrap();
    let approval = approving(&["title"], site.world.id()).await.unwrap();
    assert!(matches!(
        site.only_the_first(&edit, &approval).await,
        Error::Conflict { .. }
    ));
    assert_eq!(parts().await["title"], (1, Author::Person, None));
    assert_eq!(parts().await["fields.content"], (1, Author::Ai, Some(editor)));
    let ai = Actor::ai("connection-1", hei.id);
    apply(
        storage,
        &site
            .saving_as(ai.clone(), &ALL, hei.id, |post| post.title = "Hallo".into())
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(parts().await["title"], (1, Author::Ai, None));
    // An edit that changes nothing about where the part came from stops an approval all the same.
    let edit = site
        .saving_as(ai, &ALL, hei.id, |post| post.title = "God dag".into())
        .await
        .unwrap();
    let approval = approving(&["title"], editor).await.unwrap();
    assert!(matches!(
        site.only_the_first(&edit, &approval).await,
        Error::Conflict { .. }
    ));
    assert_eq!(parts().await["title"], (1, Author::Ai, None));

    let (_, before) = site.post(hei.id).await;
    let mut builder = site.world.builder();
    let english = MayEdit::Only([tag("en")].into());
    assert!(post::delete(storage, &mut builder, &english, &before).await.is_err());
    post::delete(storage, &mut builder, &ALL, &before).await.unwrap();
    let delete = builder.build();
    assert!(delete.events.iter().all(|event| event.operation == Operation::Delete));
    apply(storage, &delete).await;
    assert!(parts().await.is_empty());
}

/// After any series of edits, every rule still holds, and a translation is out of date exactly when a
/// part of its original has changed since (record 0004, decision 31).
pub async fn any_series_of_edits_keeps_the_rules<S: Storage>(storage: &S) {
    const TAGS: [&str; 3] = ["en", "nb", "de"];
    const PARTS: [&str; 2] = ["title", "fields.content"];
    let site = Site::start(storage).await;
    site.speak(&["nb", "de"]).await;
    site.share(&["price"]).await;
    let pick = |count| site.pick(count);
    // What each translated part was made from: the original, and what it said.
    let mut made_from: BTreeMap<(Id, &str), (Id, Json)> = BTreeMap::new();
    let mut posts: Vec<Id> = Vec::new();
    let (mut written, mut refused) = (0, 0);

    for step in 0..120 {
        let word = json!(pick(3).to_string());
        let slug = format!("slug-{}", pick(6));
        let set = |post: &mut Post, part: &str| match part {
            "title" => post.title = word.as_str().unwrap_or_default().to_owned(),
            _ => drop(
                post.fields
                    .insert("content".into(), page_saying(word.as_str().unwrap_or_default())),
            ),
        };
        let action = if posts.is_empty() { 0 } else { pick(6) };
        let mut translated = None;
        let changes = match action {
            0 => {
                let post = Post::draft(site.world.id(), &tag(TAGS[pick(3)]), "post", "0", &slug);
                site.creating(post, None).await
            }
            1 | 2 => {
                let (original, record) = site.post(posts[pick(posts.len())]).await;
                let mut post = site.translation(&original, TAGS[pick(3)]).await;
                post.slug = slug;
                post.title = "translated".into();
                let part = if original.fields.contains_key("content") {
                    PARTS[pick(2)]
                } else {
                    "title"
                };
                set(&mut post, part);
                translated = Some((post.id, part, original.id, record.at(part).unwrap_or_default()));
                let source = Source {
                    original: &record,
                    parts: &[part],
                    written_by: Author::Ai,
                    approved_by: None,
                };
                site.creating(post, Some(&source)).await
            }
            3 => {
                let part = PARTS[pick(2)];
                site.saving(posts[pick(posts.len())], |post| set(post, part)).await
            }
            4 => {
                let price = json!(pick(1_000));
                let id = posts[pick(posts.len())];
                site.saving(id, |post| drop(post.fields.insert("price".into(), price)))
                    .await
            }
            _ => site.saving(posts[pick(posts.len())], |post| post.slug = slug).await,
        };
        let changes = changes.expect("each edit is valid by itself");
        let created = changes
            .writes
            .iter()
            .find(|write| write.operation == Operation::Insert && write.record.kind == Kind::Post);
        let created = created.map(|write| write.record.id);
        match storage.apply(&changes).await {
            Ok(_) => {
                written += 1;
                posts.extend(created);
                if let Some((id, part, original, said)) = translated {
                    made_from.insert((id, part), (original, said));
                }
            }
            Err(Error::Duplicate { .. }) => refused += 1,
            Err(error) => panic!("step {step}: {error}"),
        }

        let mut now = BTreeMap::new();
        for id in &posts {
            now.insert(*id, site.post(*id).await);
        }
        let (mut slugs, mut versions, mut prices) = (Vec::new(), Vec::new(), BTreeMap::new());
        for (post, record) in now.values() {
            slugs.push((post.slug.clone(), post.language.clone()));
            versions.push((post.translation_group.to_string(), post.language.clone()));
            let price = post.fields.get("price").cloned();
            assert_eq!(
                *prices.entry(post.translation_group).or_insert_with(|| price.clone()),
                price,
                "step {step}"
            );
            let expected: Vec<_> = PARTS
                .iter()
                .filter(|part| {
                    let from = made_from.get(&(post.id, **part));
                    from.is_some_and(|(original, said)| now[original].1.at(part).unwrap_or_default() != *said)
                })
                .map(ToString::to_string)
                .collect();
            let mut found = translation::out_of_date(storage, record).await.unwrap();
            found.sort_by_key(|part| part != "title");
            assert_eq!(found, expected, "step {step}");
        }
        for all in [&mut slugs, &mut versions] {
            let count = all.len();
            all.sort();
            all.dedup();
            assert_eq!(
                all.len(),
                count,
                "step {step}: two posts have the same slug or language"
            );
        }
    }
    assert!(
        written > 40 && refused > 10,
        "it tried both: {written} written, {refused} refused"
    );
}
