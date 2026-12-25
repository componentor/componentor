//! The cases about taxonomies, terms and what is under what (record 0002, decision 4, and record 0004,
//! decision 6).

use std::collections::BTreeMap;

use componentor_core::content::translation::{self, Author, Source};
use componentor_core::content::{MayEdit, Post, PostStatus, Taxonomy, Term, post, taxonomy, term};
use componentor_core::ports::{Seq, Storage};
use componentor_core::schema::Location;
use componentor_core::{
    ChangeSet, Comparison, Error, Filter, Id, Kind, Operation, Query, Record, Result, Scalar, Target, Timestamp,
};
use serde_json::json;

use crate::languages::{Site, tag};
use crate::{apply, stored};

const ALL: MayEdit = MayEdit::EveryLanguage;

impl<S: Storage> Site<'_, S> {
    /// Add a taxonomy for posts.
    pub(crate) async fn sort_by(&self, name: &str, hierarchical: bool) {
        let mut new = Taxonomy::new(self.world.id(), name, name);
        new.hierarchical = hierarchical;
        new.applies_to = vec![Location::PostType("post".into())];
        let mut builder = self.world.builder();
        taxonomy::create(&mut builder, &new).expect("the taxonomy is valid");
        apply(self.storage, &builder.build()).await;
    }

    pub(crate) fn term(&self, taxonomy: &str, slug: &str) -> Term {
        Term::new(self.world.id(), &tag("en"), taxonomy, slug, slug)
    }

    pub(crate) async fn creating_term(&self, term: Term) -> Result<ChangeSet> {
        let mut builder = self.world.builder();
        term::create(self.storage, &mut builder, &ALL, term, None).await?;
        Ok(builder.build())
    }

    pub(crate) async fn create_term(&self, term: Term) -> Id {
        let id = term.id;
        let changes = self.creating_term(term).await.expect("the term is valid");
        apply(self.storage, &changes).await;
        id
    }

    pub(crate) async fn get_term(&self, id: Id) -> (Term, Record) {
        let term = term::load(self.storage, id).await.expect("the term loads");
        term.expect("the term exists")
    }

    pub(crate) async fn saving_term(&self, id: Id, edit: impl FnOnce(&mut Term)) -> Result<ChangeSet> {
        let (mut term, before) = self.get_term(id).await;
        edit(&mut term);
        let mut builder = self.world.builder();
        term::save(self.storage, &mut builder, &ALL, &before, &term, None).await?;
        Ok(builder.build())
    }

    pub(crate) async fn setting_terms(&self, post: Id, terms: &[Id]) -> Result<ChangeSet> {
        let (_, record) = self.post(post).await;
        let mut builder = self.world.builder();
        term::set(self.storage, &mut builder, &ALL, &record, terms).await?;
        Ok(builder.build())
    }

    pub(crate) async fn deleting_term(&self, id: Id) -> Result<ChangeSet> {
        let (_, before) = self.get_term(id).await;
        let mut builder = self.world.builder();
        term::delete(self.storage, &mut builder, &ALL, &before).await?;
        Ok(builder.build())
    }

    async fn deleting_post(&self, id: Id) -> Result<ChangeSet> {
        let (_, before) = self.post(id).await;
        let mut builder = self.world.builder();
        post::delete(self.storage, &mut builder, &ALL, &before).await?;
        Ok(builder.build())
    }
}

fn is_conflict(error: &Error) -> bool {
    matches!(error, Error::Conflict { .. })
}

