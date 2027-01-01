//! The folder that somebody makes a plugin in.
//!
//! | File | In the package |
//! |---|---|
//! | `plugin.json` | yes |
//! | `Cargo.toml`, `src/` | built, as `plugin.wasm` |
//! | `elements/` | yes |
//! | `README.md`, `LICENSE` and others that begin with `LICENSE` | yes |
//! | everything else | no |

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use componentor_migrations::Release;
use componentor_plugin_package::elements::Own;
use componentor_plugin_package::{CODE, MANIFEST, Manifest, Package, making};
use componentor_releases::making::SecretKey;
use serde_json::Value;

use crate::{About as _, Error, Result, no};

const TARGET: &str = "wasm32-unknown-unknown";
/// Stands for the code until it's built.
const NO_CODE: &[u8] = b"\0asm\x01\0\0\0";

type Files = Vec<(String, Vec<u8>)>;

/// The version of the site that plugins are checked for: that of this program.
fn here() -> Result<Release> {
    env!("CARGO_PKG_VERSION").parse().about("the version of this program")
}

/// The files that go into the package as they are.
fn files(folder: &Path) -> Result<Files> {
    let mut files = Vec::new();
    let add = |files: &mut Files, name: String| {
        let path = folder.join(&name);
        files.push((name, fs::read(&path).about(path.display())?));
        Ok(())
    };
    if !folder.join(MANIFEST).is_file() {
        return no(format!(
            "There's no {MANIFEST} in {}. Go to the folder of your plugin first.",
            folder.display()
        ));
    }
    add(&mut files, MANIFEST.to_owned())?;
    for entry in fs::read_dir(folder).about(folder.display())? {
        let name = entry.about(folder.display())?.file_name();
        let name = name.to_string_lossy();
        let belongs = name == "README.md" || name.starts_with("LICENSE");
        if belongs && folder.join(&*name).is_file() {
            add(&mut files, name.into_owned())?;
        }
    }
    let mut folders = vec!["elements".to_owned()];
    while let Some(name) = folders.pop() {
        let path = folder.join(&name);
        if !path.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&path).about(path.display())? {
            let entry = entry.about(path.display())?;
            let own = entry.file_name();
            let own = own.to_string_lossy();
            // Such as `.DS_Store`.
            if own.starts_with('.') {
                continue;
            }
            let name = format!("{name}/{own}");
            if entry.path().is_dir() {
                folders.push(name);
            } else {
                add(&mut files, name)?;
            }
        }
    }
    Ok(files)
}

fn package(files: &Files, code: &[u8], key: Option<&SecretKey>) -> Result<Package> {
    let files = files.iter().map(|(path, content)| (path.as_str(), content.as_slice()));
    let files: Vec<_> = files.chain([(CODE, code)]).collect();
    let package = making::package(&files, key, here()?).map_err(|wrong| Error(format!("Not right yet: {wrong}")))?;
    Own::read(&package).map_err(|why| Error(format!("Not right yet: {why}")))?;
    Ok(package)
}

/// Look at `plugin.json` and the elements as a site does, without building anything.
///
/// # Errors
///
/// Says what a site would refuse.
pub fn check(folder: &Path) -> Result<Manifest> {
    Ok(package(&files(folder)?, NO_CODE, None)?.manifest)
}

/// Build the code. What Cargo says goes to the terminal.
fn build(folder: &Path) -> Result<Vec<u8>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut cargo = Command::new(cargo);
    cargo
        .args(["build", "--release", "--lib", "--target", TARGET])
        .args(["--message-format", "json-render-diagnostics"])
        .current_dir(folder)
        .stderr(Stdio::inherit());
    // Flags for this computer are wrong for WebAssembly. So is cargo-llvm-cov, which puts itself around the compiler and counts
    // which lines are run. Another tool around it stays, such as one that keeps what was built.
    let is_counted = std::env::var_os("CARGO_LLVM_COV").is_some();
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.contains("RUSTFLAGS") || (is_counted && (text.contains("WRAPPER") || text.contains("LLVM"))) {
            cargo.env_remove(&name);
        }
    }
    let built = cargo.output().about("Cargo can't be started. Is Rust installed?")?;
    if !built.status.success() {
        return no("It couldn't be built. What is wrong is above.");
    }
    let said = String::from_utf8_lossy(&built.stdout);
    let mut files = said
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|one| one["reason"] == "compiler-artifact")
        .filter_map(|one| {
            let files = one["filenames"].as_array()?.iter().filter_map(Value::as_str);
            files
                .map(PathBuf::from)
                .find(|file| file.extension() == Some("wasm".as_ref()))
        });
    // The plugin itself comes last.
    let Some(file) = files.next_back() else {
        return no("Nothing came of building it. Cargo.toml needs crate-type = [\"cdylib\", \"rlib\"] below [lib].");
    };
    fs::read(&file).about(file.display())
}

/// Build the plugin, sign it, and write the file that a site installs beside its `plugin.json`. Code that somebody has built
/// already, such as in another language, isn't built again.
///
/// # Errors
///
/// Fails when it can't be built, or a site would refuse it.
pub fn pack(folder: &Path, code: Option<&Path>, key: &SecretKey) -> Result<(PathBuf, Package)> {
    // What is wrong here is known at once, and building takes a while.
    check(folder)?;
    let code = match code {
        Some(file) => fs::read(file).about(file.display())?,
        None => build(folder)?,
    };
    let package = package(&files(folder)?, &code, Some(key))?;
    let name = format!("{}-{}.tar.gz", package.manifest.slug, package.manifest.version);
    let file = folder.join(name);
    let archive = package.to_archive();
    // Read as a site reads it.
    Package::from_archive(archive.as_slice(), here()?).about("the file that came of it isn't right")?;
    fs::write(&file, archive).about(file.display())?;
    Ok((file, package))
}
