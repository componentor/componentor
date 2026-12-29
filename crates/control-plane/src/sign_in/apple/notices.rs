//! What Apple tells us by itself (Decision 40): that somebody withdrew their permission, stopped or started the
//! forwarding of a hidden address, or deleted their Apple account.
//!
//! These come from the internet and answer nothing that we asked. So only Apple's signature counts, and that they are for
//! us and new. Each has an ID, and counts once. Apple's documentation doesn't say whether it tries again, so whoever
//! calls hears clearly whether we took it: a mistake of ours for a moment isn't "no".

use std::time::Duration;

use laravel::config::config;
use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

use componentor_accounts::keyed_hash;

use super::keys::{Signed, signed_by_apple};
use super::{ISSUER, KEY, Setup, is_for, setup};
use crate::emails;
use crate::people::{self, LoginAt};
use crate::session::{self, now};

const DAY: Duration = Duration::from_hours(24);

/// Apple gives no end. An older one could be a copy that somebody kept.
const TAKEN_FOR: Duration = DAY.saturating_mul(7);

/// How far Apple's clock can be ahead of ours.
const AHEAD: Duration = Duration::from_mins(5);

/// How long we remember one, which must be longer than it's taken.
const REMEMBERED_FOR: Duration = DAY.saturating_mul(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Also when we knew it already, or it's about nobody here.
    Yes,
    NotUnderstood,
    /// Not signed by Apple, not for us, or too old.
    NotBelieved,
    /// Apple's keys can't be had right now.
    CannotTell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    PermissionWithdrawn,
    ForwardingStopped,
    ForwardingStarted,
    AccountDeleted,
}

impl What {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "consent-revoked" => Self::PermissionWithdrawn,
            "email-disabled" => Self::ForwardingStopped,
            "email-enabled" => Self::ForwardingStarted,
            // Apple's documentation has had both.
            "account-delete" | "account-deleted" => Self::AccountDeleted,
            _ => return None,
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::PermissionWithdrawn => "consent-revoked",
            Self::ForwardingStopped => "email-disabled",
            Self::ForwardingStarted => "email-enabled",
            Self::AccountDeleted => "account-deleted",
        }
    }
}

struct Notice {
    /// Apple's ID for it.
    id: String,
    what: What,
    /// Whom it is about.
    user_id: String,
    at: Timestamp,
}

/// Take a call as it came.
pub async fn hear(body: &[u8]) -> laravel::Result<Heard> {
    let Setup::Ready(client) = setup(&config()) else {
        return Ok(Heard::NotBelieved);
    };
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let Some(payload) = body["payload"].as_str() else {
        return Ok(Heard::NotUnderstood);
    };
    let claims = match signed_by_apple(payload).await? {
        Signed::Yes(claims) => claims,
        Signed::No => return Ok(Heard::NotBelieved),
        Signed::CannotTell => return Ok(Heard::CannotTell),
    };
    if claims["iss"] != ISSUER {
        return Ok(Heard::NotBelieved);
    }
    if !is_for(&claims, client.id()) {
        // Apple signed it, so its words can be in the log. If this ever is another identifier of ours, somebody must know.
        tracing::warn!(for_whom = %claims["aud"], "a notice from Apple isn't for APPLE_CLIENT_ID");
        return Ok(Heard::NotBelieved);
    }
    let made_at = claims["iat"].as_i64().and_then(|at| Timestamp::from_second(at).ok());
    let Some(made_at) = made_at.filter(|at| *at > now() - TAKEN_FOR && *at < now() + AHEAD) else {
        return Ok(Heard::NotBelieved);
    };
    let Some(notice) = read(&claims, made_at) else {
        tracing::error!("Apple told us something in a form we don't know");
        return Ok(Heard::NotUnderstood);
    };
    notice.act().await?;
    Ok(Heard::Yes)
}

fn read(claims: &Value, made_at: Timestamp) -> Option<Notice> {
    let id = claims["jti"].as_str().filter(|id| !id.is_empty())?;
    // An object in Apple's documentation, and an object inside a text for some who get them.
    let event = match &claims["events"] {
        Value::String(json) => serde_json::from_str(json).ok()?,
        event => event.clone(),
    };
    Some(Notice {
        id: id.to_owned(),
        what: What::of(event["type"].as_str()?)?,
        user_id: event["sub"].as_str()?.to_owned(),
        at: moment(&event["event_time"])?.min(made_at),
    })
}

/// The documentation shows seconds without saying so. Milliseconds are so much larger that both can be told apart.
fn moment(value: &Value) -> Option<Timestamp> {
    const NOBODY_LIVES_THEN: i64 = 100_000_000_000;
    let at = value.as_i64()?;
    let seconds = if at > NOBODY_LIVES_THEN { at / 1000 } else { at };
    Timestamp::from_second(seconds).ok()
}

