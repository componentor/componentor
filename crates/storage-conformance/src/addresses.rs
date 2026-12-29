//! Old addresses lead to where something is now, and give nothing away (record 0016).

use componentor_core::Id;
use componentor_core::access::Caller;
use componentor_core::operations::{EntryView, NewEntry};
use componentor_core::page::Elements;
use componentor_core::ports::Storage;
use componentor_core::visitors::{At, Listed, Visitors};
use serde_json::{Value as Json, json};

use crate::languages::tag;
use crate::operations::{Meanwhile, Office};

/// Somebody who moves pages around, and what visitors find.
struct Mover<'a, S: Storage> {
    storage: &'a S,
    office: Office<'a, S>,
    ada: Caller,
}

impl<'a, S: Storage> Mover<'a, S> {
    async fn new(storage: &'a S) -> Self {
        let office = Office::open(storage).await;
        let ada = office.person("editor").await;
        Self { storage, office, ada }
    }

    async fn draft(&self, post_type: &str, slug: &str, parent: Option<Id>) -> EntryView {
        self.office.world().pass(1);
        let new = NewEntry {
            post_type: post_type.into(),
            title: format!("At first {slug}"),
            slug: slug.into(),
            parent,
            ..NewEntry::default()
        };
        self.office.content().create(&self.ada, &new).await.unwrap()
    }

    async fn publish(&self, id: Id) {
        self.office.world().pass(1);
        let now = self.office.get(&self.ada, id).await;
        let content = self.office.content();
        content.publish(&self.ada, id, now.version).await.unwrap();
    }

    async fn live(&self, post_type: &str, slug: &str, parent: Option<Id>) -> Id {
        let id = self.draft(post_type, slug, parent).await.id;
        self.publish(id).await;
        id
    }

    async fn edit(&self, id: Id, edit: Json) {
        self.office.world().pass(1);
        let now = self.office.get(&self.ada, id).await;
        self.office.edit(&self.ada, &now, json!([edit])).await.unwrap();
    }

    async fn rename(&self, id: Id, slug: &str) {
        self.edit(id, json!({ "do": "set_slug", "slug": slug })).await;
        self.publish(id).await;
    }

    async fn unpublish(&self, id: Id) {
        self.office.content().unpublish(&self.ada, id).await.unwrap();
    }

    async fn trash(&self, id: Id) {
        self.office.content().trash(&self.ada, id).await.unwrap();
    }

    async fn delete(&self, id: Id) {
        self.trash(id).await;
        self.office.content().delete(&self.ada, id).await.unwrap();
    }

    /// What each address gives: `page` when it's there, the other address when it moved, or `nothing`.
    async fn finds(&self, expected: &[(&str, &str)]) {
        let visitors = Visitors::new(self.storage, Elements::built_in())
            .await
            .unwrap()
            .unwrap();
        for (path, found) in expected {
            let parts: Vec<String> = path.split('/').skip(1).map(str::to_owned).collect();
            let what = match visitors.at(&parts).await {
                Ok(At::Entry(_)) => "page".to_owned(),
                Ok(At::Moved(to)) => to,
                Ok(At::Newest(_)) => "front".to_owned(),
                Err(_) => "nothing".to_owned(),
            };
            assert_eq!(what, *found, "{path}");
        }
    }

    async fn lines(&self, slugs: &[&str]) -> usize {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let left = self.storage.places_left("page", &tag("en"), &slugs).await.unwrap();
        left.len()
    }
}

