//! What plugins have about a person (record 0018, Decision 31). Each says which of its columns hold a person, so nobody has to
//! ask the plugins themselves. They may be off, or gone.

use componentor_accounts::people::TRIES;
use futures_util::TryStreamExt as _;
use laravel::db::{self, Condition, col};
use serde_json::{Map, Value};

use super::{Made, Read, made, selections, small};
use crate::plugins::{given, store};

/// One row that is about somebody.
#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub plugin: String,
    pub table: String,
    pub row: Map<String, Value>,
}

/// The rows of a table that are about one of these: the email address and the id of a person.
fn about(made: &Made, who: &[String]) -> Option<Condition> {
    let people = made.table.columns.iter().filter(|(_, column)| column.person);
    let is_it = people.map(|(name, _)| col(name).is_in(who.to_vec()));
    is_it.reduce(|one, other| one | other)
}

/// As the site keeps them.
fn names(who: &[String]) -> Vec<String> {
    who.iter().map(|one| small(one)).collect()
}

/// Everything about this person, from every plugin that is here or was removed and isn't deleted yet.
///
/// # Errors
///
/// Fails when the database does.
pub async fn find(who: &[String]) -> laravel::Result<Vec<About>> {
    let who = names(who);
    let mut all = Vec::new();
    for plugin in store::installed().await? {
        for made in made(&plugin.slug).await? {
            let Some(is_it) = about(&made, &who) else {
                continue;
            };
            let rows = db::table(made.real_name.as_str()).filter(is_it).order_by("id");
            let rows = rows.select(selections(&made.table)).cursor::<Read>();
            let rows: Vec<Read> = rows.try_collect().await?;
            all.extend(rows.into_iter().map(|Read(row)| About {
                plugin: plugin.slug.clone(),
                table: made.name.clone(),
                row,
            }));
        }
    }
    Ok(all)
}

/// Delete all of it with every answer that may have been made from it, and say how many rows that were.
///
/// # Errors
///
/// Fails when the database does. What is gone by then stays gone.
pub async fn delete(who: &[String]) -> laravel::Result<u64> {
    let who = names(who);
    let mut deleted = 0;
    for plugin in store::installed().await? {
        let slug = &plugin.slug;
        let all = made(slug).await?.into_iter();
        let all: Vec<_> = all.filter_map(|made| Some((about(&made, &who)?, made))).collect();
        if all.is_empty() {
            continue;
        }
        deleted += db::transaction_with_attempts(TRIES, async |_| {
            let mut gone = 0;
            for (is_it, made) in &all {
                gone += db::table(made.real_name.as_str())
                    .filter(is_it.clone())
                    .delete()
                    .await?;
                given::has_changed(slug, &given::of_table(&made.name)).await?;
            }
            // What it gave pages may say something about them too.
            given::forget(slug).await?;
            Ok(gone)
        })
        .await?;
    }
    Ok(deleted)
}
