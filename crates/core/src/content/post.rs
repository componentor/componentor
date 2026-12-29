//! Posts: every post type's rows (record 0002, decisions 4, 6 and 7).
//!
//! Each language version of a post is a post of its own, linked to the others by
//! [`Post::translation_group`] (record 0004, decisions 6 and 9). [`create`], [`save`] and [`delete`]
//! keep the versions in step, check the field values, and refuse a post that would end up under itself.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde_json::{Map, Value as Json};

use super::entry::{self, Entry};
use super::translation::Source;
use super::{MayEdit, Reader, draft, kept, optional_id, tag, term};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::schema::Location;
use crate::visitors;
use crate::{ChangeSetBuilder, Error, Holder, Id, LanguageTag, Left, Move, Place, Result, Timestamp};

/// A post's status, with the familiar names (record 0002, decision 6). Trash is a status; emptying the trash
/// deletes for real.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostStatus {
    /// Not published yet.
    Draft,
    /// Waiting for review.
    Pending,
    /// Published.
    Publish,
    /// Scheduled to publish at `published_at`.
    Future,
    /// Published, but visible only to users who may read private posts.
    Private,
    /// In the trash.
    Trash,
}

impl PostStatus {
    /// Every status.
    pub const ALL: [Self; 6] = [
        Self::Draft,
        Self::Pending,
        Self::Publish,
        Self::Future,
        Self::Private,
        Self::Trash,
    ];

    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Pending => "pending",
            Self::Publish => "publish",
            Self::Future => "future",
            Self::Private => "private",
            Self::Trash => "trash",
        }
    }

    /// Whether it's published in some way: for everyone, for some, or soon.
    #[must_use]
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Publish | Self::Private | Self::Future)
    }
}

impl fmt::Display for PostStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PostStatus {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or_else(|| Error::Invalid(format!("`{text}` is not a post status")))
    }
}

/// A post of any post type.
#[derive(Debug, Clone, PartialEq)]
pub struct Post {
    /// The post's id.
    pub id: Id,
    /// The post type's name, such as `post`, `page` or `recipe`.
    pub post_type: String,
    /// The status.
    pub status: PostStatus,
    /// The title.
    pub title: String,
    /// The URL slug, unique per post type, parent and language. Empty for none yet.
    pub slug: String,
    /// The parent post, for hierarchical post types.
    pub parent_id: Option<Id>,
    /// The author.
    pub author_id: Option<Id>,
    /// The position among its siblings.
    pub menu_order: i64,
    /// When it was or will be published.
    pub published_at: Option<Timestamp>,
    /// The typed field values, by field name. The main content is the field `content`.
    pub fields: Map<String, Json>,
    /// The language it's written in.
    pub language: LanguageTag,
    /// Shared by every language version of the same post. It has at most one post per language.
    pub translation_group: Id,
}

impl Post {
    /// A draft of `post_type` with a title and slug, no fields, and a translation group of its own.
    ///
    /// [`language::main`] gives the language when nobody chose one.
    #[must_use]
    pub fn draft(id: Id, language: &LanguageTag, post_type: &str, title: &str, slug: &str) -> Self {
        Self {
            id,
            post_type: post_type.to_owned(),
            status: PostStatus::Draft,
            title: title.to_owned(),
            slug: slug.to_owned(),
            parent_id: None,
            author_id: None,
            menu_order: 0,
            published_at: None,
            fields: Map::new(),
            language: language.clone(),
            // The post's own id is as unique as any, and every copy of the site works out the same.
            translation_group: id,
        }
    }

    /// The post as a new record, for [`ChangeSetBuilder::insert`](crate::ChangeSetBuilder::insert).
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Post, self.id))
    }

    /// Write this post's values into `record`, keeping its version, times and clocks, for
    /// [`ChangeSetBuilder::update`](crate::ChangeSetBuilder::update).
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        record
            .with("type", Scalar::Text(self.post_type.clone()))
            .with("status", Scalar::Text(self.status.as_str().to_owned()))
            .with("title", Scalar::Text(self.title.clone()))
            .with("slug", Scalar::Text(self.slug.clone()))
            .with("parent_id", optional_id(self.parent_id))
            .with("author_id", optional_id(self.author_id))
            .with("menu_order", Scalar::Int(self.menu_order))
            .with(
                "published_at",
                self.published_at.map_or(Scalar::Null, Scalar::Timestamp),
            )
            .with(FIELDS, Scalar::Json(Json::Object(self.fields.clone())))
            .with("language", tag(&self.language))
            .with("translation_group", Scalar::Id(self.translation_group))
    }

    /// Read a post from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid post.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Post)?;
        Ok(Self {
            id: record.id,
            post_type: read.text("type")?,
            status: read.text("status")?.parse()?,
            title: read.text("title")?,
            slug: read.text("slug")?,
            parent_id: read.optional_id("parent_id"),
            author_id: read.optional_id("author_id"),
            menu_order: read.int("menu_order")?,
            published_at: match record.get("published_at") {
                Some(Scalar::Timestamp(at)) => Some(*at),
                _ => None,
            },
            fields: record.fields().cloned().unwrap_or_default(),
            language: read.tag("language")?,
            translation_group: read.id("translation_group")?,
        })
    }
}

