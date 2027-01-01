//! Two-factor sign-in (record 0003, Decisions 42 to 44): an authenticator app and recovery codes. A
//! passkey is a second step too, and lives in `passkeys`.
//!
//! It's on for everyone with a row in `second_steps`. While it's on, there is always an app or a passkey.
//! An app exists only while it's on.
//!
//! Recovery codes stand in for an app or a passkey that is lost, so they exist only for people who have
//! one. With two-factor sign-in on they are a second step. With it off they only pass a fresh check
//! (Decision 44), and a login alone still opens the account.

use std::pin::Pin;

use laravel::config::config;
use laravel::crypt::Encrypter;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use totp_rs::{Algorithm, Secret, Totp};

use crate::audit::{self, Action, By};
use crate::people::{self, Asker, Removed};
use crate::rate_limits::{self, CODE, Limit, TooMany, Who};
use crate::session::now;
use crate::{keyed, passkeys};

/// How many recovery codes someone gets.
pub const RECOVERY_CODES: usize = 10;

/// With this many left, or fewer, we warn.
pub const FEW: u64 = 3;

/// How the secret is encrypted and laid out, in front of it, so that either can change later.
const FORMAT: &str = "aes-256-gcm.1:";

/// What someone with two-factor sign-in on has.
#[derive(Debug, Clone, Serialize)]
pub struct SecondStep {
    pub app: Option<App>,
}

#[derive(Debug, Clone, Serialize)]
pub struct App {
    pub added_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
}

/// A person's second step, or nothing if two-factor sign-in is off.
pub async fn of(person: Uuid) -> laravel::Result<Option<SecondStep>> {
    #[derive(db::FromRow)]
    struct Row {
        app_added_at: Option<Timestamp>,
        app_last_used_at: Option<Timestamp>,
    }
    let row: Option<Row> = second_steps(person)
        .use_write_connection()
        .select(["app_added_at", "app_last_used_at"])
        .first()
        .await?;
    Ok(row.map(|row| SecondStep {
        app: row.app_added_at.map(|added_at| App {
            added_at,
            last_used_at: row.app_last_used_at,
        }),
    }))
}

/// How many recovery codes someone can still use.
pub async fn codes_left(person: Uuid) -> laravel::Result<u64> {
    let unused = codes(person).use_write_connection().filter(col("used_at").is_null());
    unused.count().await
}

pub async fn is_on(person: Uuid) -> laravel::Result<bool> {
    Ok(second_steps(person).use_write_connection().count().await? > 0)
}

/// Whether someone can prove who they are with more than a login. Then a login alone is no fresh check
/// (Decision 44).
pub async fn has_strong_proof(person: Uuid) -> laravel::Result<bool> {
    if is_on(person).await? || passkeys::has_any(person).await? {
        return Ok(true);
    }
    match laravel::resolve::<Other>().await?.0 {
        Some(has) => has(person).await,
        None => Ok(false),
    }
}

/// Whether someone has a proof that only the app knows of. See [`Accounts`](crate::Accounts).
pub type OtherProof = fn(Uuid) -> Pin<Box<dyn Future<Output = laravel::Result<bool>> + Send>>;

pub(crate) struct Other(pub Option<OtherProof>);

/// An authenticator app that shows codes for this secret. `email` and `site` are only shown
/// in the app.
fn app(secret: &str, email: &str, site: &str) -> laravel::Result<Totp> {
    // 6 digits, SHA-1 and half a minute, which is what every app supports. A code of the half-minute
    // before or after counts as well, because clocks differ.
    let secret = Secret::try_from_base32(secret)?;
    // The address of an app can't hold a colon.
    let (email, site) = (email.replace(':', " "), site.replace(':', " "));
    Ok(totp_rs::Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(6)
        .with_skew(1)
        .with_step_duration(30)
        .with_secret(secret)
        .with_issuer(Some(site))
        .with_account_name(email)
        .build()?)
}

/// A new secret, as text that can be typed.
#[must_use]
pub fn new_secret() -> String {
    Secret::generate().to_base32()
}

/// How an app takes over a secret.
#[derive(Debug, Serialize)]
pub struct Setup {
    /// For phones that open it in an app.
    pub url: String,
    /// A QR code, as the path of an SVG drawing that is `size` wide and high.
    pub drawing: String,
    pub size: i32,
    /// For typing, in groups of four.
    pub key: String,
}

