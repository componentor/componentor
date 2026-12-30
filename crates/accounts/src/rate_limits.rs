//! Limits that are counted in the database, so they hold after a restart and across copies of the
//! app (record 0003, Decision 31).
//!
//! Laravel's own limiter lets tries through again little by little, which allows almost twice as many
//! as the record says. Its count also lives wherever `CACHE_STORE` points, which can be memory.

use std::net::IpAddr;
use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::keyed;
use crate::session::now;

/// At most `tries` within any period of the length `within`.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    name: &'static str,
    pub tries: u64,
    pub within: Duration,
}

impl Limit {
    /// A limit of an app's own. `name` must differ from every other one's.
    #[must_use]
    pub const fn new(name: &'static str, tries: u64, within: Duration) -> Self {
        assert!(within.as_secs() <= LONGEST.as_secs(), "tries are kept only for a day");
        Self { name, tries, within }
    }
}

/// Who tries: an address, or a person whose account it's about.
#[derive(Debug, Clone, Copy)]
pub enum Who {
    Address(IpAddr),
    Person(Uuid),
    /// Something of the app's own that nobody signs in as.
    Thing(Uuid),
}

impl From<IpAddr> for Who {
    fn from(ip: IpAddr) -> Self {
        Self::Address(ip)
    }
}

const TEN_MINUTES: Duration = Duration::from_mins(10);
const A_DAY: Duration = Duration::from_hours(24);

/// Starting or finishing a sign-in, for each address.
pub const SIGN_IN: Limit = Limit {
    name: "sign-in",
    tries: 20,
    within: TEN_MINUTES,
};

/// Asking for a passkey, for each address. It has a limit of its own, so that asking doesn't use up the
/// tries.
pub const PASSKEY_START: Limit = Limit {
    name: "passkey-start",
    tries: 20,
    within: TEN_MINUTES,
};

/// Trying a passkey, for each address.
pub const PASSKEY: Limit = Limit {
    name: "passkey",
    tries: 20,
    within: TEN_MINUTES,
};

/// Trying a code from an app or a recovery code, for each address.
pub const CODE: Limit = Limit {
    name: "code",
    tries: 20,
    within: TEN_MINUTES,
};

/// Trying such a code to finish a sign-in, for each person. Only someone who already has one of the
/// person's logins gets this far.
pub const SECOND_STEP: Limit = Limit {
    name: "second-step",
    tries: 5,
    within: TEN_MINUTES,
};

/// Trying such a code while signed in, for each person. It's counted apart from [`SECOND_STEP`], so that
/// whoever took over a login can't keep its owner from throwing them out.
pub const FRESH_CHECK: Limit = Limit {
    name: "fresh-check",
    tries: 5,
    within: TEN_MINUTES,
};

/// Wrong codes from an app to finish a sign-in, for each person. Without it, someone who keeps a stolen
/// login could guess slowly for ever, and would probably succeed within a year.
pub const SECOND_STEP_IN_A_DAY: Limit = Limit {
    name: "second-step-in-a-day",
    tries: 30,
    within: A_DAY,
};

/// The same while signed in, counted apart like [`FRESH_CHECK`].
pub const FRESH_CHECK_IN_A_DAY: Limit = Limit {
    name: "fresh-check-in-a-day",
    tries: 30,
    within: A_DAY,
};

/// The longest period of any limit, after which a try says nothing.
const LONGEST: Duration = A_DAY;

/// How long to wait before the next try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooMany {
    pub wait: Duration,
}

/// A try that was let through and counted.
#[derive(Debug, Clone, Copy)]
pub struct Try {
    id: Uuid,
}

impl Try {
    /// Stop counting it. That's safe only when it was no guess: another limit refused it before anything
    /// was checked, or it was right. Until now every other try saw it, so none got through because of it.
    pub async fn take_back(self) -> laravel::Result<()> {
        tries().filter(col("id").eq(self.id)).delete().await?;
        Ok(())
    }
}