/// Taxonomies are data with rules of their own.
pub async fn terms_need_their_taxonomy<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    assert!(
        site.creating_term(site.term("tag", "bread")).await.is_err(),
        "there is no such taxonomy"
    );
    site.sort_by("tag", false).await;
    let (tags, before) = taxonomy::find(storage, "tag").await.unwrap().unwrap();
    assert_eq!(tags.name, "tag");

    let mut builder = site.world.builder();
    taxonomy::create(&mut builder, &Taxonomy::new(site.world.id(), "tag", "Tags")).unwrap();
    let twice = storage.apply(&builder.build()).await;
    assert!(matches!(twice, Err(Error::Duplicate { kind: "taxonomy", .. })));

    let saving = |edit: fn(&mut Taxonomy)| {
        let mut after = tags.clone();
        edit(&mut after);
        let mut builder = site.world.builder();
        taxonomy::save(&mut builder, &before, &after).map(|()| builder.build())
    };
    assert!(saving(|tags| tags.name = "tags".into()).is_err(), "terms refer to it");
    assert!(saving(|tags| tags.labels = json!([])).is_err());
    assert!(saving(|tags| tags.applies_to.push(Location::Users)).is_err(), "not yet");

    // Deleting it races with its first term, in both orders.
    let deleting = async || {
        let (_, before) = taxonomy::find(storage, "tag").await.unwrap().unwrap();
        let mut builder = site.world.builder();
        taxonomy::delete(storage, &mut builder, &before).await?;
        Ok::<_, Error>(builder.build())
    };
    let delete = deleting().await.unwrap();
    let bread = site.term("tag", "bread");
    let create = site.creating_term(bread.clone()).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&create, &delete).await));
    assert!(deleting().await.is_err(), "it has a term");
    let delete = site.deleting_term(bread.id).await.unwrap();
    apply(storage, &delete).await;
    let create = site.creating_term(site.term("tag", "butter")).await.unwrap();
    assert!(is_conflict(
        &site.only_the_first(&deleting().await.unwrap(), &create).await
    ));
}

