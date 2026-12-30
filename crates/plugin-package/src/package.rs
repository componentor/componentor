use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path};

use componentor_migrations::Release;
use componentor_releases::{PluginSignature, PublicKey, sha256};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use tar::{Archive, Builder, EntryType, Header};

use crate::{Manifest, Wrong};

pub const MANIFEST: &str = "plugin.json";
pub const CODE: &str = "plugin.wasm";
pub const SIGNATURE: &str = "signature";

/// All files of a plugin together, in bytes, and also the file that they come in.
pub const MOST_BYTES: u64 = 16 << 20;
pub const MOST_FILES: usize = 500;
const DEEPEST: usize = 6;

/// Who has signed a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignedBy {
    /// It comes inside the program, whose own signature covers it. Nothing else is ours, whatever it calls itself.
    Us,
    /// Somebody else. Their name is what they call themselves, and only the key says who they are.
    Other(PublicKey),
    Nobody,
}

/// The file `signature`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signed {
    /// The text of the public key.
    pub key: String,
    pub signature: PluginSignature,
}

/// A plugin as it came, in memory.
#[derive(Clone, PartialEq)]
pub struct Package {
    pub manifest: Manifest,
    pub signed_by: SignedBy,
    /// Every file by its path, without the signature.
    files: BTreeMap<String, Vec<u8>>,
    signature: Option<Vec<u8>>,
    digest: String,
}

impl std::fmt::Debug for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Package")
            .field("manifest", &self.manifest)
            .field("digest", &self.digest)
            .finish_non_exhaustive()
    }
}

fn no_package(why: impl ToString) -> Wrong {
    Wrong::NotAPackage(why.to_string())
}

/// Files whose names begin with a dot are the system's, such as `.DS_Store`. They never belong to a package.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn is_plain(name: &str) -> bool {
    !is_hidden(name)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+".contains(&byte))
}

/// The text that is signed: what the plugin is, and each file with its size and checksum. The digest of a package is
/// that of this text, so it's the same for the same files, whoever signs them.
pub(crate) fn listing(manifest: &Manifest, files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut text = format!("{} {}\n", manifest.slug, manifest.version);
    for (path, content) in files {
        let sum = sha256(content.as_slice()).unwrap_or_default();
        let _ = writeln!(text, "{sum} {} {path}", content.len());
    }
    text
}

/// Files that are being read, within what a package may have.
#[derive(Default)]
struct Reading {
    files: BTreeMap<String, Vec<u8>>,
    bytes: u64,
}

impl Reading {
    fn add(&mut self, path: String, from: impl Read) -> Result<(), Wrong> {
        if self.files.len() >= MOST_FILES {
            return Err(Wrong::TooLarge);
        }
        let mut content = Vec::new();
        from.take(MOST_BYTES - self.bytes + 1)
            .read_to_end(&mut content)
            .map_err(no_package)?;
        self.bytes += content.len() as u64;
        if self.bytes > MOST_BYTES {
            return Err(Wrong::TooLarge);
        }
        // On some disks, `a` and `A` are the same file.
        let is_there = self.files.keys().any(|known| known.eq_ignore_ascii_case(&path));
        if is_there {
            return Err(no_package(format!("`{path}` is in it twice")));
        }
        self.files.insert(path, content);
        Ok(())
    }
}

impl Package {
    /// Read the folder of a plugin.
    ///
    /// # Errors
    ///
    /// Fails when it isn't a plugin that can be used here, by a site that runs `here`.
    pub fn from_folder(folder: &Path, here: Release) -> Result<Self, Wrong> {
        let mut reading = Reading::default();
        read_folder(folder, "", 1, &mut reading)?;
        let package = Self::check(reading.files, here)?;
        let name = folder.file_name().and_then(|name| name.to_str());
        if name != Some(&package.manifest.slug) {
            return Err(Wrong::Manifest(format!(
                "its folder must have the name in `slug`, `{}`",
                package.manifest.slug
            )));
        }
        Ok(package)
    }

    /// Read a `.tar.gz` with that folder in it.
    ///
    /// # Errors
    ///
    /// As [`Package::from_folder`].
    pub fn from_archive(archive: impl Read, here: Release) -> Result<Self, Wrong> {
        // A little that unpacks to a lot stops here.
        let unpacked = GzDecoder::new(archive).take(2 * MOST_BYTES);
        let mut archive = Archive::new(unpacked);
        let mut reading = Reading::default();
        let mut top: Option<String> = None;
        for entry in archive.entries().map_err(no_package)? {
            let entry = entry.map_err(no_package)?;
            let path = entry.path().map_err(no_package)?.into_owned();
            let mut names = Vec::new();
            for part in path.components() {
                match part {
                    Component::Normal(name) => names.push(name.to_str().unwrap_or_default().to_owned()),
                    // `./garden-notes`, as some programs write it.
                    Component::CurDir => {}
                    _ => return Err(no_package("a path in it leads somewhere else")),
                }
            }
            if names.is_empty() || names.iter().any(|name| is_hidden(name)) {
                continue;
            }
            if top.get_or_insert_with(|| names[0].clone()) != &names[0] {
                return Err(no_package("it must have one folder, with everything in that"));
            }
            match entry.header().entry_type() {
                EntryType::Directory | EntryType::XGlobalHeader => {}
                EntryType::Regular if names.len() > 1 => {
                    if names.len() > DEEPEST + 1 || !names[1..].iter().all(|name| is_plain(name)) {
                        return Err(no_package(format!("`{}` isn't a plain name", names[1..].join("/"))));
                    }
                    reading.add(names[1..].join("/"), entry)?;
                }
                _ => return Err(no_package("there's something else than files and folders in it")),
            }
        }
        let package = Self::check(reading.files, here)?;
        if top.as_deref() != Some(&package.manifest.slug) {
            return Err(Wrong::Manifest(format!(
                "its folder must have the name in `slug`, `{}`",
                package.manifest.slug
            )));
        }
        Ok(package)
    }

