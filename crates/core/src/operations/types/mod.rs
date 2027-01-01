//! Making content types and their fields, piece by piece (record 0015, decisions 34 to 39).
//!
//! | Module | What it does |
//! |---|---|
//! | `input` | reads what callers send |
//! | `view` | a type as someone who works on it sees it |
//! | `name` | which names a type can have |
//! | `change` | beginning a type, changing its draft, publishing it, throwing the draft away and deleting the type |
//! | `effects` | what publishing would do to the entries that there are |
//! | `undo` | what was done to a type, and taking it back |
//! | `news` | what others hear about a change |
//! | `brought` | the types that a plugin brings |
//!
//! Everybody works on one draft, as with menus. A few changes that belong together are done to the draft as it is then, whatever
//! others have done to it since, and are one step in its history.

mod brought;
mod change;
mod effects;
mod input;
pub(super) mod name;
mod news;
mod undo;
mod view;

pub use brought::{Brought, bring, leave, source_of};
pub use change::{Overwritten, TypeChanged};
pub use effects::{Effect, Gone};
pub use input::TypeEdit;
pub use news::TypeNews;
pub use undo::TypeChange;
pub use view::{ListedType, TypeDetails};

use std::collections::BTreeSet;

use super::Host;
use crate::access::{Access, Action, Caller, Subject};
use crate::content::type_draft::{Making, TypeDraft};
use crate::content::{FieldGroup, PostType, all, field_group, fields, post_type};
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::schema::form::{Beside, Form};
use crate::schema::{Field, Fields, Location};
use crate::{Actor, ChangeSet, ChangeSetBuilder, Error, Query, Result};

/// Who made what a site makes itself. What a plugin made is changed by the plugin.
const OWN: &str = "admin";

/// The operations on content types.
#[derive(Debug)]
pub struct Types<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// A type as it was read.
struct Loaded {
    /// It, as it's live.
    ty: PostType,
    is_built_in: bool,
    /// Its row. Posts and pages have one once somebody has worked on their fields.
    record: Option<Record>,
    draft: TypeDraft,
    /// The fields that are its own, if it has any.
    group: Option<(FieldGroup, Record)>,
    /// The fields that its entries have from elsewhere.
    others: Vec<Field>,
    /// What a new group for its fields can be called.
    free_name: String,
}

impl Loaded {
    fn version(&self) -> u64 {
        self.record.as_ref().map_or(0, |record| record.version)
    }

    fn live(&self) -> &[Field] {
        self.group.as_ref().map_or(&[], |(group, _)| &group.fields)
    }

    /// The version of the fields.
    fn fields_version(&self) -> i64 {
        self.group.as_ref().map_or(0, |(group, _)| group.schema_version)
    }

    /// What is live, as somebody would have made it.
    fn as_live(&self) -> Making {
        // Fields that were changed somewhere else than here since they were published are read again.
        let is_ours = self.draft.of == self.fields_version();
        let kept = match &self.draft.making {
            _ if !is_ours => None,
            _ if self.draft.is_draft => self.draft.live.clone(),
            making => making.as_ref().map(|making| making.form.clone()),
        };
        Making {
            label: self.ty.label.clone(),
            hierarchical: self.ty.hierarchical,
            only_inside: self.ty.only_inside,
            form: kept.unwrap_or_else(|| Form::of(self.live())),
        }
    }

    /// What people work on: the draft, or what is live.
    fn making(&self) -> Making {
        match &self.draft.making {
            Some(making) if self.draft.is_draft => making.clone(),
            _ => self.as_live(),
        }
    }

    /// Whether `making` says something else than what is live.
    fn differs(&self, making: &Making) -> Result<bool> {
        Ok(self.draft.is_new
            || making.label != self.ty.label
            || making.hierarchical != self.ty.hierarchical
            || making.only_inside != self.ty.only_inside
            || making.form.fields()? != self.live())
    }

    fn beside(&self) -> Beside {
        let live = Form::of(self.live());
        let mut taken: BTreeSet<String> = live.paths().into_values().collect();
        taken.extend(self.draft.removed.iter().map(|one| one.path.clone()));
        taken.extend(self.others.iter().map(|field| field.name.clone()));
        Beside {
            live: Fields(self.live().to_vec()),
            taken,
        }
    }

    /// Whether it can be changed here.
    fn is_own(&self) -> bool {
        self.is_built_in || self.record.as_ref().is_some_and(|record| source(record) == OWN)
    }