impl Entry for Post {
    const KIND: Kind = Kind::Post;

    fn from_record(record: &Record) -> Result<Self> {
        Self::from_record(record)
    }

    fn write_into(&self, record: Record) -> Record {
        self.write_into(record)
    }

    fn id(&self) -> Id {
        self.id
    }

    fn home(&self) -> Location {
        Location::PostType(self.post_type.clone())
    }

    fn language(&self) -> &LanguageTag {
        &self.language
    }

    fn group(&self) -> Id {
        self.translation_group
    }

    fn parent(&self) -> Option<Id> {
        self.parent_id
    }

    fn fields(&self) -> &Map<String, Json> {
        &self.fields
    }

    fn fields_mut(&mut self) -> &mut Map<String, Json> {
        &mut self.fields
    }

    fn is_complete(&self) -> bool {
        matches!(
            self.status,
            PostStatus::Publish | PostStatus::Future | PostStatus::Private
        )
    }

    fn is_trashed(&self) -> bool {
        self.status == PostStatus::Trash
    }
}

/// The post with `id`, with the record it came from (needed to update it), or `None`.
///
/// # Errors
///
/// Returns an error when storage fails or the stored row isn't a valid post.
pub async fn load<S: Storage>(storage: &S, id: Id) -> Result<Option<(Post, Record)>> {
    entry::load(storage, id).await
}

/// Every language version in `group`, with their records.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid post.
pub async fn versions<S: Storage>(storage: &S, group: Id) -> Result<Vec<(Post, Record)>> {
    entry::versions(storage, group).await
}

/// An empty draft of `original` in another language, for [`create`]. It sits under the parent's version
/// in that language, if there is one.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid post.
pub async fn translation_of<S: Storage>(storage: &S, original: &Post, id: Id, language: &LanguageTag) -> Result<Post> {
    let mut post = Post::draft(id, language, &original.post_type, "", "");
    post.translation_group = original.translation_group;
    post.menu_order = original.menu_order;
    post.parent_id = entry::parent_in::<Post, S>(storage, original.parent_id, language).await?;
    Ok(post)
}

/// `post` with its own slug if that is free where it is, or else with the first free number after it, such as
/// `about-2`.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn with_a_free_slug<S: Storage>(storage: &S, post: &Post) -> Result<Post> {
    // Something else can be at the address of a page that is under no other.
    let taken = if post.post_type == "page" && post.parent_id.is_none() {
        visitors::reserved(storage).await?
    } else {
        BTreeSet::new()
    };
    let record = entry::with_a_free_slug(storage, taken, post.to_record()).await?;
    Post::from_record(&record)
}

/// Create `post`, and return it as it will be stored. In a group with other versions it gets their values
/// of the fields that are the same in every language. `source` says what it was translated from, if it
/// was.
///
/// A second version in the same language, or a taken slug, fails with [`Error::Duplicate`] when the
/// changeset is applied.
///
/// # Errors
///
/// Returns [`Error::Fields`] when field values don't fit. Returns [`Error::Invalid`] when the post isn't
/// valid, the site doesn't have its language or its parent, or the group holds another post type. Returns
/// [`Error::NotAllowed`] when `may` doesn't include the language.
pub async fn create<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    post: Post,
    source: Option<&Source<'_>>,
) -> Result<Post> {
    let post = entry::create(storage, builder, may, post, source).await?;
    note_move(builder, None, &post)?;
    Ok(post)
}