/// A term follows the same rules about languages as a post, with the same code.
pub async fn terms_have_a_version_per_language<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb", "de"]).await;
    site.sort_by("category", true).await;
    site.sort_by("tag", false).await;
    let definitions = json!([
        { "name": "color", "type": "color", "same_in_every_language": true, "default": "#000000" },
        { "name": "note", "type": "text" },
    ]);
    site.define("category", Location::Taxonomy("category".into()), definitions)
        .await;

    let baking = site.create_term(site.term("category", "baking")).await;
    let mut bread = site.term("category", "bread");
    bread.parent_id = Some(baking);
    bread.fields.insert("color".into(), json!("#FFF"));
    let bread = site.create_term(bread).await;
    let (original, record) = site.get_term(bread).await;
    assert_eq!(json!(original.fields), json!({ "color": "#ffffff" }));

    // The Norwegian parent comes first, so its child finds it.
    let translate = async |of: Id, name: &str| {
        let (original, _) = site.get_term(of).await;
        let mut term = term::translation_of(storage, &original, site.world.id(), &tag("nb"))
            .await
            .unwrap();
        (term.name, term.slug) = (name.into(), name.into());
        term
    };
    let bakst = site.create_term(translate(baking, "bakst").await).await;
    let brod = translate(bread, "brod").await;
    assert_eq!(brod.parent_id, Some(bakst));
    let source = Source {
        original: &record,
        parts: &["name"],
        written_by: Author::Ai,
        approved_by: None,
    };
    let mut builder = site.world.builder();
    let created = term::create(storage, &mut builder, &ALL, brod.clone(), Some(&source))
        .await
        .unwrap();
    assert_eq!(
        json!(created.fields),
        json!({ "color": "#ffffff" }),
        "it gets the shared color"
    );
    apply(storage, &builder.build()).await;
    let parts = translation::of(storage, Kind::Term, brod.id).await.unwrap();
    assert_eq!((parts[0].part.as_str(), parts[0].original_id), ("name", bread));

    let again = site.creating_term(translate(bread, "loff").await).await.unwrap();
    assert!(matches!(
        storage.apply(&again).await,
        Err(Error::Duplicate { kind: "term", .. })
    ));

    let recolor = site
        .saving_term(brod.id, |term| drop(term.fields.insert("color".into(), json!("#c00"))))
        .await;
    let recolor = recolor.unwrap();
    assert_eq!(recolor.writes.len(), 2);
    apply(storage, &recolor).await;
    assert_eq!(site.get_term(bread).await.0.fields["color"], json!("#cc0000"));
    let versions = term::versions(storage, original.translation_group).await.unwrap();
    assert_eq!(versions.len(), 2);

    // Emptied everywhere, a new version doesn't get the default either.
    let empty = site
        .saving_term(bread, |term| drop(term.fields.remove("color")))
        .await
        .unwrap();
    apply(storage, &empty).await;
    let mut brot = term::translation_of(storage, &original, site.world.id(), &tag("de"))
        .await
        .unwrap();
    brot.name = "Brot".into();
    let brot = site.create_term(brot).await;
    assert_eq!(json!(site.get_term(brot).await.0.fields), json!({}));

    // A slug belongs to one term with the same taxonomy, parent and language.
    let slug = |taxonomy: &str, parent: Option<Id>| {
        let mut term = site.term(taxonomy, "bread");
        term.parent_id = parent;
        term
    };
    let taken = site.creating_term(slug("category", Some(baking))).await.unwrap();
    assert!(matches!(
        storage.apply(&taken).await,
        Err(Error::Duplicate { kind: "term", .. })
    ));
    site.create_term(slug("category", None)).await;
    site.create_term(slug("tag", None)).await;
    let taken = site.creating_term(slug("tag", None)).await.unwrap();
    assert!(matches!(
        storage.apply(&taken).await,
        Err(Error::Duplicate { kind: "term", .. })
    ));

    assert!(
        site.saving_term(bread, |term| term.taxonomy = "tag".into())
            .await
            .is_err()
    );
    assert!(site.saving_term(bread, |term| term.name = " ".into()).await.is_err());
    assert!(
        site.saving_term(bread, |term| term.translation_group = term.id)
            .await
            .is_ok(),
        "nothing changes"
    );
    assert!(
        site.saving_term(brod.id, |term| term.translation_group = term.id)
            .await
            .is_err()
    );
    let norwegian = MayEdit::Only([tag("nb")].into());
    let mut builder = site.world.builder();
    let refused = term::create(storage, &mut builder, &norwegian, site.term("tag", "x"), None).await;
    assert!(matches!(refused, Err(Error::NotAllowed(_))));
}

