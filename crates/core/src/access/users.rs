//! The site's users, and who may change them (record 0006, decision 25):
//!
//! - Nobody gives more than they have: not a role that grants something they can't do, and not a change to
//!   a user who can do something they can't.
//! - A site always has an [`ADMINISTRATOR`], also when two people take the role from each other at the same
//!   moment.

use std::collections::{BTreeMap, BTreeSet};

use super::roles::{self, ADMINISTRATOR, CREATE_USERS, DELETE_USERS, PROMOTE_USERS, Role};
use super::{Access, Caller, Through, id, identities, text};
use crate::changeset::conflict;
use crate::content::{all, user};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Error, Guard, Id, Query, Result};

/// The status of a user who is part of the site.
pub const ACTIVE: &str = "active";

/// The status of someone who isn't any more, but has written something. Only their name is left, for that.
pub const REMOVED: &str = "removed";

/// The users who are part of the site, by name, each with the names of their roles.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<(Record, BTreeSet<String>)>> {
    let names: BTreeMap<Id, String> = roles::list(storage)
        .await?
        .into_iter()
        .map(|role| (role.id, role.name))
        .collect();
    let mut held: BTreeMap<Id, BTreeSet<String>> = BTreeMap::new();
    for row in all(storage, Query::new(Kind::UserRole)).await? {
        if let Some(name) = names.get(&id(&row, "role_id")?) {
            held.entry(id(&row, "user_id")?).or_default().insert(name.clone());
        }
    }
    let active = Query::new(Kind::User).column_eq("status", Scalar::Text(ACTIVE.into()));
    let mut users = Vec::new();
    for record in all(storage, active).await? {
        let name = text(&record, "display_name")?.to_lowercase();
        let roles = held.remove(&record.id).unwrap_or_default();
        users.push((name, record, roles));
    }
    users.sort_by(|one, other| (&one.0, one.1.id).cmp(&(&other.0, other.1.id)));
    Ok(users.into_iter().map(|(_, record, roles)| (record, roles)).collect())
}

/// What one user may do in the dashboard, with the rows that say so. [`Standing::hold`] makes a change wait for
/// it to be true when the change is written.
#[derive(Debug, Clone)]
pub struct Standing {
    access: Access,
    /// The roles they hold, by name.
    pub roles: BTreeSet<String>,
    held: Vec<Record>,
}

impl Standing {
    /// What `user` may do. Someone who isn't an active user may do nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails or a stored row isn't valid.
    pub async fn of<S: Storage>(storage: &S, user: Id) -> Result<Self> {
        // The rows first. If a role changes before the rest is read, holding these fails.
        let held = held_by(storage, user).await?;
        let caller = Caller {
            user,
            through: Through::Dashboard,
        };
        let mut access = Access::load(storage, &caller).await?;
        if !access.active {
            access.capabilities.clear();
            return Ok(Self {
                access,
                roles: BTreeSet::new(),
                held: Vec::new(),
            });
        }
        let mut names = BTreeSet::new();
        let all = roles::list(storage).await?;
        for row in &held {
            let role = id(row, "role_id")?;
            names.extend(all.iter().find(|one| one.id == role).map(|role| role.name.clone()));
        }
        Ok(Self {
            access,
            roles: names,
            held,
        })
    }

    /// Whose it is.
    #[must_use]
    pub const fn user(&self) -> Id {
        self.access.user()
    }

    /// Whether they have this capability.
    #[must_use]
    pub fn has(&self, capability: &str) -> bool {
        self.access.has(capability)
    }

    /// Whether they may do the same as in `before`.
    #[must_use]
    pub fn is_as_before(&self, before: &Self) -> bool {
        self.access.is_as_before(&before.access)
    }

    /// Refuse what they may not do.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotAllowed`] when they may not.
    pub fn require(&self, capability: &str) -> Result<()> {
        if self.has(capability) {
            Ok(())
        } else {
            Err(Error::NotAllowed(format!("this needs the capability `{capability}`")))
        }
    }

    /// Whether they may do everything that `role` grants, and so may give it. `all` is every role of the site, read at the
    /// same moment as `role`.
    ///
    /// A new content type gives the roles more to do. When that happens after this was read, the role would seem to grant
    /// more than they may, so what their own roles grant counts as it is in `all` too.
    #[must_use]
    pub fn covers(&self, role: &Role, all: &[Role]) -> bool {
        let theirs: Vec<&Role> = all.iter().filter(|one| self.roles.contains(&one.name)).collect();
        let may = |capability: &String| {
            self.has(capability) || theirs.iter().any(|one| one.capabilities.contains(capability))
        };
        role.capabilities.iter().all(may)
    }

    /// The changeset fails with a conflict if they lose or change a role before it's written. For changes
    /// that don't write their own roles.
    ///
    /// # Errors
    ///
    /// Never fails today; the signature matches the builder.
    pub fn hold<C: Clock, R: Rng>(&self, builder: &mut ChangeSetBuilder<'_, C, R>) -> Result<()> {
        for row in &self.held {
            builder.require(Guard::unchanged(row))?;
        }
        Ok(())
    }
}

