//! Taking changes back: one, or everything a tool did in one session (record 0006, decision 18).
//!
//! An undo is a change like any other, so it has a version of its own and can be undone too. It keeps what
//! others did to other parts. When someone has changed the same part since, it changes nothing and returns
//! both.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::body::{Body, Clash, Part};
use super::entry::{EntryView, Loaded, State, Writing, is_public, subject};
use super::past::Past;
use super::{Content, Host, until_written};
use crate::access::{Access, Action, Caller};
use crate::changeset::conflict;
use crate::content::PostStatus;
use crate::page::turn;
use crate::ports::{ChangeQuery, Clock, Rng, Seq, Storage, StoredChange};
use crate::query::{MAX_LIMIT, Query};
use crate::record::{Kind, Scalar};
use crate::{Actor, ChangeSetBuilder, Error, Guard, Id, Operation, Result, RevisionInfo, Timestamp};

/// How long a tool must be quiet before what it does next is a new session.
pub const QUIET_MINUTES: i64 = 30;
pub(super) const QUIET_MILLIS: i64 = QUIET_MINUTES * 60 * 1_000;

/// What history calls an undo.
pub(super) const UNDO: &str = "undo";

/// What came of undoing a session.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoneSession {
    /// The entries that changed, as they are now.
    pub entries: Vec<EntryView>,
    /// When the session began.
    pub from: Timestamp,
    /// When it ended.
    pub to: Timestamp,
    /// How many of its entries are deleted for good, and so stay deleted.
    pub gone: usize,
}

impl UndoneSession {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "entries": self.entries.iter().map(EntryView::to_json).collect::<Json>(),
            "from": self.from.unix_millis(),
            "to": self.to.unix_millis(),
            "gone": self.gone,
        })
    }
}

/// Why a change can't be taken back: what the entry should have said, and the parts that others changed since.
pub(super) struct InTheWay {
    pub wanted: Body,
    pub parts: Vec<Part>,
}

/// Everything one actor did without a long pause.
struct Session {
    changes: BTreeSet<Id>,
    /// The entries it did something to. Not the ones that only followed, such as other languages.
    entries: BTreeSet<Id>,
    from: Timestamp,
    to: Timestamp,
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// Take back one change of an entry, by its id from the [history](Self::history).
    ///
    /// Undoing the making of an entry moves it to the trash. An AI tool can do that with a draft of its own also when it
    /// may not use the trash, as long as it was never published and nobody else has had anything to do with it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Overtaken`] with both sides when someone changed the same parts since, and
    /// [`Error::Refused`] when the caller may not do what the undo comes down to, or when an AI tool wants to
    /// undo what someone else did.
    pub async fn undo(&self, caller: &Caller, id: Id, change: Id) -> Result<EntryView> {
        until_written!(self.try_undo(caller, id, change))
    }

    async fn try_undo(&self, caller: &Caller, id: Id, change: Id) -> Result<EntryView> {
        let (access, before) = self.load_for(caller, id, Action::History).await?;
        let past = Past::load(self.storage, &self.elements, id).await?;
        let its = |info: &&RevisionInfo| info.operation_id == change;
        let Some(info) = past.infos.iter().find(its) else {
            return Err(Error::Invalid(
                "this entry has no such change. A newer save may have taken its place, so read the history again"
                    .into(),
            ));
        };
        check_own(&access, &before, &info.actor)?;
        let changes = [change].into();
        let after = self.without(&before, &past, &changes).await?;
        let alone = [id].into();
        let effect = self
            .check_undo(&access, &before, &after, &past, &changes, &alone)
            .await?;
        let mut builder = self.builder(access.actor(), &[&before])?;
        let writing = Writing {
            before: &before,
            after,
            action: UNDO,
            known: true,
            supersede: false,
        };
        let written = self.stage(&access, &mut builder, writing).await?;
        if let Effect::OwnMaking(guards) = effect {
            nobody_came_between(&mut builder, &before, guards)?;
        }
        self.storage.apply(&builder.build()).await?;
        self.view(&access, &written).await
    }

    /// Take back everything that was done in the session that `change` belongs to: all changes by the same
    /// person or AI connection through the same tool, on any entry, without [`QUIET_MINUTES`] in between.
    ///
    /// It's all or nothing, in one change.
    ///
    /// # Errors
    ///
    /// The same as for [`undo`](Self::undo).
    pub async fn undo_session(&self, caller: &Caller, change: Id) -> Result<UndoneSession> {
        until_written!(self.try_undo_session(caller, change))
    }

