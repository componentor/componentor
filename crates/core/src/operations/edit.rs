//! Making and editing entries. Several people can edit one at once: changes to different parts are all kept,
//! and for the same part the last one wins (record 0006, decision 9).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::body::{Body, Clash, Overtaken, Part, overlaps};
use super::entry::{EntryView, Loaded, State, Version, Writing};
use super::past::Past;
use super::undo::QUIET_MILLIS;
use super::{Content, EntryEdit, Host, NewEntry, check_slug, until_written};
use crate::access::{Access, Action, Caller, Subject};
use crate::content::fields::{CONTENT, MAIN_PICTURE};
use crate::content::{MayEdit, Post, PostStatus, language, post, post_type};
use crate::page::{BlockId, Edit, Page, What, numbered};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Actor, Error, Id, Result, Timestamp};

/// The most edits in one call.
pub const MAX_EDITS: usize = 500;

/// What came of an edit.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedEntry {
    /// The entry after it. The next edit starts from its version.
    pub entry: EntryView,
    /// The ids of the elements that were inserted, one for each `insert`.
    pub inserted: Vec<BlockId>,
    /// The parts that were changed since the version the edit started from, and that this edit has now
    /// changed again. `theirs` is what they said. It's also in the history. The caller can be the one who
    /// changed them, in another window.
    pub overwritten: Vec<Clash>,
    /// The other parts that others changed since then. The editor hasn't seen them yet.
    pub changed_by_others: Vec<Part>,
}

