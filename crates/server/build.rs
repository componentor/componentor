//! Builds the core for browsers, which the program then has inside it. So the renderer that people build pages with is
//! always the one that the program itself has, and there's no built file in the repository that nobody can read.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

const TARGET: &str = "wasm32-unknown-unknown";

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");
    for part in [
        "Cargo.toml",
        "crates/core/Cargo.toml",
        "crates/core/src",
        "crates/core/elements",
        "crates/core/icons",
        "crates/core/sections",
        "crates/platform-browser/Cargo.toml",
        "crates/platform-browser/src",
    ] {
        println!("cargo::rerun-if-changed=../../{part}");
    }
    let of_cargo = |name: &str| env::var(name).unwrap_or_else(|_| panic!("cargo says what {name} is"));
    // Not the folder of the build around this one, which is locked for as long as that takes.
    let target = Path::new(&of_cargo("OUT_DIR")).join("browser");
    let mut build = Command::new(of_cargo("CARGO"));
    build
        .args([
            "build",
            "--release",
            "--locked",
            "--lib",
            "--package",
            "componentor-platform-browser",
            "--target",
            TARGET,
        ])
        .current_dir(Path::new(&of_cargo("CARGO_MANIFEST_DIR")).join("../.."))
        .env("CARGO_TARGET_DIR", &target);
    // What was chosen for the program around it doesn't count here, such as the checks of clippy.
    for name in [
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_TARGET",
    ] {
        build.env_remove(name);
    }
    // It goes to everyone who opens the page, and says nothing about the computer that it was built on.
    let hide = ["CARGO_MANIFEST_DIR", "CARGO_HOME", "HOME"]
        .map(|name| Some(format!("--remap-path-prefix={}=/componentor", env::var(name).ok()?)));
    let hide: Vec<_> = hide.into_iter().flatten().collect();
    build.env("CARGO_ENCODED_RUSTFLAGS", hide.join("\u{1f}"));
    let built = build
        .status()
        .unwrap_or_else(|error| panic!("cargo doesn't start: {error}"));
    assert!(
        built.success(),
        "the core couldn't be built for browsers. If {TARGET} is missing: rustup target add {TARGET}"
    );
    let file = target.join(TARGET).join("release/componentor_platform_browser.wasm");
    let place = Path::new(&of_cargo("OUT_DIR")).join("core.wasm");
    fs::copy(&file, &place).unwrap_or_else(|error| panic!("{} isn't there: {error}", file.display()));
}