    fn check_own(&self) -> Result<()> {
        if self.is_own() {
            return Ok(());
        }
        Err(Error::Invalid(format!(
            "`{}` comes from a plugin, and is changed there",
            self.ty.name
        )))
    }
}

fn source(record: &Record) -> &str {
    match record.get("source") {
        Some(Scalar::Text(source)) => source,
        _ => "",
    }
}

fn subject(name: &str) -> Subject {
    Subject::of_type(name)
}

impl<'a, S: Storage, H: Host> Types<'a, S, H> {
    /// The operations on the content types in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    async fn access(&self, caller: &Caller) -> Result<Access> {
        Access::load(self.storage, caller).await
    }

    async fn load_for(&self, caller: &Caller, name: &str, action: Action) -> Result<(Access, Loaded)> {
        let access = self.access(caller).await?;
        access.check(action, &subject(name))?;
        Ok((access, self.load(name).await?))
    }

    /// The type called `name`, or [`Error::NotFound`].
    async fn load(&self, name: &str) -> Result<Loaded> {
        let query = Query::new(Kind::PostType).column_eq("name", Scalar::Text(name.into()));
        let record = self.storage.query(&query.limit(1)).await?.records.pop();
        let built_in = post_type::BUILT_IN.iter().any(|(built_in, ..)| *built_in == name);
        let ty = match &record {
            Some(record) if !built_in => PostType::from_record(record)?,
            _ if built_in => post_type::find(self.storage, name).await?,
            _ => return Err(Error::NotFound),
        };
        let place = Location::PostType(name.to_owned());
        let mut groups = Vec::new();
        for record in all(self.storage, Query::new(Kind::FieldGroup)).await? {
            groups.push((FieldGroup::from_record(&record)?, record));
        }
        let is_own = |group: &FieldGroup| group.source == OWN && group.locations == [place.clone()];
        // The one with the name of the type, if it's one of several.
        groups.sort_by_key(|(group, _)| (group.name != name, group.id));
        let own = groups.iter().position(|(group, _)| is_own(group));
        let names: Vec<&str> = groups.iter().map(|(group, _)| group.name.as_str()).collect();
        let free_name = [name.to_owned(), format!("{name}_fields")];
        let free_name = free_name.into_iter().find(|name| !names.contains(&name.as_str()));
        let free_name = free_name.unwrap_or_else(|| format!("{name}_own_fields"));
        let group = own.map(|index| groups.remove(index));
        let mine = group.as_ref().map_or(&[][..], |(group, _)| &group.fields);
        let mut others = fields::of(self.storage, &place).await?.0;
        others.retain(|field| mine.iter().all(|one| one.name != field.name));
        Ok(Loaded {
            draft: record
                .as_ref()
                .map(TypeDraft::from_record)
                .transpose()?
                .unwrap_or_default(),
            is_built_in: built_in,
            record,
            ty,
            group,
            others,
            free_name,
        })
    }

    /// A changeset by `actor`, after everything on `rows`.
    fn builder<'b>(
        &self,
        actor: Actor,
        rows: impl IntoIterator<Item = &'b Record>,
    ) -> Result<ChangeSetBuilder<'_, H, H>> {
        let clocks = rows.into_iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        ChangeSet::builder(self.host, self.host, hlc, actor, self.host.origin())
    }

    /// Make `new` the fields that entries have. Gives the version of them.
    async fn save_group(
        &self,
        builder: &mut ChangeSetBuilder<'_, H, H>,
        now: &Loaded,
        label: &str,
        new: Vec<Field>,
    ) -> Result<i64> {
        if let Some((group, record)) = &now.group {
            let mut after = group.clone();
            after.fields = new;
            if !label.is_empty() {
                label.clone_into(&mut after.title);
            }
            let is_changed = after.fields != group.fields;
            field_group::save(self.storage, builder, record, &after).await?;
            return Ok(group.schema_version + i64::from(is_changed));
        }
        if new.is_empty() {
            return Ok(0);
        }
        let title = if label.is_empty() { &now.ty.name } else { label };
        let mut group = FieldGroup::new(builder.new_id()?, &now.free_name, title);
        group.locations = vec![Location::PostType(now.ty.name.clone())];
        group.fields = new;
        field_group::create(self.storage, builder, group).await?;
        Ok(1)
    }
}
