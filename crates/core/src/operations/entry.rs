//! An entry with its working copy: loading both, and writing both back in one changeset.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{Map, Value as Json, json};

use super::body::Body;
use super::objections::{Live, Planned, Proposal};
use super::{Content, Host, past};
use crate::access::{Access, Action, Caller, PictureSubject, Subject};
use crate::changeset::conflict;
use crate::content::{
    Draft, MayEdit, Post, PostStatus, Relation, all as all_of, design, draft, fields, icon_set, media, post,
};
use crate::page::{Icons, Look, Pictures};
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::schema::{Fields, Location, rich_text};
use crate::visitors;
use crate::{Actor, ChangeSet, ChangeSetBuilder, Error, Guard, Hlc, Id, Operation, Result, RevisionInfo, Write};

/// A version of an entry: the number of the live entry, and that of its working copy if it has one. As text
/// it's `3` or `3.7`. Callers send back what they got, and needn't understand it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub(super) live: u64,
    pub(super) draft: Option<u64>,
}

impl Version {
    /// Whether there is a working copy that isn't live.
    pub(super) const fn has_draft(self) -> bool {
        self.draft.is_some()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.live)?;
        self.draft.map_or(Ok(()), |draft| write!(f, ".{draft}"))
    }
}

impl FromStr for Version {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let number = |text: &str| {
            let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
            digits
                .then(|| text.parse::<u64>().ok())
                .flatten()
                .filter(|number| *number > 0)
        };
        let (live, draft) = match text.split_once('.') {
            None => (number(text), Some(None)),
            Some((live, draft)) => (number(live), number(draft).map(Some)),
        };
        match (live, draft) {
            (Some(live), Some(draft)) => Ok(Self { live, draft }),
            _ => Err(Error::Invalid(format!(
                "{:?} isn't a version. Send the `version` that came with the entry when you read it",
                text.chars().take(40).collect::<String>()
            ))),
        }
    }
}

/// An entry as people work with it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct State {
    /// The live entry.
    pub post: Arc<Post>,
    /// The working copy. The same as the live entry when there is none.
    pub body: Body,
}

/// A [`State`] with the rows it came from.
#[derive(Debug, Clone)]
pub(super) struct Loaded {
    pub state: State,
    pub version: Version,
    pub post_record: Record,
    pub draft_record: Option<Record>,
}

impl Loaded {
    pub fn subject(&self) -> Subject {
        subject(&self.state.post)
    }

    /// The newest clock on the entry. The next change must have a higher one.
    fn clock(&self) -> Option<Hlc> {
        let draft = self.draft_record.iter().flat_map(|record| record.clocks.values());
        self.post_record.clocks.values().chain(draft).copied().max()
    }
}

pub(super) fn subject(post: &Post) -> Subject {
    Subject {
        id: Some(post.id),
        post_type: post.post_type.clone(),
        status: post.status,
        author: post.author_id,
    }
}

/// What to write, and how.
pub(super) struct Writing<'a> {
    pub before: &'a Loaded,
    pub after: State,
    /// What history calls it.
    pub action: &'a str,
    /// Whether the values were stored before, as when something is undone, so that they don't have to fit
    /// today's fields.
    pub known: bool,
    /// Whether it takes the place of the working copy's last revision.
    pub supersede: bool,
}

/// What reads show of an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryView {
    /// The entry's id.
    pub id: Id,
    /// The version that everything here belongs to.
    pub version: Version,
    /// The live entry. Its title, slug, parent and fields can differ from the ones below.
    pub post: Post,
    /// Whether this is the working copy. Otherwise it's what visitors see, because the caller asked for that or may not
    /// see more.
    pub working_copy: bool,
    /// Whether the working copy says something else than the live entry. Never when the caller may not see it.
    pub unpublished_changes: bool,
    /// The title.
    pub title: String,
    /// The slug.
    pub slug: String,
    /// The parent.
    pub parent: Option<Id>,
    /// The field values that may be sent, without the page.
    pub fields: Map<String, Json>,
    /// The names of the fields that hold something that can't be sent yet.
    pub withheld: Vec<String>,
    /// The page.
    pub page: crate::page::Page,
    /// The pictures on the page and in the fields, as they are now.
    pub pictures: Pictures,
    /// The icons of the site's own on the page, as they are now.
    pub icons: Icons,
    /// What the caller may do with the entry.
    pub allowed: Vec<Action>,
}