/// However often something moves, each of its addresses leads right to the last one, and only while it's published.
pub async fn an_old_address_leads_to_the_new_one<S: Storage>(storage: &S) {
    let site = Mover::new(storage).await;
    let page = site.draft("page", "never", None).await.id;
    site.edit(page, json!({ "do": "set_slug", "slug": "one" })).await;
    site.publish(page).await;
    site.edit(page, json!({ "do": "set_slug", "slug": "two" })).await;
    site.finds(&[("/one", "page"), ("/two", "nothing")]).await;
    site.publish(page).await;
    site.rename(page, "three").await;
    site.finds(&[
        ("/never", "nothing"),
        ("/one", "/three"),
        ("/two", "/three"),
        ("/three", "page"),
    ])
    .await;
    // Back to where it was.
    site.rename(page, "one").await;
    site.finds(&[("/one", "page"), ("/two", "/one"), ("/three", "/one")])
        .await;

    // Another type has other addresses.
    let post = site.live("post", "one", None).await;
    site.rename(post, "news").await;
    site.finds(&[("/post/one", "/post/news"), ("/one", "page"), ("/post/two", "nothing")])
        .await;

    // Nothing leads to what nobody can see, and it leads there again when it's back, also under another name.
    site.unpublish(page).await;
    site.finds(&[("/one", "nothing"), ("/two", "nothing"), ("/three", "nothing")])
        .await;
    site.rename(page, "four").await;
    site.finds(&[("/one", "/four"), ("/two", "/four"), ("/three", "/four")])
        .await;
    site.trash(page).await;
    site.finds(&[("/one", "nothing"), ("/four", "nothing")]).await;
    site.office.content().delete(&site.ada, page).await.unwrap();
    site.finds(&[("/one", "nothing"), ("/four", "nothing"), ("/post/one", "/post/news")])
        .await;
    assert_eq!(site.lines(&["one", "two", "three", "four"]).await, 0);
}

/// An address is of whoever is there last, also when nobody can see that one any more.
pub async fn an_address_belongs_to_who_took_it<S: Storage>(storage: &S) {
    let site = Mover::new(storage).await;
    let old = site.live("page", "about", None).await;
    site.rename(old, "history").await;
    let new = site.draft("page", "about", None).await.id;
    site.finds(&[("/about", "/history")]).await;
    site.publish(new).await;
    site.finds(&[("/about", "page")]).await;
    site.unpublish(new).await;
    site.finds(&[("/about", "nothing")]).await;
    site.publish(new).await;
    site.rename(new, "us").await;
    site.finds(&[("/about", "/us"), ("/history", "page")]).await;
    site.delete(new).await;
    site.finds(&[("/about", "nothing"), ("/us", "nothing"), ("/history", "page")])
        .await;

    // One in the trash finds its address taken, and gets another. The one that has it keeps it.
    site.trash(old).await;
    let other = site.live("page", "history", None).await;
    site.office.content().restore(&site.ada, old).await.unwrap();
    site.publish(old).await;
    site.finds(&[("/history", "page"), ("/history-2", "page")]).await;
    site.rename(other, "past").await;
    site.finds(&[("/history", "/past"), ("/history-2", "page")]).await;
}

/// A page that moves takes one line, and everything under it is still found, however both moved.
pub async fn what_is_under_a_page_moves_with_it<S: Storage>(storage: &S) {
    let site = Mover::new(storage).await;
    let about = site.live("page", "about", None).await;
    let team = site.live("page", "team", Some(about)).await;
    let ada = site.live("page", "ada", Some(team)).await;
    site.rename(about, "us").await;
    site.finds(&[
        ("/about", "/us"),
        ("/about/team", "/us/team"),
        ("/about/team/ada", "/us/team/ada"),
        ("/about/ada", "nothing"),
        ("/team", "nothing"),
    ])
    .await;
    assert_eq!(site.lines(&["about", "team", "ada"]).await, 1);
    site.rename(team, "people").await;
    site.edit(ada, json!({ "do": "set_parent", "parent": null })).await;
    site.publish(ada).await;
    site.finds(&[
        ("/about/team", "/us/people"),
        ("/us/team", "/us/people"),
        ("/about/team/ada", "/ada"),
        ("/us/people/ada", "/ada"),
    ])
    .await;

    // Somebody else's page at the old address of the upper one doesn't take away what was under that.
    let new = site.live("page", "about", None).await;
    site.finds(&[("/about", "page"), ("/about/team", "/us/people")]).await;
    let theirs = site.live("page", "team", Some(new)).await;
    site.finds(&[("/about/team", "page")]).await;
    site.unpublish(theirs).await;
    site.finds(&[("/about/team", "nothing"), ("/us/team", "/us/people")])
        .await;

    // What was above it is gone for good, and links to it still work. When it goes too, nothing is left.
    site.delete(team).await;
    site.finds(&[
        ("/us/people", "nothing"),
        ("/us/people/ada", "/ada"),
        ("/about/team/ada", "/ada"),
    ])
    .await;
    site.delete(ada).await;
    assert_eq!(site.lines(&["team", "people", "ada"]).await, 0);
    site.finds(&[("/us", "page"), ("/us/people/ada", "nothing")]).await;
}

