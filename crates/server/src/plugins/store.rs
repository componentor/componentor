//! What the database has about plugins. All copies of a site share it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use componentor_accounts::session::now;
use componentor_migrations::Release;
use componentor_plugin_package::{Hooked, Manifest, Package, Permission, SignedBy, Time};
use componentor_releases::PublicKey;
use laravel::db::{self, Builder, FromRow, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

const KIND: &str = "plugin";
/// As much as a blob of MySQL holds, and a little less.
const A_PIECE: usize = 60_000;

/// The three states of an installed plugin.
pub const ON: &str = "on";
pub const OFF: &str = "off";
pub const REMOVED: &str = "removed";

/// Who a name belongs to, when it isn't a key of somebody else.
pub const US: &str = "us";
pub const NOBODY: &str = "nobody";

/// A plugin that an administrator has installed.
#[derive(Debug, Clone, FromRow)]
pub struct Installed {
    pub id: Uuid,
    pub slug: String,
    pub status: String,
    pub version_id: Uuid,
    pub before_id: Option<Uuid>,
    pub signer: String,
    pub paused_at: Option<Timestamp>,
    pub paused_why: Option<String>,
    pub removed_at: Option<Timestamp>,
    pub installed_at: Timestamp,
    /// Only for ours: the version that the program had inside it when this one was chosen.
    pub inside: Option<String>,
}

/// One version of a plugin.
#[derive(Debug, Clone, FromRow)]
pub struct Version {
    pub id: Uuid,
    pub slug: String,
    pub version: String,
    pub digest: String,
    manifest: String,
    pub signer: String,
    pub signer_key: Option<String>,
    granted: Option<String>,
}

impl Version {
    /// What its `plugin.json` says. It was read with this version of the site or an older one, or went back from a newer.
    #[must_use]
    pub fn manifest(&self) -> Option<Manifest> {
        // Whether it works with this version is checked when it comes and when it's started, and not when it's shown.
        let any = "999999999.0.0".parse().ok()?;
        Manifest::read(self.manifest.as_bytes(), any).ok()
    }

    /// What an administrator has allowed it.
    #[must_use]
    pub fn granted(&self) -> BTreeSet<Permission> {
        // What can't be read isn't allowed.
        let granted = self.granted.as_deref().unwrap_or("[]");
        serde_json::from_str(granted).unwrap_or_default()
    }

    /// Whether an administrator has approved it at some time.
    #[must_use]
    pub const fn is_approved(&self) -> bool {
        self.granted.is_some()
    }

    #[must_use]
    pub fn key(&self) -> Option<PublicKey> {
        PublicKey::read(self.signer_key.as_deref()?)
    }
}

/// The current set or the one that is being prepared, or how a change ended.
#[derive(Debug, Clone, FromRow)]
pub struct SetRow {
    pub id: Uuid,
    pub number: i64,
    pub state: String,
    content: String,
    pub slug: String,
    pub version: String,
    pub why: Option<String>,
    pub detail: Option<String>,
    pub made_at: Timestamp,
}

pub const PREPARING: &str = "preparing";
pub const CURRENT: &str = "current";
pub const EARLIER: &str = "earlier";
pub const FAILED: &str = "failed";

/// Which plugins a set has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Content {
    /// How many are installed, also those that are off.
    pub installed: usize,
    pub plugins: Vec<Entry>,
    /// Those that are off and have elements, which can be on a page, or content types, which can have entries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<Entry>,
    /// Those that were removed and are still here, with their content types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<Entry>,
}

impl Content {
    /// Whether this isn't in it, and must be started after it.
    pub(super) fn is_new(&self, entry: &Entry) -> bool {
        entry.paused.is_none() && !self.plugins.contains(entry)
    }
}

/// How the permissions of a plugin are written in a set. A site that goes back to an older version reads the same set. 0.7.0 and
/// those before it can't read any of it with a permission that they don't know, and then no plugin works. So the newer ones are
/// in a place of their own, which is read without those that this version doesn't know.
mod granted {
    use std::collections::BTreeSet;