    async fn try_undo_session(&self, caller: &Caller, change: Id) -> Result<UndoneSession> {
        let access = self.access(caller).await?;
        let no_such = || Error::Invalid("there is no such change".into());
        let query = ChangeQuery {
            operation_id: Some(change),
            limit: 1,
            ..ChangeQuery::default()
        };
        let first = self.storage.changes(&query).await?.pop().ok_or_else(no_such)?;
        let session = self.session(&first).await?;

        let mut gone = 0;
        let mut plans: Vec<(Loaded, State, Effect)> = Vec::new();
        for id in &session.entries {
            let Some(before) = self.load_any(*id).await? else {
                gone += 1;
                continue;
            };
            // Whoever may not see an entry isn't told about it, only that there is something.
            access.check(Action::History, &before.subject())?;
            check_own(&access, &before, &first.event.actor)?;
            let past = Past::load(self.storage, &self.elements, *id).await?;
            let after = self.without(&before, &past, &session.changes).await?;
            let effect = self
                .check_undo(&access, &before, &after, &past, &session.changes, &session.entries)
                .await?;
            if effect != Effect::None {
                plans.push((before, after, effect));
            }
        }
        if session.entries.is_empty() {
            access.check(Action::Find, &crate::access::Subject::of_type("post"))?;
            return Err(no_such());
        }

        let all: Vec<&Loaded> = plans.iter().map(|(before, ..)| before).collect();
        let mut builder = self.builder(access.actor(), &all)?;
        // Entries that go to the trash come first, so that their slugs are free for the others.
        plans.sort_by_key(|(_, after, _)| after.post.status != PostStatus::Trash);
        let mut written = Vec::new();
        for (before, after, effect) in plans {
            let id = before.state.post.id;
            if builder.writes().iter().any(|write| write.record.id == id) {
                return Err(Error::Invalid(
                    "this session published several languages of one entry with values that they share. Undo its \
                     changes one by one"
                        .into(),
                ));
            }
            let writing = Writing {
                before: &before,
                after,
                action: UNDO,
                known: true,
                supersede: false,
            };
            written.push(self.stage(&access, &mut builder, writing).await?);
            if let Effect::OwnMaking(guards) = effect {
                nobody_came_between(&mut builder, &before, guards)?;
            }
        }
        let changes = builder.build();
        if !changes.is_empty() {
            self.storage.apply(&changes).await?;
        }
        let mut entries = Vec::new();
        for loaded in &written {
            entries.push(self.view(&access, loaded).await?);
        }
        Ok(UndoneSession {
            entries,
            from: session.from,
            to: session.to,
            gone,
        })
    }

