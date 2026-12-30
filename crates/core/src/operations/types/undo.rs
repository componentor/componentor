//! What was done to a content type, and taking it back. An undo is a change like any other, which can be undone too.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::change::Done;
use super::{TypeChanged, Types};
use crate::access::{Action, Caller};
use crate::content::type_draft::{Making, TypeDraft};
use crate::operations::body::actor_to_json;
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::schema::Fields;
use crate::schema::form::{FOLLOWS, Form, LIVE, live_at};
use crate::schema::rows::{self, Difference};
use crate::{Actor, Error, Id, Result, RevisionInfo, Timestamp};

/// How many changes a history shows, the last ones.
const MOST_SHOWN: usize = 100;

/// Something that was done to a content type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeChange {
    /// Its id, to [undo](Types::undo) it by.
    pub change: Id,
    /// The version that the type got with it.
    pub version: u64,
    /// What was done: `create_type`, `change_type`, `publish_type` or `discard_type`.
    pub action: Option<String>,
    /// The labels of the fields that came, went and are different.
    pub added: Vec<String>,
    /// Those that went.
    pub removed: Vec<String>,
    /// Those that were changed or moved.
    pub changed: Vec<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl TypeChange {
    /// It as JSON, like a change of an entry.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "change": self.change.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
            "version": self.version,
            "did": { "added": self.added, "removed": self.removed, "changed": self.changed },
        })
    }

    fn of(info: RevisionInfo, was: Option<&Making>, now: Option<&Making>) -> Self {
        let mut change = Self {
            change: info.operation_id,
            version: info.number,
            action: info.action,
            added: Vec::new(),
            removed: Vec::new(),
            changed: Vec::new(),
            by: info.actor,
            at: info.created_at,
        };
        let none = Making::default();
        let (was, now) = (was.unwrap_or(&none), now.unwrap_or(&none));
        let (before, after) = (was.form.paths(), now.form.paths());
        let label = |form: &Form, id: &str| match form.get(id) {
            Ok((_, row)) => row["label"].as_str().unwrap_or_default().to_owned(),
            Err(_) => String::new(),
        };
        let mut ids = BTreeSet::new();
        for what in rows::differences(was.form.rows(), now.form.rows()) {
            let (Difference::At(place) | Difference::Order(place)) = &what;
            // The field that it's in, by the last id on the way.
            ids.extend(
                place
                    .split('.')
                    .filter_map(|name| name.strip_prefix('#'))
                    .next_back()
                    .map(str::to_owned),
            );
        }
        // From the top of the form, as people see them.
        for id in now.form.ids().filter(|id| ids.contains(*id)) {
            match before.contains_key(id) {
                false => change.added.push(label(&now.form, id)),
                true => change.changed.push(label(&now.form, id)),
            }
        }
        let gone = was
            .form
            .ids()
            .filter(|id| ids.contains(*id) && !after.contains_key(*id));
        change.removed.extend(gone.map(|id| label(&was.form, id)));
        change
    }
}