/// Nothing is ever under itself, however far down, and whoever moves things at once.
pub async fn no_term_is_under_itself<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.sort_by("category", true).await;
    site.sort_by("place", true).await;
    site.sort_by("tag", false).await;
    let mut ids = Vec::new();
    for slug in ["a", "b", "c"] {
        let mut term = site.term("category", slug);
        term.parent_id = ids.last().copied();
        ids.push(site.create_term(term).await);
    }
    let [a, b, c] = ids[..] else { unreachable!() };
    let under = |parent: Id| move |term: &mut Term| term.parent_id = Some(parent);

    for (id, parent, why) in [
        (a, a, "itself"),
        (a, b, "its child"),
        (a, c, "its grandchild"),
        (a, site.world.id(), "nothing"),
        (
            a,
            site.create_term(site.term("place", "oslo")).await,
            "another taxonomy",
        ),
    ] {
        assert!(site.saving_term(id, under(parent)).await.is_err(), "under {why}");
    }
    let itself = site.term("category", "x");
    let mut itself = Term {
        parent_id: Some(itself.id),
        ..itself
    };
    assert!(site.creating_term(itself.clone()).await.is_err());
    itself.taxonomy = "tag".into();
    itself.parent_id = Some(site.create_term(site.term("tag", "y")).await);
    assert!(site.creating_term(itself).await.is_err(), "tags aren't hierarchical");

    // x and y are at the top. Each goes under the other, at once.
    let x = site.create_term(site.term("category", "x")).await;
    let y = site.create_term(site.term("category", "y")).await;
    let first = site.saving_term(x, under(y)).await.unwrap();
    let second = site.saving_term(y, under(x)).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&first, &second).await));

    // The circle would go through terms that neither of them writes: x is under y, and c under b.
    let first = site.saving_term(y, under(c)).await.unwrap();
    let second = site.saving_term(a, under(x)).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&first, &second).await));

    // Renaming what is above doesn't stand in the way.
    let z = site.create_term(site.term("category", "z")).await;
    let moved = site.saving_term(z, under(c)).await.unwrap();
    apply(
        storage,
        &site.saving_term(b, |term| term.name = "B".into()).await.unwrap(),
    )
    .await;
    apply(storage, &moved).await;

    // What has something under it can't be deleted, also when that comes at the same moment.
    assert!(site.deleting_term(a).await.is_err());
    let mut child = site.term("category", "child");
    child.parent_id = Some(z);
    let (create, delete) = (
        site.creating_term(child).await.unwrap(),
        site.deleting_term(z).await.unwrap(),
    );
    assert!(is_conflict(&site.only_the_first(&create, &delete).await));
    let lone = site.create_term(site.term("category", "lone")).await;
    let mut child = site.term("category", "child");
    child.parent_id = Some(lone);
    let (create, delete) = (
        site.creating_term(child).await.unwrap(),
        site.deleting_term(lone).await.unwrap(),
    );
    assert!(is_conflict(&site.only_the_first(&delete, &create).await));
}

/// The same for posts.
pub async fn no_post_is_under_itself<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    let (x, _) = site.create(site.world.post("X", "x")).await;
    let (y, _) = site.create(site.world.post("Y", "y")).await;
    let under = |parent: Id| move |post: &mut Post| post.parent_id = Some(parent);
    assert!(site.saving(x.id, under(x.id)).await.is_err());
    assert!(
        site.saving(x.id, under(site.world.id())).await.is_err(),
        "it doesn't exist"
    );

    let first = site.saving(x.id, under(y.id)).await.unwrap();
    let second = site.saving(y.id, under(x.id)).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&first, &second).await));
    assert!(site.saving(y.id, under(x.id)).await.is_err());

    assert!(site.deleting_post(y.id).await.is_err(), "x is under it");
    let mut child = site.world.post("Child", "child");
    child.parent_id = Some(x.id);
    let (create, delete) = (
        site.creating(child, None).await.unwrap(),
        site.deleting_post(x.id).await.unwrap(),
    );
    assert!(is_conflict(&site.only_the_first(&delete, &create).await));

    // From before this was checked. An edit goes through, and the way out of the circle is open.
    let mut circle = Vec::new();
    for slug in ["one", "two"] {
        circle.push(
            site.world
                .insert(storage, site.world.post(slug, slug).to_record())
                .await,
        );
    }
    for (one, other) in [(0, 1), (1, 0)] {
        let after = circle[one].clone().with("parent_id", Scalar::Id(circle[other].id));
        let changes = site
            .world
            .changes(|builder| builder.update(&circle[one], after).map(|_| ()));
        apply(storage, &changes).await;
    }
    let one = circle[0].id;
    apply(
        storage,
        &site.saving(one, |post| post.title = "One".into()).await.unwrap(),
    )
    .await;
    let (new, _) = site.create(site.world.post("New", "new")).await;
    assert!(
        site.saving(new.id, under(one)).await.is_err(),
        "nothing goes into a circle"
    );
    apply(storage, &site.saving(one, |post| post.parent_id = None).await.unwrap()).await;
}

