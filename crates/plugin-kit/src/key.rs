//! The key that the maker of plugins signs with. It's made on their computer, and only its public half is in a package. A site
//! asks once whether to trust it, so all plugins of one maker should have the same.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use componentor_releases::making::SecretKey;

use crate::{About as _, Error, Result, no};

/// Where the key is, when it isn't in the usual place.
pub const VARIABLE: &str = "COMPONENTOR_PLUGIN_KEY";

/// Where it is when nobody says anything else.
///
/// # Errors
///
/// Fails on a computer that doesn't say where a person's own files are.
pub fn usual_place() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os(VARIABLE).filter(|path| !path.is_empty()) {
        return Ok(path.into());
    }
    let folder = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::home_dir().map(|home| home.join(".config"))
    };
    let folder = folder.ok_or_else(|| Error(format!("Say with {VARIABLE} where your key is.")))?;
    Ok(folder.join("componentor").join("plugin-key"))
}

/// Read the key in this file.
///
/// # Errors
///
/// Fails when there's none, or it isn't one.
pub fn read(file: &Path) -> Result<SecretKey> {
    let text = fs::read_to_string(file).about(file.display())?;
    let read = text.split_once('\n').and_then(|(name, key)| SecretKey::read(name, key));
    read.ok_or_else(|| Error(format!("{} isn't a key that this program made.", file.display())))
}

/// The name of a key has only plain letters, digits and hyphens, so that no name can look like another: `Ann Berg` becomes
/// `Ann-Berg`.
fn plain(name: &str) -> String {
    let mut plain = String::new();
    for letter in name.chars().take(60) {
        match letter {
            'a'..='z' | 'A'..='Z' | '0'..='9' => plain.push(letter),
            'å' | 'ä' | 'á' | 'à' => plain.push('a'),
            'Å' | 'Ä' | 'Á' => plain.push('A'),
            'ø' | 'ö' | 'ó' => plain.push('o'),
            'Ø' | 'Ö' | 'Ó' => plain.push('O'),
            'æ' => plain.push_str("ae"),
            'Æ' => plain.push_str("Ae"),
            'é' | 'è' => plain.push('e'),
            'É' => plain.push('E'),
            'ü' => plain.push('u'),
            'Ü' => plain.push('U'),
            _ if !plain.is_empty() && !plain.ends_with('-') => plain.push('-'),
            _ => {}
        }
    }
    plain.trim_end_matches('-').to_owned()
}

/// Make one with this name. Sites show the name, and tell keys apart by their fingerprint.
///
/// # Errors
///
/// Fails when a file is there already, or it can't be written.
pub fn make(file: &Path, name: &str) -> Result<SecretKey> {
    let name = plain(name);
    if name.is_empty() {
        return no(
            "The key needs a name with letters from A to Z. Give it one with: componentor-plugin key --name ann-berg",
        );
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).about(folder.display())?;
    }
    let key = SecretKey::make(&name);
    let mut options = OpenOptions::new();
    // One that is there may be the only one that their sites trust.
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut to = options.open(file).about(file.display())?;
    to.write_all(format!("{name}\n{}\n", key.to_secret_text()).as_bytes())
        .about(file.display())?;
    Ok(key)
}

/// The fingerprint in groups, as a site shows it.
#[must_use]
pub fn fingerprint(key: &SecretKey) -> String {
    let all = key.public().fingerprint();
    let groups: Vec<_> = all.as_bytes().chunks(4).map(String::from_utf8_lossy).collect();
    groups.join(" ")
}
