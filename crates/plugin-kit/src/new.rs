//! The folder of a new plugin.

use std::fs;
use std::path::{Path, PathBuf};

use componentor_plugin_package::is_slug;
use serde_json::json;

use crate::{About as _, Result, no};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every file, by where it goes.
const FILES: [(&str, &str); 10] = [
    (".gitignore", include_str!("../template/gitignore")),
    // Cargo would take a `Cargo.toml` there for a part of this repository.
    ("Cargo.toml", include_str!("../template/Cargo.toml.txt")),
    ("README.md", include_str!("../template/README.md")),
    ("plugin.json", include_str!("../template/plugin.json")),
    ("rust-toolchain.toml", include_str!("../template/rust-toolchain.toml")),
    ("src/lib.rs", include_str!("../template/src/lib.rs")),
    (
        "elements/hello/element.json",
        include_str!("../template/elements/hello/element.json"),
    ),
    (
        "elements/hello/template.html",
        include_str!("../template/elements/hello/template.html"),
    ),
    (
        "elements/hello/style.css",
        include_str!("../template/elements/hello/style.css"),
    ),
    (
        "elements/hello/languages/en.ftl",
        include_str!("../template/elements/hello/languages/en.ftl"),
    ),
];

/// What a new plugin is to be.
#[derive(Debug, Clone)]
pub struct New<'a> {
    /// Its name in addresses and files, and that of its folder.
    pub slug: &'a str,
    /// What people read.
    pub name: Option<&'a str>,
    pub author: &'a str,
    /// Where the SDK is on this computer. It comes from the repository otherwise.
    pub sdk: Option<&'a Path>,
}

/// `garden-notes` as `Garden notes`.
fn readable(slug: &str) -> String {
    let mut name = slug.replace('-', " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

/// As it's written inside the quotes of JSON and TOML.
fn quoted(text: &str) -> String {
    let text = json!(text).to_string();
    text[1..text.len() - 1].to_owned()
}

/// Write it to a new folder in `place`.
///
/// # Errors
///
/// Fails when the name can't be one, or the folder is there already.
pub fn write(place: &Path, new: &New) -> Result<PathBuf> {
    let slug = new.slug;
    if !is_slug(slug) {
        return no(format!(
            "`{slug}` can't be the name. It has only small letters, digits and hyphens, and begins with a letter, such as garden-notes"
        ));
    }
    let folder = place.join(slug);
    fs::create_dir(&folder).about(folder.display())?;
    let sdk = match new.sdk {
        Some(path) => {
            let path = path.canonicalize().about(path.display())?;
            format!("path = \"{}\"", quoted(&path.to_string_lossy()))
        }
        None => format!("git = \"{}\", tag = \"v{VERSION}\"", env!("CARGO_PKG_REPOSITORY")),
    };
    let name = new.name.map_or_else(|| readable(slug), str::to_owned);
    let words = [
        ("%slug%", slug),
        ("%name%", &quoted(&name)),
        ("%author%", &quoted(new.author)),
        ("%version%", VERSION),
        ("%sdk%", &sdk),
    ];
    for (path, content) in FILES {
        let content = words
            .iter()
            .fold(content.to_owned(), |content, (word, is)| content.replace(word, is));
        let to = folder.join(path);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).about(parent.display())?;
        }
        fs::write(&to, content).about(to.display())?;
    }
    Ok(folder)
}