/// A post has terms, and a term finds its posts.
pub async fn posts_have_terms<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.sort_by("category", true).await;
    site.sort_by("tag", false).await;
    let (bread, _) = site.create(site.world.post("Bread", "bread")).await;
    let baking = site.create_term(site.term("category", "baking")).await;
    let mut tags = Vec::new();
    for slug in ["sour", "dark", "quick"] {
        tags.push(site.create_term(site.term("tag", slug)).await);
    }
    let of = async |post: Id| {
        let terms = term::of(storage, Kind::Post, post).await.unwrap();
        terms.into_iter().map(|term| term.id).collect::<Vec<_>>()
    };

    apply(
        storage,
        &site.setting_terms(bread.id, &[tags[1], baking, tags[0]]).await.unwrap(),
    )
    .await;
    assert_eq!(of(bread.id).await, [baking, tags[1], tags[0]], "in order, by taxonomy");
    assert_eq!(
        stored(storage, Kind::Post, bread.id).await.version,
        1,
        "the post itself didn't change"
    );
    let change = site.setting_terms(bread.id, &[baking, tags[0], tags[1]]).await.unwrap();
    assert!(
        change.writes.iter().all(|write| write.operation == Operation::Update),
        "it only sorts them"
    );
    apply(storage, &change).await;
    assert_eq!(of(bread.id).await, [baking, tags[0], tags[1]]);
    assert!(
        site.setting_terms(bread.id, &[baking, tags[0], tags[1]])
            .await
            .unwrap()
            .is_empty()
    );

    assert!(site.setting_terms(bread.id, &[baking, baking]).await.is_err(), "twice");
    assert!(
        site.setting_terms(bread.id, &[site.world.id()]).await.is_err(),
        "it doesn't exist"
    );
    let (_, record) = site.post(bread.id).await;
    let norwegian = MayEdit::Only([tag("nb")].into());
    let mut builder = site.world.builder();
    let refused = term::set(storage, &mut builder, &norwegian, &record, &[]).await;
    assert!(matches!(refused, Err(Error::NotAllowed(_))));
    let mut page = site.world.post("Page", "page");
    page.post_type = "page".into();
    let (page, _) = site.create(page).await;
    assert!(
        site.setting_terms(page.id, &[baking]).await.is_err(),
        "categories are for posts"
    );

    // Two people each give it another list.
    let one = site.setting_terms(bread.id, &[baking, tags[0]]).await.unwrap();
    let two = site
        .setting_terms(bread.id, &[baking, tags[0], tags[1], tags[2]])
        .await
        .unwrap();
    assert!(is_conflict(&site.only_the_first(&one, &two).await));
    let one = site.setting_terms(bread.id, &[baking, tags[1]]).await.unwrap();
    let two = site.setting_terms(bread.id, &[baking, tags[0], tags[2]]).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&two, &one).await));
    let one = site
        .setting_terms(bread.id, &[baking, tags[0], tags[2], tags[1]])
        .await
        .unwrap();
    let two = site
        .setting_terms(bread.id, &[baking, tags[0], tags[2], tags[1]])
        .await
        .unwrap();
    site.only_the_first(&one, &two).await;
    assert_eq!(of(bread.id).await.len(), 4);

    // Deleting a term takes it off its posts, also one that gets it at the same moment.
    let (other, _) = site.create(site.world.post("Other", "other")).await;
    let delete = site.deleting_term(tags[2]).await.unwrap();
    let give = site.setting_terms(other.id, &[tags[2]]).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&give, &delete).await));
    let delete = site.deleting_term(tags[2]).await.unwrap();
    let (late, _) = site.create(site.world.post("Late", "late")).await;
    let give = site.setting_terms(late.id, &[tags[2]]).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&delete, &give).await));
    assert_eq!(of(bread.id).await, [baking, tags[0], tags[1]]);
    assert!(of(other.id).await.is_empty());

    // Deleting a post, too.
    let delete = site.deleting_post(bread.id).await.unwrap();
    let give = site.setting_terms(bread.id, &[baking]).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&delete, &give).await));
    assert!(of(bread.id).await.is_empty());
}

