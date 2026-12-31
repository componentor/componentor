//! What staff see of the sites that we run (record 0011, step 3). They stop one by freezing its name, which has a reason, a
//! message to the owner and an appeal already ([`crate::fair_names`]).

use std::collections::HashSet;

use laravel::db::{col, table};
use laravel::str::Uuid;

use super::{GONE, HostedSite, from_all};

/// How many the page shows.
pub const SHOWN: u64 = 100;

/// A site, and whether its name is taken or frozen by us.
#[derive(Debug, Clone)]
pub struct Listed {
    pub site: HostedSite,
    pub is_held_back: bool,
}

/// The newest sites, or those with this in their name, and how many there are. Without those that are only backups.
pub async fn list(with: &str) -> laravel::Result<(Vec<Listed>, u64)> {
    let all = || {
        let all = from_all().filter(col("wish").ne(GONE));
        if with.is_empty() {
            all
        } else {
            all.filter(col("name").contains(with))
        }
    };
    let sites: Vec<HostedSite> = all()
        .order_by(col("made_at").desc())
        .order_by(col("id").desc())
        .limit(SHOWN)
        .get()
        .await?;
    let held_back: Vec<Uuid> = table("site_names")
        .use_write_connection()
        .filter(col("id").is_in(sites.iter().map(|site| site.site_name_id).collect::<Vec<_>>()))
        .filter(col("frozen_in").is_not_null() | col("released_at").is_not_null())
        .pluck("id")
        .await?;
    let held_back: HashSet<_> = held_back.into_iter().collect();
    let sites = sites.into_iter().map(|site| Listed {
        is_held_back: held_back.contains(&site.site_name_id),
        site,
    });
    Ok((sites.collect(), all().count().await?))
}

/// How many there are in all, with the backups of deleted ones: that is what our servers have room for.
pub async fn count_all() -> laravel::Result<u64> {
    from_all().count().await
}
