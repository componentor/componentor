//! Makes packages, for whoever makes a plugin. A site only reads them.

use std::collections::BTreeMap;

use componentor_migrations::Release;
use componentor_releases::making::SecretKey;

use crate::{Package, Wrong};

/// A package of these files, signed with this key if there is one.
///
/// # Errors
///
/// Fails when it couldn't be used by a site that runs `here`.
pub fn package(files: &[(&str, &[u8])], key: Option<&SecretKey>, here: Release) -> Result<Package, Wrong> {
    let files: BTreeMap<_, _> = files
        .iter()
        .map(|(path, content)| ((*path).to_owned(), content.to_vec()))
        .collect();
    let mut package = Package::of(files, here)?;
    if let Some(key) = key {
        package.sign(key);
    }
    Ok(package)
}
