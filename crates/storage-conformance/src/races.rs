//! Pairs of changesets that can't both be written, for an adapter's tests to write at the same time
//! (record 0004, decision 31). Each pair is built before either is written, as by two people.

use componentor_core::content::{FieldGroup, Post, PostStatus, field_group, post};
use componentor_core::ports::Storage;
use componentor_core::schema::{Field, FieldType, Location};
use componentor_core::{ChangeSet, Id};
use serde_json::json;

use crate::languages::{Site, tag};

/// A site to race on. Each pair uses new posts, so a test can repeat it.
#[allow(missing_debug_implementations)] // A storage needn't have one.
pub struct Races<'a, S> {
    site: Site<'a, S>,
}

impl<'a, S: Storage> Races<'a, S> {
    /// A new site on an empty database, with four languages and a shared price.
    pub async fn start(storage: &'a S) -> Self {
        let site = Site::start(storage).await;
        site.speak(&["nb", "de", "fr"]).await;
        site.share(&["price"]).await;
        site.sort_by("category", true).await;
        Self { site }
    }

    async fn original(&self, slug: &str) -> Post {
        let mut original = self.site.world.post(slug, slug);
        original.fields.insert("price".into(), json!(0));
        self.site.create(original).await.0
    }

    /// Two new posts with the same slug, without a parent.
    pub async fn same_slug(&self, slug: &str) -> [ChangeSet; 2] {
        [self.new_post(slug).await, self.new_post(slug).await]
    }

    /// The same, in changesets that only write the post, as sync does. Nothing else that both of them
    /// read or lock can make them wait for each other.
    pub fn same_slug_in_plain_writes(&self, slug: &str) -> [ChangeSet; 2] {
        [(); 2].map(|()| {
            let post = self.site.world.post(slug, slug).to_record();
            self.site.world.changes(|builder| builder.insert(post).map(|_| ()))
        })
    }

    async fn new_post(&self, slug: &str) -> ChangeSet {
        let post = self.site.world.post(slug, slug);
        self.site.creating(post, None).await.expect("the post is valid")
    }

    async fn translate(&self, original: &Post, language: &str) -> ChangeSet {
        let translation = self.site.translation(original, language).await;
        self.site
            .creating(translation, None)
            .await
            .expect("the translation is valid")
    }

    /// Two translations of one post into the same language.
    pub async fn same_language(&self, slug: &str) -> [ChangeSet; 2] {
        let original = self.original(slug).await;
        [
            self.translate(&original, "nb").await,
            self.translate(&original, "nb").await,
        ]
    }

    /// The price saved from two language versions of one post. Also gives their group.
    pub async fn shared_field(&self, slug: &str) -> ([ChangeSet; 2], Id) {
        let original = self.original(slug).await;
        let (other, _) = self.site.create(self.site.translation(&original, "nb").await).await;
        let changes = [self.price(original.id, 1).await, self.price(other.id, 2).await];
        (changes, original.translation_group)
    }

    /// The price saved while another language version is added. Also gives their group.
    pub async fn shared_field_and_new_language(&self, slug: &str) -> ([ChangeSet; 2], Id) {
        let original = self.original(slug).await;
        let changes = [self.price(original.id, 1).await, self.translate(&original, "de").await];
        (changes, original.translation_group)
    }

    async fn price(&self, id: Id, price: i64) -> ChangeSet {
        let save = self
            .site
            .saving(id, |post| drop(post.fields.insert("price".into(), json!(price))));
        save.await.expect("the price is valid")
    }

    /// Two terms at the top that each move under the other.
    pub async fn terms_under_each_other(&self, slug: &str) -> [ChangeSet; 2] {
        let one = self
            .site
            .create_term(self.site.term("category", &format!("{slug}-1")))
            .await;
        let two = self
            .site
            .create_term(self.site.term("category", &format!("{slug}-2")))
            .await;
        let under = async |id: Id, parent: Id| {
            let save = self.site.saving_term(id, |term| term.parent_id = Some(parent));
            save.await.expect("nobody has moved yet")
        };
        [under(one, two).await, under(two, one).await]
    }

