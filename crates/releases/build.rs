//! Builds in the public keys of release/keys.
//!
//! `COMPONENTOR_RELEASE_KEYS` names another folder, for programs that are only for tests. It's read when a program is
//! built and never when it runs, and release/build.sh takes it away.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-env-changed=COMPONENTOR_RELEASE_KEYS");
    let folder = env::var_os("COMPONENTOR_RELEASE_KEYS").map_or_else(
        || PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets it")).join("../../release/keys"),
        PathBuf::from,
    );
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files: Vec<_> = fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("the keys in {}: {error}", folder.display()))
        .map(|entry| entry.expect("a key can be read").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "pub"))
        .collect();
    files.sort();
    let mut code = String::from("&[");
    for file in files {
        println!("cargo::rerun-if-changed={}", file.display());
        let text = fs::read_to_string(&file).expect("a key can be read");
        write!(code, "{text:?},").expect("a string takes it");
    }
    code.push(']');
    let to = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets it")).join("keys.rs");
    fs::write(to, code).expect("the keys can be written");
}
