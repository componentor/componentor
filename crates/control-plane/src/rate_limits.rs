//! The limits (record 0003, Decision 31), with those that only this app has.

use std::time::Duration;

pub use componentor_accounts::rate_limits::*;

const A_DAY: Duration = Duration::from_hours(24);

/// Downloading everything we store about a person, for each person.
pub const DOWNLOAD: Limit = Limit::new("download", 5, A_DAY);

/// Changing one's name, for each person.
pub const RENAME: Limit = Limit::new("rename", 10, A_DAY);

/// Choosing another contact address, for each person.
pub const CONTACT: Limit = Limit::new("contact", 10, A_DAY);

/// Asking whether a site name is free, for each person.
pub const CHECK_SITE_NAME: Limit = Limit::new("check-site-name", 30, Duration::from_mins(1));

/// Reserving a site name, releasing it or taking it back, for each person.
pub const CHANGE_SITE_NAME: Limit = Limit::new("change-site-name", 10, Duration::from_hours(1));

/// Making, starting, stopping, deleting and bringing back a site, for each person. All of them count together.
pub const CHANGE_SITE: Limit = Limit::new("change-site", 30, Duration::from_hours(1));

/// Making sites, for each address. Somebody with many accounts gets no further, and a class or an office that shares one
/// has to wait until the next day, or can write to us.
pub const NEW_SITES_FROM_HERE: Limit = Limit::new("new-sites-from-here", 10, A_DAY);

/// Making sites, for everybody together. The setting `HOSTING_NEW_A_DAY` says how many.
#[must_use]
pub const fn new_sites(in_a_day: u64) -> Limit {
    Limit::new("new-sites", in_a_day, A_DAY)
}

/// Reporting a site, for each address.
pub const REPORT_A_SITE: Limit = Limit::new("report-a-site", 20, A_DAY);

/// Codes that a site asks about and that aren't good, for each address. Many sites can ask from one address, so a good code
/// works also after this many.
pub const WRONG_SITE_CODE: Limit = Limit::new("wrong-site-code", 300, Duration::from_mins(1));

/// Creating an organization or an invitation to one, for each person. Both count together.
pub const ORGANIZE: Limit = Limit::new("organize", 10, A_DAY);

/// Opening an invitation link, for each IP address.
pub const OPEN_INVITATION: Limit = Limit::new("open-invitation", 20, Duration::from_hours(1));
