//! What an owner has chosen for a plugin, and its secrets (record 0018, Decisions 22 and 23).
//!
//! A secret is encrypted, and is only used for the places that it was typed for. When one of them changes, such as the mail
//! server in another setting, somebody must type it again: whoever can change the place doesn't get the secret with that.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::access::users::address;
use componentor_core::operations::published_pages;
use componentor_plugin_package::{Manifest, Permission, Setting, SettingKind, WrongValue};
use componentor_store_laravel::LaravelStore;
use laravel::crypt::{decrypt_string, encrypt_string};
use laravel::db::{self, Builder, FromRow, col, values};

use super::{given, webhooks};
use crate::outside::{self, Failed, Outside};

fn rows(slug: &str) -> Builder {
    db::table("package_settings").filter(col("slug").eq(slug))
}

/// As the database has it.
#[derive(Debug, Clone, Default)]
pub struct Kept {
    values: BTreeMap<String, String>,
    secrets: BTreeMap<String, Secret>,
}

/// Still encrypted.
#[derive(Clone)]
struct Secret {
    value: String,
    given_for: BTreeSet<String>,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secret")
            .field("given_for", &self.given_for)
            .finish_non_exhaustive()
    }
}

/// Why something that was typed can't be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    Value(WrongValue),
    /// It isn't the name of a server on the internet.
    NotAServer,
    NotAnEmail,
    /// One of the addresses can't be one, or it's in the site's own network.
    NotAnAddress,
    /// It's a mail server in the site's own network, and whoever runs the server hasn't allowed it.
    Inside,
    /// A secret was for another place, and must be typed again.
    TypeAgain,
}

impl Wrong {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Value(WrongValue::Missing) => "missing",
            Self::Value(WrongValue::NotAChoice) => "not-a-choice",
            Self::Value(WrongValue::NotANumber) => "not-a-number",
            Self::Value(WrongValue::NotValid) => "not-valid",
            Self::Value(WrongValue::NotThisKind) => "not-this-kind",
            Self::NotAServer => "not-a-server",
            Self::NotAnEmail => "not-an-email",
            Self::NotAnAddress => "not-an-address",
            Self::Inside => "inside",
            Self::TypeAgain => "type-again",
        }
    }
}

/// How it is with a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Given {
    No,
    Yes,
    /// For another place, or with another key of the site.
    Before,
}

/// Where a secret can go with these values.
pub(super) fn place(permission: &Permission, values: &BTreeMap<String, String>) -> Option<String> {
    match permission {
        Permission::Network(_) | Permission::Webhook(_) => Some(permission.to_string()),
        Permission::MailServer(key) => Some(format!("mail-server:{}", values.get(key)?)),
        _ => None,
    }
}

fn places(setting: &Setting, values: &BTreeMap<String, String>) -> BTreeSet<String> {
    setting.belongs_to.iter().filter_map(|one| place(one, values)).collect()
}

/// Whether the plugin may connect to the mail server in this setting.
fn is_a_server(setting: &Setting, manifest: &Manifest) -> bool {
    manifest
        .permissions
        .contains(&Permission::MailServer(setting.key.clone()))
}

/// Whether the plugin may write to the address in this setting.
fn is_an_email(setting: &Setting, manifest: &Manifest) -> bool {
    manifest
        .permissions
        .contains(&Permission::SendEmail(setting.key.clone()))
}

pub async fn read(slug: &str) -> laravel::Result<Kept> {
    #[derive(FromRow)]
    struct Row {
        key: String,
        value: String,
        given_for: Option<String>,
    }
    let all: Vec<Row> = rows(slug).use_write_connection().get().await?;
    let mut kept = Kept::default();
    for Row { key, value, given_for } in all {
        match given_for {
            Some(places) => {
                let given_for = serde_json::from_str(&places).unwrap_or_default();
                kept.secrets.insert(key, Secret { value, given_for });
            }
            None => drop(kept.values.insert(key, value)),
        }
    }
    Ok(kept)
}