impl Notice {
    async fn act(&self) -> laravel::Result<()> {
        // Whose it is can change until that person's row is locked. Then we look at the next one.
        while let Some(login) = people::login_at(KEY, &self.user_id).await? {
            if self.act_on(login.person_id).await? {
                break;
            }
        }
        Ok(())
    }

    /// Says whether the login was this person's, or nobody's any more.
    async fn act_on(&self, person: Uuid) -> laravel::Result<bool> {
        let done = db::transaction_with_attempts(people::TRIES, async |_| {
            people::lock(person).await?;
            let login = match people::login_at(KEY, &self.user_id).await? {
                Some(login) if login.person_id == person => login,
                other => return Ok(other.is_none()),
            };
            // First, so that the same one at the same moment stops here.
            notices()
                .insert(values! {
                    notice: keyed_hash("apple-notice", &self.id)?,
                    person_id: login.person_id,
                    login_id: login.id,
                    what: self.what.name(),
                    happened_at: self.at,
                    heard_at: now(),
                })
                .await?;
            self.change(&login).await?;
            Ok(true)
        })
        .await;
        match done {
            // We know it already.
            Err(error) if db::is_unique_violation(&error) => Ok(true),
            done => done,
        }
    }

    async fn change(&self, login: &LoginAt) -> laravel::Result<()> {
        let person = login.person_id;
        match self.what {
            What::PermissionWithdrawn => session::end_started_with(person, KEY, self.at).await,
            What::ForwardingStopped | What::ForwardingStarted => {
                let Some(address) = &login.email else { return Ok(()) };
                if self.is_out_of_date(login.id).await? {
                    return Ok(());
                }
                if self.what == What::ForwardingStopped {
                    emails::addresses::cannot_be_reached(person, address).await
                } else {
                    emails::addresses::can_be_reached(person, address).await
                }
            }
            // Whoever deleted it can't have connected it after that.
            What::AccountDeleted if login.connected_at > self.at => Ok(()),
            What::AccountDeleted => people::login_is_gone(login).await,
        }
    }

    /// Whether we've heard something newer about forwarding: they needn't come in order.
    async fn is_out_of_date(&self, login: Uuid) -> laravel::Result<bool> {
        let both = [What::ForwardingStopped, What::ForwardingStarted].map(What::name);
        notices()
            .filter(col("login_id").eq(login) & col("what").is_in(both) & col("happened_at").gt(self.at))
            .exists()
            .await
    }
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    notices()
        .filter(col("heard_at").le(now() - REMEMBERED_FOR))
        .delete()
        .await?;
    Ok(())
}

/// Those about a person whose account is being deleted.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    notices().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

fn notices() -> Builder {
    db::table("apple_notices")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn both_ways_to_write_an_event_are_read() {
        let made_at = Timestamp::from_second(1_800_000_000).unwrap();
        let event = json!({ "type": "account-deleted", "sub": "001.a", "event_time": 1_799_999_000 });
        for events in [event.clone(), json!(event.to_string())] {
            let notice = read(&json!({ "jti": "a", "events": events }), made_at).unwrap();
            assert_eq!(
                (notice.what, notice.at.as_second()),
                (What::AccountDeleted, 1_799_999_000)
            );
        }
        let with = |name: &str, value: Value| {
            let mut event = event.clone();
            event[name] = value;
            read(&json!({ "jti": "a", "events": event }), made_at)
        };
        assert_eq!(
            with("event_time", json!(1_799_999_000_123_i64)).unwrap().at.as_second(),
            1_799_999_000
        );
        // Nothing happens after it was told.
        assert_eq!(with("event_time", json!(1_900_000_000)).unwrap().at, made_at);
        assert_eq!(
            with("type", json!("account-delete")).unwrap().what,
            What::AccountDeleted
        );
        for (name, value) in [
            ("type", json!("something-new")),
            ("type", Value::Null),
            ("sub", json!(1)),
            ("event_time", json!("now")),
        ] {
            assert!(with(name, value.clone()).is_none(), "{name}: {value}");
        }
        for claims in [
            json!({ "events": event }),
            json!({ "jti": "", "events": event }),
            json!({ "jti": "a", "events": "{" }),
        ] {
            assert!(read(&claims, made_at).is_none(), "{claims}");
        }
    }

    #[test]
    fn a_notice_is_remembered_for_longer_than_it_is_taken() {
        assert!(REMEMBERED_FOR > TAKEN_FOR + AHEAD);
    }
}