/// An entry and its terms share a language, and so do a parent and what is under it, also when two people
/// save at once.
pub async fn entries_that_belong_together_share_a_language<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    site.sort_by("category", true).await;
    let nb = |post: &mut Post| post.language = tag("nb");
    let nb_term = |term: &mut Term| term.language = tag("nb");
    let new = async |slug: &str| site.create(site.world.post(slug, slug)).await.0.id;
    let new_term = async |slug: &str| site.create_term(site.term("category", slug)).await;
    let why = |refused: Result<ChangeSet>| refused.unwrap_err().to_string();

    // A post and its terms.
    let post = new("post").await;
    let (baking, bakst) = (new_term("baking").await, new_term("bakst").await);
    apply(storage, &site.saving_term(bakst, nb_term).await.unwrap()).await;
    let refused = why(site.setting_terms(post, &[bakst]).await);
    assert!(
        refused.contains("`bakst` is in `nb`, and this post is in `en`"),
        "{refused}"
    );
    apply(storage, &site.setting_terms(post, &[baking]).await.unwrap()).await;
    let refused = why(site.saving(post, nb).await);
    assert!(refused.contains("`baking`"), "it names what is in the way: {refused}");
    let refused = why(site.saving_term(baking, nb_term).await);
    assert!(refused.contains("Take it off them first"), "{refused}");
    assert_eq!(
        term::of(storage, Kind::Post, post).await.unwrap().len(),
        1,
        "nothing was dropped"
    );
    apply(storage, &site.setting_terms(post, &[]).await.unwrap()).await;
    apply(storage, &site.saving(post, nb).await.unwrap()).await;
    apply(storage, &site.setting_terms(post, &[bakst]).await.unwrap()).await;

    // Two people: one changes the language of either, and the other puts them together.
    let post = new("two").await;
    let give = site.setting_terms(post, &[baking]).await.unwrap();
    let change = site.saving(post, nb).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&give, &change).await));
    let post = new("three").await;
    let give = site.setting_terms(post, &[baking]).await.unwrap();
    let change = site.saving(post, nb).await.unwrap();
    assert!(is_conflict(&site.only_the_first(&change, &give).await));
    for give_first in [true, false] {
        let post = new(if give_first { "four" } else { "five" }).await;
        let term = new_term(if give_first { "four" } else { "five" }).await;
        let give = site.setting_terms(post, &[term]).await.unwrap();
        let change = site.saving_term(term, nb_term).await.unwrap();
        let (first, second) = if give_first { (&give, &change) } else { (&change, &give) };
        assert!(is_conflict(&site.only_the_first(first, second).await));
    }

    // A parent and what is under it, for posts and terms.
    let (parent, child) = (new("parent").await, new("child").await);
    let under = |post: &mut Post| post.parent_id = Some(parent);
    apply(storage, &site.saving(child, under).await.unwrap()).await;
    let refused = why(site.saving(child, nb).await);
    assert!(refused.contains("the parent is in `en`"), "{refused}");
    let refused = why(site.saving(parent, nb).await);
    assert!(
        refused.contains("something under it is in another language (1 in all)"),
        "{refused}"
    );
    let trash = |post: &mut Post| post.status = PostStatus::Trash;
    apply(storage, &site.saving(child, trash).await.unwrap()).await;
    let refused = why(site.saving(parent, nb).await);
    assert!(refused.contains("1 of them in the trash"), "{refused}");
    let away = |post: &mut Post| {
        post.parent_id = None;
        post.language = tag("nb");
    };
    apply(storage, &site.saving(child, away).await.unwrap()).await;
    let refused = why(site.saving(child, under).await);
    assert!(refused.contains("Choose a parent in `nb`"), "{refused}");
    let mut late = site.world.post("Late", "late");
    late.language = tag("nb");
    late.parent_id = Some(parent);
    assert!(site.creating(late, None).await.is_err());

    let top = new_term("top").await;
    let mut low = site.term("category", "low");
    low.parent_id = Some(top);
    let low = site.create_term(low).await;
    assert!(site.saving_term(low, nb_term).await.is_err());
    assert!(site.saving_term(top, nb_term).await.is_err());

    // Two people again.
    for move_first in [true, false] {
        let name = if move_first { "six" } else { "seven" };
        let (above, below) = (new(name).await, new(&format!("{name}-below")).await);
        let moves = site.saving(below, |post| post.parent_id = Some(above)).await.unwrap();
        let change = site.saving(above, nb).await.unwrap();
        let (first, second) = if move_first {
            (&moves, &change)
        } else {
            (&change, &moves)
        };
        assert!(is_conflict(&site.only_the_first(first, second).await));
    }
}

