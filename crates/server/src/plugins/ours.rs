//! The plugins that come inside the program (record 0018, Decision 43), and how those that are installed follow it to
//! another version.
//!
//! **Nothing else is ours.** They are built with the program and are part of its file, so the signature on the program covers
//! them too. They have none of their own, and what somebody sends never counts as one, whatever it calls itself.
//!
//! **When the program has another version, the plugin goes along,** forward and back. If it wants or adds something that
//! nobody has approved, the one that is there goes on, and the page shows the other. When somebody chooses another version
//! than the program's, that stays until the program changes again.

use std::borrow::Cow;
use std::time::Duration;

use componentor_plugin_package::{Manifest, Package, Wrong};
use laravel::str::Uuid;
use tokio::time::Instant;

use super::change::{No, Wish};
use super::review;
use super::store::{self, Installed, Version};
use super::{Plugins, Why};

macro_rules! inside {
    ($($slug:literal),*) => {
        [$(($slug, include_bytes!(concat!(env!("OUT_DIR"), "/", $slug, ".tar.gz")))),*]
    };
}

/// Made by `build.rs`.
const INSIDE: [(&str, &[u8]); 4] = inside!["email", "forms", "shop", "stripe"];

/// Another copy of the site can be an older program, which can't run it. It's tried again so much later.
const LATER: Duration = Duration::from_hours(1);

/// One of ours, as it is in the program.
#[derive(Clone)]
pub struct Inside {
    pub slug: String,
    archive: Cow<'static, [u8]>,
}

impl std::fmt::Debug for Inside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Inside").field(&self.slug).finish()
    }
}

impl Inside {
    #[must_use]
    pub fn of_this_program() -> Vec<Self> {
        let one = |(slug, archive): (&str, &'static [u8])| Self {
            slug: slug.to_owned(),
            archive: archive.into(),
        };
        INSIDE.map(one).into()
    }

    /// Another program would have this one. For tests.
    #[must_use]
    pub fn of(package: &Package) -> Self {
        Self {
            slug: package.manifest.slug.clone(),
            archive: package.to_archive().into(),
        }
    }
}

/// When this copy of the site looks whether its plugins are the ones of the program.
#[derive(Debug, Default)]
pub(super) enum Looks {
    #[default]
    Now,
    After(Instant),
    /// Only another program has others.
    Done,
}

impl Plugins {
    #[must_use]
    pub fn is_inside(&self, slug: &str) -> bool {
        self.inside.iter().any(|one| one.slug == slug)
    }

    /// Read one of ours. `None` when there's none with this name.
    ///
    /// # Errors
    ///
    /// Fails when it can't be read, which a test would have found.
    pub async fn read_inside(&self, slug: &str) -> laravel::Result<Option<Package>> {
        let Some(one) = self.inside.iter().find(|one| one.slug == slug).cloned() else {
            return Ok(None);
        };
        let here = self.version;
        let read = tokio::task::spawn_blocking(move || Package::from_program(one.archive.as_ref(), here));
        let package: Result<_, Wrong> = read.await?;
        Ok(Some(package.map_err(|wrong| {
            laravel::Error::msg(format!("the plugin `{slug}` in the program: {wrong}"))
        })?))
    }

    /// What all of ours say about themselves.
    ///
    /// # Errors
    ///
    /// As [`Plugins::read_inside`].
    pub async fn all_inside(&self) -> laravel::Result<Vec<Manifest>> {
        let mut all = Vec::new();
        for one in &self.inside {
            all.extend(self.read_inside(&one.slug).await?.map(|package| package.manifest));
        }
        Ok(all)
    }

