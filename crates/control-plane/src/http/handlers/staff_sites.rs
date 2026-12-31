//! The list of sites that we run, for staff (record 0011, step 3). `http/middleware/staff.rs` hides it from everyone else.

use laravel::config::config;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::hosting::phase_of;
use super::visitor::page;
use crate::config::hosting::Hosting;
use crate::hosting::by_staff::{self, Listed};
use crate::sign_in::one_line;

pub const SITES: &str = "/staff/sites";

#[derive(Debug, Serialize)]
struct Row {
    id: Uuid,
    name: String,
    address: String,
    title: String,
    phase: &'static str,
    version: Option<String>,
    size: Option<String>,
    copied_at: Option<Timestamp>,
    made_at: Timestamp,
}

impl From<Listed> for Row {
    fn from(Listed { site, is_held_back }: Listed) -> Self {
        Self {
            id: site.id,
            phase: phase_of(&site, is_held_back),
            address: site.address(),
            size: site.copy_size(),
            name: site.name,
            title: site.title,
            version: site.version,
            copied_at: site.copied_at,
            made_at: site.made_at,
        }
    }
}

#[derive(Debug)]
#[laravel::query]
pub struct Search {
    name: Option<String>,
}

pub async fn show(session: Session, Query(Search { name }): Query<Search>) -> laravel::Result<Response> {
    let with = one_line(&name.unwrap_or_default()).to_lowercase();
    let (sites, count) = by_staff::list(&with).await?;
    let sites: Vec<Row> = sites.into_iter().map(Row::from).collect();
    let config = config();
    let limits = config.section::<Hosting>();
    let data = data! {
        sites, count, with, in_all => by_staff::count_all().await?, most => limits.most_sites,
        is_for_everyone => limits.is_for_everyone(),
    };
    page(&session, "staff-sites", data).await
}
