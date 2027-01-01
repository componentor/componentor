//! Builds what the program has inside it for WebAssembly: the core for browsers, and our own plugins (record 0018, Decision
//! 43). So the renderer that people build pages with is always the one that the program itself has, a plugin of ours is
//! covered by the signature on the program, and there's no built file in the repository that nobody can read.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use flate2::{Compression, GzBuilder};
use tar::{Builder, EntryType, Header};

const TARGET: &str = "wasm32-unknown-unknown";

/// Everything that is read here, in the folder of the repository. `opening/included.mjs` reads this list.
const READS: [&str; 25] = [
    "Cargo.toml",
    "crates/core/Cargo.toml",
    "crates/core/src",
    "crates/core/elements",
    "crates/core/icons",
    "crates/core/sections",
    "crates/platform-browser/Cargo.toml",
    "crates/platform-browser/src",
    "crates/plugin-sdk/Cargo.toml",
    "crates/plugin-sdk/src",
    "plugins/email/Cargo.toml",
    "plugins/email/plugin.json",
    "plugins/email/sandbox",
    "plugins/email/src",
    "plugins/forms/Cargo.toml",
    "plugins/forms/elements",
    "plugins/forms/plugin.json",
    "plugins/forms/src",
    "plugins/shop/Cargo.toml",
    "plugins/shop/elements",
    "plugins/shop/plugin.json",
    "plugins/shop/src",
    "plugins/stripe/Cargo.toml",
    "plugins/stripe/plugin.json",
    "plugins/stripe/src",
];

/// The plugins that come with the program, by the names of their folders.
const PLUGINS: [&str; 4] = ["email", "forms", "shop", "stripe"];

fn of_cargo(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("cargo says what {name} is"))
}

/// The folder of the repository.
fn root() -> PathBuf {
    let folder = PathBuf::from(of_cargo("CARGO_MANIFEST_DIR")).join("../..");
    folder
        .canonicalize()
        .unwrap_or_else(|error| panic!("{} can't be read: {error}", folder.display()))
}

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");
    for part in READS {
        println!("cargo::rerun-if-changed=../../{part}");
    }
    let out = PathBuf::from(of_cargo("OUT_DIR"));
    let core = built("componentor-platform-browser");
    fs::copy(&core, out.join("core.wasm")).unwrap_or_else(|error| panic!("{} isn't there: {error}", core.display()));
    for slug in PLUGINS {
        let code = built(&format!("componentor-{slug}-plugin"));
        let folder = root().join("plugins").join(slug);
        let packed = pack(slug, &folder, &code)
            .unwrap_or_else(|error| panic!("the plugin in {} can't be packed: {error}", folder.display()));
        fs::write(out.join(format!("{slug}.tar.gz")), packed).expect("the folder of the build can be written");
    }
}

/// Build one of our packages for WebAssembly.
fn built(package: &str) -> PathBuf {
    // Not the folder of the build around this one, which is locked for as long as that takes.
    let target = Path::new(&of_cargo("OUT_DIR")).join("browser");
    let mut build = Command::new(of_cargo("CARGO"));
    build
        .args(["build", "--release", "--locked", "--lib", "--package", package])
        .args(["--target", TARGET])
        .current_dir(root())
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
    // It goes to everyone, and says nothing about the computer that it was built on. The last one that fits counts.
    let home = env::var("HOME").unwrap_or_else(|_| "/nowhere".to_owned());
    let cargo = env::var("CARGO_HOME").unwrap_or_else(|_| format!("{home}/.cargo"));
    let hide = [
        (home, "home"),
        (cargo, "cargo"),
        (root().display().to_string(), "componentor"),
    ]
    .map(|(from, to)| format!("--remap-path-prefix={from}=/{to}"));
    build.env("CARGO_ENCODED_RUSTFLAGS", hide.join("\u{1f}"));
    let status = build
        .status()
        .unwrap_or_else(|error| panic!("cargo doesn't start: {error}"));
    assert!(
        status.success(),
        "{package} couldn't be built for WebAssembly. If {TARGET} is missing: rustup target add {TARGET}"
    );
    let file = format!("{}.wasm", package.replace('-', "_"));
    target.join(TARGET).join("release").join(file)
}

/// The package of a plugin, the same from the same files: in order, and without a time or an owner.
fn pack(slug: &str, folder: &Path, code: &Path) -> std::io::Result<Vec<u8>> {
    let mut files = vec![
        ("plugin.json".to_owned(), folder.join("plugin.json")),
        ("plugin.wasm".to_owned(), code.to_owned()),
    ];
    if folder.join("elements").is_dir() {
        find(&folder.join("elements"), "elements", &mut files)?;
    }
    files.sort();
    let mut archive = Builder::new(GzBuilder::new().mtime(0).write(Vec::new(), Compression::best()));
    for (path, from) in files {
        let content = fs::read(from)?;
        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::Regular);
        header.set_mode(0o644);
        header.set_size(content.len() as u64);
        archive.append_data(&mut header, format!("{slug}/{path}"), content.as_slice())?;
    }
    archive.into_inner()?.finish()
}

fn find(folder: &Path, name: &str, files: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        // The system's own, such as `.DS_Store`.
        if file.starts_with('.') {
            continue;
        }
        let name = format!("{name}/{file}");
        if entry.file_type()?.is_dir() {
            find(&entry.path(), &name, files)?;
        } else {
            files.push((name, entry.path()));
        }
    }
    Ok(())
}
