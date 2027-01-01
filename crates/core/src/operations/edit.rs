//! Making and editing entries. Several people can edit one at once: changes to different parts are all kept,
//! and for the same part the last one wins (record 0006, decision 9). What two people write in different places of
//! the same text is kept too (record 0005, step 4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Map, Value as Json};

use super::body::{Body, Clash, Overtaken, Part, overlaps};
use super::entry::{EntryView, Loaded, State, Version, Writing};
use super::past::Past;
use super::saving::{self, Save};
use super::undo::QUIET_MILLIS;
use super::{Content, EntryEdit, Host, NewEntry, RowEdit, check_slug, until_written};
use crate::access::{Access, Action, Caller, Subject};
use crate::content::fields::{CONTENT, MAIN_PICTURE};
use crate::content::{MayEdit, Post, PostStatus, design, fields, language, post, post_type};
use crate::page::{BlockId, Edit, Page, What, numbered, tokens_for, turn};
use crate::ports::Storage;
use crate::record::Kind;
use crate::schema::Location;
use crate::schema::rows::{self, ROW_ID, RowPlace};
use crate::{Actor, Error, Id, Result, Timestamp};

/// The most edits in one call.
pub const MAX_EDITS: usize = 500;

/// What came of an edit.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedEntry {
    /// The version that this was made from: the newest one, which isn't always the one that the edit started from.
    pub before: Version,
    /// The entry after it. The next edit starts from its version.
    pub entry: EntryView,
    /// The ids of the elements that were inserted, one for each `insert`, `duplicate` and `wrap`.
    pub inserted: Vec<BlockId>,
    /// The places of the rows that were added, one for each `add_row` and `duplicate_row`.
    pub inserted_rows: Vec<String>,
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
        with_entry(
            &self.entry,
            saving::answer(
                (&self.inserted, &self.inserted_rows),
                &self.overwritten,
                &self.changed_by_others,
            ),
        )
    }
}

fn with_entry(entry: &EntryView, mut answer: Json) -> Json {
    answer["entry"] = entry.to_json();
    answer
}