    use componentor_plugin_package::Permission;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize)]
    struct Written<'a> {
        granted: Vec<&'a Permission>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        granted_too: Vec<&'a Permission>,
    }

    #[derive(Deserialize)]
    struct Read {
        granted: Vec<String>,
        #[serde(default)]
        granted_too: Vec<String>,
    }

    pub fn serialize<S: Serializer>(all: &BTreeSet<Permission>, into: S) -> Result<S::Ok, S::Error> {
        let (granted, granted_too) = all.iter().partition(|one| match one {
            Permission::ReadUsers
            | Permission::ReadVisitor
            | Permission::ReadSecret(_)
            | Permission::MailServer(_)
            | Permission::Network(_)
            | Permission::SendEmail(_)
            | Permission::ReadPublished(_) => true,
            Permission::RememberVisitors
            | Permission::WriteEntries(_)
            | Permission::EmailPeople(_)
            | Permission::Webhook(_) => false,
        });
        Written { granted, granted_too }.serialize(into)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeSet<Permission>, D::Error> {
        let Read { granted, granted_too } = Read::deserialize(from)?;
        Ok(granted
            .iter()
            .chain(&granted_too)
            .filter_map(|one| one.parse().ok())
            .collect())
    }
}

/// One plugin in a set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub slug: String,
    pub version_id: Uuid,
    pub version: String,
    pub digest: String,
    pub signer: String,
    #[serde(flatten, with = "granted")]
    pub granted: BTreeSet<Permission>,
    /// What it does at which hook. By name, because another version of the site may know others.
    #[serde(default)]
    pub hooks: BTreeMap<String, Hooked>,
    /// The names of its content types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// What it does by itself, by its name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub times: BTreeMap<String, Time>,
    /// It failed too often, so it isn't called.
    pub paused: Option<String>,
}

impl SetRow {
    pub fn content(&self) -> laravel::Result<Content> {
        Ok(serde_json::from_str(&self.content)?)
    }
}

/// How a copy of the site gets on with the next set.
#[derive(Debug, Clone, FromRow)]
pub struct CopyRow {
    pub id: Uuid,
    pub is_ready: bool,
    pub trouble: Option<String>,
}

pub fn sets() -> Builder {
    db::table("package_sets")
}

pub fn copies() -> Builder {
    db::table("package_copies")
}

pub fn all_installed() -> Builder {
    db::table("installed_packages").filter(col("kind").eq(KIND))
}

pub fn versions() -> Builder {
    db::table("package_versions").filter(col("kind").eq(KIND))
}

const OF_A_SET: [&str; 9] = [
    "id", "number", "state", "content", "slug", "version", "why", "detail", "made_at",
];

/// The current set, and the one that is being prepared if there is one.
pub async fn now_and_next() -> laravel::Result<(Option<SetRow>, Option<SetRow>)> {
    let rows: Vec<SetRow> = sets()
        .use_write_connection()
        .filter(col("state").is_in([CURRENT, PREPARING]))
        .order_by("number")
        .select(OF_A_SET)
        .get()
        .await?;
    let last = |state: &str| rows.iter().rfind(|row| row.state == state).cloned();
    Ok((last(CURRENT), last(PREPARING)))
}

/// How the last change ended.
pub async fn last_change() -> laravel::Result<Option<SetRow>> {
    sets()
        .use_write_connection()
        .filter(col("state").ne(PREPARING))
        .order_by(col("number").desc())
        .select(OF_A_SET)
        .first()
        .await
}

pub async fn highest_number() -> laravel::Result<i64> {
    let highest: Option<i64> = sets()
        .use_write_connection()
        .order_by(col("number").desc())
        .value("number")
        .await?;
    Ok(highest.unwrap_or_default())
}

pub async fn installed() -> laravel::Result<Vec<Installed>> {
    all_installed().use_write_connection().order_by("slug").get().await
}

pub async fn version(id: Uuid) -> laravel::Result<Option<Version>> {
    versions()
        .use_write_connection()
        .filter(col("id").eq(id))
        .select([
            "id",
            "slug",
            "version",
            "digest",
            "manifest",
            "signer",
            "signer_key",
            "granted",
        ])
        .first()
        .await
}