pub fn setup(secret: &str, email: &str, site: &str) -> laravel::Result<Setup> {
    let url = app(secret, email, site)?.to_url()?;
    let code = QrCode::encode_text(&url, QrCodeEcc::Medium)?;
    let mut drawing = String::new();
    for y in 0..code.size() {
        for x in (0..code.size()).filter(|x| code.get_module(*x, y)) {
            drawing.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    Ok(Setup {
        url,
        drawing,
        size: code.size(),
        key: in_groups(secret),
    })
}

fn in_groups(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let groups: Vec<String> = letters.chunks(4).map(|group| group.iter().collect()).collect();
    groups.join(" ")
}

/// The half-minute that a code from the app belongs to, if it's right.
pub fn check_app(secret: &str, code: &str) -> laravel::Result<Option<i64>> {
    let now = u64::try_from(now().as_second())?;
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    Ok(match app(secret, "", "")?.check(&code, now) {
        Some(half_minute) => Some(i64::try_from(half_minute)?),
        None => None,
    })
}

/// New recovery codes: 12 letters and digits each, which is 60 random bits.
#[must_use]
pub fn new_codes() -> Vec<String> {
    (0..RECOVERY_CODES)
        .map(|_| {
            let random = Secret::generate().to_base32().to_lowercase();
            format!("{}-{}-{}", &random[..4], &random[4..8], &random[8..12])
        })
        .collect()
}

/// A recovery code without what people add or mix up while typing. The codes have no 0, 1 or 8.
#[must_use]
pub fn plain(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_lowercase() {
            '0' => 'o',
            '1' => 'l',
            '8' => 'b',
            other => other,
        })
        .collect()
}

/// An app whose first code was right.
#[derive(Debug, Clone)]
pub struct ProvedApp {
    pub secret: String,
    /// The half-minute of that code, so it can't be used again.
    pub last_code: i64,
}

/// Turn two-factor sign-in on, and sign out every other browser. `new_codes` must have been saved by the
/// person. Any codes from before stop working, because they were made for less. Says whether it happened:
/// it needs an app or a passkey, and must have been off.
pub async fn turn_on(asker: Asker, app: Option<ProvedApp>, new_codes: &[String]) -> laravel::Result<bool> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || is_on(by.person).await? {
            return Ok(false);
        }
        if app.is_none() && !passkeys::has_any(by.person).await? {
            return Ok(false);
        }
        if !passkeys::has_any(by.person).await? {
            people::protection_begins(by).await?;
        }
        db::table("second_steps")
            .insert(values! { person_id: by.person, turned_on_at: now() })
            .await?;
        if write_codes(by.person, new_codes).await? {
            audit::record(by, Action::RecoveryCodesReplaced, None, None).await?;
        }
        people::start_new_round(asker).await?;
        audit::record(by, Action::TwoFactorOn, None, None).await?;
        if let Some(app) = &app {
            write_app(by, app).await?;
        }
        Ok(true)
    })
    .await
}

/// Turn it off. The app goes with it. Passkeys stay, and so do the recovery codes of whoever has one.
pub async fn turn_off(asker: Asker) -> laravel::Result<bool> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || !is_on(by.person).await? {
            return Ok(false);
        }
        second_steps(by.person).delete().await?;
        people::end_if_unprotected(by.person).await?;
        audit::record(by, Action::TwoFactorOff, None, None).await?;
        Ok(true)
    })
    .await
}

/// Everything here of a person.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    second_steps(person).delete().await?;
    codes(person).delete().await?;
    Ok(())
}

/// Add an app next to a passkey, or in place of another app.
pub async fn add_app(asker: Asker, app: ProvedApp) -> laravel::Result<bool> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || !is_on(asker.by.person).await? {
            return Ok(false);
        }
        write_app(asker.by, &app).await?;
        Ok(true)
    })
    .await
}

/// Take away the app. A passkey must be left, or two-factor sign-in must be turned off instead.
pub async fn remove_app(asker: Asker) -> laravel::Result<Removed> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || !of(by.person).await?.is_some_and(|second| second.app.is_some()) {
            return Ok(Removed::NotTheirs);
        }
        if !passkeys::has_any(by.person).await? {
            return Ok(Removed::LastSecondStep);
        }
        second_steps(by.person)
            .update(values! {
                app_secret: None::<String>,
                app_last_code: None::<i64>,
                app_added_at: None::<Timestamp>,
                app_last_used_at: None::<Timestamp>,
            })
            .await?;
        audit::record(by, Action::AppRemoved, None, None).await?;
        Ok(Removed::Done("The authenticator app".to_owned()))
    })
    .await
}

