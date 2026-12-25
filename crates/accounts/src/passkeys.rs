//! Passkeys (record 0003, Decisions 42 and 43): a key pair on someone's device, which only works after
//! the device has checked the person's face, fingerprint or PIN. So a passkey counts as both steps.
//!
//! `webauthn-rs` checks what a device answers: that it belongs to our question, our site and the public
//! key we know, and that the device checked the person. Here is what it leaves to us: whose passkey it is, and
//! that a question works once.

use std::time::Duration;

use laravel::config::config;
use laravel::db::{self, Builder, col, values};
use laravel::session::Session;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use webauthn_rs::prelude::{
    CreationChallengeResponse, DiscoverableAuthentication, Passkey, PasskeyAuthentication, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse, Url, WebauthnError,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};
use webauthn_rs_proto::{CollectedClientData, ResidentKeyRequirement};

use crate::audit::{self, Action};
use crate::people::{self, Asker, Entry, Removed};
use crate::second_step;
use crate::session::{hex, now};

/// What a device answers with, when it has made a passkey and when it uses one.
pub use webauthn_rs::prelude::{PublicKeyCredential as UsedPasskey, RegisterPublicKeyCredential as NewPasskey};

/// The name of this way of signing in, next to the keys of the providers.
pub const KEY: &str = "passkey";

/// How long someone may take to answer.
pub const IN_TIME: Duration = Duration::from_mins(5);

const QUESTION: &str = "passkey.question";

/// Our site, as devices know it. A passkey is tied to the domain in `APP_URL` and works nowhere else.
///
/// `name` is shown only when a passkey is made.
fn site(name: &str) -> laravel::Result<Webauthn> {
    let url = Url::parse(&config().app.url)?;
    let Some(domain) = url.domain() else {
        return Err(laravel::Error::msg(
            "APP_URL must have a domain name, because passkeys are tied to it",
        ));
    };
    Ok(WebauthnBuilder::new(domain, &url)?
        .rp_name(name)
        .timeout(IN_TIME)
        .build()?)
}

/// What a passkey is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    SignIn,
    /// Sign in to the account they already have, and then connect the login that is waiting.
    Join,
    /// Finish a sign-in that began at a provider.
    SecondStep,
    /// Confirm who they are (Decision 44).
    Confirm,
    /// Make a new one.
    Add,
}

/// What the device was asked. It stays on the server, in the session: whoever could choose it could use
/// an old answer again.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Challenge {
    /// Any passkey for this site. The answer says whose it is.
    Anyone(DiscoverableAuthentication),
    /// One of a person's own.
    Person(PasskeyAuthentication),
    New(PasskeyRegistration),
}

/// A question to a device. It can be answered once, in the browser that got it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    pub purpose: Purpose,
    /// Whose passkey must answer, unless anyone's may.
    pub person: Option<Uuid>,
    /// Where to go afterwards: one of our own paths.
    pub next: Option<String>,
    challenge: Challenge,
    asked_at: i64,
}

impl Question {
    fn keep(session: &Session, purpose: Purpose, person: Option<Uuid>, next: Option<String>, challenge: Challenge) {
        let asked_at = now().as_second();
        session.put(
            QUESTION,
            Self {
                purpose,
                person,
                next,
                challenge,
                asked_at,
            },
        );
    }

    /// The question that this browser got. It's gone afterwards, whatever happens.
    pub fn take(session: &Session) -> Option<Self> {
        let question: Self = session.pull(QUESTION)?;
        let age = u64::try_from(now().as_second() - question.asked_at).ok()?;
        (age < IN_TIME.as_secs()).then_some(question)
    }
}

/// Ask for any passkey for this site, so that nobody has to type who they are.
///
/// The library's function is meant for suggestions while typing, so it asks the browser to wait for
/// those. We ask when a button is pressed.
pub fn ask_anyone(
    session: &Session,
    purpose: Purpose,
    next: Option<String>,
) -> laravel::Result<RequestChallengeResponse> {
    let (mut options, challenge) = site("")?.start_discoverable_authentication()?;
    options.mediation = None;
    Question::keep(session, purpose, None, next, Challenge::Anyone(challenge));
    Ok(options)
}

