//! A content type as someone who works on it sees it.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

use super::{Loaded, Types};
use crate::access::{Access, Action, Caller};
use crate::content::type_draft::TypeDraft;
use crate::content::{PostType, all, fields, post_type};
use crate::operations::Host;
use crate::ports::Storage;
use crate::record::Kind;
use crate::schema::form::{Form, Lack, live_at};
use crate::schema::{Field, Fields};
use crate::{Query, Result};

/// A content type with its draft.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Each says something of its own about the type.
pub struct TypeDetails {
    /// Its name in addresses and code.
    pub name: String,
    /// What people call its entries, in the draft. Empty for posts and pages, which have a name in every language.
    pub label: String,
    /// Whether they can be under each other, in the draft.
    pub hierarchical: bool,
    /// Whether they have no pages of their own, in the draft.
    pub only_inside: bool,
    /// Whether every site has it. Then only its fields can change.
    pub is_built_in: bool,
    /// Whether it was never published, so that nobody can make entries of it yet.
    pub is_new: bool,
    /// Whether the draft says something else than what is live.
    pub has_changes: bool,
    /// Whether it's changed here, and not by a plugin.
    pub is_own: bool,
    /// The version of its row.
    pub version: u64,
    /// The fields in the draft.
    pub form: Form,
    /// The names on the way to each field and kind of row of the draft that is live, by its id.
    pub live: BTreeMap<String, String>,
    /// The fields that are live.
    pub live_fields: Vec<Field>,
    /// Fields that its entries have from a plugin. Not what every type has, such as the text and what search engines are told.
    pub others: Vec<Field>,
    /// What was taken away and can be brought back, because entries still have its values: the names on the way to each, and what
    /// it's called.
    pub removed: Vec<(String, String)>,
    /// What the caller may do with it.
    pub allowed: Vec<Action>,
}

impl TypeDetails {
    pub(super) fn of(access: &Access, now: &Loaded) -> Result<Self> {
        let making = now.making();
        let live = Fields(now.live().to_vec());
        let paths = making.form.paths();
        // What was taken out of the draft, and then what was taken off the site.
        let mut removed: Vec<(String, String)> = Vec::new();
        for (path, label) in super::effects::fields_gone(now.live(), &making.form)? {
            if !making.form.moved().iter().any(|(was, _)| *was == path) {
                removed.push((path, label));
            }
        }
        for one in &now.draft.removed {
            let is_there = live_at(&live, &one.path).is_some() || paths.values().any(|path| *path == one.path);
            if !is_there {
                let label = one.field["label"].as_str().unwrap_or(&one.path);
                removed.push((one.path.clone(), label.to_owned()));
            }
        }
        let subject = super::subject(&now.ty.name);
        let may = |action: &Action| access.check(*action, &subject).is_ok();
        Ok(Self {
            name: now.ty.name.clone(),
            label: making.label.clone(),
            hierarchical: making.hierarchical,
            only_inside: making.only_inside,
            is_built_in: now.is_built_in,
            is_new: now.draft.is_new,
            has_changes: now.draft.is_new || now.draft.is_draft,
            is_own: now.is_own(),
            version: now.version(),
            removed,
            form: making.form,
            live: paths
                .into_iter()
                .filter(|(_, path)| live_at(&live, path).is_some())
                .collect(),
            live_fields: live.0,
            others: now
                .others
                .iter()
                .filter(|field| !fields::is_given(field))
                .cloned()
                .collect(),
            allowed: [
                Action::ChangeType,
                Action::DiscardType,
                Action::PublishType,
                Action::DeleteType,
            ]
            .into_iter()
            .filter(may)
            .collect(),
        })
    }

    /// What is missing before it can be published: the names on the way to the field, and what it lacks.
    #[must_use]
    pub fn lacks(&self) -> Vec<(String, Lack)> {
        let paths = self.form.paths();
        let lacks = self.form.lacks().into_iter();
        lacks
            .map(|(id, lack)| (paths.get(&id).cloned().unwrap_or(id), lack))
            .collect()
    }

    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let lacks = self.lacks();
        json!({
            "name": self.name,
            "label": self.label,
            "hierarchical": self.hierarchical,
            "only_inside": self.only_inside,
            "is_new": self.is_new,
            "has_changes": self.has_changes,
            "version": self.version,
            "fields": self.form.definitions(),
            "live": self.live_fields.iter().map(Field::to_json).collect::<Json>(),
            "from_plugins": self.others.iter().map(Field::to_json).collect::<Json>(),
            "taken_away": self.removed.iter().map(|(path, _)| path).collect::<Vec<_>>(),
            "lacks": lacks.iter().map(|(field, lack)| json!({ "field": field, "needs": lack.as_str() })).collect::<Json>(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Vec<_>>(),
        })
    }
}

/// A content type in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedType {
    /// Its name.
    pub name: String,
    /// What people call its entries.
    pub label: String,
    /// Whether it was never published.
    pub is_new: bool,
    /// Whether it has a draft with changes.
    pub has_changes: bool,
}

impl ListedType {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "name": self.name,
            "label": self.label,
            "is_new": self.is_new,
            "has_changes": self.has_changes,
        })
    }
}

impl<S: Storage, H: Host> Types<'_, S, H> {
    /// Every content type that people work with: posts and pages, and the site's own by name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not change content types.
    pub async fn list(&self, caller: &Caller) -> Result<Vec<ListedType>> {
        let access = self.access(caller).await?;
        access.check(Action::ChangeType, &super::subject(""))?;
        let rows = all(self.storage, Query::new(Kind::PostType)).await?;
        let mut found = Vec::new();
        for (name, ..) in post_type::BUILT_IN {
            found.push(ListedType {
                name: name.to_owned(),
                label: String::new(),
                is_new: false,
                has_changes: false,
            });
        }
        for row in &rows {
            let (ty, draft) = (PostType::from_record(row)?, TypeDraft::from_record(row)?);
            if let Some(built_in) = found.iter_mut().find(|one| one.name == ty.name) {
                built_in.has_changes = draft.is_draft;
            } else if !ty.hidden || draft.is_new {
                let label = draft.making.filter(|_| draft.is_draft).map(|making| making.label);
                found.push(ListedType {
                    label: label.unwrap_or(ty.label),
                    is_new: draft.is_new,
                    has_changes: draft.is_draft,
                    name: ty.name,
                });
            }
        }
        found[post_type::BUILT_IN.len()..]
            .sort_by(|one, other| (&one.label, &one.name).cmp(&(&other.label, &other.name)));
        Ok(found)
    }

    /// A content type, with its draft.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not change content types, and [`Error::NotFound`] when there's none.
    pub async fn get(&self, caller: &Caller, name: &str) -> Result<TypeDetails> {
        let (access, now) = self.load_for(caller, name, Action::ChangeType).await?;
        TypeDetails::of(&access, &now)
    }
}
