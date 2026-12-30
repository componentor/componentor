//! Beginning a content type, changing its draft, publishing it, throwing the draft away and deleting the type.

use serde_json::{Value as Json, json};

use super::effects::fields_gone;
use super::{Loaded, TypeDetails, TypeEdit, Types, name};
use crate::access::{Access, Action, Caller, roles};
use crate::changeset::conflict;
use crate::content::post_type::{self, tidy_label};
use crate::content::type_draft::{Making, Removed, TypeDraft};
use crate::content::{all, field_group};
use crate::operations::{Host, until_written};
use crate::page::numbered;
use crate::ports::{Clock, Storage};
use crate::record::{Kind, Scalar};
use crate::schema::ROW_ID;
use crate::schema::form::{At, Beside, name_from};
use crate::{ChangeSetBuilder, Error, Filter, Guard, Id, Query, Result, Target};

/// The most characters of the name of a type that is made from its label, with room for a number.
const LONGEST_NAME: usize = 17;

/// What somebody wrote over that they hadn't seen.
#[derive(Debug, Clone, PartialEq)]
pub struct Overwritten {
    /// The names on the way to the field.
    pub field: String,
    /// The setting.
    pub setting: String,
    /// What it said.
    pub was: Json,
}

/// A type after a change.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeChanged {
    /// The type as it is now.
    pub details: TypeDetails,
    /// The change, to [undo](Types::undo) it by. `None` when nothing changed.
    pub change: Option<Id>,
    /// The ids of the fields that came, in the order of the edits.
    pub made: Vec<String>,
    /// What was written over.
    pub overwritten: Vec<Overwritten>,
}

impl TypeChanged {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let paths = self.details.form.paths();
        let made: Vec<_> = self.made.iter().filter_map(|id| paths.get(id)).collect();
        let mut json = self.details.to_json();
        json["change"] = self.change.map(|id| id.to_string()).into();
        json["made"] = json!(made);
        let overwritten = self.overwritten.iter();
        json["overwritten"] = overwritten
            .map(|one| json!({ "field": one.field, "setting": one.setting, "was": one.was }))
            .collect();
        json
    }
}