/// A user to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewUser<'a> {
    /// The user's id.
    pub id: Id,
    /// What others see.
    pub name: &'a str,
    /// From [`address`].
    pub email: &'a str,
}

/// Add a user with a role, by its id. Whether anyone may is up to the caller: the first administrator is added by
/// nobody, and everyone else by accepting an invitation that [`may_give`] allowed.
///
/// A second user with the same address fails with [`Error::Duplicate`] when the changeset is applied.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the name is empty, or an error when storage fails.
pub async fn add<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    new: NewUser<'_>,
    role: Id,
) -> Result<Record> {
    if new.name.trim().is_empty() {
        return Err(Error::Invalid("a user needs a name".into()));
    }
    let record = Record::new(Kind::User, new.id)
        .with("login", Scalar::Text(free_login(storage, new.email).await?))
        .with("email", Scalar::Text(new.email.to_owned()))
        .with("display_name", Scalar::Text(new.name.to_owned()))
        .with("status", Scalar::Text(ACTIVE.into()))
        .with("fields", Scalar::Json(serde_json::json!({})));
    let record = user::create(storage, builder, record).await?;
    roles::give(builder, new.id, role)?;
    Ok(record)
}

/// The role called `name`, if `by` may invite someone with it.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when they may not, and [`Error::NotFound`] when there's no such role.
pub async fn may_give<S: Storage>(storage: &S, by: &Standing, name: &str) -> Result<Role> {
    by.require(CREATE_USERS)?;
    covered(storage, by, name).await
}

/// Give a user the role called `name`, in place of those they have.
///
/// # Errors
///
/// - [`Error::NotAllowed`] when `by` may not do it.
/// - [`Error::LastAdministrator`] when nobody would be left with that role.
/// - [`Error::NotFound`] when there's no such user or role.
/// - [`Error::Conflict`] when applied, if something it depends on changed at the same moment. Try again.
pub async fn change_role<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    by: &Standing,
    user: Id,
    name: &str,
) -> Result<()> {
    by.require(PROMOTE_USERS)?;
    if by.user() != user {
        by.hold(builder)?;
    }
    let role = covered(storage, by, name).await?;
    changeable(storage, by, user).await?;
    if role.name != ADMINISTRATOR {
        one_is_left(storage, builder, user).await?;
    }

    // A conflict is better than a user with two roles, when two people choose one at the same moment.
    let held = held_by(storage, user).await?;
    let (same, others): (Vec<_>, Vec<_>) = held
        .iter()
        .partition(|row| id(row, "role_id").is_ok_and(|one| one == role.id));
    match (same.first(), others.split_first()) {
        (Some(_), _) => {
            for row in others {
                builder.delete(row)?;
            }
        }
        (None, Some((first, rest))) => {
            builder.update(first, (*first).clone().with("role_id", Scalar::Id(role.id)))?;
            for row in rest {
                builder.delete(row)?;
            }
        }
        (None, None) => roles::give(builder, user, role.id)?,
    }
    Ok(())
}

/// Take a user off the site. Whoever has written or uploaded something leaves their name with it, and nothing else.
///
/// # Errors
///
/// The same as [`change_role`].
pub async fn remove<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    by: &Standing,
    user: Id,
) -> Result<()> {
    by.require(DELETE_USERS)?;
    if by.user() != user {
        by.hold(builder)?;
    }
    let record = changeable(storage, by, user).await?;
    one_is_left(storage, builder, user).await?;
    for row in held_by(storage, user).await? {
        builder.delete(&row)?;
    }
    for row in identities::of(storage, user).await? {
        builder.delete(&row)?;
    }

    let made = [(Kind::Post, "author_id"), (Kind::Media, "uploader_id")]
        .map(|(kind, column)| Query::new(kind).column_eq(column, Scalar::Id(user)).limit(1));
    let mut nothing = true;
    for query in &made {
        nothing = nothing && storage.query(query).await?.records.is_empty();
    }
    if nothing {
        for query in made {
            builder.require(Guard::new(query, Vec::new(), conflict(Kind::User, user)))?;
        }
        return user::delete(storage, builder, &record).await;
    }
    // Both are unique, so someone with the same address can be invited again.
    let gone = Scalar::Text(user.to_string());
    let after = record
        .clone()
        .with("login", gone.clone())
        .with("email", gone)
        .with("status", Scalar::Text(REMOVED.into()));
    user::save(storage, builder, &record, after).await?;
    Ok(())
}

