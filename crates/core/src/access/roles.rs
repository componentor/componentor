//! The five built-in roles and what each may do, with the familiar names (record 0002, decision 5).
//!
//! Setup writes them to the site's tables with [`install`]. From then on the tables decide, so a site can
//! change what a role may do.

use std::collections::{BTreeMap, BTreeSet};

use super::{id, text};
use crate::content::{all, post_type, template};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Error, Id, Query, Result};

/// The role that may do everything. Someone always has it.
pub const ADMINISTRATOR: &str = "administrator";

/// See the site's users.
pub const LIST_USERS: &str = "list_users";
/// Invite users.
pub const CREATE_USERS: &str = "create_users";
/// Give users another role.
pub const PROMOTE_USERS: &str = "promote_users";
/// Remove users.
pub const DELETE_USERS: &str = "delete_users";
/// Change the site's settings.
pub const MANAGE_OPTIONS: &str = "manage_options";
/// Turning plugins on and off.
pub const ACTIVATE_PLUGINS: &str = "activate_plugins";
/// Installing, updating and removing plugins, and saying what they may do.
pub const INSTALL_PLUGINS: &str = "install_plugins";

/// The built-in roles, with the name people see.
pub const BUILT_IN: [(&str, &str); 5] = [
    (ADMINISTRATOR, "Administrator"),
    ("editor", "Editor"),
    ("author", "Author"),
    ("contributor", "Contributor"),
    ("subscriber", "Subscriber"),
];

/// A role, with what it grants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    /// The row's id.
    pub id: Id,
    /// Its name, such as `editor`.
    pub name: String,
    /// What people call it. For the built-in roles, a page has its own words.
    pub label: String,
    /// The names of what it grants.
    pub capabilities: BTreeSet<String>,
}

/// The site's roles, the one that grants most first.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<Role>> {
    let mut granted: BTreeMap<Id, BTreeSet<String>> = BTreeMap::new();
    for record in all(storage, Query::new(Kind::RoleCapability)).await? {
        let capability = text(&record, "capability")?;
        granted.entry(id(&record, "role_id")?).or_default().insert(capability);
    }
    let mut roles = Vec::new();
    for record in all(storage, Query::new(Kind::Role)).await? {
        roles.push(Role {
            id: record.id,
            name: text(&record, "name")?,
            label: text(&record, "label")?,
            capabilities: granted.remove(&record.id).unwrap_or_default(),
        });
    }
    roles.sort_by(|one, other| (other.capabilities.len(), &one.name).cmp(&(one.capabilities.len(), &other.name)));
    Ok(roles)
}

/// The role called `name`.
///
/// # Errors
///
/// Returns [`Error::NotFound`] when the site doesn't have it.
pub async fn find<S: Storage>(storage: &S, name: &str) -> Result<Role> {
    let role = list(storage).await?.into_iter().find(|role| role.name == name);
    role.ok_or(Error::NotFound)
}

/// The capability to do `verb` with entries of a post type, such as `edit_others_posts`. Templates are a part of the look of
/// the whole site, so they take the right that the [design](super::design) takes.
#[must_use]
pub fn capability(verb: &str, post_type: &str) -> String {
    if post_type == template::TYPE {
        return super::design::CHANGE.to_owned();
    }
    format!("{verb}_{post_type}s")
}

/// What a built-in role may do apart from post types.
#[must_use]
pub fn general(role: &str) -> &'static [&'static str] {
    match role {
        "administrator" => &[
            "read",
            "upload_files",
            "manage_categories",
            "edit_theme_options",
            MANAGE_OPTIONS,
            LIST_USERS,
            CREATE_USERS,
            "edit_users",
            DELETE_USERS,
            PROMOTE_USERS,
            ACTIVATE_PLUGINS,
            INSTALL_PLUGINS,
        ],
        "editor" => &["read", "upload_files", "manage_categories"],
        "author" => &["read", "upload_files"],
        "contributor" | "subscriber" => &["read"],
        _ => &[],
    }
}