impl Kept {
    /// The values that count now, without the secrets.
    #[must_use]
    pub fn now(&self, manifest: &Manifest) -> BTreeMap<String, String> {
        let mut now = BTreeMap::new();
        for setting in manifest.settings.iter().filter(|setting| !setting.is_secret()) {
            // Another version may have had other choices.
            let kept = self
                .values
                .get(&setting.key)
                .and_then(|value| setting.check(value).ok()?);
            if let Some(value) = kept.or_else(|| setting.default.clone())
                && setting.counts(&now)
            {
                now.insert(setting.key.clone(), value);
            }
        }
        now
    }

    /// Also what doesn't count now, for the page.
    #[must_use]
    pub fn value<'a>(&'a self, setting: &'a Setting) -> Option<&'a str> {
        self.values
            .get(&setting.key)
            .or(setting.default.as_ref())
            .map(String::as_str)
    }

    #[must_use]
    pub fn given(&self, setting: &Setting, values: &BTreeMap<String, String>) -> Given {
        match self.secrets.get(&setting.key) {
            None => Given::No,
            Some(secret) if !places(setting, values).is_subset(&secret.given_for) => Given::Before,
            Some(secret) if decrypt_string(&secret.value).is_err() => Given::Before,
            Some(_) => Given::Yes,
        }
    }

    /// The first setting that is missing, if one is.
    #[must_use]
    pub fn missing<'a>(&self, manifest: &'a Manifest) -> Option<&'a Setting> {
        let now = self.now(manifest);
        manifest.settings.iter().find(|setting| {
            setting.required
                && setting.counts(&now)
                && match setting.is_secret() {
                    true => self.given(setting, &now) != Given::Yes,
                    false => !now.contains_key(&setting.key),
                }
        })
    }

    /// A secret, to use at this place. Without a place, it's for the plugin itself.
    pub(super) fn secret(&self, manifest: &Manifest, key: &str, place: Option<&str>) -> Result<String, String> {
        let setting = manifest
            .settings
            .iter()
            .find(|setting| setting.key == key && setting.is_secret());
        let setting = setting.ok_or_else(|| format!("there is no secret `{}`", key.escape_debug()))?;
        let now = self.now(manifest);
        let secret = self.secrets.get(key).filter(|_| setting.counts(&now));
        let secret = secret.ok_or_else(|| format!("nobody has typed the secret `{key}`"))?;
        if let Some(place) = place {
            if !places(setting, &now).contains(place) {
                return Err(format!("the secret `{key}` isn't for `{place}`"));
            }
            if !secret.given_for.contains(place) {
                return Err(format!("the secret `{key}` was typed for another place"));
            }
        }
        decrypt_string(&secret.value).map_err(|_| format!("the secret `{key}` must be typed again"))
    }
}

impl Kept {
    /// A secret that the site checks signatures with. The plugin never sees it.
    pub(super) fn secret_that_checks(&self, manifest: &Manifest, key: &str) -> Result<String, String> {
        let is_one = |setting: &&Setting| setting.key == key && setting.checks;
        if manifest.settings.iter().find(is_one).is_none() {
            return Err(format!("no secret `{}` has `checks`", key.escape_debug()));
        }
        self.secret(manifest, key, None)
    }
}

/// What somebody typed on the page.
#[derive(Debug, Default)]
pub struct Typed {
    pub values: BTreeMap<String, String>,
    /// The secrets to forget.
    pub forget: BTreeSet<String>,
}