/// Entries from before the rule stay as they are, and can be edited in every other way.
pub async fn entries_from_before_the_rule_about_languages_stay<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.speak(&["nb"]).await;
    site.sort_by("category", true).await;
    let parent = site.create(site.world.post("Parent", "parent")).await.0.id;
    let old = site.create_term(site.term("category", "old")).await;
    let other = site.create_term(site.term("category", "other")).await;
    // A Norwegian post under an English one, with English terms.
    let mut post = site.world.post("Post", "post");
    post.language = tag("nb");
    post.parent_id = Some(parent);
    let mut below = site.term("category", "below");
    below.language = tag("nb");
    below.parent_id = Some(old);
    let changes = site.world.changes(|builder| {
        builder.insert(post.to_record())?;
        builder.insert(below.to_record())?;
        for (position, term) in [(0, old), (1, other)] {
            let row = Record::new(Kind::TermRelationship, site.world.id())
                .with("term_id", Scalar::Id(term))
                .with("object_kind", Scalar::Text("post".into()))
                .with("object_id", Scalar::Id(post.id))
                .with("position", Scalar::Int(position));
            builder.insert(row)?;
        }
        Ok(())
    });
    apply(storage, &changes).await;

    for status in [PostStatus::Publish, PostStatus::Trash, PostStatus::Draft] {
        let edit = site.saving(post.id, |post| {
            post.title = "Edited".into();
            post.status = status;
        });
        apply(storage, &edit.await.unwrap()).await;
    }
    apply(
        storage,
        &site.saving(parent, |post| post.slug = "p".into()).await.unwrap(),
    )
    .await;
    for id in [old, below.id] {
        apply(
            storage,
            &site.saving_term(id, |term| term.name = "Edited".into()).await.unwrap(),
        )
        .await;
    }
    apply(storage, &site.setting_terms(post.id, &[other, old]).await.unwrap()).await;
    apply(storage, &site.setting_terms(post.id, &[old]).await.unwrap()).await;
    assert_eq!(site.post(post.id).await.0.parent_id, Some(parent));
    assert_eq!(term::of(storage, Kind::Post, post.id).await.unwrap().len(), 1);
    assert!(
        site.setting_terms(post.id, &[old, other]).await.is_err(),
        "it was taken off"
    );

    // A change of language that puts things right is what the rule is for.
    apply(
        storage,
        &site.saving(post.id, |post| post.language = tag("en")).await.unwrap(),
    )
    .await;
    apply(
        storage,
        &site
            .saving_term(below.id, |term| term.language = tag("en"))
            .await
            .unwrap(),
    )
    .await;
}