/// What a built-in role may do with the entries of a post type. Pages are for administrators and editors.
/// Every other type works like posts.
#[must_use]
pub fn for_type(role: &str, post_type: &str) -> Vec<String> {
    let verbs: &[&str] = match (role, post_type) {
        ("administrator" | "editor", _) => &[
            "edit",
            "edit_others",
            "edit_published",
            "edit_private",
            "read_private",
            "publish",
            "delete",
            "delete_others",
            "delete_published",
            "delete_private",
        ],
        (_, "page") => &[],
        ("author", _) => &["edit", "edit_published", "publish", "delete", "delete_published"],
        ("contributor", _) => &["edit", "delete"],
        _ => &[],
    };
    verbs.iter().map(|verb| capability(verb, post_type)).collect()
}

/// Give a new site the built-in roles, with what they may do with posts, pages and the content types that it has already: a plugin
/// can bring some before anybody has set up the site. Returns their ids, in the order of [`BUILT_IN`].
///
/// # Errors
///
/// Returns an error when storage or the random source fails. A site that has them already refuses the changeset.
pub async fn install<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
) -> Result<Vec<Id>> {
    let mut types: BTreeSet<String> = post_type::BUILT_IN
        .iter()
        .map(|(name, ..)| (*name).to_owned())
        .collect();
    for record in all(storage, Query::new(Kind::PostType)).await? {
        types.insert(text(&record, "name")?);
    }
    let mut ids = Vec::new();
    // All the roles before what they may do, so that storage can write each of the two at once.
    for (name, label) in BUILT_IN {
        let id = builder.new_id()?;
        let role = Record::new(Kind::Role, id)
            .with("name", Scalar::Text(name.into()))
            .with("label", Scalar::Text(label.into()));
        builder.insert(role)?;
        ids.push(id);
    }
    for ((name, _), id) in BUILT_IN.into_iter().zip(ids.iter().copied()) {
        for capability in general(name) {
            grant(builder, id, (*capability).to_owned())?;
        }
        for post_type in &types {
            for capability in for_type(name, post_type) {
                grant(builder, id, capability)?;
            }
        }
    }
    Ok(ids)
}

/// Let the built-in roles work with a post type as they do with posts. What they may already stays.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn add_type<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    post_type: &str,
) -> Result<()> {
    for role in list(storage).await? {
        for capability in for_type(&role.name, post_type) {
            if !role.capabilities.contains(&capability) {
                grant(builder, role.id, capability)?;
            }
        }
    }
    Ok(())
}

/// Give the user a role, by its name.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the site doesn't have the role.
pub async fn assign<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    user: Id,
    role: &str,
) -> Result<()> {
    let query = Query::new(Kind::Role).column_eq("name", Scalar::Text(role.into()));
    let found = storage.query(&query.limit(1)).await?.records.pop();
    let found = found.ok_or_else(|| Error::Invalid(format!("this site has no role `{role}`")))?;
    give(builder, user, found.id)
}

/// Give the user a role, by its id.
pub(super) fn give<C: Clock, R: Rng>(builder: &mut ChangeSetBuilder<'_, C, R>, user: Id, role: Id) -> Result<()> {
    let record = Record::new(Kind::UserRole, builder.new_id()?)
        .with("user_id", Scalar::Id(user))
        .with("role_id", Scalar::Id(role));
    builder.insert(record)?;
    Ok(())
}

fn grant<C: Clock, R: Rng>(builder: &mut ChangeSetBuilder<'_, C, R>, role: Id, capability: String) -> Result<()> {
    let record = Record::new(Kind::RoleCapability, builder.new_id()?)
        .with("role_id", Scalar::Id(role))
        .with("capability", Scalar::Text(capability));
    builder.insert(record)?;
    Ok(())
}