/// Keep it, or say what is wrong with which setting. Then nothing is changed.
pub async fn save(
    slug: &str,
    manifest: &Manifest,
    typed: &Typed,
) -> laravel::Result<Result<(), BTreeMap<String, Wrong>>> {
    let kept = read(slug).await?;
    let (mut now, mut wrong) = (BTreeMap::new(), BTreeMap::new());
    let mut new = Kept::default();
    let text = |key: &str| typed.values.get(key).map_or("", String::as_str);
    for setting in manifest.settings.iter().filter(|setting| !setting.is_secret()) {
        let key = &setting.key;
        let mut value = setting.check(text(key)).map_err(Wrong::Value);
        if let Ok(Some(name)) = &mut value
            && is_a_server(setting, manifest)
        {
            name.make_ascii_lowercase();
            match laravel::resolve::<Outside>().await?.check_mail_server(name).await {
                Ok(()) => {}
                Err(Failed::Inside) => value = Err(Wrong::Inside),
                Err(_) => value = Err(Wrong::NotAServer),
            }
        }
        if let Ok(Some(email)) = &mut value
            && is_an_email(setting, manifest)
        {
            match address(email) {
                Some(address) => *email = address,
                None => value = Err(Wrong::NotAnEmail),
            }
        }
        if let Ok(Some(addresses)) = &value
            && manifest.permissions.contains(&Permission::Webhook(key.clone()))
        {
            let mut all = addresses.split_whitespace();
            let is_one = |one: &str| outside::address(one, webhooks::LONGEST_ADDRESS).is_some();
            if all.clone().count() > webhooks::MOST || !all.all(is_one) {
                value = Err(Wrong::NotAnAddress);
            }
        }
        if let Ok(Some(page)) = &value
            && setting.kind == SettingKind::Page
            // One that isn't published now can be again.
            && kept.values.get(key) != Some(page)
        {
            let pages = published_pages(&LaravelStore::new()).await?;
            if !pages.iter().any(|one| one.translation_group.to_string() == *page) {
                value = Err(Wrong::Value(WrongValue::NotAChoice));
            }
        }
        let counts = setting.counts(&now);
        let value = match value {
            Ok(value) => value,
            Err(why) if counts => {
                wrong.insert(key.clone(), why);
                continue;
            }
            // Nobody sees what is wrong with it now.
            Err(_) => kept.values.get(key).cloned(),
        };
        if let Some(value) = value {
            if counts {
                now.insert(key.clone(), value.clone());
            }
            new.values.insert(key.clone(), value);
        } else if let Some(default) = setting.default.as_ref().filter(|_| counts) {
            now.insert(key.clone(), default.clone());
        }
    }
    for setting in manifest.settings.iter().filter(|setting| setting.is_secret()) {
        let key = &setting.key;
        let counts = setting.counts(&now);
        let old = kept.secrets.get(key).filter(|_| !typed.forget.contains(key));
        let given = old.map_or(Given::No, |_| kept.given(setting, &now));
        match setting.check(text(key)) {
            Ok(Some(value)) => {
                let secret = Secret {
                    value: encrypt_string(&value)?,
                    given_for: places(setting, &now),
                };
                new.secrets.insert(key.clone(), secret);
                continue;
            }
            Err(why) if counts && why != WrongValue::Missing => {
                wrong.insert(key.clone(), Wrong::Value(why));
            }
            _ if counts && given == Given::Before => {
                wrong.insert(key.clone(), Wrong::TypeAgain);
            }
            _ if counts && given == Given::No && setting.required => {
                wrong.insert(key.clone(), Wrong::Value(WrongValue::Missing));
            }
            _ => {}
        }
        if let Some(old) = old {
            new.secrets.insert(key.clone(), old.clone());
        }
    }
    if !wrong.is_empty() {
        return Ok(Err(wrong));
    }
    let keys: Vec<_> = manifest.settings.iter().map(|setting| setting.key.clone()).collect();
    db::transaction(async |_| {
        rows(slug).filter(col("key").is_in(keys)).delete().await?;
        let table = || db::table("package_settings");
        for (key, value) in new.values {
            table().insert(values! { slug: slug, key: key, value: value }).await?;
        }
        for (key, Secret { value, given_for }) in new.secrets {
            let given_for = serde_json::to_string(&given_for)?;
            table()
                .insert(values! { slug: slug, key: key, value: value, given_for: given_for })
                .await?;
        }
        given::has_changed(slug, given::SETTINGS).await?;
        Ok(())
    })
    .await?;
    Ok(Ok(()))
}

/// Somebody else signs the plugin now, so it gets no secret that was typed for the one before.
pub(super) async fn forget_secrets(slug: &str) -> laravel::Result<()> {
    rows(slug).filter(col("given_for").is_not_null()).delete().await?;
    Ok(())
}

pub(super) async fn delete(slug: &str) -> laravel::Result<()> {
    rows(slug).delete().await?;
    Ok(())
}