impl EntryView {
    /// The entry as JSON, with its whole page.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = self.head();
        json["icons"] = self.icons.to_json(self.working_copy, true);
        json["content"] = self.page.to_json();
        json
    }

    /// The entry as JSON, with an outline of its page: every element with its id and the start of its text.
    #[must_use]
    pub fn to_outline_json(&self) -> Json {
        let mut json = self.head();
        rich_text::as_words(&mut json["fields"]);
        json["outline"] = self.page.outline().iter().map(|item| item.to_json()).collect();
        json
    }

    /// The entry as JSON, with its page as [text](crate::page::Page::to_text), which says the id of each element.
    #[must_use]
    pub fn to_text_json(&self) -> Json {
        let mut json = self.head();
        rich_text::as_words(&mut json["fields"]);
        json["text"] = self.page.to_text(true).into();
        json
    }

    fn head(&self) -> Json {
        json!({
            "id": self.id.to_string(),
            "version": self.version.to_string(),
            "type": self.post.post_type,
            "status": self.post.status.as_str(),
            "language": self.post.language.as_str(),
            "translation_group": self.post.translation_group.to_string(),
            "author": self.post.author_id.map(|id| id.to_string()),
            "published_at": self.post.published_at.map(|at| at.unix_millis()),
            "working_copy": self.working_copy,
            "unpublished_changes": self.unpublished_changes,
            "title": self.title,
            "slug": self.slug,
            "parent": self.parent.map(|id| id.to_string()),
            "fields": self.fields,
            "withheld_fields": self.withheld,
            "start": visitors::description_of(&self.page),
            "pictures": self.pictures.to_json(self.working_copy),
            "icons": self.icons.to_json(self.working_copy, false),
            "reminders": self.page.reminders().iter().map(crate::page::Reminder::to_json).collect::<Json>(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        })
    }
}

/// How a working copy will look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The version it shows.
    pub version: Version,
    /// The language, for the page around it.
    pub language: String,
    /// The title, as text.
    pub title: String,
    /// The page as safe HTML. Each element has its id in `data-block`.
    pub html: String,
    /// What the elements on it look like, on top of the design of the site.
    pub css: String,
    /// The page as plain text.
    pub text: String,
}