/// The set that these plugins make.
pub async fn content(installed: &[Installed]) -> laravel::Result<Content> {
    let mut content = Content {
        installed: installed.len(),
        ..Content::default()
    };
    for one in installed {
        let Some(version) = version(one.version_id).await? else {
            return Err(laravel::Error::msg(format!("the version of `{}` is gone", one.slug)));
        };
        let manifest = version.manifest();
        let has_elements = manifest.as_ref().is_some_and(|manifest| !manifest.elements.is_empty());
        let types: Vec<_> = manifest.iter().flat_map(|one| one.types.keys().cloned()).collect();
        let is_needed = match one.status.as_str() {
            ON => true,
            REMOVED => !types.is_empty(),
            _ => has_elements || !types.is_empty(),
        };
        if !is_needed {
            continue;
        }
        let (hooks, times) = manifest
            .map(|manifest| (manifest.hooks, manifest.times))
            .unwrap_or_default();
        let entry = Entry {
            slug: one.slug.clone(),
            hooks: hooks
                .into_iter()
                .map(|(hook, hooked)| (hook.name().to_owned(), hooked))
                .collect(),
            types,
            times,
            version_id: version.id,
            granted: version.granted(),
            version: version.version,
            digest: version.digest,
            signer: version.signer,
            paused: one.paused_why.clone(),
        };
        match one.status.as_str() {
            ON => content.plugins.push(entry),
            REMOVED => content.away.push(entry),
            _ => content.off.push(entry),
        }
    }
    Ok(content)
}

fn signer(package: &Package) -> (String, Option<&PublicKey>) {
    match &package.signed_by {
        SignedBy::Us => (US.to_owned(), None),
        SignedBy::Other(key) => (key.fingerprint(), Some(key)),
        SignedBy::Nobody => (NOBODY.to_owned(), None),
    }
}

/// Put a package in the database. It does nothing there until somebody approves it. Returns its id, or that of the same
/// one if it's there already.
pub async fn take_in(package: &Package) -> laravel::Result<Uuid> {
    let (signer, key) = signer(package);
    let slug = &package.manifest.slug;
    let same = versions()
        .use_write_connection()
        .filter(col("slug").eq(slug) & col("digest").eq(package.digest()) & col("signer").eq(&signer))
        .value::<Uuid>("id")
        .await?;
    if let Some(id) = same {
        // It's looked at now, so the clean-up leaves it for another day.
        versions()
            .filter(col("id").eq(id))
            .update(values! { added_at: now() })
            .await?;
        return Ok(id);
    }
    let id = uuid7();
    let archive = package.to_archive();
    let manifest = package.file(componentor_plugin_package::MANIFEST).unwrap_or_default();
    db::transaction(async |_| {
        for (number, piece) in archive.chunks(A_PIECE).enumerate() {
            let number = i32::try_from(number).unwrap_or(i32::MAX);
            db::table("package_parts")
                .insert(values! { version_id: id, number: number, content: piece.to_vec() })
                .await?;
        }
        db::table("package_versions")
            .insert(values! {
                id: id, kind: KIND, slug: slug, version: package.manifest.version.to_string(), digest: package.digest(),
                manifest: String::from_utf8_lossy(manifest).into_owned(), signer: &signer,
                signer_key: key.map(PublicKey::to_text), added_at: now(),
            })
            .await
    })
    .await?;
    Ok(id)
}

/// The package itself, checked again from the beginning. `None` when it isn't there, or isn't what it was.
pub async fn package(entry: &Entry, here: Release) -> laravel::Result<Result<Package, String>> {
    let mut archive = Vec::new();
    for number in 0.. {
        // One at a time, so that no answer of the database is large.
        let piece: Option<Vec<u8>> = db::table("package_parts")
            .use_write_connection()
            .filter(col("version_id").eq(entry.version_id) & col("number").eq(number))
            .value("content")
            .await?;
        let Some(piece) = piece else { break };
        archive.extend(piece);
    }
    // That it's ours is written down with it. It can be from another version of the program, so this one may not have it.
    let is_ours = entry.signer == US;
    let read = tokio::task::spawn_blocking(move || {
        let archive = Cursor::new(archive);
        if is_ours {
            Package::from_program(archive, here)
        } else {
            Package::from_archive(archive, here)
        }
    });
    let package = match read.await? {
        Ok(package) => package,
        Err(wrong) => return Ok(Err(wrong.to_string())),
    };
    if package.digest() != entry.digest || package.manifest.slug != entry.slug || signer(&package).0 != entry.signer {
        return Ok(Err("it isn't the package that was approved".to_owned()));
    }
    Ok(Ok(package))
}