/// What came of a save.
enum Done {
    Now(Box<EditedEntry>),
    /// The same save was done before, and this is what it was answered. The entry is as it is now.
    Before(Box<EntryView>, Json),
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
            let page = Page::from_new_json(content, &self.elements, self.host)?;
            self.check_look(access, None, &Page::default(), &page).await?;
            post.fields.insert(CONTENT.into(), page.to_json());
        }
        self.check_free(&post, &post.slug).await?;
        builder.does(id, Action::Create.as_str());
        let post = post::create(self.storage, &mut builder, &MayEdit::EveryLanguage, post, None).await?;
        self.check_what_is_used(access, &builder, id).await?;
        let written = builder.writes().iter().find(|write| write.record.kind == Kind::Post);
        let post_record = written.map(|write| write.record.clone()).ok_or(Error::NotFound)?;
        self.storage.apply(&builder.build()).await?;
        let loaded = Loaded {
            version: Version { live: 1, draft: None },
            state: State {
                body: Body::of_post(&post, &self.elements)?,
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
        check_count(edits)?;
        let done = until_written!(self.try_edit(caller, id, from, Changes::Edits(edits), How::Do))?;
        now(done)
    }

    /// The same for a window that somebody writes in. `save` is done once: when it comes again, because the answer got
    /// lost, it gets the same answer again. What it writes over is worked out from what that person had seen.
    ///
    /// Gives what [`EditedEntry::to_json`] does.
    ///
    /// # Errors
    ///
    /// As [`edit`](Self::edit). [`Error::ReadAgain`] also when it takes away something that they haven't seen.
    pub async fn save(&self, caller: &Caller, id: Id, from: Version, edits: &[EntryEdit], save: &Save) -> Result<Json> {
        check_count(edits)?;
        let done = until_written!(self.try_edit(caller, id, from, Changes::Edits(edits), How::Save(save)))?;
        Ok(match done {
            Done::Now(edited) => edited.to_json(),
            Done::Before(entry, answer) => with_entry(&entry, answer),
        })
    }

    /// Change the page of an entry by saying all of it as [text](Page::to_text). What differs from the page at `from` is
    /// done as edits, by the same rules as [`edit`](Self::edit): what others did elsewhere since then stays.
    ///
    /// # Errors
    ///
    /// As [`edit`](Self::edit). What is wrong in the text is said with its line, and then nothing has changed.
    pub async fn edit_as_text(&self, caller: &Caller, id: Id, from: Version, text: &str) -> Result<EditedEntry> {
        let done = until_written!(self.try_edit(caller, id, from, Changes::Text(text), How::Do))?;
        now(done)
    }

    /// What [`edit`](Self::edit) or [`edit_as_text`](Self::edit_as_text) would come to, without doing it. It's refused for the
    /// same reasons.
    ///
    /// # Errors
    ///
    /// As those two.
    pub async fn only_try(&self, caller: &Caller, id: Id, from: Version, changes: Changes<'_>) -> Result<EditedEntry> {
        if let Changes::Edits(edits) = changes {
            check_count(edits)?;
        }
        now(self.try_edit(caller, id, from, changes, How::OnlyTry).await?)
    }

    async fn try_edit(
        &self,
        caller: &Caller,
        id: Id,
        from: Version,
        changes: Changes<'_>,
        how: How<'_>,
    ) -> Result<Done> {
        let save = match how {
            How::Save(save) => Some(save),
            How::Do | How::OnlyTry => None,
        };
        let access = self.access(caller).await?;
        // Before the entry: another copy of the same save can be written in between, and then this one is refused.
        let last = match save {
            Some(save) => self.storage.last_save(save.window).await?,
            None => None,
        };
        let before = self.load(&access, id).await?;
        if let Some(save) = save
            && let Some(answer) = save.answer_in(last, id, access.user())?
        {
            access.check(Action::Read, &before.subject())?;
            return Ok(Done::Before(Box::new(self.view(&access, &before).await?), answer));
        }
        access.check(Action::Edit, &before.subject())?;
        not_in_trash(&before)?;

        let now = &before.state.body;
        let others = if from == before.version {
            Others::none(now)
        } else if save.is_some() {
            // Only for who did what. What this person had seen comes along.
            match self.changed_since(&access, &before, from).await {
                Err(Error::ReadAgain(_) | Error::Invalid(_)) => Others::none(now),
                others => others?,
            }
        } else {
            self.changed_since(&access, &before, from).await?
        };
        let seen = save.filter(|_| !access.is_ai());
        let with_others = match (seen, changes) {
            (Some(save), Changes::Edits(edits)) => {
                let location = Location::PostType(before.state.post.post_type.clone());
                save.with_others(edits, now, &fields::of(self.storage, &location).await?)
            }
            _ => None,
        };
        let (body, touched, (inserted, inserted_rows)) = match changes {
            Changes::Edits(edits) => self.apply_edits(now, with_others.as_ref().map_or(edits, |(edits, _)| edits))?,
            Changes::Text(text) => {
                let edited = now.page.edited_as_text(&others.base, text, self.host)?;
                let mut body = now.clone();
                body.page = edited.page;
                (body, on_blocks(edited.touched), (edited.inserted, Vec::new()))
            }
        };
        self.check_look(&access, Some(id), &now.page, &body.page).await?;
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
        let both = with_others.map(|(_, both)| both).unwrap_or_default();
        if let Some(save) = seen {
            clashes = save.writes_over(&touched, (now, &body), &both, &|part| others.who(part))?;
        }
        for (part, by) in &others.parts {
            let over = others.written_over(&access, &touched, part, by);
            // The caller hasn't seen what others wrote in the same text either, and it's still there.
            let is_both = both.contains(part);
            if over.is_empty() || is_both {
                elsewhere.push(part.clone());
            }
            // That is known for certain already.
            let over = if seen.is_some() { Vec::new() } else { over };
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
        let overwritten = self.sendable(&before.state.post.post_type, clashes).await?;
        let mut builder = self.builder(access.actor(), &[&before])?;
        if let Some(save) = save {
            builder.save(save.done(
                id,
                access.user(),
                saving::answer((&inserted, &inserted_rows), &overwritten, &elsewhere),
            ));
        }
        let writing = Writing {
            before: &before,
            after,
            action: Action::Edit.as_str(),
            known: false,
            supersede,
        };
        let written = self.stage(&access, &mut builder, writing).await?;
        if !matches!(how, How::OnlyTry) {
            self.storage.apply(&builder.build()).await?;
        }
        Ok(Done::Now(Box::new(EditedEntry {
            before: before.version,
            entry: self.view(&access, &written).await?,
            inserted,
            inserted_rows,
            overwritten,
            changed_by_others: elsewhere,
        })))
    }

    /// Whether the caller may give the page the CSS that is in `after` and wasn't in `before`, and whether the design has what it uses.
    async fn check_look(&self, access: &Access, id: Option<Id>, before: &Page, after: &Page) -> Result<()> {
        if let Err(refused) = access.check_design(Action::WriteCss) {
            let known = before.own_css();
            let mut new = after.own_css();
            new.retain(|css| !known.contains(css));
            // Whoever may not write it can take back what somebody else wrote here.
            if !new.is_empty() && !self.has_had(id, new).await? {
                return Err(refused);
            }
        }
        self.check_tokens(access, before, after).await
    }

    /// Whether the entry `id` has had all of `css` before.
    async fn has_had(&self, id: Option<Id>, mut css: BTreeSet<(bool, &str)>) -> Result<bool> {
        let Some(id) = id else {
            return Ok(false);
        };
        let past = Past::load(self.storage, &self.elements, id).await?;
        let versions = past.whole_changes(0..past.infos.len());
        let versions: Vec<_> = versions.into_iter().map(|(_, version)| version).rev().collect();
        let mut states = past.states(versions.iter().copied());
        for version in versions {
            turn().await;
            let state = states.at(version).await?;
            let had = state.body.page.own_css();
            css.retain(|css| !had.contains(css));
            if css.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the site's design has the tokens and the named styles that `after` uses and `before` didn't. Only names that not every design
    /// has take a look at it. An AI tool uses only the colors of the design, so that what it makes follows that, in light and in dark
    /// (record 0005, decision 38). A length can be exact, for whoever asks it for that.
    async fn check_tokens(&self, access: &Access, before: &Page, after: &Page) -> Result<()> {
        if access.is_ai() {
            let known = before.free_values();
            let is_new_color = |free: &(&str, &str)| free.1.starts_with('#') && !known.contains(free);
            if let Some((name, value)) = after.free_values().into_iter().find(is_new_color) {
                return Err(Error::Invalid(format!(
                    "AI tools use the tokens of the site's design for `{name}`, not {value:?}. {}",
                    tokens_for(name)
                )));
            }
        }
        if !after.uses_more_of_design(before) {
            return Ok(());
        }
        let (design, _) = design::load(self.storage).await?;
        match after.not_in_design(before, &design) {
            None => Ok(()),
            Some((_, says)) => Err(Error::Invalid(says)),
        }
    }

    fn apply_edits(&self, now: &Body, edits: &[EntryEdit]) -> Result<(Body, BTreeSet<Part>, Added)> {
        let mut body = now.clone();
        let mut touched = BTreeSet::new();
        let mut on_page: Vec<(usize, &Edit)> = Vec::new();
        let mut rows = Vec::new();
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
                    let place = rows::now(&body.fields, name).unwrap_or_else(|| name.clone());
                    let mut value = value.clone();
                    let was = rows::at(&body.fields, &place);
                    rows::with_ids(&mut value, was, &place, &mut rows::ids(&body.fields));
                    rows::set(&mut body.fields, &place, value)
                        .map_err(|error| numbered(index + 1, edits.len(), error))?;
                    touched.insert(Part::Field(place));
                }
                EntryEdit::Row(edit) => {
                    let new = self
                        .edit_row(&mut body.fields, edit, &mut touched)
                        .map_err(|error| numbered(index + 1, edits.len(), error))?;
                    rows.extend(new);
                }
                EntryEdit::Page(edit) => on_page.push((index + 1, edit)),
            }
        }
        let mut inserted = Vec::new();
        if !on_page.is_empty() {
            let edited = now.page.edited_with_numbers(&on_page, edits.len(), self.host)?;
            body.page = edited.page;
            inserted = edited.inserted;
            touched.extend(on_blocks(edited.touched));
        }
        Ok((body, touched, (inserted, rows)))
    }

    /// Do an edit of a row. Gives the place of a new one.
    fn edit_row(
        &self,
        fields: &mut Map<String, Json>,
        edit: &RowEdit,
        touched: &mut BTreeSet<Part>,
    ) -> Result<Option<String>> {
        let list = |place: &str| rows::split(place).0.to_owned();
        let place = match edit {
            RowEdit::Remove(row) => {
                let place = rows::now(fields, row).unwrap_or_else(|| row.clone());
                rows::remove(fields, &place)?;
                touched.insert(Part::Field(place));
                return Ok(None);
            }
            RowEdit::Move(row, to) => {
                let was = rows::now(fields, row).unwrap_or_else(|| row.clone());
                let place = rows::move_to(fields, &was, to)?;
                touched.insert(Part::Order(list(&place)));
                return Ok(None);
            }
            RowEdit::Add(row, to) => {
                let mut row = Json::Object(row.clone());
                let mut taken = rows::ids(fields);
                let own = rows::ids(&Map::from_iter([(String::new(), Json::Array(vec![row.clone()]))]));
                if let Some(id) = own.intersection(&taken).next() {
                    return Err(Error::Invalid(format!("there is a row {id} already")));
                }
                match rows::row_id(&row).map(str::parse::<BlockId>).transpose()? {
                    Some(id) => drop(taken.insert(id)),
                    None => row[ROW_ID] = BlockId::generate(self.host)?.as_str().into(),
                }
                let place = rows::row_id(&row).unwrap_or_default().to_owned();
                rows::with_ids(&mut row, None, &place, &mut taken);
                rows::insert(fields, row, to)?
            }
            RowEdit::Duplicate(row, to) => {
                let place = rows::now(fields, row).unwrap_or_else(|| row.clone());
                let mut copy = rows::at(fields, &place)
                    .filter(|copy| rows::row_id(copy).is_some())
                    .cloned()
                    .ok_or_else(|| rows::gone(row))?;
                rows::as_copy(&mut copy, BlockId::generate(self.host)?, &mut rows::ids(fields));
                rows::insert(fields, copy, to.as_ref().unwrap_or(&RowPlace::After(place)))?
            }
        };
        touched.insert(Part::Field(place.clone()));
        Ok(Some(place))
    }

    /// What was changed since the caller's version, with who changed each part last. It can be the caller, in another
    /// window: what they wrote there isn't on this screen, so they are told about it like about anyone else's.
    async fn changed_since(&self, access: &Access, now: &Loaded, from: Version) -> Result<Others> {
        let past = Past::load(self.storage, &self.elements, now.state.post.id).await?;
        let start = past.position_near(from, access)?;
        let base = past.version_after(start).ok_or(Error::NotFound)?;
        let first = past.states([base]).at(base).await?;
        let last = past.who_changed(start).await?;
        let (mut parts, mut moved) = (Vec::new(), BTreeMap::new());
        for part in first.body.changes(&now.state.body) {
            // Something that was taken away and put back is as whoever put it back left it, though nobody changed its text.
            let back = match &part {
                Part::Block(id, _) => last.get(&Part::Block(*id, What::Added)),
                _ => None,
            };
            // A row that went and came again as a whole can differ in one field from what it was.
            let around = last
                .iter()
                .filter(|(other, _)| part.place().is_some() && overlaps(&part, other));
            let all = back.into_iter().chain(last.get(&part)).chain(around.map(|(_, by)| by));
            if let Some(by) = all.max_by_key(|(_, at)| *at) {
                if let Some(inside) = first.body.in_moved_row(&now.state.body, &part) {
                    moved.insert(part.clone(), inside);
                }
                parts.push((part, by.clone()));
            }
        }
        Ok(Others {
            parts,
            moved,
            last,
            base: first.body.page.clone(),
        })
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
        if clashes.iter().any(|clash| clash.part.place().is_some()) {
            let location = Location::PostType(post_type.to_owned());
            let schema = fields::of(self.storage, &location).await?;
            for clash in &mut clashes {
                if let Some(place) = clash.part.place()
                    && fields::sent(&schema, place, Json::Null).is_none()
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

/// The ids of the elements that were inserted, and the places of the rows that were added.
type Added = (Vec<BlockId>, Vec<String>);

/// What others changed: each part, with who changed it last and when.
struct Others {
    parts: Vec<(Part, By)>,
    /// What they changed in the rows of `parts` that they put in another list. Where a row is, is nothing that somebody who writes
    /// in it writes over.
    moved: BTreeMap<Part, Vec<Part>>,
    /// Who changed each part last, also of an element that is new.
    last: BTreeMap<Part, By>,
    /// The page as the caller had it.
    base: Page,
}

impl Others {
    /// Nobody has changed anything since, or it isn't known who did.
    fn none(now: &Body) -> Self {
        Self {
            parts: Vec::new(),
            moved: BTreeMap::new(),
            last: BTreeMap::new(),
            base: now.page.clone(),
        }
    }

    /// Who changed this part last. For an element of which that isn't known, who did anything to it last.
    fn who(&self, part: &Part) -> Option<By> {
        let exact = self.last.get(part);
        let Some(block) = part.block() else {
            let all = self.last.iter().filter(|(other, _)| overlaps(part, other));
            return all.map(|(_, by)| by).max_by_key(|by| by.1).cloned();
        };
        // Whoever puts an element back is behind all that it says.
        let added = self.last.get(&Part::Block(block, What::Added));
        let any = || {
            let on_it = self.last.iter().filter(|(other, _)| other.block() == Some(block));
            on_it.map(|(_, by)| by).max_by_key(|by| by.1)
        };
        added
            .into_iter()
            .chain(exact)
            .max_by_key(|by| by.1)
            .or_else(any)
            .cloned()
    }

    /// What the caller, who `touched` these parts, writes over of what `by` did to `part`.
    ///
    /// When an element is new since, that is what they touched of it. Someone who made it and has been alone with it
    /// knows what it says, also when they send the version from before it: but not a person, who can have two windows.
    fn written_over(&self, access: &Access, touched: &BTreeSet<Part>, part: &Part, by: &By) -> Vec<(Part, By)> {
        if let Some(inside) = self.moved.get(part) {
            let mine = inside
                .iter()
                .filter(|one| touched.iter().any(|mine| overlaps(mine, one)));
            return mine.map(|one| (one.clone(), by.clone())).collect();
        }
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
        let since = |mine: &Part| self.who(mine).unwrap_or_else(|| by.clone());
        mine.into_iter().map(|mine| (mine.clone(), since(mine))).collect()
    }
}

/// What to do with a change once it's known to be right.
#[derive(Clone, Copy)]
enum How<'a> {
    Do,
    /// Once, however often it's sent.
    Save(&'a Save),
    /// Say what would come of it.
    OnlyTry,
}

/// How a caller says what to change.
#[derive(Debug, Clone, Copy)]
pub enum Changes<'a> {
    /// One by one.
    Edits(&'a [EntryEdit]),
    /// The whole page as text.
    Text(&'a str),
}

fn check_count(edits: &[EntryEdit]) -> Result<()> {
    if edits.is_empty() || edits.len() > MAX_EDITS {
        return Err(Error::Invalid(format!(
            "send 1 to {MAX_EDITS} edits at a time, not {}",
            edits.len()
        )));
    }
    Ok(())
}

/// What came of something that has no save, and so is always done now.
fn now(done: Done) -> Result<EditedEntry> {
    match done {
        Done::Now(edited) => Ok(*edited),
        Done::Before(..) => Err(Error::NotFound),
    }
}

fn on_blocks(touched: BTreeSet<(BlockId, What)>) -> BTreeSet<Part> {
    touched.into_iter().map(|(id, what)| Part::Block(id, what)).collect()
}

pub(super) fn not_in_trash(loaded: &Loaded) -> Result<()> {
    if loaded.state.post.status == PostStatus::Trash {
        return Err(Error::InTrash);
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
