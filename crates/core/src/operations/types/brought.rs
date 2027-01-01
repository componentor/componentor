//! The content types that a plugin brings (record 0019, Decision 29). They're made when it's turned on, and stay when it's turned
//! off, because there can be entries of them.

use super::{OWN, name, source};
use crate::access::roles;
use crate::changeset::conflict;
use crate::content::type_draft::Making;
use crate::content::{FieldGroup, all, field_group, post_type};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::schema::{Fields, Location, form::Form};
use crate::{Actor, ChangeSet, Error, Query, Result};

/// A content type that a plugin brings, in the main language of the program.
#[derive(Debug, Clone, PartialEq)]
pub struct Brought {
    /// Its name in addresses and code.
    pub name: String,
    /// What people call its entries.
    pub label: String,
    /// Whether its entries can be under each other.
    pub hierarchical: bool,
    /// Whether its entries are only shown inside others.
    pub only_inside: bool,
    /// Its fields, besides those that every type has.
    pub fields: Fields,
}

/// What a row says of who made it, when that is the plugin with this slug.
#[must_use]
pub fn source_of(plugin: &str) -> String {
    format!("plugin:{plugin}")
}

/// Make the content types of a plugin, or change them to what it brings now. No value of any entry changes.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the site has something else with one of the names, or can't have one of the fields.
pub async fn bring<S: Storage, H: Host>(storage: &S, host: &H, plugin: &str, types: &[Brought]) -> Result<()> {
    for ty in types {
        until_written!(bring_one(storage, host, plugin, ty))?;
    }
    Ok(())
}

async fn bring_one<S: Storage, H: Host>(storage: &S, host: &H, plugin: &str, ty: &Brought) -> Result<()> {
    let source = source_of(plugin);
    let query = Query::new(Kind::PostType).column_eq("name", Scalar::Text(ty.name.clone()));
    let there = storage.query(&query.limit(1)).await?.records.pop();
    if there.as_ref().is_some_and(|there| self::source(there) != source) {
        return Err(name::taken(
            &ty.name,
            "the site has a content type with that name already",
        ));
    }
    let group = group_of(storage, &source, &ty.name).await?;
    let rows = there.iter().chain(group.iter().map(|(_, record)| record));
    let hlc = host.tick(rows.flat_map(|row| row.clocks.values().copied()).max())?;
    let mut builder = ChangeSet::builder(host, host, hlc, Actor::plugin(plugin), host.origin())?;
    let making = Making {
        label: post_type::tidy_label(&ty.label)?,
        hierarchical: ty.hierarchical,
        only_inside: ty.only_inside,
        form: Form::default(),
    };
    let id = there.as_ref().map_or_else(|| builder.new_id(), |there| Ok(there.id))?;
    match &there {
        Some(before) => builder.update(before, post_type::as_made(before.clone(), &making))?,
        None => {
            builder.require(name::check(storage, &ty.name, id).await?)?;
            let record = post_type::new_record(id, &ty.name, &ty.label, ty.hierarchical)?;
            builder.insert(post_type::as_made(record, &making).with("source", Scalar::Text(source.clone())))?
        }
    };
    // Also for one that is there: a site that was set up while it came has roles that don't know it.
    roles::add_type(storage, &mut builder, &ty.name).await?;
    match &group {
        Some((group, before)) => {
            let after = FieldGroup {
                title: making.label,
                fields: ty.fields.0.clone(),
                ..group.clone()
            };
            field_group::save(storage, &mut builder, before, &after).await?;
        }
        None if ty.fields.0.is_empty() => {}
        None => {
            let name = format!("{plugin}_{}", ty.name);
            let mut group = FieldGroup::new(builder.new_id()?, &name, &making.label);
            group.source = source;
            group.locations = vec![Location::PostType(ty.name.clone())];
            group.fields.clone_from(&ty.fields.0);
            field_group::create(storage, &mut builder, group).await?;
        }
    }
    let changes = builder.build();
    match storage.apply(&changes).await {
        // Somebody made one with this name at the same moment.
        Err(Error::Duplicate { .. }) => Err(conflict(Kind::PostType, id)),
        result => result.map(drop),
    }
}

/// The fields that the plugin gave this type.
async fn group_of<S: Storage>(storage: &S, from: &str, ty: &str) -> Result<Option<(FieldGroup, Record)>> {
    let place = Location::PostType(ty.to_owned());
    for record in all(storage, Query::new(Kind::FieldGroup)).await? {
        if source(&record) != from {
            continue;
        }
        let group = FieldGroup::from_record(&record)?;
        if group.locations == [place.clone()] {
            return Ok(Some((group, record)));
        }
    }
    Ok(None)
}

/// The plugin is gone for good. Its content types are the site's own from now on, with every entry and field.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn leave<S: Storage, H: Host>(storage: &S, host: &H, plugin: &str) -> Result<()> {
    until_written!(leave_all(storage, host, plugin))
}

async fn leave_all<S: Storage, H: Host>(storage: &S, host: &H, plugin: &str) -> Result<()> {
    let from = source_of(plugin);
    let mut rows = all(storage, Query::new(Kind::PostType)).await?;
    rows.extend(all(storage, Query::new(Kind::FieldGroup)).await?);
    rows.retain(|row| source(row) == from);
    let hlc = host.tick(rows.iter().flat_map(|row| row.clocks.values().copied()).max())?;
    let mut builder = ChangeSet::builder(host, host, hlc, Actor::plugin(plugin), host.origin())?;
    for row in rows {
        builder.update(&row, row.clone().with("source", Scalar::Text(OWN.into())))?;
    }
    storage.apply(&builder.build()).await.map(drop)
}