/// A key of somebody else that an administrator has approved.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Key {
    pub fingerprint: String,
    pub name: String,
    pub approved_at: Timestamp,
}

pub async fn keys() -> laravel::Result<Vec<Key>> {
    db::table("package_keys")
        .use_write_connection()
        .order_by("name")
        .order_by("fingerprint")
        .get()
        .await
}

/// Plugins with this key need a new approval.
pub async fn forget_key(key: &Key) -> laravel::Result<()> {
    db::table("package_keys")
        .filter(col("fingerprint").eq(&key.fingerprint))
        .delete()
        .await?;
    Ok(())
}

/// Whether an administrator has approved this key.
pub async fn is_approved(signer: &str) -> laravel::Result<bool> {
    db::table("package_keys")
        .use_write_connection()
        .filter(col("fingerprint").eq(signer))
        .exists()
        .await
}

pub async fn approve_key(key: &PublicKey) -> laravel::Result<()> {
    db::table("package_keys")
        .insert_or_ignore(values! { fingerprint: key.fingerprint(), name: name_of(key), approved_at: now() })
        .await?;
    Ok(())
}

/// What a key calls itself, no longer than there's room for.
#[must_use]
pub fn name_of(key: &PublicKey) -> String {
    key.name().chars().take(100).collect()
}

pub async fn approve(version: &Version, granted: &BTreeSet<Permission>) -> laravel::Result<()> {
    versions()
        .filter(col("id").eq(version.id))
        .update(values! { granted: serde_json::to_string(granted)? })
        .await?;
    Ok(())
}

/// Write down how a plugin is now, whether it's new or not. Says who it belonged to before.
pub async fn save(one: &Installed) -> laravel::Result<Option<String>> {
    let values = values! {
        slug: &one.slug, status: &one.status, version_id: one.version_id, before_id: one.before_id, signer: &one.signer,
        paused_at: one.paused_at, paused_why: one.paused_why.clone(), removed_at: one.removed_at,
        installed_at: one.installed_at, inside: one.inside.clone(),
    };
    let signer: Option<String> = all_installed()
        .use_write_connection()
        .filter(col("id").eq(one.id))
        .value("signer")
        .await?;
    if signer.is_some() {
        all_installed().filter(col("id").eq(one.id)).update(values).await?;
    } else {
        db::table("installed_packages")
            .insert(values.set("id", one.id).set("kind", KIND))
            .await?;
    }
    Ok(signer)
}

/// Write down which version the program has inside it, when that is the one that is used.
pub async fn set_inside(id: Uuid, version: &str) -> laravel::Result<()> {
    all_installed()
        .filter(col("id").eq(id))
        .update(values! { inside: version })
        .await?;
    Ok(())
}

/// Delete versions with their files.
pub async fn delete_versions(ids: Vec<Uuid>) -> laravel::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    versions().filter(col("id").is_in(ids.clone())).delete().await?;
    db::table("package_parts")
        .filter(col("version_id").is_in(ids))
        .delete()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_older_version_can_read_the_set() {
        let entry = json!({
            "slug": "shop", "version_id": Uuid::nil(), "version": "1.0.0", "digest": "", "signer": US,
            "granted": ["read-users"], "granted_too": ["write-entries:product", "fly:home"], "paused": null,
        });
        let entry: Entry = serde_json::from_value(entry).unwrap();
        let written = serde_json::to_value(&entry).unwrap();
        // What it doesn't know isn't allowed, and stops nothing else.
        assert_eq!(entry.granted.len(), 2);
        assert_eq!(written["granted"], json!(["read-users"]));
        assert_eq!(written["granted_too"], json!(["write-entries:product"]));
    }
}