    /// The session around a change in the log.
    async fn session(&self, first: &StoredChange) -> Result<Session> {
        const AT_ONCE: u32 = 500;
        let mut session = Session {
            changes: BTreeSet::new(),
            entries: BTreeSet::new(),
            from: first.event.created_at,
            to: first.event.created_at,
        };
        for newest_first in [true, false] {
            let mut last = first.event.created_at;
            // The change itself is in the first round too.
            let mut position = Seq(first.seq.0 + i64::from(newest_first) * 2 - 1);
            'log: loop {
                let query = ChangeQuery {
                    actor: Some(first.event.actor.clone()),
                    after: (!newest_first).then_some(position),
                    before: newest_first.then_some(position),
                    newest_first,
                    limit: AT_ONCE,
                    ..ChangeQuery::default()
                };
                let found = self.storage.changes(&query).await?;
                for change in &found {
                    let at = change.event.created_at;
                    if (at.unix_millis() - last.unix_millis()).abs() >= QUIET_MILLIS {
                        break 'log;
                    }
                    last = at;
                    position = change.seq;
                    session.from = session.from.min(at);
                    session.to = session.to.max(at);
                    session.changes.insert(change.event.operation_id);
                    let is_entry = matches!(change.event.kind, Kind::Post | Kind::Draft);
                    if is_entry && change.event.action.is_some() {
                        session.entries.insert(change.event.entity_id);
                    }
                }
                if found.len() < AT_ONCE as usize {
                    break;
                }
            }
        }
        Ok(session)
    }

    /// Check that the caller may do what undoing `changes` comes down to, and say what that is.
    /// `together` are all the entries that change in it.
    async fn check_undo(
        &self,
        access: &Access,
        before: &Loaded,
        after: &State,
        past: &Past<'_, S>,
        changes: &BTreeSet<Id>,
        together: &BTreeSet<Id>,
    ) -> Result<Effect> {
        let refused = match check_effect(access, &before.state, after) {
            Ok(true) => return Ok(Effect::Usual),
            Ok(false) => return Ok(Effect::None),
            Err(refused) => refused,
        };
        // An AI tool may also take back that it made a draft, without the permission for the trash (record 0006).
        let Some(making) = past.infos.first().filter(|info| {
            info.kind == Kind::Post
                && info.operation == Operation::Insert
                && info.action.as_deref() == Some(Action::Create.as_str())
                && changes.contains(&info.operation_id)
        }) else {
            return Err(refused);
        };
        let from_draft_to_trash =
            before.state.post.status == PostStatus::Draft && after.post.status == PostStatus::Trash;
        if !access.is_ai() || !from_draft_to_trash {
            return Err(refused);
        }
        let subject = before.subject();
        access.check_undo_making(&subject)?;
        let but = |why: &str| {
            let reason = format!("{why}, so it takes the permission to move things to the trash");
            Err(access.refuse(Action::Trash, &subject, reason))
        };
        if !is_by(access, &making.actor) || past.infos.iter().any(|info| !is_by(access, &info.actor)) {
            return but("someone else has worked on it");
        }
        // Publishing, the trash and restoring all change the entry itself. Edits only change its working copy.
        if (making.number, before.version.live) != (1, 1) {
            return but("it has been published, or in the trash");
        }
        if self
            .storage
            .load(Kind::Kept, subject.id.ok_or(Error::NotFound)?)
            .await?
            .is_some()
        {
            return but("someone has kept it");
        }
        match self.only_used_by(access, before.state.post.id, together).await? {
            Some(guards) => Ok(Effect::OwnMaking(guards)),
            None => but("someone else uses it"),
        }
    }

    /// What must stay true for the entry to be used by nobody but the caller, when that is so now. An entry uses it when
    /// it's under it or points at it. Those in `together` are changed in the same undo.
    async fn only_used_by(&self, access: &Access, id: Id, together: &BTreeSet<Id>) -> Result<Option<Vec<Guard>>> {
        let under = |kind| Query::new(kind).column_eq("parent_id", Scalar::Id(id)).limit(MAX_LIMIT);
        let points = Query::new(Kind::Relation)
            .column_eq("to_kind", Scalar::Text(Kind::Post.as_str().into()))
            .column_eq("to_id", Scalar::Id(id))
            .limit(MAX_LIMIT);
        let mut guards = Vec::new();
        let mut known = BTreeSet::from([id]);
        for (query, column) in [
            (under(Kind::Post), None),
            (under(Kind::Draft), None),
            (points, Some("from_id")),
        ] {
            let rows = self.storage.rows(&query, column.as_slice()).await?;
            if rows.len() >= MAX_LIMIT as usize {
                // There can be more than these, so nobody can be sure.
                return Ok(None);
            }
            let users: BTreeSet<Id> = rows
                .iter()
                .filter_map(|row| column.map_or(Some(row.id), |column| row.id_in(column)))
                .collect();
            for user in &users {
                if !known.insert(*user) {
                    continue;
                }
                for kind in [Kind::Post, Kind::Draft] {
                    let history = self.storage.history(kind, *user).await?;
                    if history.iter().any(|info| !is_by(access, &info.actor)) {
                        return Ok(None);
                    }
                }
            }
            // The undo itself can take away what these have.
            if users.is_disjoint(together) {
                let same = rows.iter().map(|row| row.id).collect();
                guards.push(Guard::new(query, same, conflict(Kind::Post, id)));
            }
        }
        Ok(Some(guards))
    }

    /// The entry without `changes`.
    pub(super) async fn without(&self, now: &Loaded, past: &Past<'_, S>, changes: &BTreeSet<Id>) -> Result<State> {
        let mut state = now.state.clone();
        // Newest first. Changes that follow each other are taken back in one step.
        let steps = past.runs(|info| changes.contains(&info.operation_id), |_, _| true);
        let mut states = past.states_around(&steps);
        for run in steps {
            // There can be hundreds of them, and others don't wait for all.
            turn().await;
            let after = past.version_after(run.end).ok_or(Error::NotFound)?;
            let after = states.at(after).await?;
            let result = match past.version_after(run.start) {
                Some(before) => take_back(&state, &*states.at(before).await?, &after)?,
                None => unmake(&state, &after),
            };
            state = match result {
                Ok(state) => state,
                Err(in_the_way) => return Err(self.clash(now, past, run.end, *in_the_way).await?),
            };
        }
        Ok(state)
    }

    pub(super) async fn clash(
        &self,
        now: &Loaded,
        past: &Past<'_, S>,
        start: usize,
        InTheWay { wanted, parts }: InTheWay,
    ) -> Result<Error> {
        let last = past.who_changed(start).await?;
        let (theirs, yours) = (now.state.body.values(), wanted.values());
        let clashes = parts
            .into_iter()
            .map(|part| Clash {
                theirs: theirs(&part),
                yours: yours(&part),
                by: last.get(&part).map(|(actor, _)| actor.clone()),
                at: last.get(&part).map(|(_, at)| *at),
                part,
            })
            .collect();
        self.overtaken(&now.state.post.post_type, now.version, clashes).await
    }
}