async fn write_app(by: By, app: &ProvedApp) -> laravel::Result<()> {
    second_steps(by.person)
        .update(values! {
            app_secret: seal(by.person, &app.secret)?,
            app_last_code: app.last_code,
            app_added_at: now(),
            app_last_used_at: None::<Timestamp>,
        })
        .await?;
    audit::record(by, Action::AppAdded, None, None).await
}

/// Give someone with a passkey, two-factor sign-in on or a proof that the app knows of their recovery codes, which they must have saved.
/// Any old ones stop working. Two-factor sign-in stays as it is.
pub async fn save_codes(asker: Asker, new_codes: &[String]) -> laravel::Result<bool> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || !has_strong_proof(by.person).await? {
            return Ok(false);
        }
        let action = if write_codes(by.person, new_codes).await? {
            Action::RecoveryCodesReplaced
        } else {
            Action::RecoveryCodesAdded
        };
        audit::record(by, action, None, None).await?;
        Ok(true)
    })
    .await
}

/// Says whether there were others, which are gone now.
async fn write_codes(person: Uuid, new_codes: &[String]) -> laravel::Result<bool> {
    let replaced = codes(person).delete().await? > 0;
    let rows = new_codes.iter().map(|code| {
        Ok(values! { id: uuid7(), person_id: person, code_hash: keyed::hash(&for_codes(person), &plain(code))? })
    });
    let rows = rows.collect::<laravel::Result<Vec<_>>>()?;
    db::table("recovery_codes").insert(rows).await?;
    Ok(replaced)
}

/// Which code was right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Used {
    App,
    RecoveryCode,
}

impl Used {
    /// Its name in the audit log.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::RecoveryCode => "recovery_code",
        }
    }
}

/// The limits on codes for one person.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// For every code.
    short: Limit,
    /// For wrong codes from the app, which are short enough to guess. A recovery code isn't.
    in_a_day: Limit,
}

/// While signing in.
pub const SIGNING_IN: Limits = Limits {
    short: rate_limits::SECOND_STEP,
    in_a_day: rate_limits::SECOND_STEP_IN_A_DAY,
};

/// While signed in, to confirm who it is.
pub const CONFIRMING: Limits = Limits {
    short: rate_limits::FRESH_CHECK,
    in_a_day: rate_limits::FRESH_CHECK_IN_A_DAY,
};

/// What came of a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    Right(Used),
    Wrong,
    /// There were too many wrong codes from the app in a day, so this one wasn't checked. Recovery codes
    /// and passkeys still work.
    Paused,
    TooMany(TooMany),
}

/// Try a code from the app, or a recovery code, within the limits. A right one is used up: of two tries
/// at the same moment, on any copy of the app, the database lets one through.
///
/// A right code from the app doesn't count towards the day. It does until it's known to be right, so
/// tries at the same moment can't get more guesses out of it.
pub async fn try_code(by: By, code: &str, limits: Limits) -> laravel::Result<Tried> {
    let person = Who::Person(by.person);
    let counted = match rate_limits::attempt_all(&[(CODE, Who::Address(by.ip)), (limits.short, person)]).await? {
        Ok(counted) => counted,
        Err(too_many) => return Ok(Tried::TooMany(too_many)),
    };
    let used = if looks_like_app_code(code) {
        let Ok(today) = rate_limits::attempt(limits.in_a_day, person).await? else {
            rate_limits::take_back(counted).await?;
            return Ok(Tried::Paused);
        };
        let used = use_app_code(by.person, code).await?;
        if used {
            today.take_back().await?;
        }
        used.then_some(Used::App)
    } else {
        use_recovery(by, code).await?
    };
    Ok(used.map_or(Tried::Wrong, Tried::Right))
}

/// Try a recovery code by itself, for an app where it's a way in. Only the address has a limit: 60 random bits
/// can't be guessed, and a limit for each person would let strangers keep them out.
pub async fn try_recovery_code(by: By, code: &str) -> laravel::Result<Tried> {
    if let Err(too_many) = rate_limits::attempt(CODE, by.ip).await? {
        return Ok(Tried::TooMany(too_many));
    }
    let used = use_recovery(by, code).await?;
    Ok(used.map_or(Tried::Wrong, Tried::Right))
}

/// How long codes from this person's app are paused, if they are.
pub async fn paused(person: Uuid, limits: Limits) -> laravel::Result<Option<TooMany>> {
    rate_limits::is_reached(limits.in_a_day, Who::Person(person)).await
}

/// Six digits. No recovery code looks like that, and nothing else is ever compared with the app.
fn looks_like_app_code(code: &str) -> bool {
    let mut digits = code.chars().filter(|c| !c.is_whitespace());
    digits.by_ref().take(6).filter(char::is_ascii_digit).count() == 6 && digits.next().is_none()
}