impl<S: Storage, H: Host> Types<'_, S, H> {
    /// What was done to a content type here, the last first. The last 100 changes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not change content types, and [`Error::NotFound`] when there's none.
    pub async fn history(&self, caller: &Caller, name: &str) -> Result<Vec<TypeChange>> {
        let (_, now) = self.load_for(caller, name, Action::ChangeType).await?;
        let Some(record) = &now.record else {
            return Ok(Vec::new());
        };
        let mut infos = self.storage.history(Kind::PostType, record.id).await?;
        infos.reverse();
        // One more, for what the last of them began with.
        let numbers: Vec<u64> = infos.iter().take(MOST_SHOWN + 1).map(|info| info.number).collect();
        let mut kept = BTreeMap::new();
        for one in self
            .storage
            .revisions_numbered(Kind::PostType, record.id, &numbers)
            .await?
        {
            let draft = TypeDraft::from_record(&Record::from_snapshot(&one.snapshot)?)?;
            kept.insert(one.number, draft.making);
        }
        infos.truncate(MOST_SHOWN);
        let making = |number: u64| kept.get(&number).and_then(Option::as_ref);
        let change = |info: RevisionInfo| {
            let (was, now) = (making(info.number.saturating_sub(1)), making(info.number));
            // The first change of posts and pages, and of a type that was made in one go, was made to what was live, which isn't
            // in the row. Then nothing is said about it.
            let was = if info.action.as_deref() == Some(Action::CreateType.as_str()) {
                was
            } else {
                was.or(now)
            };
            TypeChange::of(info, was, now)
        };
        Ok(infos.into_iter().map(change).collect())
    }

    /// Take back one change of the draft, or the last publishing, by its id from the [history](Self::history).
    ///
    /// What others did to other fields stays. Taking back that it was published leaves what was published as the draft.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, or when an AI tool wants to undo what someone else did,
    /// [`Error::ReadAgain`] when someone has changed the same since, and [`Error::Invalid`] when it can't be undone.
    pub async fn undo(&self, caller: &Caller, name: &str, change: Id) -> Result<TypeChanged> {
        until_written!(self.try_undo(caller, name, change))
    }

    async fn try_undo(&self, caller: &Caller, name: &str, change: Id) -> Result<TypeChanged> {
        let (access, now) = self.load_for(caller, name, Action::ChangeType).await?;
        now.check_own()?;
        let no_such = || Error::Invalid("this content type has no such change. Read its history again".into());
        let id = now.record.as_ref().ok_or_else(no_such)?.id;
        let history = self.storage.history(Kind::PostType, id).await?;
        let place = history
            .iter()
            .position(|info| info.operation_id == change)
            .ok_or_else(no_such)?;
        let its = &history[place];
        let me = access.actor();
        if access.is_ai() && (me.kind, &me.id) != (its.actor.kind, &its.actor.id) {
            let reason = "an AI tool can only undo what it did itself".into();
            return Err(access.refuse(Action::ChangeType, &super::subject(name), reason));
        }
        let is_publishing = |info: &RevisionInfo| info.action.as_deref() == Some(Action::PublishType.as_str());
        match its.action.as_deref() {
            Some("publish_type") => {
                access.check(Action::PublishType, &super::subject(name))?;
                if history[place + 1..].iter().any(is_publishing) || now.draft.of != now.fields_version() {
                    return Err(Error::ReadAgain(
                        "it was published again since. Read the content type again".into(),
                    ));
                }
                let Some(before) = &now.draft.before else {
                    return Err(Error::Invalid(
                        "it was published for the first time then, so there's nothing to go back to".into(),
                    ));
                };
                self.put_live(&access, &now, before, Some(now.making())).await
            }
            Some("change_type" | "discard_type") => {
                let (was, then) = (self.kept(id, its.number - 1).await?, self.kept(id, its.number).await?);
                let then = then.and_then(|then| then.making).ok_or_else(no_such)?;
                // The first change was made to what was live.
                let was = match was.and_then(|was| was.making) {
                    Some(was) => was,
                    None if now.draft.of == now.fields_version() => now.as_live(),
                    None => return Err(Error::Invalid("this can't be undone any more".into())),
                };
                let making = without(&now.making(), &was, &then, &Fields(now.live().to_vec()))?;
                self.save_draft(&access, &now, making, Done::default()).await
            }
            _ => Err(Error::Invalid(
                "this can't be undone. Delete the content type instead".into(),
            )),
        }
    }

    async fn kept(&self, id: Id, number: u64) -> Result<Option<TypeDraft>> {
        let kept = self.storage.revision(Kind::PostType, id, number).await?;
        kept.map(|kept| TypeDraft::from_record(&Record::from_snapshot(&kept.snapshot)?))
            .transpose()
    }
}

/// `now` without the change from `was` to `then`.
fn without(now: &Making, was: &Making, then: &Making, live: &Fields) -> Result<Making> {
    let (mut values, was, then) = (now.to_values(), was.to_values(), then.to_values());
    let (before, after) = (without_marks(&was), without_marks(&then));
    for what in rows::differences(&before, &after) {
        let now = without_marks(&values);
        if rows::is_same(&now, &before, &what) {
            continue;
        }
        if !rows::is_same(&now, &after, &what) {
            return Err(Error::ReadAgain(
                "somebody has changed the same field since. Read the content type again".into(),
            ));
        }
        rows::take(&mut values, &what, &was);
    }
    let after = Making::from_values(values)
        .map_err(|_| Error::Invalid("it doesn't fit with what was done since, so it can't be undone".into()))?;
    // What was published in the meantime keeps its name, because that's where entries have its values.
    let names = after.form.paths();
    for (id, path) in now.form.paths() {
        let last = |path: &str| path.rsplit('.').next().unwrap_or_default().to_owned();
        let is_renamed = names.get(&id).is_some_and(|new| last(new) != last(&path));
        if is_renamed && live_at(live, &path).is_some() {
            return Err(Error::Invalid(format!(
                "`{path}` was published since, so its name in code stays"
            )));
        }
    }
    Ok(after)
}

/// Publishing marks every field, and nobody changed anything with that.
fn without_marks(values: &Map<String, Json>) -> Map<String, Json> {
    fn bare(value: &Json) -> Json {
        match value {
            Json::Array(list) => list.iter().map(bare).collect(),
            Json::Object(object) => without_marks(object).into(),
            other => other.clone(),
        }
    }
    let kept = values
        .iter()
        .filter(|(key, _)| ![FOLLOWS, LIVE].contains(&key.as_str()));
    kept.map(|(key, value)| (key.clone(), bare(value))).collect()
}