/// Ask for one of a person's own passkeys, if they have any.
pub async fn ask(
    session: &Session,
    purpose: Purpose,
    person: Uuid,
    next: Option<String>,
) -> laravel::Result<Option<RequestChallengeResponse>> {
    let theirs = keys(person).await?;
    if theirs.is_empty() {
        return Ok(None);
    }
    let (options, challenge) = site("")?.start_passkey_authentication(&theirs)?;
    Question::keep(session, purpose, Some(person), next, Challenge::Person(challenge));
    Ok(Some(options))
}

/// Whom a new passkey is for. The device shows all three names, and we keep none of them.
#[derive(Debug, Clone, Copy)]
pub struct Owner<'a> {
    pub id: Uuid,
    pub name: &'a str,
    pub email: &'a str,
    /// The name of the site.
    pub site: &'a str,
}

/// Ask a device to make a passkey that it doesn't have yet.
pub async fn ask_for_new(session: &Session, owner: Owner<'_>) -> laravel::Result<CreationChallengeResponse> {
    let known = keys(owner.id).await?.iter().map(|key| key.cred_id().clone()).collect();
    let (mut options, challenge) =
        site(owner.site)?.start_passkey_registration(owner.id, owner.email, owner.name, Some(known))?;
    // The device must keep it, or it couldn't be found without typing who you are.
    if let Some(device) = &mut options.public_key.authenticator_selection {
        device.resident_key = Some(ResidentKeyRequirement::Required);
        device.require_resident_key = true;
    }
    Question::keep(session, Purpose::Add, Some(owner.id), None, Challenge::New(challenge));
    Ok(options)
}

/// What an answer proves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proved {
    /// Whose it is, and the round of their sessions when it was still there. Whatever takes it away and
    /// starts a new round at the same moment ends the session that begins with this.
    Person(Entry),
    /// The device counts how often a passkey is used, and the count went back. So someone may have copied
    /// the passkey. It proves nothing, and its owner must know.
    Copied {
        person: Uuid,
        passkey: Uuid,
    },
    Nothing,
}

/// Check an answer to a question.
pub async fn check(answer: &PublicKeyCredential, question: &Question) -> laravel::Result<Proved> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        person_id: Uuid,
        credential: String,
        counter: i64,
    }

    // The library refuses pages inside another site's page only for new passkeys.
    let framed = serde_json::from_slice::<CollectedClientData>(&answer.response.client_data_json)
        .map_or(true, |page| page.cross_origin.unwrap_or(false));
    if framed {
        return Ok(Proved::Nothing);
    }

    let site = site("")?;
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Locked, so that two answers at the same moment are counted one after the other.
        let row: Option<Row> = passkeys()
            .select(["id", "person_id", "credential", "counter"])
            .filter(col("credential_hash").eq(hash(answer.get_credential_id())))
            .lock_for_update()
            .first()
            .await?;
        let Some(row) = row else { return Ok(Proved::Nothing) };

        // Whose it is, by our own list. The device may say it too, and must say it if we didn't ask for
        // someone.
        let says = answer.get_user_unique_id();
        let theirs = says.map_or(question.person.is_some(), |id| id == row.person_id.as_bytes());
        if !theirs || question.person.is_some_and(|person| person != row.person_id) {
            return Ok(Proved::Nothing);
        }

        // While the passkey is locked, nobody can take it away. So this is a round in which it was there.
        let Some(round) = people::round(row.person_id).await? else {
            return Ok(Proved::Nothing);
        };
        let mut key: Passkey = serde_json::from_str(&row.credential)?;
        let result = match &question.challenge {
            Challenge::Anyone(asked) => site.finish_discoverable_authentication_v2(answer, asked.clone(), &key),
            Challenge::Person(asked) => site.finish_passkey_authentication(answer, asked),
            Challenge::New(_) => return Ok(Proved::Nothing),
        };
        let copied = Proved::Copied {
            person: row.person_id,
            passkey: row.id,
        };
        let result = match result {
            Ok(result) if result.user_verified() => result,
            Err(WebauthnError::CredentialPossibleCompromise) => return Ok(copied),
            Ok(_) | Err(_) => return Ok(Proved::Nothing),
        };
        // The library compares with the count when the question was asked, and this with the count now.
        let counter = i64::from(result.counter());
        if (counter > 0 || row.counter > 0) && counter <= row.counter {
            return Ok(copied);
        }

        key.update_credential(&result);
        passkeys()
            .filter(col("id").eq(row.id))
            .update(values! { credential: serde_json::to_string(&key)?, counter: counter, last_used_at: now() })
            .await?;
        Ok(Proved::Person(Entry {
            person: row.person_id,
            round,
        }))
    })
    .await
}