/// Each language version has its own addresses.
pub async fn an_old_address_stays_in_its_language<S: Storage>(storage: &S) {
    let site = Mover::new(storage).await;
    site.office.site.speak(&["nb"]).await;
    let english = site.live("page", "bread", None).await;
    let new = NewEntry {
        post_type: "page".into(),
        title: "Brød".into(),
        slug: "bread".into(),
        language: Some(tag("nb")),
        translation_of: Some(english),
        ..NewEntry::default()
    };
    let norwegian = site.office.content().create(&site.ada, &new).await.unwrap().id;
    site.publish(norwegian).await;
    site.rename(norwegian, "brød").await;
    site.finds(&[("/bread", "page"), ("/nb/bread", "/nb/brød"), ("/brød", "nothing")])
        .await;
    site.rename(english, "loaf").await;
    site.finds(&[("/bread", "/loaf"), ("/nb/bread", "/nb/brød"), ("/nb/loaf", "nothing")])
        .await;
}

/// Every published address once, with its other languages, and nothing that somebody keeps out. However many there are, a
/// part takes the same few queries.
pub async fn what_is_published_is_listed<S: Storage>(storage: &S) {
    let site = Mover::new(storage).await;
    site.office.site.speak(&["nb"]).await;
    let about = site.live("page", "about", None).await;
    site.live("page", "team", Some(about)).await;
    let post = site.live("post", "bread", None).await;
    let secret = site.live("post", "secret", None).await;
    site.draft("post", "draft", None).await;
    let new = NewEntry {
        post_type: "post".into(),
        title: "Brød".into(),
        language: Some(tag("nb")),
        translation_of: Some(post),
        ..NewEntry::default()
    };
    let norwegian = site.office.content().create(&site.ada, &new).await.unwrap().id;
    site.publish(norwegian).await;

    let hide = json!({ "do": "set_field", "field": "search_hidden", "value": true });
    let counting = Meanwhile::new(storage, async {});
    let visitors = Visitors::new(&counting, Elements::built_in()).await.unwrap().unwrap();
    let everything = async || {
        let mut all = Vec::new();
        for group in visitors
            .list_part(visitors.list_parts().await.unwrap()[0], None)
            .await
            .unwrap()
        {
            all.push(group.into_iter().map(|one| one.address).collect::<Vec<_>>().join(" "));
        }
        all.sort();
        all
    };
    let all = ["/about", "/about/team", "/post/bread /nb/post/brød", "/post/secret"];
    assert_eq!(everything().await, all);
    let starts = visitors.list_parts().await.unwrap();
    counting.whole_posts();
    counting.queries();
    visitors.list_part(starts[0], None).await.unwrap();
    // What is there, what is kept out, and the one level above.
    assert_eq!((counting.queries(), counting.whole_posts()), (3, 0));

    // It counts when it's published, like everything else.
    site.edit(secret, hide.clone()).await;
    assert_eq!(everything().await, all);
    site.publish(secret).await;
    assert_eq!(everything().await, all[..3]);
    let other = visitors
        .versions(&site.office.get(&site.ada, post).await.post)
        .await
        .unwrap();
    assert!(!other[0].is_hidden);
    site.edit(norwegian, hide).await;
    site.publish(norwegian).await;
    let other = visitors
        .versions(&site.office.get(&site.ada, post).await.post)
        .await
        .unwrap();
    assert!(other[0].is_hidden);
    assert_eq!(everything().await, ["/about", "/about/team", "/post/bread"]);

    let listing = visitors.listing(&tag("en")).await.unwrap();
    let addresses = |all: Vec<Listed>| all.into_iter().map(|one| one.address).collect::<Vec<_>>();
    assert_eq!(addresses(listing.pages), ["/about", "/about/team"]);
    assert_eq!(addresses(listing.others), ["/post/bread"]);
    assert_eq!(visitors.lists().await.unwrap().len(), 2);

    // Parts of two each start where the third and the fifth are, and never in the middle of a group.
    let starts = storage.published_parts(2).await.unwrap();
    let mut found = 0;
    for (index, from) in starts.iter().enumerate() {
        let part = visitors.list_part(*from, starts.get(index + 1).copied()).await.unwrap();
        found += part.len();
    }
    assert_eq!((found, starts.len() > 1), (3, true));
}