/// `now` without the change from `before` to `after`.
fn take_back(now: &State, before: &State, after: &State) -> Result<std::result::Result<State, Box<InTheWay>>> {
    let mut clashes = Vec::new();
    let mut post = Arc::clone(&now.post);
    if before.post != after.post && now.post != before.post {
        if now.post == after.post {
            post = Arc::clone(&before.post);
        } else {
            clashes.push(Part::Live);
        }
    }
    let parts = match now.body.revert(&before.body, &after.body, None)? {
        Ok(body) if clashes.is_empty() => return Ok(Ok(State { post, body })),
        Ok(_) => clashes,
        Err(parts) => clashes.into_iter().chain(parts).collect(),
    };
    let wanted = before.body.clone();
    Ok(Err(Box::new(InTheWay { wanted, parts })))
}

/// `now` without the entry having been made: in the trash. Unless others have worked on it since.
fn unmake(now: &State, after: &State) -> std::result::Result<State, Box<InTheWay>> {
    if now.post.status == PostStatus::Trash {
        return Ok(now.clone());
    }
    let mut parts: Vec<Part> = after.body.changes(&now.body).into_iter().collect();
    if now.post != after.post {
        parts.insert(0, Part::Live);
    }
    if !parts.is_empty() {
        let wanted = after.body.clone();
        return Err(Box::new(InTheWay { wanted, parts }));
    }
    let mut state = now.clone();
    Arc::make_mut(&mut state.post).status = PostStatus::Trash;
    Ok(state)
}

/// What an undo comes down to.
#[derive(Debug, PartialEq)]
enum Effect {
    /// Nothing: it was undone already.
    None,
    /// Something that the caller may do anyway.
    Usual,
    /// Moving a draft to the trash that only this AI tool has worked on, which may not use the trash. These say that
    /// nobody else uses it.
    OwnMaking(Vec<Guard>),
}

/// Whether `actor` is the caller: the same person, or the same connection.
fn is_by(access: &Access, actor: &Actor) -> bool {
    let me = access.actor();
    (me.kind, &me.id) == (actor.kind, &actor.id)
}

/// Nobody may have begun to work on the draft, to use it, or kept it, since `before` was read. Then the undo starts
/// over, and sees it. That the entry itself is as it was is checked for every change.
fn nobody_came_between<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Loaded,
    guards: Vec<Guard>,
) -> Result<()> {
    for guard in guards {
        builder.require(guard)?;
    }
    let id = before.state.post.id;
    let none = |kind| {
        let query = Query::new(kind).column_eq("id", Scalar::Id(id));
        Guard::new(query, Vec::new(), conflict(kind, id))
    };
    builder.require(none(Kind::Kept))?;
    match &before.draft_record {
        None => drop(builder.require(none(Kind::Draft))?),
        // Taking its edits back deletes the working copy, and only as it was read.
        Some(draft) => {
            let mut writes = builder.writes().iter();
            if !writes.any(|write| (write.record.kind, write.record.id) == (Kind::Draft, id)) {
                builder.require(Guard::unchanged(draft))?;
            }
        }
    }
    Ok(())
}

/// An AI tool can take back its own changes, not anyone else's.
pub(super) fn check_own(access: &Access, entry: &Loaded, actor: &Actor) -> Result<()> {
    if !access.is_ai() || is_by(access, actor) {
        return Ok(());
    }
    Err(access.refuse(
        Action::Edit,
        &entry.subject(),
        "an AI tool can only undo what it did itself".into(),
    ))
}

/// Check that the caller may do what an undo comes down to. Returns whether it does anything.
pub(super) fn check_effect(access: &Access, before: &State, after: &State) -> Result<bool> {
    let (was, is) = (before.post.status, after.post.status);
    let mut needed = Vec::new();
    if before.body != after.body {
        needed.push(Action::Edit);
    }
    if was != is {
        if is == PostStatus::Trash {
            needed.push(Action::Trash);
        } else if was == PostStatus::Trash {
            needed.push(Action::Restore);
        }
        if is.is_live() {
            needed.push(Action::Publish);
        } else if was.is_live() && is != PostStatus::Trash {
            needed.push(Action::Unpublish);
        }
    } else if before.post != after.post {
        // What visitors see changes, or what they would.
        needed.push(if is_public(is) { Action::Publish } else { Action::Edit });
    }
    for action in &needed {
        access.check(*action, &subject(&before.post))?;
    }
    Ok(before != after)
}