/// Count a try. A refused one doesn't count, so waiting always helps.
///
/// The try is written before the others are counted. Of tries at the same moment, each one therefore
/// sees all that were written before it, and no more than the limit get through. Perhaps fewer, if
/// they all see each other.
pub async fn attempt(limit: Limit, who: impl Into<Who>) -> laravel::Result<Result<Try, TooMany>> {
    let who = who.into();
    let this = Try { id: uuid7() };
    tries()
        .insert(values! { id: this.id, counted_for: counted_for(limit, who)?, tried_at: now() })
        .await?;
    if recent(limit, who)?.count().await? <= limit.tries {
        return Ok(Ok(this));
    }

    this.take_back().await?;
    Ok(Err(TooMany {
        wait: until_the_oldest_ends(limit, who).await?,
    }))
}

/// Count a try for several limits. If one refuses it, it counts for none.
pub async fn attempt_all(limits: &[(Limit, Who)]) -> laravel::Result<Result<Vec<Try>, TooMany>> {
    let mut counted = Vec::with_capacity(limits.len());
    for (limit, who) in limits {
        match attempt(*limit, *who).await? {
            Ok(one) => counted.push(one),
            Err(too_many) => {
                take_back(counted).await?;
                return Ok(Err(too_many));
            }
        }
    }
    Ok(Ok(counted))
}

/// [`Try::take_back`] for several.
pub async fn take_back(tries: Vec<Try>) -> laravel::Result<()> {
    for one in tries {
        one.take_back().await?;
    }
    Ok(())
}

/// Whether the next try would be refused. Only for telling people: [`attempt`] decides.
pub async fn is_reached(limit: Limit, who: impl Into<Who>) -> laravel::Result<Option<TooMany>> {
    let who = who.into();
    if recent(limit, who)?.count().await? < limit.tries {
        return Ok(None);
    }
    let wait = until_the_oldest_ends(limit, who).await?;
    Ok(Some(TooMany { wait }))
}

fn recent(limit: Limit, who: Who) -> laravel::Result<Builder> {
    let counted_for = counted_for(limit, who)?;
    Ok(tries()
        .use_write_connection()
        .filter(col("counted_for").eq(counted_for) & col("tried_at").gt(now() - limit.within)))
}

async fn until_the_oldest_ends(limit: Limit, who: Who) -> laravel::Result<Duration> {
    let oldest = recent(limit, who)?.order_by(col("tried_at")).value("tried_at").await?;
    Ok(oldest.map_or(limit.within, |oldest: Timestamp| {
        let left = (oldest + limit.within).as_second() - now().as_second();
        Duration::from_secs(u64::try_from(left).unwrap_or(0).max(1))
    }))
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    tries().filter(col("tried_at").le(now() - LONGEST)).delete().await?;
    Ok(())
}

/// Who a try is counted for, as a keyed hash: addresses are kept only in the audit log (Decision 29).
pub fn counted_for(limit: Limit, who: impl Into<Who>) -> laravel::Result<String> {
    let who = match who.into() {
        Who::Address(ip) => network(ip),
        Who::Person(id) | Who::Thing(id) => id.to_string(),
    };
    keyed::hash("rate-limit", &format!("{}\n{who}", limit.name))
}

/// One connection has a single IPv4 address, but at least a whole /64 of IPv6 addresses.
fn network(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => {
            let [a, b, c, d, ..] = ip.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
        }
    }
}

fn tries() -> Builder {
    db::table("rate_limits")
}

#[cfg(test)]
mod tests {
    use super::network;

    #[test]
    fn a_connection_counts_as_one_whatever_address_it_uses() {
        for (ip, expected) in [
            ("203.0.113.7", "203.0.113.7"),
            ("::ffff:203.0.113.7", "203.0.113.7"),
            ("2001:db8:1:2::1", "2001:db8:1:2::/64"),
            ("2001:db8:1:2:ffff:ffff:ffff:ffff", "2001:db8:1:2::/64"),
            ("2001:db8:1:3::1", "2001:db8:1:3::/64"),
        ] {
            assert_eq!(network(ip.parse().unwrap()), expected, "{ip}");
        }
    }
}