impl Preview {
    /// The preview as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "version": self.version.to_string(),
            "language": self.language,
            "title": self.title,
            "html": self.html,
            "css": self.css,
            "text": self.text,
        })
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// One entry: its working copy, or what is live when the caller may not see that.
    ///
    /// Reading is open to whoever may read published entries. An entry the caller may not read at all gives
    /// the same error as one that doesn't exist, so nobody can find out which ids there are.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when there is no such entry for the caller.
    pub async fn get(&self, caller: &Caller, id: Id) -> Result<EntryView> {
        let access = self.access(caller).await?;
        let loaded = self.load(&access, id).await?;
        access.check(Action::Read, &loaded.subject())?;
        self.view(&access, &loaded).await
    }

    /// What visitors see of an entry, also for someone who may see its working copy.
    ///
    /// Its version is the one that is live. So an edit from there is refused, or says what it wrote over, when the
    /// working copy says something else in the same place.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when there is no such entry for the caller, and [`Error::Invalid`] when visitors
    /// see nothing of it.
    pub async fn live(&self, caller: &Caller, id: Id) -> Result<EntryView> {
        let access = self.access(caller).await?;
        let loaded = self.load(&access, id).await?;
        access.check(Action::Read, &loaded.subject())?;
        let status = loaded.state.post.status;
        if !is_public(status) {
            return Err(Error::Invalid(format!(
                "visitors see nothing of this: its status is `{status}`"
            )));
        }
        self.view_of(&access, &loaded, false).await
    }

    /// The working copy as it will look.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see it.
    pub async fn preview(&self, caller: &Caller, id: Id) -> Result<Preview> {
        let access = self.access(caller).await?;
        let loaded = self.load(&access, id).await?;
        access.check(Action::Preview, &loaded.subject())?;
        let body = &loaded.state.body;
        let used = body.page.pictures().map(|placed| placed.id);
        let pictures = media::with_ids(self.storage, used).await?;
        let icons = icon_set::shown_with(self.storage, body.page.own_icons()).await?;
        let (design, _) = design::load(self.storage).await?;
        let look = Look {
            ids: true,
            icons: &icons,
            styles: design.styles(),
            language: loaded.state.post.language.as_str(),
            ..Look::plain(&pictures)
        };
        let rendered = body.page.render(&look);
        Ok(Preview {
            version: loaded.version,
            language: loaded.state.post.language.as_str().to_owned(),
            title: body.title.clone(),
            html: rendered.html,
            css: rendered.css,
            text: body.page.to_plain_text(),
        })
    }

    /// The entry with its working copy. One that `access` may not even read isn't found.
    pub(super) async fn load(&self, access: &Access, id: Id) -> Result<Loaded> {
        let loaded = self.load_any(id).await?.ok_or(Error::NotFound)?;
        // Someone who isn't active, or an AI tool without permission to read, is told so instead. That says
        // nothing about the entry.
        if access.check(Action::Find, &loaded.subject()).is_ok()
            && access.check(Action::Read, &loaded.subject()).is_err()
        {
            return Err(Error::NotFound);
        }
        Ok(loaded)
    }

    pub(super) async fn load_any(&self, id: Id) -> Result<Option<Loaded>> {
        // The draft first: a working copy is only written while its entry is as it was, so an entry that is read
        // later is the one it belongs to, or a newer one.
        let draft_record = self.storage.load(Kind::Draft, id).await?;
        let Some((post, post_record)) = post::load(self.storage, id).await? else {
            return Ok(None);
        };
        let body = match &draft_record {
            None => Body::of_post(&post, &self.elements)?,
            Some(record) => {
                let draft = Draft::from_record(record)?;
                past::rebased(self.storage, &self.elements, &draft, &post, post_record.version).await?
            }
        };
        Ok(Some(Loaded {
            version: Version {
                live: post_record.version,
                draft: draft_record.as_ref().map(|record| record.version),
            },
            state: State {
                post: post.into(),
                body,
            },
            post_record,
            draft_record,
        }))
    }

    pub(super) async fn view(&self, access: &Access, loaded: &Loaded) -> Result<EntryView> {
        self.view_of(access, loaded, true).await
    }

    /// The working copy if it's `wanted` and the caller may see it. Otherwise what is live.
    async fn view_of(&self, access: &Access, loaded: &Loaded, wanted: bool) -> Result<EntryView> {
        let subject = loaded.subject();
        let post = &loaded.state.post;
        let live = Body::of_post(post, &self.elements)?;
        let may_see_changes = access.check(Action::History, &subject).is_ok();
        let working_copy = wanted && may_see_changes;
        let body = if working_copy { &loaded.state.body } else { &live };
        let schema = fields::of(self.storage, &Location::PostType(post.post_type.clone())).await?;
        let (fields, withheld) = fields::that_may_be_sent(&schema, &body.fields);
        let pictures = media::with_ids(self.storage, body.pictures(&schema)).await?;
        let icons = icon_set::shown_with(self.storage, body.page.own_icons()).await?;
        Ok(EntryView {
            id: post.id,
            version: Version {
                draft: loaded.version.draft.filter(|_| working_copy),
                ..loaded.version
            },
            post: Post::clone(post),
            working_copy,
            unpublished_changes: may_see_changes && loaded.state.body != live,
            title: body.title.clone(),
            slug: body.slug.clone(),
            parent: body.parent,
            fields,
            withheld,
            page: body.page.clone(),
            pictures,
            icons,
            allowed: access.allowed(&subject),
        })
    }

    /// A changeset by `actor`, after everything on the entries it's about.
    pub(super) fn builder(&self, actor: Actor, after: &[&Loaded]) -> Result<ChangeSetBuilder<'_, H, H>> {
        let hlc = self.host.tick(after.iter().filter_map(|loaded| loaded.clock()).max())?;
        ChangeSet::builder(self.host, self.host, hlc, actor, self.host.origin())
    }

    /// Write one entry, and return it as it is then. Writes nothing when nothing differs.
    pub(super) async fn write(&self, access: &Access, writing: Writing<'_>) -> Result<Loaded> {
        let mut builder = self.builder(access.actor(), &[writing.before])?;
        let written = self.stage(access, &mut builder, writing).await?;
        self.storage.apply(&builder.build()).await?;
        Ok(written)
    }

    /// Whether nobody else objects to what becomes of these. They're `other` ones than what somebody is changing when a
    /// shared field changes them too.
    async fn ask_others(&self, access: &Access, planned: Planned, posts: &[&Post], other: bool) -> Result<()> {
        let bodies = posts.iter().map(|post| Body::of_post(post, &self.elements));
        let bodies = bodies.collect::<Result<Vec<_>>>()?;
        let entries: Vec<_> = posts
            .iter()
            .copied()
            .zip(bodies.iter().map(|body| &body.page))
            .collect();
        let proposal = Proposal {
            planned,
            entries: &entries,
            other,
            person: access.user(),
        };
        let objections = self.host.objections(&proposal).await?;
        if objections.is_empty() {
            Ok(())
        } else {
            Err(Error::Stopped(objections))
        }
    }

    /// Let others write what they keep about an entry, when something of it that is live changes. `builder` has all of that,
    /// also in other languages.
    async fn write_beside(&self, access: &Access, builder: &mut ChangeSetBuilder<'_, H, H>, post: &Post) -> Result<()> {
        if !self.host.is_kept_beside(&post.post_type).await? {
            return Ok(());
        }
        let group = post.translation_group;
        let all = Query::new(Kind::Post).column_eq("translation_group", Scalar::Id(group));
        let before = all_of(self.storage, all.clone()).await?;
        let mut after = before.clone();
        for write in builder.writes() {
            if let Some(record) = after.iter_mut().find(|record| record.id == write.record.id) {
                record.clone_from(&write.record);
            }
        }
        // Nobody else puts a language live or takes one off meanwhile.
        builder.require(Guard::still(all, &after, conflict(Kind::Post, post.id)))?;
        let live = |records: &[Record]| {
            let posts = records.iter().map(Post::from_record);
            let posts = posts.filter(|post| post.as_ref().is_ok_and(|post| post.status.is_live()) || post.is_err());
            posts.collect::<Result<Vec<_>>>()
        };
        let live = Live {
            group,
            post_type: &post.post_type,
            before: &live(&before)?,
            after: &live(&after)?,
            person: access.user(),
        };
        for beside in self.host.beside(&live).await? {
            builder.beside(beside);
        }
        Ok(())
    }

    /// Add what differs to `builder`.
    pub(super) async fn stage(
        &self,
        access: &Access,
        builder: &mut ChangeSetBuilder<'_, H, H>,
        writing: Writing<'_>,
    ) -> Result<Loaded> {
        let Writing {
            before,
            after,
            action,
            known,
            supersede,
        } = writing;
        let id = before.state.post.id;
        if after == before.state {
            return Ok(before.clone());
        }
        if let Some(planned) = Planned::of(&before.state.post, &after.post) {
            self.ask_others(access, planned, &[&after.post], false).await?;
        }
        builder.does(id, action);
        let live_before = Body::of_post(&before.state.post, &self.elements)?;
        let mut saved = Arc::clone(&after.post);
        if after.post != before.state.post {
            // Every operation has checked its own permission, and languages have no permissions yet.
            let may = MayEdit::EveryLanguage;
            let already = builder.writes().len();
            saved = post::save(self.storage, builder, &may, &before.post_record, &after.post, None)
                .await?
                .into();
            let others = check_others(access, id, &builder.writes()[already..])?;
            let live: Vec<_> = others.iter().filter(|post| post.status.is_live()).collect();
            if !live.is_empty() {
                self.ask_others(access, Planned::Publish, &live, true).await?;
            }
            if before.state.post.status.is_live() || saved.status.is_live() {
                self.write_beside(access, builder, &saved).await?;
            }
        }
        let find = |kind: Kind, builder: &ChangeSetBuilder<'_, H, H>| {
            let mut writes = builder.writes().iter();
            writes
                .find(|write| (write.record.kind, write.record.id) == (kind, id))
                .map(|write| write.record.clone())
        };
        let post_record = match find(Kind::Post, builder) {
            Some(record) => record,
            None => {
                builder.require(Guard::unchanged(&before.post_record))?;
                before.post_record.clone()
            }
        };

        let live = Body::of_post(&saved, &self.elements)?;
        let mut body = after.body;
        // Restoring an entry can give it another slug, and then the working copy that had the old one follows.
        if saved.slug != after.post.slug && body.slug == after.post.slug {
            body.slug.clone_from(&saved.slug);
        }
        let mut draft_record = before.draft_record.clone();
        if body == live {
            // A working copy that says the same as the entry is none.
            if let Some(record) = draft_record.take() {
                draft::delete(self.storage, builder, &record).await?;
            }
        } else if draft_record.is_none() || body != before.state.body || live != live_before {
            let last = match &draft_record {
                Some(record) => record.version,
                None => {
                    let history = self.storage.history(Kind::Draft, id).await?;
                    history.last().map_or(0, |last: &RevisionInfo| last.number)
                }
            };
            let checked = if known { &body } else { &before.state.body };
            let draft = Draft {
                id,
                base_version: post_record.version,
                title: body.title.clone(),
                slug: body.slug.clone(),
                parent_id: body.parent,
                fields: body.stored_fields(),
            };
            let known = checked.stored_fields();
            let draft = draft::put(
                self.storage,
                builder,
                &saved,
                draft_record.as_ref(),
                last,
                &known,
                draft,
            )
            .await?;
            // Checking brings values into one form.
            body = Body::of_draft(&draft, None, &live)?;
            if supersede && draft_record.is_some() && find(Kind::Draft, builder).is_some() {
                builder.supersede(Kind::Draft, id, last);
            }
            if let Some(record) = find(Kind::Draft, builder) {
                draft_record = Some(record);
            }
        }
        self.check_what_is_used(access, builder, id).await?;
        Ok(Loaded {
            version: Version {
                live: post_record.version,
                draft: draft_record.as_ref().map(|record| record.version),
            },
            state: State { post: saved, body },
            post_record,
            draft_record,
        })
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// Whoever puts a picture in an entry that didn't have it must be allowed to use pictures (record 0009, decision 9), and
    /// so with an icon of the site's own (record 0014, decision 9). `builder` holds all that is written of the entry `id`.
    pub(super) async fn check_what_is_used(
        &self,
        access: &Access,
        builder: &ChangeSetBuilder<'_, H, H>,
        id: Id,
    ) -> Result<()> {
        let mut new = BTreeSet::new();
        for write in builder.writes() {
            if write.record.kind == Kind::Relation && write.operation == Operation::Insert {
                let relation = Relation::from_record(&write.record)?;
                if relation.from_id == id && may_use(access, relation.to_kind, None).is_err() {
                    new.insert((relation.to_kind, relation.to_id));
                }
            }
        }
        for kind in [Kind::Media, Kind::Icon] {
            let mut new: BTreeSet<Id> = new.iter().filter(|new| new.0 == kind).map(|new| new.1).collect();
            if new.is_empty() {
                continue;
            }
            // A working copy has the id of its entry. So this finds what either of them has.
            let had = Query::new(Kind::Relation)
                .column_eq("from_id", Scalar::Id(id))
                .column_eq("to_kind", Scalar::Text(kind.as_str().into()))
                .filter(Filter::In {
                    target: Target::Column("to_id".into()),
                    values: new.iter().copied().map(Scalar::Id).collect(),
                })
                .limit(MAX_LIMIT);
            for row in self.storage.rows(&had, &["to_id"]).await? {
                row.id_in("to_id").map(|had| new.remove(&had));
            }
            if let Some(new) = new.pop_first() {
                may_use(access, kind, Some(new))?;
            }
        }
        Ok(())
    }

    /// `body` without the pictures that are gone for good. Nobody can bring those back, so nothing new points at them.
    pub(super) async fn without_what_is_gone(&self, post_type: &str, mut body: Body) -> Result<Body> {
        let schema: Fields = fields::of(self.storage, &Location::PostType(post_type.to_owned())).await?;
        let pictures = media::with_ids(self.storage, body.pictures(&schema)).await?;
        body.lose_pictures(&pictures.gone().collect(), &schema);
        Ok(body)
    }
}