    /// The same for two posts.
    pub async fn posts_under_each_other(&self, slug: &str) -> [ChangeSet; 2] {
        let one = self.original(&format!("{slug}-1")).await.id;
        let two = self.original(&format!("{slug}-2")).await.id;
        let under = async |id: Id, parent: Id| {
            let save = self.site.saving(id, |post| post.parent_id = Some(parent));
            save.await.expect("nobody has moved yet")
        };
        [under(one, two).await, under(two, one).await]
    }

    /// Two lists of terms for one post, which share no row.
    pub async fn lists_of_terms(&self, slug: &str) -> [ChangeSet; 2] {
        let post = self.original(slug).await.id;
        let one = self
            .site
            .create_term(self.site.term("category", &format!("{slug}-1")))
            .await;
        let two = self
            .site
            .create_term(self.site.term("category", &format!("{slug}-2")))
            .await;
        let set = async |term: Id| {
            let terms = [term];
            let set = self.site.setting_terms(post, &terms);
            set.await.expect("the terms are there")
        };
        [set(one).await, set(two).await]
    }

    /// A term that goes while another is made under it.
    pub async fn delete_and_new_child(&self, slug: &str) -> [ChangeSet; 2] {
        let parent = self.site.create_term(self.site.term("category", slug)).await;
        let mut child = self.site.term("category", slug);
        child.parent_id = Some(parent);
        let child = self.site.creating_term(child).await;
        let delete = self.site.deleting_term(parent).await;
        [
            child.expect("the parent is there"),
            delete.expect("nothing is under it"),
        ]
    }

    /// A post that changes language while it gets a term, and while another gets it as its parent, and a
    /// term that changes language while a post gets it.
    pub async fn languages_apart(&self, slug: &str) -> [[ChangeSet; 2]; 3] {
        let site = &self.site;
        let term = site.create_term(site.term("category", slug)).await;
        let post = self.original(slug).await.id;
        let below = self.original(&format!("{slug}-below")).await.id;
        let nb = || async {
            site.saving(post, |post| post.language = tag("nb"))
                .await
                .expect("it can change")
        };
        let give = || async {
            let terms = [term];
            let give = site.setting_terms(post, &terms);
            give.await.expect("they share a language")
        };
        let parent = post;
        let under = site.saving(below, |post| post.parent_id = Some(parent));
        let under = under.await.expect("they share a language");
        let term = site.saving_term(term, |term| term.language = tag("nb"));
        let term = term.await.expect("nobody has it");
        [[nb().await, give().await], [nb().await, under], [term, give().await]]
    }

    /// Two posts restored from the trash with one slug, which a third has by now.
    pub async fn restored(&self, slug: &str) -> [ChangeSet; 2] {
        let mut old = Vec::new();
        for _ in 0..2 {
            let id = self.original(slug).await.id;
            let trash = self.site.saving(id, |post| post.status = PostStatus::Trash).await;
            crate::apply(self.site.storage, &trash.expect("it can go")).await;
            old.push(id);
        }
        self.original(slug).await;
        let restore = async |id: Id| {
            let restore = self.site.saving(id, |post| post.status = PostStatus::Draft);
            restore.await.expect("there is a free slug")
        };
        [restore(old[0]).await, restore(old[1]).await]
    }

    /// Two field groups that give users a field with the same name.
    pub async fn same_field(&self, name: &str) -> [ChangeSet; 2] {
        let group = async |number: u8| {
            let mut group = FieldGroup::new(self.site.world.id(), &format!("{name}-{number}"), name);
            group.locations = vec![Location::Users];
            group.fields = vec![Field::new(name, FieldType::TrueFalse)];
            let mut builder = self.site.world.builder();
            let create = field_group::create(self.site.storage, &mut builder, group).await;
            create.expect("nobody has the field yet");
            builder.build()
        };
        [group(1).await, group(2).await]
    }

    /// Check that every version in `group` has the same price.
    pub async fn assert_one_price(&self, group: Id) {
        let versions = post::versions(self.site.storage, group)
            .await
            .expect("the versions load");
        let mut prices: Vec<_> = versions
            .iter()
            .map(|(post, _)| post.fields["price"].to_string())
            .collect();
        prices.dedup();
        assert_eq!(prices.len(), 1, "the versions of {group} disagree: {prices:?}");
    }
}