async fn use_recovery(by: By, code: &str) -> laravel::Result<Option<Used>> {
    if use_recovery_code(by.person, code).await? {
        audit::record(by, Action::RecoveryCodeUsed, None, None).await?;
        return Ok(Some(Used::RecoveryCode));
    }
    Ok(None)
}

async fn use_app_code(person: Uuid, code: &str) -> laravel::Result<bool> {
    let secret: Option<Option<String>> = second_steps(person).use_write_connection().value("app_secret").await?;
    let Some(sealed) = secret.flatten() else {
        return Ok(false);
    };
    let Some(half_minute) = check_app(&open(person, &sealed)?, code)? else {
        return Ok(false);
    };
    let used = second_steps(person)
        // The app could have been replaced a moment ago.
        .filter(col("app_secret").eq(&sealed) & col("app_last_code").lt(half_minute))
        .update(values! { app_last_code: half_minute, app_last_used_at: now() })
        .await?;
    Ok(used == 1)
}

async fn use_recovery_code(person: Uuid, code: &str) -> laravel::Result<bool> {
    let code = plain(code);
    if code.is_empty() {
        return Ok(false);
    }
    let used = codes(person)
        .filter(col("code_hash").is_in(keyed::hashes(&for_codes(person), &code)?) & col("used_at").is_null())
        .update(values! { used_at: now() })
        .await?;
    Ok(used == 1)
}

/// Encrypts the secret together with whose it is. So nobody who can write to the database can give
/// someone else's account their own secret.
fn seal(person: Uuid, secret: &str) -> laravel::Result<String> {
    let encrypter = Encrypter::from_config(&config().app)?;
    Ok(format!(
        "{FORMAT}{}",
        encrypter.encrypt_string(&format!("{person}:{secret}"))?
    ))
}

fn open(person: Uuid, sealed: &str) -> laravel::Result<String> {
    let encrypter = Encrypter::from_config(&config().app)?;
    sealed
        .strip_prefix(FORMAT)
        .and_then(|sealed| encrypter.decrypt_string(sealed).ok())
        .and_then(|text| text.strip_prefix(&format!("{person}:")).map(str::to_owned))
        .ok_or_else(|| laravel::Error::msg("the secret of an authenticator app can't be read"))
}

fn for_codes(person: Uuid) -> String {
    format!("recovery-code {person}")
}

fn second_steps(person: Uuid) -> Builder {
    db::table("second_steps").filter(col("person_id").eq(person))
}

fn codes(person: Uuid) -> Builder {
    db::table("recovery_codes").filter(col("person_id").eq(person))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_codes_are_random_and_forgive_how_they_are_typed() {
        let codes = new_codes();
        let different: std::collections::BTreeSet<_> = codes.iter().collect();
        assert_eq!((codes.len(), different.len()), (10, 10));
        for code in &codes {
            assert_eq!((code.len(), plain(code).len()), (14, 12), "{code}");
            assert!(!code.contains(['0', '1', '8', '9']), "{code}");
        }
        assert_eq!(plain(" ABCD efgh_2345\n"), "abcdefgh2345");
        assert_eq!(plain("0l1o-8b"), "ollobb");
        assert_eq!(plain("  - "), "");
    }

    #[test]
    fn only_six_digits_are_a_code_from_an_app() {
        for code in ["123456", " 123 456\n", "000000"] {
            assert!(looks_like_app_code(code), "{code}");
        }
        for code in [
            "",
            "12345",
            "1234567",
            "12345a",
            "123-456",
            "１２３４５６",
            "abcd-efgh-2345",
        ] {
            assert!(!looks_like_app_code(code), "{code}");
        }
        assert!(new_codes().iter().all(|code| !looks_like_app_code(code)));
    }

    #[test]
    fn an_app_gets_a_secret_of_160_bits_and_the_name_of_the_account() {
        let secret = new_secret();
        assert_eq!(secret.len(), 32);
        assert_ne!(secret, new_secret());
        let setup = setup(&secret, "a:b@example.com", "Componentor").unwrap();
        assert!(
            setup.url.starts_with("otpauth://totp/Componentor:a%20b%40example.com?"),
            "{}",
            setup.url
        );
        assert!(setup.url.contains(&format!("secret={secret}")) && setup.url.contains("issuer=Componentor"));
        assert_eq!(setup.key.replace(' ', ""), secret);
        assert!(setup.size >= 21 && setup.drawing.starts_with("M0 0h1v1h-1z"));
    }
}