/// Save `after` over `before`, the post as read. A changed field that is the same in every language
/// changes in every version, in the same changeset. `source` says what was translated, if anything.
///
/// Only values that change are checked. The others stay as they are, even when their field is gone.
///
/// Returns the post as it will be stored. Its slug can differ from the one in `after`: while a post is in
/// the trash, another can take its slug. When it's restored it then gets the first free one of `about-2`,
/// `about-3` and so on, so tell whoever restores it.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when `may` doesn't include the post's language, or every version's
/// language if a shared field changes. Returns [`Error::Fields`] when field values don't fit. Returns
/// [`Error::Invalid`] when the post isn't valid, moves to another group or under itself, or gets another
/// type than its other versions, or another language than its parent, its terms or what is under it.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
    after: &Post,
    source: Option<&Source<'_>>,
) -> Result<Post> {
    term::check_language(storage, builder, before, after).await?;
    let saved = entry::save(storage, builder, may, before, after, source).await?;
    note_move(builder, Some(&Post::from_record(before)?), &saved)?;
    Ok(saved)
}

/// Where it is on the site. Nowhere without a last part, and a template is around everything instead.
fn place_of(post: &Post) -> Option<Place> {
    (!post.slug.is_empty() && post.post_type != super::template::TYPE).then(|| Place {
        post_type: post.post_type.clone(),
        language: post.language.clone(),
        parent: post.parent_id,
        slug: post.slug.clone(),
    })
}

/// Say where visitors find a post from now on, if that changes, and what leads to it from before (record 0016).
fn note_move<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Post>,
    after: &Post,
) -> Result<()> {
    let (was, is) = (before.and_then(place_of), place_of(after));
    let moves = was != is;
    // Nobody has a link to what was never published.
    let known = before.filter(|post| moves && post.published_at.is_some());
    let leaves = match (known, was) {
        (Some(post), Some(place)) => Some(Left {
            id: builder.new_id()?,
            place,
            was: match post.status {
                PostStatus::Publish => Holder::Public,
                PostStatus::Trash => Holder::Trashed,
                _ => Holder::Hidden,
            },
        }),
        _ => None,
    };
    let is_new = moves || before.is_none_or(|post| post.status != PostStatus::Publish);
    let takes = is.filter(|_| is_new && after.status == PostStatus::Publish);
    if leaves.is_some() || takes.is_some() {
        builder.moves(Move {
            entry: after.id,
            leaves,
            takes,
        });
    }
    Ok(())
}

/// Delete a post for good, and with it its draft, what is kept in it, where its parts came from, which terms it had and what its fields
/// pointed at. Other language versions stay.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when `may` doesn't include the post's language, [`Error::Invalid`] when
/// other posts are under it, or an error when storage fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
) -> Result<()> {
    entry::delete::<Post, S, C, R>(storage, builder, may, before).await?;
    draft::forget(storage, builder, before.id).await?;
    kept::forget(storage, builder, before.id).await?;
    term::forget(storage, builder, Kind::Post, before.id).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Post, PostStatus};
    use crate::record::{Kind, Record, Scalar};
    use crate::{Error, Id, LanguageTag, Timestamp};

    fn nb() -> LanguageTag {
        "nb".parse().unwrap()
    }

    #[test]
    fn a_post_round_trips_through_its_record() {
        let id = Id::v7(Timestamp::from_unix_millis(1), [3; 10]).unwrap();
        let mut post = Post::draft(id, &nb(), "recipe", "Bread", "bread");
        post.status = PostStatus::Publish;
        post.parent_id = Some(id);
        post.published_at = Some(Timestamp::from_unix_millis(99));
        post.fields.insert("cook_minutes".into(), json!(45));

        let record = post.to_record();
        record.validate().unwrap();
        assert_eq!(Post::from_record(&record).unwrap(), post);
    }

    #[test]
    fn a_new_post_has_a_group_of_its_own() {
        let id = Id::from_bytes([3; 16]);
        assert_eq!(Post::draft(id, &nb(), "post", "", "").translation_group, id);
    }

    #[test]
    fn statuses_keep_their_stored_names() {
        let names: Vec<_> = PostStatus::ALL.iter().map(|status| status.as_str()).collect();
        assert_eq!(names, ["draft", "pending", "publish", "future", "private", "trash"]);
        assert!("published".parse::<PostStatus>().is_err());
    }

    #[test]
    fn a_record_of_another_kind_is_not_a_post() {
        let id = Id::v7(Timestamp::from_unix_millis(1), [3; 10]).unwrap();
        let record = Post::draft(id, &nb(), "post", "Bread", "bread").to_record();
        Post::from_record(&record).unwrap();

        let other_kind = Record {
            kind: Kind::User,
            ..record.clone()
        };
        assert_eq!(
            Post::from_record(&other_kind),
            Err(Error::Invalid("a user is not a post".into()))
        );
        let unknown_status = record.with("status", Scalar::Text("published".into()));
        assert!(Post::from_record(&unknown_status).is_err());
    }
}
