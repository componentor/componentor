//! What the supplier tells us about emails that didn't arrive (record 0007, Decision 8).
//!
//! The plugin checks the signature, and nothing else in a call is believed before that. Then only what is about an
//! email of ours counts.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use componentor_email::{Call, Failure, ReportError, Why};
use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;

use super::addresses;
use super::office::Office;
use super::outbox::emails;
use crate::people;
use crate::session::now;
use crate::unused;

/// What to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    Yes,
    /// It isn't signed by the supplier, or too long ago.
    NotBelieved,
    NotUnderstood,
}

fn clock() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(now().as_second().unsigned_abs())
}

/// Take a call as it came.
pub async fn take(headers: &[(&str, &str)], body: &[u8]) -> laravel::Result<Taken> {
    let office = Office::get().await?;
    let Some(sender) = office.sender() else {
        return Ok(Taken::NotBelieved);
    };
    let failures = match sender.read_report(&Call { headers, body }, clock()) {
        Ok(failures) => failures,
        Err(ReportError::NotUnderstood) => {
            tracing::error!("the email supplier told us something in a form we don't know");
            return Ok(Taken::NotUnderstood);
        }
        Err(error) => {
            tracing::warn!("a report about emails isn't believed: {error}");
            return Ok(Taken::NotBelieved);
        }
    };
    for failure in &failures {
        note(failure).await?;
    }
    Ok(Taken::Yes)
}

#[derive(db::FromRow)]
struct Sent {
    person_id: Uuid,
    address: String,
    kind: String,
}

async fn note(failure: &Failure) -> laravel::Result<()> {
    let id = failure.message_id.as_deref().and_then(|id| id.parse::<Uuid>().ok());
    // Another program can send through the same account at the supplier.
    let Some(id) = id else { return Ok(()) };
    let event = componentor_accounts::keyed_hash("email-report", &failure.event_id)?;
    let noted = db::transaction_with_attempts(people::TRIES, async |_| {
        let sent: Option<Sent> = emails()
            .use_write_connection()
            .select(["person_id", "address", "kind"])
            .filter(col("id").eq(id))
            .first()
            .await?;
        let Some(sent) = sent else { return Ok(()) };
        if people::lock(sent.person_id).await?.is_none() {
            return Ok(());
        }
        // The same news can come again for a while, also after the person has said that the address works now.
        reports().insert(values! { event: &event, seen_at: now() }).await?;
        tracing::warn!(email = %id, why = ?failure.why, "an email wasn't delivered");
        if sent.kind == super::UNUSED {
            // No email, no deletion.
            unused::stop(sent.person_id).await?;
        }
        if matches!(failure.why, Why::Address | Why::Complaint) {
            addresses::cannot_be_reached(sent.person_id, &sent.address).await?;
        }
        Ok(())
    })
    .await;
    match noted {
        // We know it already.
        Err(error) if db::is_unique_violation(&error) => Ok(()),
        noted => noted,
    }
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    reports()
        .filter(col("seen_at").le(now() - Failure::KEPT))
        .delete()
        .await?;
    Ok(())
}

fn reports() -> Builder {
    super::table("email_reports")
}
