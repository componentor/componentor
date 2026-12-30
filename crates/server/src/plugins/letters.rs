//! Emails from plugins to the owner of the site (record 0018, Decision 47): only to an address that an administrator has
//! typed in the settings of the plugin, and never to one that the plugin chooses.

use std::time::Duration;

use componentor_accounts::rate_limits::{Limit, Who, attempt};
use componentor_core::access::users::address;
use componentor_core::content::language;
use componentor_plugin_package::Permission;
use componentor_plugin_sdk::emails::Letter;
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::str::Uuid;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::questions::Answers;
use crate::emails::{self, New};
use crate::languages::Language;
use crate::site;

/// So many, for each plugin. Whoever fills in a form a thousand times fills no inbox with it.
const WITHIN_AN_HOUR: Limit = Limit::new("plugin-emails", 100, Duration::from_hours(1));
const LONGEST_SUBJECT: usize = 200;
const LONGEST_TEXT: usize = 50_000;

/// The same number for a plugin every time.
fn id_of(slug: &str) -> Uuid {
    let mut id = [0; 16];
    id.copy_from_slice(&Sha256::digest(slug)[..16]);
    Uuid::from_bytes(id)
}

pub(super) async fn send(answers: &Answers, letter: Letter) -> laravel::Result<Result<Value, String>> {
    if let Err(no) = answers.check(&Permission::SendEmail(letter.to.clone())) {
        return Ok(Err(no));
    }
    let is_a_line = |text: &str| !text.trim().is_empty() && !text.contains(char::is_control);
    if !is_a_line(&letter.subject) || letter.subject.chars().count() > LONGEST_SUBJECT {
        return Ok(Err(format!(
            "`subject` must be one line of at most {LONGEST_SUBJECT} characters"
        )));
    }
    if letter.text.trim().is_empty() || letter.text.len() > LONGEST_TEXT {
        return Ok(Err(format!("`text` must have 1 to {LONGEST_TEXT} bytes")));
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
        return Ok(Err("it has sent too many emails within an hour".to_owned()));
    }
    let tag = language::main(&LaravelStore::new()).await?;
    let words = Language::preferred(tag.as_str());
    let about = FluentArgs::from_iter([
        ("plugin", manifest.name.in_language(words.tag()).to_owned()),
        ("site", site::title().await?),
    ]);
    let from = words.text("email-from-plugin", &about).map_err(laravel::Error::msg)?;
    let id = emails::queue(New {
        kind: "plugin",
        to,
        name: None,
        subject: letter.subject,
        text: format!("{}\n\n-- \n{from}\n", letter.text.trim_end()),
    })
    .await?;
    emails::send_soon(id);
    Ok(Ok(true.into()))
}
