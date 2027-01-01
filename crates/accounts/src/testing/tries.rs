//! Tries that were there before a test begins.

use laravel::db::{self, values};
use laravel::str::uuid7;

use crate::rate_limits::{Limit, Who, counted_for};

/// `times` tries of `who` a moment ago, each as [`attempt`](crate::rate_limits::attempt) writes it, for a test of what
/// happens after them. All in one question to the database, and not two for each.
pub async fn have_been(limit: Limit, who: impl Into<Who>, times: u64) -> laravel::Result<()> {
    let counted_for = counted_for(limit, who)?;
    let now = laravel::now().timestamp();
    let rows = (0..times).map(|_| values! { id: uuid7(), counted_for: counted_for.clone(), tried_at: now });
    db::table("rate_limits").insert(rows.collect::<Vec<_>>()).await?;
    Ok(())
}