/// How many passkeys an account can have, so that nobody can fill it without end.
pub const MOST: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    Done,
    /// The account has [`MOST`] already.
    Full,
    /// The answer wasn't good, or came too late.
    No,
}

/// Keep a new passkey.
pub async fn add(
    asker: Asker,
    name: &str,
    answer: &RegisterPublicKeyCredential,
    question: &Question,
) -> laravel::Result<Added> {
    let by = asker.by;
    let Challenge::New(asked) = &question.challenge else {
        return Ok(Added::No);
    };
    if question.person != Some(by.person) {
        return Ok(Added::No);
    }
    let Ok(key) = site("")?.finish_passkey_registration(answer, asked) else {
        return Ok(Added::No);
    };
    let credential = serde_json::to_string(&key)?;

    let added = db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Added::No);
        }
        if !second_step::has_strong_proof(by.person).await? {
            people::protection_begins(by).await?;
        }
        let id = uuid7();
        if of(by.person).count().await? >= MOST {
            return Ok(Added::Full);
        }
        passkeys()
            .insert(values! {
                id: id,
                person_id: by.person,
                credential_hash: hash(key.cred_id()),
                credential: &credential,
                counter: 0_i64,
                name: name,
                added_at: now(),
            })
            .await?;
        audit::record(by, Action::PasskeyAdded, Some(id), None).await?;
        Ok(Added::Done)
    })
    .await;
    match added {
        // A device never gives two passkeys the same ID, so this one was sent twice, or isn't honest.
        Err(error) if db::is_unique_violation(&error) => Ok(Added::No),
        added => added,
    }
}

/// A passkey as its owner sees it.
#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct Info {
    pub id: Uuid,
    pub name: String,
    pub added_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
}

/// A person's passkeys, oldest first.
pub async fn list(person: Uuid) -> laravel::Result<Vec<Info>> {
    of(person)
        .select(["id", "name", "added_at", "last_used_at"])
        .order_by(col("added_at"))
        .order_by(col("id"))
        .get()
        .await
}

pub async fn has_any(person: Uuid) -> laravel::Result<bool> {
    Ok(of(person).count().await? > 0)
}

/// Take away a passkey. There must be another way in after it: another passkey, or what the app knows of.
/// `other_way` is asked while the person is locked. The recovery codes go with the last one, unless two-factor sign-in is on.
pub async fn remove<F: Future<Output = laravel::Result<bool>> + Send>(
    asker: Asker,
    id: Uuid,
    other_way: impl Fn() -> F + Send + Sync,
) -> laravel::Result<Removed> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Removed::NotTheirs);
        }
        let theirs = list(by.person).await?;
        let Some(passkey) = theirs.iter().find(|passkey| passkey.id == id) else {
            return Ok(Removed::NotTheirs);
        };
        if theirs.len() == 1 {
            if !other_way().await? {
                return Ok(Removed::LastOne);
            }
            let second = second_step::of(by.person).await?;
            if second.is_some_and(|second| second.app.is_none()) {
                return Ok(Removed::LastSecondStep);
            }
        }

        passkeys()
            .filter(col("id").eq(id) & col("person_id").eq(by.person))
            .delete()
            .await?;
        people::end_if_unprotected(by.person).await?;
        audit::record(by, Action::PasskeyRemoved, Some(id), None).await?;
        Ok(Removed::Done(passkey.name.clone()))
    })
    .await
}

/// Everything here of a person.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    passkeys().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

async fn keys(person: Uuid) -> laravel::Result<Vec<Passkey>> {
    let all: Vec<String> = of(person).order_by(col("id")).pluck("credential").await?;
    Ok(all
        .iter()
        .map(|key| serde_json::from_str(key))
        .collect::<Result<_, _>>()?)
}

fn hash(credential_id: &[u8]) -> String {
    hex(&Sha256::digest(credential_id))
}

fn of(person: Uuid) -> Builder {
    passkeys().use_write_connection().filter(col("person_id").eq(person))
}

fn passkeys() -> Builder {
    db::table("passkeys")
}