impl EditedEntry {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "entry": self.entry.to_json(),
            "inserted": self.inserted.iter().map(|id| id.as_str()).collect::<Json>(),
            "overwritten": self.overwritten.iter().map(Clash::to_json).collect::<Json>(),
            "changed_by_others": self.changed_by_others.iter().map(Part::to_json).collect::<Json>(),
        })
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// Make an entry. It's a draft, whoever makes it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] or [`Error::Fields`] when
    /// something in it is wrong.
    pub async fn create(&self, caller: &Caller, new: &NewEntry) -> Result<EntryView> {
        let access = self.access(caller).await?;
        access.check(Action::Create, &Subject::of_type(&new.post_type))?;
        let ty = post_type::find(self.storage, &new.post_type).await?;
        check_slug(&new.slug)?;
        until_written!(self.try_create(&access, new, ty.hierarchical))
    }

    async fn try_create(&self, access: &Access, new: &NewEntry, hierarchical: bool) -> Result<EntryView> {
        let mut builder = self.builder(access.actor(), &[])?;
        let id = builder.new_id()?;
        let mut post = match new.translation_of {
            None => {
                let language = match &new.language {
                    Some(language) => language.clone(),
                    None => language::main(self.storage).await?,
                };
                Post::draft(id, &language, &new.post_type, "", "")
            }
            Some(original) => {
                let original = self.load(access, original).await?;
                // Its page is copied, so a tool that may only write would read it this way.
                access.check(Action::Read, &original.subject())?;
                let language = new
                    .language
                    .as_ref()
                    .ok_or_else(|| Error::Invalid("a translation needs a `language`".into()))?;
                let mut post = post::translation_of(self.storage, &original.state.post, id, language).await?;
                if post.post_type != new.post_type {
                    return Err(Error::Invalid(format!(
                        "the original is a `{}`, so its translation can't be a `{}`",
                        post.post_type, new.post_type
                    )));
                }
                let copy = self.view(access, &original).await?;
                let mut fields = copy.fields;
                fields.retain(|name, _| name == MAIN_PICTURE);
                let copy = Body {
                    fields,
                    page: copy.page,
                    ..Body::default()
                };
                let copy = self.without_what_is_gone(&post.post_type, copy).await?;
                post.fields.extend(copy.stored_fields());
                post
            }
        };
        post.title.clone_from(&new.title);
        post.slug.clone_from(&new.slug);
        post.author_id = Some(access.user());
        post.parent_id = new.parent.or(post.parent_id);
        check_parent(&post, post.parent_id, hierarchical)?;
        post.fields.extend(new.fields.clone());
        if let Some(content) = &new.content {
            let page = Page::from_new_json(content, self.host)?;
            post.fields.insert(CONTENT.into(), page.to_json());
        }
        self.check_free(&post, &post.slug).await?;
        builder.does(id, Action::Create.as_str());
        let post = post::create(self.storage, &mut builder, &MayEdit::EveryLanguage, post, None).await?;
        self.check_pictures(access, &builder, id).await?;
        let written = builder.writes().iter().find(|write| write.record.kind == Kind::Post);
        let post_record = written.map(|write| write.record.clone()).ok_or(Error::NotFound)?;
        self.storage.apply(&builder.build()).await?;
        let loaded = Loaded {
            version: Version { live: 1, draft: None },
            state: State {
                body: Body::of_post(&post)?,
                post: post.into(),
            },
            post_record,
            draft_record: None,
        };
        self.view(access, &loaded).await
    }

    /// Change the working copy of an entry. All the edits are done, or none.
    ///
    /// `from` is the version the caller had when they made the edits. The edits are done on the newest
    /// version, so what others changed elsewhere stays. If others changed the same parts since:
    ///
    /// - a person wins, and is told what they wrote over
    /// - an AI tool is refused, and gets both (record 0006, decision 16).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::Overtaken`] for an AI tool that would write
    /// over something newer, [`Error::Invalid`] or [`Error::Fields`] when an edit can't be done, and
    /// [`Error::ReadAgain`] when `from` is [too far behind](MOST_BEHIND).
    pub async fn edit(&self, caller: &Caller, id: Id, from: Version, edits: &[EntryEdit]) -> Result<EditedEntry> {
        if edits.is_empty() || edits.len() > MAX_EDITS {
            return Err(Error::Invalid(format!(
                "send 1 to {MAX_EDITS} edits at a time, not {}",
                edits.len()
            )));
        }
        until_written!(self.try_edit(caller, id, from, edits))
    }

    async fn try_edit(&self, caller: &Caller, id: Id, from: Version, edits: &[EntryEdit]) -> Result<EditedEntry> {
        let access = self.access(caller).await?;
        let before = self.load(&access, id).await?;
        access.check(Action::Edit, &before.subject())?;
        not_in_trash(&before)?;

        let now = &before.state.body;
        let others = if from == before.version {
            Others::default()
        } else {
            self.changed_since(&access, &before, from).await?
        };
        let (body, touched, inserted) = self.apply_edits(now, edits)?;
        let hierarchical = post_type::find(self.storage, &before.state.post.post_type)
            .await?
            .hierarchical;
        if body.parent != now.parent {
            check_parent(&before.state.post, body.parent, hierarchical)?;
        }
        if body.slug != now.slug || body.parent != now.parent {
            let mut post = Post::clone(&before.state.post);
            body.write_into(&mut post);
            self.check_free(&post, &body.slug).await?;
        }

        let (mut clashes, mut elsewhere) = (Vec::new(), Vec::new());
        for (part, by) in &others.parts {
            let over = others.written_over(&access, &touched, part, by);
            if over.is_empty() {
                elsewhere.push(part.clone());
            }
            for (part, by) in over {
                let clash = Clash {
                    theirs: now.value(&part),
                    yours: body.value(&part),
                    at: Some(by.1),
                    by: Some(by.0),
                    part,
                };
                // When both say the same, as when an answer got lost and the same is sent again, nothing is lost. An AI
                // tool is told anyway: it works on something it hasn't seen.
                if access.is_ai() || clash.theirs != clash.yours || matches!(clash.part, Part::Block(_, What::Removed))
                {
                    clashes.push(clash);
                }
            }
        }
        if access.is_ai() && !clashes.is_empty() {
            return Err(self
                .overtaken(&before.state.post.post_type, before.version, clashes)
                .await?);
        }

        let after = State {
            post: Arc::clone(&before.state.post),
            body,
        };
        // What was written over stays in the history, also when the same person wrote it in another window.
        let supersede = access.is_dashboard() && clashes.is_empty() && self.is_same_sitting(&access, &before).await?;
        let written = self
            .write(
                &access,
                Writing {
                    before: &before,
                    after,
                    action: Action::Edit.as_str(),
                    known: false,
                    supersede,
                },
            )
            .await?;
        Ok(EditedEntry {
            entry: self.view(&access, &written).await?,
            inserted,
            overwritten: self.sendable(&before.state.post.post_type, clashes).await?,
            changed_by_others: elsewhere,
        })
    }

    fn apply_edits(&self, now: &Body, edits: &[EntryEdit]) -> Result<(Body, BTreeSet<Part>, Vec<BlockId>)> {
        let mut body = now.clone();
        let mut touched = BTreeSet::new();
        let mut on_page: Vec<(usize, &Edit)> = Vec::new();
        for (index, edit) in edits.iter().enumerate() {
            match edit {
                EntryEdit::Title(title) => {
                    body.title.clone_from(title);
                    touched.insert(Part::Title);
                }
                EntryEdit::Slug(slug) => {
                    check_slug(slug).map_err(|error| numbered(index + 1, edits.len(), error))?;
                    body.slug.clone_from(slug);
                    touched.insert(Part::Slug);
                }
                EntryEdit::Parent(parent) => {
                    body.parent = *parent;
                    touched.insert(Part::Parent);
                }
                EntryEdit::Field(name, value) => {
                    if name == CONTENT {
                        return Err(Error::Invalid(format!("`{CONTENT}` isn't changed as a field")));
                    }
                    body.fields.insert(name.clone(), value.clone());
                    touched.insert(Part::Field(name.clone()));
                }
                EntryEdit::Page(edit) => on_page.push((index + 1, edit)),
            }
        }
        let mut inserted = Vec::new();
        if !on_page.is_empty() {
            let edited = now.page.edited_with_numbers(&on_page, edits.len(), self.host)?;
            body.page = edited.page;
            inserted = edited.inserted;
            touched.extend(edited.touched.into_iter().map(|(id, what)| Part::Block(id, what)));
        }
        Ok((body, touched, inserted))
    }

    /// What was changed since the caller's version, with who changed each part last. It can be the caller, in another
    /// window: what they wrote there isn't on this screen, so they are told about it like about anyone else's.
    async fn changed_since(&self, access: &Access, now: &Loaded, from: Version) -> Result<Others> {
        let past = Past::load(self.storage, now.state.post.id).await?;
        let start = past.position_near(from, access)?;
        let base = past.version_after(start).ok_or(Error::NotFound)?;
        let first = past.states([base]).at(base).await?;
        let last = past.who_changed(start).await?;
        let mut parts = Vec::new();
        for part in first.body.changes(&now.state.body) {
            // Something that was taken away and put back is as whoever put it back left it, though nobody changed its text.
            let back = match &part {
                Part::Block(id, _) => last.get(&Part::Block(*id, What::Added)),
                _ => None,
            };
            if let Some(by) = back.into_iter().chain(last.get(&part)).max_by_key(|(_, at)| *at) {
                parts.push((part, by.clone()));
            }
        }
        Ok(Others { parts, last })
    }

    /// Whether the last change to the working copy was by the same person in the same sitting. Then this save
    /// takes its place, so that hours of autosaves become one version (record 0005, decision 9).
    async fn is_same_sitting(&self, access: &Access, before: &Loaded) -> Result<bool> {
        let Some(record) = &before.draft_record else {
            return Ok(false);
        };
        let history = self.storage.history(Kind::Draft, record.id).await?;
        Ok(history.last().is_some_and(|last| {
            last.number == record.version
                && last.action.as_deref() == Some(Action::Edit.as_str())
                && last.actor == access.actor()
                && self.host.now().unix_millis() - last.created_at.unix_millis() < QUIET_MILLIS
        }))
    }

    /// Check that no other entry has `slug` where `post` is. When two people take one at once, the changeset
    /// that publishes decides.
    pub(super) async fn check_free(&self, post: &Post, slug: &str) -> Result<()> {
        if slug.is_empty() || post.status == PostStatus::Trash {
            return Ok(());
        }
        let mut wanted = post.clone();
        wanted.slug = slug.to_owned();
        let free = post::with_a_free_slug(self.storage, &wanted).await?.slug;
        if free == slug {
            return Ok(());
        }
        Err(Error::SlugTaken {
            slug: slug.to_owned(),
            free,
        })
    }

    /// Leave out of `clashes` the values that may not be sent.
    pub(super) async fn sendable(&self, post_type: &str, mut clashes: Vec<Clash>) -> Result<Vec<Clash>> {
        use crate::content::fields;
        if clashes.iter().any(|clash| matches!(clash.part, Part::Field(_))) {
            let location = crate::schema::Location::PostType(post_type.to_owned());
            let schema = fields::of(self.storage, &location).await?;
            for clash in &mut clashes {
                if let Part::Field(name) = &clash.part
                    && fields::sent(&schema, name, Json::Null).is_none()
                {
                    (clash.theirs, clash.yours) = (Json::Null, Json::Null);
                }
            }
        }
        Ok(clashes)
    }

    pub(super) async fn overtaken(&self, post_type: &str, version: Version, clashes: Vec<Clash>) -> Result<Error> {
        let clashes = self.sendable(post_type, clashes).await?;
        Ok(Error::Overtaken(Box::new(Overtaken { version, clashes })))
    }
}