    /// Read one that is inside the program, or that an administrator approved as such.
    ///
    /// # Errors
    ///
    /// As [`Package::from_folder`], and when somebody has signed it.
    pub fn from_program(archive: impl Read, here: Release) -> Result<Self, Wrong> {
        let package = Self::from_archive(archive, here)?;
        if package.signed_by != SignedBy::Nobody {
            return Err(Wrong::Signature);
        }
        Ok(Self {
            signed_by: SignedBy::Us,
            ..package
        })
    }

    fn check(mut files: BTreeMap<String, Vec<u8>>, here: Release) -> Result<Self, Wrong> {
        let signature = files.remove(SIGNATURE);
        let manifest = files
            .get(MANIFEST)
            .ok_or_else(|| no_package(format!("there's no `{MANIFEST}` in it")))?;
        let manifest = Manifest::read(manifest, here)?;
        if !files.get(CODE).is_some_and(|code| code.starts_with(b"\0asm")) {
            return Err(no_package(format!(
                "there's no `{CODE}` in it, or it isn't WebAssembly"
            )));
        }
        let listing = listing(&manifest, &files);
        let signed_by = match &signature {
            None => SignedBy::Nobody,
            Some(text) => {
                let signed: Signed = serde_json::from_slice(text).map_err(|_| Wrong::Signature)?;
                let key = PublicKey::read(&signed.key).ok_or(Wrong::Signature)?;
                if !key.has_signed_plugin(&listing, &signed.signature) {
                    return Err(Wrong::Signature);
                }
                SignedBy::Other(key)
            }
        };
        Ok(Self {
            manifest,
            signed_by,
            digest: sha256(listing.as_bytes()).unwrap_or_default(),
            files,
            signature,
        })
    }

    /// What tells it from every other package, as 64 hexadecimal digits.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// One of its files.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    /// The paths of all of them, without the signature.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// An archive that [`Package::from_archive`] reads.
    ///
    /// # Panics
    ///
    /// Panics when there's no memory for it.
    #[must_use]
    pub fn to_archive(&self) -> Vec<u8> {
        let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        let signature = self.signature.as_ref().map(|content| (SIGNATURE, content));
        let files = self.files.iter().map(|(path, content)| (path.as_str(), content));
        for (path, content) in files.chain(signature) {
            let mut header = Header::new_gnu();
            header.set_entry_type(EntryType::Regular);
            header.set_mode(0o644);
            header.set_size(content.len() as u64);
            builder
                .append_data(
                    &mut header,
                    format!("{}/{path}", self.manifest.slug),
                    content.as_slice(),
                )
                .expect("it's written to memory");
        }
        builder
            .into_inner()
            .and_then(GzEncoder::finish)
            .expect("it's written to memory")
    }

    /// Write its files to an empty folder, with the signature.
    ///
    /// # Errors
    ///
    /// Fails when they can't be written.
    pub fn write_to(&self, folder: &Path) -> io::Result<()> {
        for (path, content) in &self.files {
            let to = folder.join(path);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(to, content)?;
        }
        if let Some(signature) = &self.signature {
            fs::write(folder.join(SIGNATURE), signature)?;
        }
        Ok(())
    }

    #[cfg(feature = "sign")]
    pub(crate) fn sign(&mut self, key: &componentor_releases::making::SecretKey) {
        let public = key.public();
        let signed = Signed {
            key: public.to_text(),
            signature: key.sign_plugin(&listing(&self.manifest, &self.files)),
        };
        self.signature = Some(serde_json::to_vec_pretty(&signed).expect("it's plain data"));
        self.signed_by = SignedBy::Other(public);
    }

    #[cfg(feature = "sign")]
    pub(crate) fn of(files: BTreeMap<String, Vec<u8>>, here: Release) -> Result<Self, Wrong> {
        Self::check(files, here)
    }
}

fn read_folder(folder: &Path, before: &str, depth: usize, reading: &mut Reading) -> Result<(), Wrong> {
    for entry in fs::read_dir(folder).map_err(no_package)? {
        let entry = entry.map_err(no_package)?;
        let name = entry.file_name();
        let name = name.to_str().unwrap_or_default();
        if is_hidden(name) {
            continue;
        }
        let path = format!("{before}{name}");
        if !is_plain(name) || name.is_empty() {
            return Err(no_package(format!("`{path}` isn't a plain name")));
        }
        // It says what a link is, and doesn't follow it.
        let kind = entry.file_type().map_err(no_package)?;
        if kind.is_dir() && depth < DEEPEST {
            read_folder(&entry.path(), &format!("{path}/"), depth + 1, reading)?;
        } else if kind.is_file() {
            reading.add(path, fs::File::open(entry.path()).map_err(no_package)?)?;
        } else {
            return Err(no_package(format!("`{path}` is a link, or too deep")));
        }
    }
    Ok(())
}