/// Whether the caller may put what is of `kind` in an entry, as far as that has rules of its own.
fn may_use(access: &Access, kind: Kind, id: Option<Id>) -> Result<()> {
    match kind {
        Kind::Media => access.check_picture(Action::UsePicture, PictureSubject { id, uploader: None }),
        Kind::Icon => access.check_icon(Action::UseIcon, id),
        _ => Ok(()),
    }
}

/// A value that is the same in every language changes in the other versions too. So whoever changes it must be
/// allowed to change those. Returns them, as they will be.
fn check_others(access: &Access, id: Id, writes: &[Write]) -> Result<Vec<Post>> {
    let mut others = Vec::new();
    for write in writes {
        if write.record.kind != Kind::Post || write.record.id == id {
            continue;
        }
        let post = Post::from_record(&write.record)?;
        let other = subject(&post);
        let action = if is_public(other.status) {
            Action::Publish
        } else {
            Action::Edit
        };
        if access.check(action, &other).is_err() {
            let why = "it changes values that are the same in every language, and you can't change them in all of them";
            return Err(access.refuse(action, &other, why.into()));
        }
        others.push(post);
    }
    Ok(others)
}

/// Whether visitors can see an entry with this status.
pub(super) const fn is_public(status: PostStatus) -> bool {
    matches!(status, PostStatus::Publish)
}