/// The newest posts of a term, page by page. This is what a category page shows.
pub async fn the_posts_of_a_term_are_listed_in_order<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.sort_by("tag", false).await;
    let sour = site.create_term(site.term("tag", "sour")).await;
    let dark = site.create_term(site.term("tag", "dark")).await;
    let mut expected = Vec::new();
    for number in 0..12_i64 {
        let mut post = site.world.post("Bread", &format!("bread-{number}"));
        if number != 5 {
            post.status = PostStatus::Publish;
            // Two at a time are published at the same moment.
            post.published_at = Some(Timestamp::from_unix_millis(1_766_275_200_000 + number / 2 * 1_000));
        }
        let (post, _) = site.create(post).await;
        let terms = match number % 3 {
            0 => vec![sour],
            1 => vec![sour, dark],
            _ => vec![],
        };
        if !terms.is_empty() {
            apply(storage, &site.setting_terms(post.id, &terms).await.unwrap()).await;
            expected.push((post.published_at, post.id));
        }
    }
    // Newest first, and of two at the same moment the one made last.
    expected.sort();
    let expected: Vec<Id> = expected.into_iter().rev().map(|(_, id)| id).collect();

    let query = |terms: &[Id]| {
        Query::new(Kind::Post)
            .column_eq("status", Scalar::Text("publish".into()))
            .filter(Filter::IsNotNull(Target::Column("published_at".into())))
            .filter(Filter::HasTerm(terms.to_vec()))
            .order_by("published_at", true)
            .limit(3)
    };
    let list = async |terms: &[Id]| {
        let mut found = Vec::new();
        let mut query = query(terms);
        loop {
            let page = storage.query(&query).await.unwrap();
            found.extend(page.records.iter().map(|record| record.id));
            match page.next {
                Some(next) => query = query.after(next),
                None => return found,
            }
        }
    };
    assert_eq!(list(&[sour]).await, expected);
    assert_eq!(list(&[sour, dark]).await, expected, "each post once");
    assert_eq!(list(&[dark]).await.len(), 4);
    assert!(list(&[]).await.is_empty());
    assert!(list(&[site.world.id()]).await.is_empty());
}

/// Terms move around at random. Whatever is accepted leaves a tree, and what is refused changes nothing.
pub async fn any_series_of_moves_leaves_a_tree<S: Storage>(storage: &S) {
    let site = Site::start(storage).await;
    site.sort_by("category", true).await;
    let mut ids = Vec::new();
    for number in 0..7 {
        ids.push(site.create_term(site.term("category", &format!("t{number}"))).await);
    }
    let (mut moved, mut refused, mut conflicts) = (0, 0, 0);
    for step in 0..150 {
        // Two people read the same tree, and each moves something.
        let mut pair = Vec::new();
        for _ in 0..2 {
            let (id, parent) = (ids[site.pick(ids.len())], ids[site.pick(ids.len())]);
            let parent = (site.pick(5) > 0).then_some(parent);
            match site.saving_term(id, |term| term.parent_id = parent).await {
                Ok(changes) if changes.is_empty() => {}
                Ok(changes) => pair.push(changes),
                Err(Error::Invalid(_)) => refused += 1,
                Err(error) => panic!("step {step}: {error}"),
            }
        }
        for changes in pair {
            match storage.apply(&changes).await {
                Ok(_) => moved += 1,
                Err(Error::Conflict { .. }) => conflicts += 1,
                Err(error) => panic!("step {step}: {error}"),
            }
        }
        let mut parents = BTreeMap::new();
        for id in &ids {
            parents.insert(*id, site.get_term(*id).await.0.parent_id);
        }
        for id in &ids {
            let mut above = parents[id];
            for _ in 0..ids.len() {
                above = above.and_then(|above| parents[&above]);
            }
            assert_eq!(above, None, "step {step}: {id} is in a circle");
        }
    }
    assert!(
        moved > 40 && refused > 20 && conflicts > 5,
        "{moved} {refused} {conflicts}"
    );
    let log = storage.changes_after(Seq::START, 1_000).await.unwrap();
    let moves = log.iter().filter(|change| change.event.fields == ["parent_id"]);
    assert_eq!(moves.count(), moved);
    let top = Query::new(Kind::Term).filter(Filter::Compare {
        target: Target::Column("taxonomy".into()),
        comparison: Comparison::Eq,
        value: Scalar::Text("category".into()),
    });
    assert_eq!(storage.query(&top).await.unwrap().records.len(), ids.len());
}