    /// Take one of ours, for an administrator to approve.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn take_inside(&self, slug: &str) -> laravel::Result<Option<Uuid>> {
        match self.read_inside(slug).await? {
            Some(package) => store::take_in(&package).await.map(Some),
            None => Ok(None),
        }
    }

    /// Whether somebody uses the name of one of ours for another plugin. That always takes a warning (Decision 45).
    #[must_use]
    pub fn takes_our_name(&self, new: &Version, old: Option<&Installed>) -> bool {
        let is_known = old.is_some_and(|old| old.signer == new.signer);
        new.signer != store::US && self.is_inside(&new.slug) && !is_known
    }

    /// Let ours go along with the program, if it's another one than when they were chosen. Safe to call often.
    ///
    /// # Errors
    ///
    /// Fails when the database does. The next one goes on from there.
    pub async fn follow_program(&self) -> laravel::Result<()> {
        // One that waits until it takes the visitors is still at it.
        let Ok(mut looks) = self.looks.try_lock() else {
            return Ok(());
        };
        match *looks {
            Looks::Done => return Ok(()),
            Looks::After(when) if Instant::now() < when => return Ok(()),
            _ => {}
        }
        let mut next = Looks::Done;
        if !self.is_off() {
            for one in store::installed().await? {
                match self.follow_with(&one).await? {
                    Ok(()) | Err(No::Failed(_)) => {}
                    Err(No::Busy) => next = Looks::Now,
                    Err(_) if matches!(next, Looks::Now) => {}
                    Err(_) => next = Looks::After(Instant::now() + LATER),
                }
            }
        }
        *looks = next;
        Ok(())
    }

    /// The same for one plugin.
    async fn follow_with(&self, one: &Installed) -> laravel::Result<Result<(), No>> {
        if one.signer != store::US {
            return Ok(Ok(()));
        }
        let Some(package) = self.read_inside(&one.slug).await? else {
            return Ok(Ok(()));
        };
        let number = package.manifest.version.to_string();
        if one.inside.as_ref() == Some(&number) {
            return Ok(Ok(()));
        }
        let Some(used) = store::version(one.version_id).await? else {
            return Ok(Ok(()));
        };
        if used.version == number {
            // Such as after going back to the program that it came with.
            return store::set_inside(one.id, &number).await.map(Ok);
        }
        let is_older = used
            .manifest()
            .is_some_and(|used| package.manifest.version < used.version);
        if !is_older && !super::takes_visitors().await {
            return Ok(Ok(()));
        }
        let version = store::take_in(&package).await?;
        let done = self.change(Wish::Follow { version }, None).await?;
        let (slug, before) = (&one.slug, &used.version);
        match done {
            Ok(_) => {
                tracing::info!(plugin = slug, before, now = number, "a plugin has followed the program");
                Ok(Ok(()))
            }
            Err(No::NotAllowed) => {
                tracing::info!(
                    plugin = slug,
                    before,
                    new = number,
                    "a plugin wants more now, so somebody must approve it"
                );
                Ok(Ok(()))
            }
            Err(No::Failed(why)) if Self::is_for_later(&why) => {
                tracing::warn!(
                    plugin = slug,
                    new = number,
                    why = why.what,
                    "a plugin couldn't follow the program yet"
                );
                Ok(Err(if why.what == "another-copy" {
                    No::NotNow
                } else {
                    No::Busy
                }))
            }
            Err(no) => {
                if let No::Failed(why) = &no {
                    let (why, detail) = (why.what, &why.detail);
                    tracing::error!(
                        plugin = slug,
                        new = number,
                        why,
                        detail,
                        "a plugin couldn't follow the program"
                    );
                }
                Ok(Err(no))
            }
        }
    }

    /// Whether it says nothing about the plugin itself.
    fn is_for_later(why: &Why) -> bool {
        matches!(why.what, "another-copy" | "interrupted" | "gave-way")
    }
}

/// Whether a version wants or adds something that nobody has approved. It's what the page would show as new.
pub(super) fn wants_more(new: &Version, used: &Version) -> bool {
    let (Some(wants), Some(had)) = (new.manifest(), used.manifest()) else {
        return true;
    };
    // It was approved before, such as when the program goes back.
    if new.is_approved() {
        return false;
    }
    let adds_more = review::adds(&wants, &had).iter().any(|(_, is_new)| *is_new);
    adds_more
        || !wants.permissions.is_subset(&used.granted())
        || wants.hooks.keys().any(|hook| !had.hooks.contains_key(hook))
}