/// Who changed something, and when.
type By = (Actor, Timestamp);

/// What others changed: each part, with who changed it last and when.
#[derive(Default)]
struct Others {
    parts: Vec<(Part, By)>,
    /// Who changed each part last, also of an element that is new.
    last: BTreeMap<Part, By>,
}

impl Others {
    /// What the caller, who `touched` these parts, writes over of what `by` did to `part`.
    ///
    /// When an element is new since, that is what they touched of it. Someone who made it and has been alone with it
    /// knows what it says, also when they send the version from before it: but not a person, who can have two windows.
    fn written_over(&self, access: &Access, touched: &BTreeSet<Part>, part: &Part, by: &By) -> Vec<(Part, By)> {
        let mine: Vec<&Part> = touched.iter().filter(|mine| overlaps(mine, part)).collect();
        let is_removal = |part: &Part| matches!(part, Part::Block(_, What::Removed));
        let Part::Block(block, What::Added) = part else {
            return mine.first().map(|_| (part.clone(), by.clone())).into_iter().collect();
        };
        if mine.iter().any(|mine| is_removal(mine)) {
            return vec![(part.clone(), by.clone())];
        }
        let mut writers = self.last.iter().filter(|(part, _)| part.block() == Some(*block));
        if !access.is_dashboard() && writers.all(|(_, (actor, _))| *actor == access.actor()) {
            return Vec::new();
        }
        let since = |mine: &Part| self.last.get(mine).filter(|last| last.1 >= by.1).unwrap_or(by).clone();
        mine.into_iter().map(|mine| (mine.clone(), since(mine))).collect()
    }
}

pub(super) fn not_in_trash(loaded: &Loaded) -> Result<()> {
    if loaded.state.post.status == PostStatus::Trash {
        return Err(Error::Invalid("this is in the trash. Restore it first".into()));
    }
    Ok(())
}

fn check_parent(post: &Post, parent: Option<Id>, hierarchical: bool) -> Result<()> {
    if parent.is_none() || hierarchical {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "a {} can't be under another one, so it has no parent",
        post.post_type
    )))
}