impl<S: Storage, H: Host> Types<'_, S, H> {
    /// Begin a content type, with some fields if there are `edits`. Nobody can make entries of it until it's published.
    ///
    /// Its name in addresses and code is made from the label, and stays.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when the label or an edit is wrong.
    pub async fn begin(&self, caller: &Caller, label: &str, edits: &[TypeEdit]) -> Result<TypeChanged> {
        until_written!(self.try_begin(caller, label, edits))
    }

    async fn try_begin(&self, caller: &Caller, label: &str, edits: &[TypeEdit]) -> Result<TypeChanged> {
        let access = self.access(caller).await?;
        access.check(Action::CreateType, &super::subject(""))?;
        access.check(Action::ChangeType, &super::subject(""))?;
        let label = tidy_label(label)?;
        let mut builder = self.builder(access.actor(), [])?;
        let id = builder.new_id()?;
        let short = name_from(&label).unwrap_or_else(|| "type".into());
        let short: String = short.chars().take(LONGEST_NAME).collect();
        let short = short.trim_end_matches('_');
        let mut tried = 1;
        let (name, guard) = loop {
            let name = if tried == 1 {
                short.to_owned()
            } else {
                format!("{short}_{tried}")
            };
            match name::check(self.storage, &name, id).await {
                Ok(guard) => break (name, guard),
                Err(Error::Invalid(_)) if tried < 30 => tried += 1,
                Err(error) => return Err(error),
            }
        };
        let mut making = Making {
            label: label.clone(),
            ..Making::default()
        };
        let mut done = Done::default();
        self.apply_all(&mut making, edits, &Beside::default(), &[], &mut done)?;
        let draft = TypeDraft {
            is_new: true,
            is_draft: true,
            making: Some(making),
            ..TypeDraft::default()
        };
        let record = draft.write_into(post_type::new_record(id, &name, &label, false)?)?;
        builder.require(guard)?;
        builder.does(id, Action::CreateType.as_str());
        builder.insert(record)?;
        self.finish(&access, &name, id, builder, done).await
    }

    /// Change the draft of a content type. The edits are done to the draft as it is now, one after the other, and all of them or
    /// none. They are one step in its history.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when a field is gone, and [`Error::Invalid`] when
    /// something is wrong or the type comes from a plugin.
    pub async fn change(&self, caller: &Caller, name: &str, edits: &[TypeEdit]) -> Result<TypeChanged> {
        until_written!(self.try_change(caller, name, edits))
    }

    async fn try_change(&self, caller: &Caller, name: &str, edits: &[TypeEdit]) -> Result<TypeChanged> {
        let (access, now) = self.load_for(caller, name, Action::ChangeType).await?;
        now.check_own()?;
        let mut making = now.making();
        let mut done = Done::default();
        if now.is_built_in && edits.iter().any(|edit| matches!(edit, TypeEdit::Set { .. })) {
            return Err(Error::Invalid(format!(
                "every site has `{name}`, so only its fields can change"
            )));
        }
        let removed: Vec<(String, Json)> = {
            let live = now.as_live().form;
            let gone = fields_gone(now.live(), &making.form)?.into_iter();
            let gone = gone.filter_map(|(path, _)| Some((path.clone(), Json::Object(live.get(&path).ok()?.1.clone()))));
            let before = now
                .draft
                .removed
                .iter()
                .map(|one| (one.path.clone(), one.field.clone()));
            gone.chain(before).collect()
        };
        self.apply_all(&mut making, edits, &now.beside(), &removed, &mut done)?;
        self.save_draft(&access, &now, making, done).await
    }

    fn apply_all(
        &self,
        making: &mut Making,
        edits: &[TypeEdit],
        beside: &Beside,
        removed: &[(String, Json)],
        done: &mut Done,
    ) -> Result<()> {
        for (index, edit) in edits.iter().enumerate() {
            self.apply(making, edit, beside, removed, done)
                .map_err(|error| numbered(index + 1, edits.len(), error))?;
        }
        Ok(())
    }

    fn apply(
        &self,
        making: &mut Making,
        edit: &TypeEdit,
        beside: &Beside,
        removed: &[(String, Json)],
        done: &mut Done,
    ) -> Result<()> {
        let form = &mut making.form;
        match edit {
            TypeEdit::Set {
                label,
                hierarchical,
                only_inside,
            } => {
                if let Some(label) = label {
                    making.label = tidy_label(label)?;
                }
                making.hierarchical = hierarchical.unwrap_or(making.hierarchical);
                making.only_inside = only_inside.unwrap_or(making.only_inside);
            }
            TypeEdit::Add(field, at) => done.made.push(form.add(field, at, beside, self.host)?),
            TypeEdit::Move(field, at) => form.go(field, at, beside)?,
            TypeEdit::Remove(field) => drop(form.remove(field)?),
            TypeEdit::Duplicate(field, at) => {
                done.made.push(form.duplicate(field, at.as_ref(), beside, self.host)?);
            }
            TypeEdit::Change { field, set, seen } => {
                // Its name can change with its label, and its id doesn't.
                let id = form.get(field)?.1[ROW_ID].as_str().unwrap_or(field).to_owned();
                let over = form.change(field, set, seen.as_ref(), beside)?;
                let (path, _) = form.get(&id)?;
                done.overwritten
                    .extend(over.into_iter().map(|(setting, was)| Overwritten {
                        field: path.clone(),
                        setting,
                        was,
                    }));
            }
            TypeEdit::BringBack(path) => {
                let (_, row) = removed.iter().find(|(one, _)| one == path).ok_or_else(|| {
                    Error::ReadAgain(format!(
                        "`{path}` isn't among what was taken away. Read the content type again"
                    ))
                })?;
                let inside = path.rsplit_once('.').map(|(above, _)| above.to_owned());
                form.put_back(row.clone(), &At::EndOf(inside), beside)?;
            }
        }
        Ok(())
    }

    /// Write `making` as the draft.
    pub(super) async fn save_draft(
        &self,
        access: &Access,
        now: &Loaded,
        making: Making,
        done: Done,
    ) -> Result<TypeChanged> {
        if making == now.making() {
            return Ok(TypeChanged {
                details: TypeDetails::of(access, now)?,
                change: None,
                made: done.made,
                overwritten: done.overwritten,
            });
        }
        let is_draft = now.differs(&making)?;
        let draft = TypeDraft {
            is_draft,
            making: Some(making),
            live: (is_draft && !now.draft.is_new).then(|| now.as_live().form),
            of: now.fields_version(),
            ..now.draft.clone()
        };
        self.write(access, now, &draft, None, Action::ChangeType, done).await
    }

    /// Put the draft live, as the caller saw it at `seen`. If somebody has changed it since, nothing is done.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when the draft has changed since, and
    /// [`Error::Invalid`] when something is missing in it.
    pub async fn publish(&self, caller: &Caller, name: &str, seen: u64) -> Result<TypeChanged> {
        until_written!(async {
            let (access, now) = self.load_for(caller, name, Action::PublishType).await?;
            now.check_own()?;
            now.is_as_seen(seen)?;
            if !now.draft.is_draft {
                return self.save_draft(&access, &now, now.making(), Done::default()).await;
            }
            let making = now.making();
            self.put_live(&access, &now, &making, None).await
        })
    }

    /// Make `wanted` what is live. `then` is a draft that there is afterwards.
    pub(super) async fn put_live(
        &self,
        access: &Access,
        now: &Loaded,
        wanted: &Making,
        then: Option<Making>,
    ) -> Result<TypeChanged> {
        if let Some((id, lack)) = wanted.form.lacks().first() {
            let label = wanted
                .form
                .get(id)
                .ok()
                .and_then(|(_, row)| row["label"].as_str().map(str::to_owned));
            let label = label.filter(|label| !label.is_empty()).unwrap_or_else(|| id.clone());
            return Err(Error::Invalid(format!(
                "the field \u{201c}{label}\u{201d} needs {} first",
                match lack.as_str() {
                    "label" => "a name",
                    "fields" => "a field inside it",
                    "kinds" => "a kind of row",
                    _ => "choices",
                }
            )));
        }
        wanted.form.whole_fields()?;
        let was = now.as_live();
        let at = Clock::now(self.host);
        let mut removed = Vec::new();
        for (path, _) in fields_gone(now.live(), &wanted.form)? {
            let (_, field) = was.form.get(&path)?;
            removed.push(Removed {
                field: Json::Object(field.clone()),
                path,
                at,
            });
        }
        let paths: Vec<String> = wanted.form.paths().into_values().collect();
        let known = |one: &&Removed| !paths.contains(&one.path) && removed.iter().all(|new| new.path != one.path);
        let before: Vec<Removed> = now.draft.removed.iter().filter(known).cloned().collect();
        removed.extend(before);
        let published = Making {
            form: wanted.form.clone().published(),
            ..wanted.clone()
        };
        let draft = TypeDraft {
            is_new: false,
            is_draft: then.is_some(),
            live: then.is_some().then(|| published.form.clone()),
            making: Some(then.unwrap_or_else(|| published.clone())),
            // It's set when the fields are written.
            of: 0,
            before: (!now.draft.is_new).then_some(was),
            removed,
        };
        self.write(
            access,
            now,
            &draft,
            Some(&published),
            Action::PublishType,
            Done::default(),
        )
        .await
    }

    /// Throw the draft away, as the caller saw it at `seen`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when the draft has changed since, and
    /// [`Error::Invalid`] when the type was never published.
    pub async fn discard(&self, caller: &Caller, name: &str, seen: u64) -> Result<TypeChanged> {
        until_written!(async {
            let (access, now) = self.load_for(caller, name, Action::DiscardType).await?;
            now.check_own()?;
            now.is_as_seen(seen)?;
            if now.draft.is_new {
                return Err(Error::Invalid(
                    "it was never published, so there's nothing else than the draft. Delete it instead".into(),
                ));
            }
            let draft = TypeDraft {
                is_draft: false,
                making: Some(now.as_live()),
                live: None,
                of: now.fields_version(),
                ..now.draft.clone()
            };
            if !now.draft.is_draft {
                return self.save_draft(&access, &now, now.making(), Done::default()).await;
            }
            self.write(&access, &now, &draft, None, Action::DiscardType, Done::default())
                .await
        })
    }

    /// Delete a content type that has no entries, with its fields and what the roles may do with it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it has entries, comes from a plugin or is
    /// one that every site has.
    pub async fn delete(&self, caller: &Caller, name: &str) -> Result<()> {
        until_written!(async {
            let (access, now) = self.load_for(caller, name, Action::DeleteType).await?;
            now.check_own()?;
            let Some(record) = now.record.as_ref().filter(|_| !now.is_built_in) else {
                return Err(Error::Invalid(format!(
                    "every site has `{name}`, so it can't be deleted"
                )));
            };
            let entries = Query::new(Kind::Post).column_eq("type", Scalar::Text(name.into()));
            let count = self.storage.count(&entries).await?;
            if count > 0 {
                return Err(Error::Invalid(format!(
                    "it has {count} entries, those in the trash included. Delete them for good first"
                )));
            }
            let mut builder = self.builder(access.actor(), [record])?;
            builder.require(Guard::new(entries, Vec::new(), conflict(Kind::PostType, record.id)))?;
            builder.does(record.id, Action::DeleteType.as_str());
            builder.delete(record)?;
            if let Some((_, group)) = &now.group {
                field_group::delete(&mut builder, group)?;
            }
            let rights = roles::for_type(roles::ADMINISTRATOR, name)
                .into_iter()
                .map(Scalar::Text);
            let rights = Query::new(Kind::RoleCapability).filter(Filter::In {
                target: Target::Column("capability".into()),
                values: rights.collect(),
            });
            for right in all(self.storage, rights).await? {
                builder.delete(&right)?;
            }
            self.storage.apply(&builder.build()).await.map(drop)
        })
    }

    /// Write `draft`, and what is live with it when something is `published`.
    async fn write(
        &self,
        access: &Access,
        now: &Loaded,
        draft: &TypeDraft,
        published: Option<&Making>,
        action: Action,
        done: Done,
    ) -> Result<TypeChanged> {
        let rows = now.record.iter().chain(now.group.iter().map(|(_, record)| record));
        let mut builder = self.builder(access.actor(), rows)?;
        let name = &now.ty.name;
        let id = now
            .record
            .as_ref()
            .map_or_else(|| builder.new_id(), |record| Ok(record.id))?;
        let mut record = match &now.record {
            Some(record) => record.clone(),
            // Its label is only here because every row has one. The dashboard has the names of posts and pages.
            None => post_type::new_record(id, name, name, now.ty.hierarchical)?,
        };
        let mut draft = draft.clone();
        if let Some(making) = published {
            draft.of = self
                .save_group(&mut builder, now, &making.label, making.form.whole_fields()?)
                .await?;
            if !now.is_built_in {
                record = post_type::as_made(record, making);
            }
            if now.draft.is_new {
                builder.require(name::no_page(self.storage, name, id).await?)?;
                roles::add_type(self.storage, &mut builder, name).await?;
            }
        }
        let record = draft.write_into(record)?;
        builder.does(id, action.as_str());
        match &now.record {
            Some(before) => builder.update(before, record)?,
            None => builder.insert(record)?,
        };
        self.finish(access, name, id, builder, done).await
    }

    async fn finish(
        &self,
        access: &Access,
        name: &str,
        id: Id,
        builder: ChangeSetBuilder<'_, H, H>,
        done: Done,
    ) -> Result<TypeChanged> {
        let change = builder.operation_id();
        match self.storage.apply(&builder.build()).await {
            // Somebody else began to work on the same type at the same moment.
            Err(Error::Duplicate { .. }) => return Err(conflict(Kind::PostType, id)),
            result => result?,
        };
        Ok(TypeChanged {
            details: TypeDetails::of(access, &self.load(name).await?)?,
            change: Some(change),
            made: done.made,
            overwritten: done.overwritten,
        })
    }
}

/// What came of some edits.
#[derive(Default)]
pub(super) struct Done {
    made: Vec<String>,
    overwritten: Vec<Overwritten>,
}

impl Loaded {
    fn is_as_seen(&self, seen: u64) -> Result<()> {
        if self.version() == seen {
            return Ok(());
        }
        Err(Error::ReadAgain(
            "somebody has changed it since. Read the content type again".into(),
        ))
    }
}
