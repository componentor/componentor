//! Saving users, whose fields come from field groups like those of posts and terms (record 0002,
//! decision 4). Accounts and sign-in are record 0003.

use serde_json::Map;

use super::fields::{self, Values};
use super::relation;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record};
use crate::schema::{Location, Moment};
use crate::{ChangeSetBuilder, Error, Result};

/// A user is made by signing in, which can't ask for anything. So a required field only can't be emptied.
const fn moment(new: bool) -> Moment {
    Moment {
        new,
        complete: true,
        was_complete: true,
    }
}

/// Insert a user with its field values checked, and return it as it will be stored.
///
/// # Errors
///
/// Returns [`Error::Fields`] when field values don't fit, and [`Error::Invalid`] when `user` isn't a valid
/// user.
pub async fn create<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    user: Record,
) -> Result<Record> {
    is_user(&user)?;
    let schema = fields::load(storage, builder, &Location::Users, user.id).await?;
    let values = Values {
        was: &Map::new(),
        moment: moment(true),
    };
    fields::insert(storage, builder, &schema, &Location::Users, &values, user).await
}

/// Save `after` over `before`, the user as read, with the changed field values checked. Returns it as it
/// will be stored.
///
/// # Errors
///
/// Returns [`Error::Fields`] when field values don't fit, and [`Error::Invalid`] when `after` isn't a
/// valid user.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
    after: Record,
) -> Result<Record> {
    is_user(before)?;
    is_user(&after)?;
    let schema = fields::load(storage, builder, &Location::Users, after.id).await?;
    let empty = Map::new();
    let values = Values {
        was: before.fields().unwrap_or(&empty),
        moment: moment(false),
    };
    fields::update(storage, builder, &schema, &Location::Users, &values, before, after).await
}

/// Delete a user, and with it what its fields pointed at.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when `before` isn't a user, or an error when storage fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
) -> Result<()> {
    is_user(before)?;
    relation::forget(storage, builder, Kind::User, before.id).await?;
    builder.delete(before)?;
    Ok(())
}

fn is_user(record: &Record) -> Result<()> {
    if record.kind == Kind::User {
        record.validate()
    } else {
        Err(Error::Invalid(format!("a {} is not a user", record.kind)))
    }
}
