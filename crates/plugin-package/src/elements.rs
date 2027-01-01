//! The elements that plugins bring for pages (record 0018, Decision 38). They have the same format as ours, and a site reads
//! them when the plugin is started. The set of plugins has them, so a page and its elements always fit each other.
//!
//! **Those of a plugin that is off or paused stay,** so that what is on a page still shows what it can (Decision 35). Nobody
//! is offered a new one.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::page::{Elements, Folder, LANGUAGES, Pack};
use componentor_plugin_sdk::elements::{Asked, Element};
use serde_json::{Map, Value};

use crate::{Brought, Manifest, Package, Takes};

/// Where they are in a package.
const FOLDER: &str = "elements/";

/// The elements of one plugin.
#[derive(Debug, Clone, Default)]
pub struct Own {
    folders: Vec<Folder>,
    /// How each gets what isn't on the page, by its type and version.
    gives: BTreeMap<(String, u32), Brought>,
}

/// An element to try, before anybody uses it.
#[derive(Debug, Clone)]
pub struct Example {
    pub ty: String,
    pub version: u32,
    pub function: String,
    pub props: Map<String, Value>,
}

impl Example {
    /// What the function gets.
    #[must_use]
    pub fn input(&self) -> Asked {
        Asked {
            element: Element {
                ty: self.ty.clone(),
                props: self.props.clone(),
            },
            language: "en".to_owned(),
            entry: None,
            query: BTreeMap::new(),
            key: None,
        }
    }
}

fn is_of(slug: &str, ty: &str) -> bool {
    ty.split_once('/').is_some_and(|(pack, _)| pack == slug)
}

impl Own {
    /// Read them.
    ///
    /// # Errors
    ///
    /// Says what is wrong with which.
    pub fn read(package: &Package) -> Result<Self, String> {
        let manifest = &package.manifest;
        let known: BTreeSet<_> = manifest.elements.keys().map(String::as_str).collect();
        let there = package.paths().filter_map(|path| path.strip_prefix(FOLDER));
        let other = there
            .filter_map(|path| path.split_once('/'))
            .map(|(name, _)| name)
            .find(|name| !known.contains(name));
        if let Some(other) = other {
            return Err(format!("`plugin.json` says nothing about the element `{other}`"));
        }
        let mut own = Self::default();
        for (name, brought) in manifest.elements.iter() {
            let (folder, id) = read(package, name).map_err(|why| format!("the element `{name}`: {why}"))?;
            own.gives.insert(id, brought.clone());
            own.folders.push(folder);
        }
        own.check(manifest)?;
        Ok(own)
    }

    fn check(&self, manifest: &Manifest) -> Result<(), String> {
        let set = Elements::none()
            .with(&self.folders)
            .map_err(|error| error.to_string())?;
        let wants: BTreeSet<_> = set
            .wants_in(&manifest.slug)
            .map(|(ty, version, _)| (ty.to_owned(), version))
            .collect();
        for (id, brought) in &self.gives {
            let (ty, _) = id;
            match (wants.contains(id), &brought.function) {
                (true, None) => return Err(format!("`{ty}` has `given`, and no function that gives it")),
                (false, Some(_)) => return Err(format!("`{ty}` has a function, and no `given` in its element.json")),
                _ => {}
            }
        }
        for (ty, forms) in set.forms_in(&manifest.slug) {
            for to in forms {
                let is_there = manifest
                    .addresses
                    .get(to)
                    .is_some_and(|one| one.takes() == Some(Takes::Form));
                if !is_there {
                    return Err(format!("the form of `{ty}` goes to `{to}`, which takes no form"));
                }
            }
        }
        Ok(())
    }

    /// How an element on a page gets what isn't there.
    #[must_use]
    pub fn gives(&self, ty: &str, version: u32) -> Option<(&Brought, &str)> {
        let brought = self.gives.get(&(ty.to_owned(), version))?;
        Some((brought, brought.function.as_deref()?))
    }

    /// Those that a function gives something.
    #[must_use]
    pub fn examples(&self, slug: &str) -> Vec<Example> {
        let Ok(set) = Elements::none().with(&self.folders) else {
            return Vec::new();
        };
        let example = |(ty, version, props): (&str, u32, Map<String, Value>)| {
            let (_, function) = self.gives(ty, version)?;
            Some(Example {
                ty: ty.to_owned(),
                version,
                function: function.to_owned(),
                props,
            })
        };
        set.wants_in(slug).filter_map(example).collect()
    }

    /// For the set. One of a plugin that doesn't run is only for the pages that have it.
    pub fn folders(&self, is_off: bool) -> impl Iterator<Item = Folder> {
        self.folders.iter().cloned().map(move |mut folder| {
            if let Some(pack) = &mut folder.from {
                pack.is_off = is_off;
            }
            folder
        })
    }
}

fn read(package: &Package, name: &str) -> Result<(Folder, (String, u32)), String> {
    let manifest = &package.manifest;
    let file = |path: &str| {
        let content = package.file(&format!("{FOLDER}{name}/{path}"))?;
        Some(String::from_utf8(content.to_vec()).map_err(|_| format!("{path} isn't a text")))
    };
    let needed = |path: &str| file(path).unwrap_or_else(|| Err(format!("it has no {path}")));
    let element = needed("element.json")?;
    let json: Value = serde_json::from_str(&element).map_err(|error| format!("element.json: {error}"))?;
    let ty = json["type"].as_str().unwrap_or_default();
    if !is_of(&manifest.slug, ty) {
        return Err(format!("its type must begin with `{}/`", manifest.slug));
    }
    if json["outside"].as_array().is_some_and(|outside| !outside.is_empty()) {
        return Err("no plugin can let a page ask another website for something yet".to_owned());
    }
    let version = json["version"].as_u64().and_then(|version| u32::try_from(version).ok());
    let id = (ty.to_owned(), version.unwrap_or_default());
    let english = needed("languages/en.ftl")?;
    let mut languages = Vec::new();
    for language in LANGUAGES {
        // Whoever makes a plugin may not know all of our languages.
        languages.push(file(&format!("languages/{language}.ftl")).unwrap_or_else(|| Ok(english.clone()))?);
    }
    let folder = Folder {
        element,
        template: needed("template.html")?,
        style: file("style.css").transpose()?.unwrap_or_default(),
        languages: languages.try_into().map_err(|_| "it has too few languages")?,
        from: Some(Pack {
            name: LANGUAGES.map(|language| manifest.name.in_language(language).to_owned()),
            is_off: false,
        }),
    };
    Ok((folder, id))
}
