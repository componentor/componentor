//! Emails from plugins: to the owner of the site, at an address that an administrator has typed in the settings of the plugin
//! (record 0018, Decision 47), and to people whom the plugin has in its tables, where the site finds the address (record 0019).

use std::time::Duration;

use componentor_accounts::rate_limits::{Limit, Who, attempt};
use componentor_core::access::users::address;
use componentor_core::content::language;
use componentor_plugin_package::Permission;
use componentor_plugin_sdk::emails::{Letter, ToPerson};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::str::Uuid;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::questions::Answers;
use super::tables;
use crate::emails::{self, New};
use crate::languages::Language;
use crate::site;

/// So many, for each plugin. Whoever fills in a form a thousand times fills no inbox with it.
const WITHIN_AN_HOUR: Limit = Limit::new("plugin-emails", 100, Duration::from_hours(1));
/// To all the people whom a plugin has, and to each of them.
const TO_PEOPLE: Limit = Limit::new("plugin-emails-to-people", 1_000, Duration::from_hours(1));
const TO_ONE: Limit = Limit::new("plugin-emails-to-one", 20, Duration::from_hours(1));
const TOO_MANY: &str = "it has sent too many emails within an hour";
const LONGEST_SUBJECT: usize = 200;
const LONGEST_TEXT: usize = 50_000;

/// The same number for a plugin every time.
fn id_of(slug: &str) -> Uuid {
    let mut id = [0; 16];
    id.copy_from_slice(&Sha256::digest(slug)[..16]);
    Uuid::from_bytes(id)
}

/// Why this can't be sent, if it can't.
fn wrong(subject: &str, text: &str) -> Option<String> {
    let is_a_line = !subject.trim().is_empty() && !subject.contains(char::is_control);
    if !is_a_line || subject.chars().count() > LONGEST_SUBJECT {
        return Some(format!(
            "`subject` must be one line of at most {LONGEST_SUBJECT} characters"
        ));
    }
    if text.trim().is_empty() || text.len() > LONGEST_TEXT {
        return Some(format!("`text` must have 1 to {LONGEST_TEXT} bytes"));
    }
    None
}

/// To the owner.
pub(super) async fn send(answers: &Answers, letter: Letter) -> laravel::Result<Result<Value, String>> {
    if let Err(no) = answers.check(&Permission::SendEmail(letter.to.clone())) {
        return Ok(Err(no));
    }
    if let Some(no) = wrong(&letter.subject, &letter.text) {
        return Ok(Err(no));
    }
    if answers.is_a_try {
        return Ok(Ok(true.into()));
    }
    let manifest = &answers.manifest;
    let now = answers.settings().await?.now(manifest);
    // It may have been typed for another version, when it was something else.
    let Some(to) = now.get(&letter.to).and_then(|to| address(to)) else {
        return Ok(Ok(false.into()));
    };
    if !emails::are_sent().await? {
        return Ok(Ok(false.into()));
    }
    if attempt(WITHIN_AN_HOUR, Who::Thing(id_of(&manifest.slug)))
        .await?
        .is_err()
    {
        return Ok(Err(TOO_MANY.to_owned()));
    }
    queue(answers, to, letter.subject, &letter.text, "email-from-plugin").await?;
    Ok(Ok(true.into()))
}

/// To a person whom the plugin has in a table of its own (record 0019, Decision 29). The site reads the address there itself.
pub(super) async fn send_to(answers: &Answers, letter: ToPerson) -> laravel::Result<Result<Value, String>> {
    if let Err(no) = answers.check(&Permission::EmailPeople(letter.table.clone())) {
        return Ok(Err(no));
    }
    if let Some(no) = wrong(&letter.subject, &letter.text) {
        return Ok(Err(no));
    }
    let person = match tables::person(answers, &letter.table, &letter.row, &letter.column).await? {
        Ok(person) => person,
        Err(no) => return Ok(Err(no)),
    };
    if answers.is_a_try {
        return Ok(Ok(true.into()));
    }
    let Some(to) = person.as_deref().and_then(address) else {
        return Ok(Ok(false.into()));
    };
    if !emails::are_sent().await? {
        return Ok(Ok(false.into()));
    }
    // A stranger can type the address of somebody else, so nobody's inbox is filled with it.
    let slug = &answers.manifest.slug;
    if attempt(TO_ONE, Who::Thing(id_of(&format!("{slug} {to}"))))
        .await?
        .is_err()
        || attempt(TO_PEOPLE, Who::Thing(id_of(slug))).await?.is_err()
    {
        return Ok(Err(TOO_MANY.to_owned()));
    }
    queue(answers, to, letter.subject, &letter.text, "email-from-site").await?;
    Ok(Ok(true.into()))
}

/// With where it's from below it, in the main language of the site.
async fn queue(answers: &Answers, to: String, subject: String, text: &str, from: &str) -> laravel::Result<()> {
    let tag = language::main(&LaravelStore::new()).await?;
    let words = Language::preferred(tag.as_str());
    let about = FluentArgs::from_iter([
        ("plugin", answers.manifest.name.in_language(words.tag()).to_owned()),
        ("site", site::title().await?),
    ]);
    let from = words.text(from, &about).map_err(laravel::Error::msg)?;
    let id = emails::queue(New {
        kind: "plugin",
        to,
        name: None,
        subject,
        text: format!("{}\n\n-- \n{from}\n", text.trim_end()),
    })
    .await?;
    emails::send_soon(id);
    Ok(())
}
