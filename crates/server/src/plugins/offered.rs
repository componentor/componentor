//! Plugins that come here: from the folder where a person puts them, and as a file (record 0018, Decision 43). Coming here
//! does nothing yet. An administrator sees what a plugin asks for, and approves it or doesn't.

use std::io::Read;

use componentor_plugin_package::{MOST_BYTES, Package, SignedBy, Wrong, is_slug};
use laravel::str::Uuid;

use super::{Plugins, store};

/// More plugins than anybody puts there.
const MOST: usize = 100;

/// A plugin in the folder.
#[derive(Debug)]
pub struct Offered {
    pub slug: String,
    pub package: Result<Package, Refused>,
}

/// Why a plugin can't be installed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Package(Wrong),
    /// Nobody has signed it, and this isn't development.
    Unsigned,
    /// This server only runs our own.
    OnlyOurs,
}

impl Refused {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Package(wrong) => wrong.as_str(),
            Self::Unsigned => "unsigned",
            Self::OnlyOurs => "only-ours",
        }
    }

    #[must_use]
    pub fn detail(&self) -> &str {
        match self {
            Self::Package(wrong) => wrong.detail(),
            Self::Unsigned | Self::OnlyOurs => "",
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Package(wrong) => wrong.fmt(f),
            Self::Unsigned => f.write_str("nobody has signed the plugin, and that is only possible in development"),
            Self::OnlyOurs => f.write_str("this server only runs the plugins that come with Componentor"),
        }
    }
}

impl Plugins {
    fn may_come(&self, package: Result<Package, Wrong>) -> Result<Package, Refused> {
        let package = package.map_err(Refused::Package)?;
        if self.only_ours && package.signed_by != SignedBy::Us {
            return Err(Refused::OnlyOurs);
        }
        if package.signed_by == SignedBy::Nobody && !self.may_be_unsigned {
            return Err(Refused::Unsigned);
        }
        Ok(package)
    }

    /// The names of the folders that somebody has put there.
    #[must_use]
    pub fn offered_names(&self) -> Vec<String> {
        let Ok(folders) = std::fs::read_dir(&self.offered) else {
            return Vec::new();
        };
        let mut names: Vec<_> = folders
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| is_slug(name))
            .take(MOST)
            .collect();
        names.sort();
        names
    }

    /// Read all plugins in the folder.
    pub async fn offered(self: std::sync::Arc<Self>) -> laravel::Result<Vec<Offered>> {
        let read = move || {
            let names = self.offered_names().into_iter();
            names
                .map(|slug| Offered {
                    package: self.in_the_folder(&slug),
                    slug,
                })
                .collect()
        };
        Ok(tokio::task::spawn_blocking(read).await?)
    }

    fn in_the_folder(&self, slug: &str) -> Result<Package, Refused> {
        self.may_come(Package::from_folder(&self.offered.join(slug), self.version))
    }

    /// Take a plugin from the folder. Returns the id of this version of it, for an administrator to approve.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn take_from_folder(self: std::sync::Arc<Self>, slug: String) -> laravel::Result<Result<Uuid, Refused>> {
        if !is_slug(&slug) {
            let wrong = Wrong::NotAPackage("that can't be the name of a plugin".to_owned());
            return Ok(Err(Refused::Package(wrong)));
        }
        let read = tokio::task::spawn_blocking(move || self.in_the_folder(&slug));
        self::take(read.await?).await
    }

    /// The same for a file that somebody sent.
    ///
    /// # Errors
    ///
    /// As [`Plugins::take_from_folder`].
    pub async fn take_file(
        self: std::sync::Arc<Self>,
        file: impl Read + Send + 'static,
    ) -> laravel::Result<Result<Uuid, Refused>> {
        let read = tokio::task::spawn_blocking(move || {
            let mut archive = Vec::new();
            let read = file.take(MOST_BYTES + 1).read_to_end(&mut archive);
            self.may_come(match read {
                Err(error) => Err(Wrong::NotAPackage(error.to_string())),
                Ok(_) if archive.len() as u64 > MOST_BYTES => Err(Wrong::TooLarge),
                Ok(_) => Package::from_archive(archive.as_slice(), self.version),
            })
        });
        self::take(read.await?).await
    }
}

async fn take(package: Result<Package, Refused>) -> laravel::Result<Result<Uuid, Refused>> {
    match package {
        Ok(package) => Ok(Ok(store::take_in(&package).await?)),
        Err(refused) => Ok(Err(refused)),
    }
}
