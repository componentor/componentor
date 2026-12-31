//! The first page of an account: what someone has, and whether anything needs them. Everything on it has a page of its
//! own, which the menu leads to.

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use laravel::time::ToSpan;

use super::security::{changes_of, failures_of};
use super::site_names::shown;
use super::visitor::{current, go, page};
use super::{cases, hosting, invitations, organizations};
use crate::people;
use crate::safety::{self, Period};
use crate::second_step::{self, FEW};
use crate::session::now;
use crate::sign_in::Providers;
use crate::site_names::SiteName;
use crate::{bans, passkeys, site_names};

pub const OVERVIEW: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";

/// How many site names and organizations are shown. The rest are on their own pages.
const NEWEST: u64 = 5;

/// How many changes are shown.
const LATEST: usize = 3;

pub async fn show(session: Session, has_downloads: bool) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let providers = resolve::<Providers>().await?;
    let passkeys = passkeys::list(person.id).await?.len();
    let logins = people::logins(person.id).await?.len();
    let (has_second_step, codes_left) = (
        second_step::is_on(person.id).await?,
        second_step::codes_left(person.id).await?,
    );

    // Long enough ago, it's no news. The page about signing in has all of the last 30 days.
    let lately = now() - (7 * 24).hours();
    let mut changes = changes_of(person.id, &providers).await?;
    changes.retain(|change| change.at > lately);
    changes.truncate(LATEST);
    let mut failures = failures_of(person.id, &providers).await?;
    failures.retain(|failure| failure.at > lately);
    let mut decisions = cases::decisions_for(person.id).await?;
    let a_month_ago = now() - (30 * 24).hours();
    decisions.retain(|decision| decision.waits_for_us || decision.at.is_some_and(|at| at > a_month_ago));

    let mut organizations = organizations::of(person.id).await?;
    let organizations_count = organizations.len();
    // Those that need them are above the lists in any case.
    let needing: Vec<_> = organizations.iter().filter(|one| one.needs_them()).cloned().collect();
    organizations.truncate(usize::try_from(NEWEST)?);
    let lifted = bans::lifted_lately(person.id).await?;
    let names = site_names::newest(person.id, NEWEST).await?;
    let data = data! {
        name => person.name, has_downloads, needing, organizations, organizations_count, decisions, changes, failures,
        can_make => name_for_a_site(person.id, &names).await?, can_host => crate::hosting::may_make(person.id),
        sites => hosting::rows(person.id).await?, names => shown(names),
        names_count => site_names::count(person.id).await?,
        lifted => lifted.map(|ban| data! {
            since => ban.banned_at, until => ban.lifted_at, why => ban.reason, lift_reason => ban.lift_reason,
        }),
        undo_until => safety::period(person.id).await?.map(Period::until),
        invitation => invitations::waiting(&session),
        only_way_in => logins == 1 && passkeys == 0,
        has_second_step, codes_left,
        few_codes => codes_left <= FEW && (passkeys > 0 || has_second_step),
    };
    page(&session, "overview", data).await
}

/// The newest of these names that they can make a site with right now.
async fn name_for_a_site(person: Uuid, names: &[SiteName]) -> laravel::Result<Option<Uuid>> {
    for name in names {
        if hosting::shown(person, name)
            .await?
            .is_some_and(|shown| shown.can_make())
        {
            return Ok(Some(name.id));
        }
    }
    Ok(None)
}
