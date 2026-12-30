//! What somebody has to see before they approve a version. The page and the command both say it.

use std::collections::BTreeSet;

use componentor_plugin_package::{Address, Manifest, Takes, Text};

use super::store::{self, Installed};
use crate::connections::names::are_alike;

/// Something that a plugin adds to the site.
#[derive(Debug)]
pub enum Adds<'a> {
    Elements(usize),
    /// A page in the dashboard, with this name.
    Page(&'a Text),
    /// It gets what visitors send in its forms.
    Forms,
    /// An address that everybody can send to, and the headers that it sees.
    Call {
        path: String,
        headers: String,
    },
    Tool {
        description: &'a str,
        changes: bool,
    },
    /// It keeps something about people.
    People,
}

/// What a version adds, and whether the one before it, `had`, didn't. What is new comes first.
#[must_use]
pub fn adds<'a>(manifest: &'a Manifest, had: &Manifest) -> Vec<(Adds<'a>, bool)> {
    let mut all = Vec::new();
    if !manifest.elements.is_empty() {
        let is_new = manifest.elements.keys().any(|name| !had.elements.contains_key(name));
        all.push((Adds::Elements(manifest.elements.len()), is_new));
    }
    for page in &manifest.pages {
        let is_new = !had.pages.iter().any(|old| old.key == page.key);
        all.push((Adds::Page(&page.name), is_new));
    }
    let takes = forms(manifest);
    if !takes.is_empty() {
        all.push((Adds::Forms, !takes.is_subset(&forms(had))));
    }
    for (name, address) in calls(manifest) {
        let is_new = calls(had).find(|(old, _)| *old == name).is_none_or(|(_, old)| {
            // It gets to see more of what comes.
            !address.headers.is_subset(&old.headers)
        });
        let headers: Vec<_> = address.headers.iter().map(String::as_str).collect();
        let (path, headers) = (path_of(manifest, name), headers.join(", "));
        all.push((Adds::Call { path, headers }, is_new));
    }
    for (name, tool) in &manifest.tools {
        // One that changes something now is another tool than it was.
        let is_new = had.tools.get(name).is_none_or(|old| tool.changes && !old.changes);
        let (description, changes) = (tool.description.as_str(), tool.changes);
        all.push((Adds::Tool { description, changes }, is_new));
    }
    if keeps_people(manifest) {
        all.push((Adds::People, !keeps_people(had)));
    }
    all.sort_by_key(|(_, is_new)| !is_new);
    all
}

fn forms(manifest: &Manifest) -> BTreeSet<&String> {
    let forms = manifest.addresses.iter().filter(|(_, one)| one.takes == Takes::Form);
    forms.map(|(name, _)| name).collect()
}

/// The addresses that other servers can send to.
pub fn calls(manifest: &Manifest) -> impl Iterator<Item = (&String, &Address)> {
    manifest.addresses.iter().filter(|(_, one)| one.takes == Takes::Call)
}

#[must_use]
pub fn path_of(manifest: &Manifest, address: &str) -> String {
    format!("/p/{}/{address}", manifest.slug)
}

fn keeps_people(manifest: &Manifest) -> bool {
    let mut columns = manifest.tables.values().flat_map(|table| table.columns.values());
    columns.any(|column| column.person)
}

/// Whether somebody can take one of them for the other, by its name in any language or by its slug.
#[must_use]
pub fn are_like(one: &Manifest, other: &Manifest) -> bool {
    names(one).any(|name| names(other).any(|other| are_alike(name, other)))
}

/// A plugin of the site that somebody can take this one for.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn alike(manifest: &Manifest, installed: &[Installed]) -> laravel::Result<Option<Manifest>> {
    let others = installed
        .iter()
        .filter(|one| one.slug != manifest.slug && one.status != store::REMOVED);
    for one in others {
        let Some(other) = store::version(one.version_id)
            .await?
            .and_then(|version| version.manifest())
        else {
            continue;
        };
        if are_like(manifest, &other) {
            return Ok(Some(other));
        }
    }
    Ok(None)
}

fn names(manifest: &Manifest) -> impl Iterator<Item = &String> {
    std::iter::once(&manifest.slug).chain(manifest.name.all())
}
