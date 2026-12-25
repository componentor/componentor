//! The accounts elsewhere that a user signs in with, such as one at componentor.com (record 0002, decision 4).

use super::id;
use crate::content::all;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Id, Query, Result};

/// Let the account called `subject` at `provider` sign in as `user`. Applying this fails when that account signs in
/// somebody already.
///
/// # Errors
///
/// Returns an error when no id can be made.
pub fn add<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    user: Id,
    provider: &str,
    subject: &str,
) -> Result<()> {
    let record = Record::new(Kind::UserIdentity, builder.new_id()?)
        .with("user_id", Scalar::Id(user))
        .with("provider", Scalar::Text(provider.to_owned()))
        .with("subject", Scalar::Text(subject.to_owned()));
    builder.insert(record)?;
    Ok(())
}

/// Whom the account called `subject` at `provider` signs in. They may have left the site since.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn user_of<S: Storage>(storage: &S, provider: &str, subject: &str) -> Result<Option<Id>> {
    let query = Query::new(Kind::UserIdentity)
        .column_eq("provider", Scalar::Text(provider.to_owned()))
        .column_eq("subject", Scalar::Text(subject.to_owned()));
    let found = storage.query(&query.limit(1)).await?.records;
    found.first().map(|row| id(row, "user_id")).transpose()
}

/// Whether `user` can sign in with an account at `provider`.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn has<S: Storage>(storage: &S, user: Id, provider: &str) -> Result<bool> {
    let query = Query::new(Kind::UserIdentity)
        .column_eq("user_id", Scalar::Id(user))
        .column_eq("provider", Scalar::Text(provider.to_owned()));
    Ok(!storage.query(&query.limit(1)).await?.records.is_empty())
}

pub(super) async fn of<S: Storage>(storage: &S, user: Id) -> Result<Vec<Record>> {
    all(
        storage,
        Query::new(Kind::UserIdentity).column_eq("user_id", Scalar::Id(user)),
    )
    .await
}