/// Someone else must have the role of administrator after this changeset, if `user` has it now. Which one
/// doesn't matter, so the changeset names one of them. If that one loses it first, this fails with a
/// conflict, and the next try sees who is left.
async fn one_is_left<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    user: Id,
) -> Result<()> {
    let role = roles::find(storage, ADMINISTRATOR).await?.id;
    let holds = Query::new(Kind::UserRole).column_eq("role_id", Scalar::Id(role));
    let rows = all(storage, holds.clone()).await?;
    let mut others = Vec::new();
    for row in &rows {
        others.push((id(row, "user_id")?, row));
    }
    if others.iter().all(|(one, _)| *one != user) {
        return Ok(());
    }
    for (other, row) in others {
        let record = storage.load(Kind::User, other).await?;
        if other != user && record.is_some_and(|record| is_active(&record)) {
            // The row can be about another role by then, so its id alone says nothing.
            let refused = Error::Conflict {
                kind: Kind::UserRole.as_str(),
                id: row.id.to_string(),
            };
            let still = holds.column_eq("user_id", Scalar::Id(other));
            builder.require(Guard::new(still, vec![row.id], refused))?;
            return Ok(());
        }
    }
    Err(Error::LastAdministrator)
}

/// The user, if `by` may change them: nobody changes someone who can do more than they can.
async fn changeable<S: Storage>(storage: &S, by: &Standing, user: Id) -> Result<Record> {
    let record = storage.load(Kind::User, user).await?.ok_or(Error::NotFound)?;
    if !is_active(&record) {
        return Err(Error::NotFound);
    }
    let held = held_by(storage, user).await?;
    let all = roles::list(storage).await?;
    let mut theirs = all.iter().filter(|role| {
        held.iter()
            .any(|row| id(row, "role_id").is_ok_and(|one| one == role.id))
    });
    if theirs.all(|role| by.covers(role, &all)) {
        Ok(record)
    } else {
        Err(Error::NotAllowed("this user may do more than you".into()))
    }
}

/// The role called `name`, if it grants nothing that `by` may not do.
async fn covered<S: Storage>(storage: &S, by: &Standing, name: &str) -> Result<Role> {
    let all = roles::list(storage).await?;
    let role = all.iter().find(|role| role.name == name).ok_or(Error::NotFound)?;
    if by.covers(role, &all) {
        Ok(role.clone())
    } else {
        Err(Error::NotAllowed(format!("the role `{name}` may do more than you")))
    }
}

async fn held_by<S: Storage>(storage: &S, user: Id) -> Result<Vec<Record>> {
    all(
        storage,
        Query::new(Kind::UserRole).column_eq("user_id", Scalar::Id(user)),
    )
    .await
}

/// What a user is called, also one who has left.
#[must_use]
pub fn name_of(user: &Record) -> String {
    match user.get("display_name") {
        Some(Scalar::Text(name)) => name.clone(),
        _ => String::new(),
    }
}

/// Whether this user is part of the site.
#[must_use]
pub fn is_active(user: &Record) -> bool {
    matches!(user.get("status"), Some(Scalar::Text(status)) if status == ACTIVE)
}

/// An email address as it's stored: without spaces around it, and in lower case. `None` when it can't be
/// one.
#[must_use]
pub fn address(typed: &str) -> Option<String> {
    let email = typed.trim().to_lowercase();
    let (name, domain) = email.rsplit_once('@')?;
    let ok = !name.is_empty()
        && !name.contains('@')
        && !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.chars().count() <= 191
        && !email
            .chars()
            .any(|one| one.is_whitespace() || one.is_control() || "<>\"(),:;[]\\".contains(one));
    ok.then_some(email)
}

/// A name for the user that nobody else has, from the address. Nobody signs in with it.
async fn free_login<S: Storage>(storage: &S, email: &str) -> Result<String> {
    let name = email.split('@').next().unwrap_or_default();
    let fits = |one: &char| one.is_ascii_alphanumeric() || ".-_".contains(*one);
    let name: String = name.chars().filter(fits).take(50).collect();
    let name = if name.is_empty() { "user".to_owned() } else { name };
    let mut login = name.clone();
    for number in 2_u32.. {
        let query = Query::new(Kind::User).column_eq("login", Scalar::Text(login.clone()));
        if storage.query(&query.limit(1)).await?.records.is_empty() {
            break;
        }
        login = format!("{name}-{number}");
    }
    Ok(login)
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn an_address_is_kept_as_it_is_compared() {
        for (typed, expected) in [
            (" Ann@Example.COM\n", Some("ann@example.com")),
            ("a.b+c@sub.example.com", Some("a.b+c@sub.example.com")),
            ("ann@localhost", Some("ann@localhost")),
            ("", None),
            ("ann", None),
            ("@example.com", None),
            ("ann@", None),
            ("a@b@example.com", None),
            ("ann@.com", None),
            ("ann b@example.com", None),
            ("<ann@example.com>", None),
            ("ann@example.com, bo@example.com", None),
        ] {
            assert_eq!(address(typed).as_deref(), expected, "{typed:?}");
        }
        assert_eq!(address(&format!("{}@example.com", "a".repeat(180))), None);
    }
}
