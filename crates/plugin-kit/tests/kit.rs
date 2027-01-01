//! The program as people use it. That what comes of it works in a site is a test of the server, with the documentation.

use std::path::Path;
use std::process::{Command, Output};

use componentor_plugin_kit::new::{self, New};
use componentor_plugin_kit::{key, source};
use componentor_plugin_package::{Package, SignedBy};

fn kit(folder: &Path, words: &[&str]) -> Output {
    let mut kit = Command::new(env!("CARGO_BIN_EXE_componentor-plugin"));
    kit.args(words).current_dir(folder);
    // Never the key of whoever runs the tests.
    kit.env(key::VARIABLE, folder.join("keys/mine")).output().unwrap()
}

fn said(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr].concat();
    String::from_utf8(all).unwrap()
}

fn ann(slug: &str) -> New<'_> {
    New {
        slug,
        name: None,
        author: "Ann \"B\" Berg",
        sdk: None,
    }
}

#[test]
fn a_new_plugin_is_right() {
    let place = tempfile::tempdir().unwrap();
    let folder = new::write(place.path(), &ann("garden-notes")).unwrap();
    let manifest = source::check(&folder).unwrap();
    assert_eq!(manifest.name.in_language("en"), "Garden notes");
    assert_eq!(manifest.author, "Ann \"B\" Berg");
    let cargo = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap();
    let tag = format!("tag = \"v{}\"", env!("CARGO_PKG_VERSION"));
    assert!(cargo.contains(&tag) && !cargo.contains('%'), "{cargo}");
    // One that is there stays as it is.
    assert!(new::write(place.path(), &ann("garden-notes")).is_err());
    for name in ["Garden", "../a", "", "a b"] {
        assert!(new::write(place.path(), &ann(name)).is_err(), "{name}");
    }
}

#[test]
fn what_is_wrong_is_said_before_it_is_built() {
    let place = tempfile::tempdir().unwrap();
    let output = kit(place.path(), &["new", "notes", "--author", "Ann"]);
    assert!(output.status.success(), "{}", said(&output));
    let folder = place.path().join("notes");
    let output = kit(&folder, &["check"]);
    assert!(output.status.success(), "{}", said(&output));
    let template = folder.join("elements/hello/template.html");
    std::fs::write(template, "<p onclick=\"x\">{{ given.line }}</p>").unwrap();
    let output = kit(&folder, &["pack"]);
    let words = said(&output);
    assert!(
        !output.status.success() && words.contains("`onclick` can't be on <p>"),
        "{words}"
    );
    std::fs::write(folder.join("plugin.json"), "{ \"format\": 1 }").unwrap();
    let words = said(&kit(&folder, &["check"]));
    assert!(words.contains("`plugin.json` isn't right"), "{words}");
    let words = said(&kit(place.path(), &["check"]));
    assert!(words.contains("no plugin.json"), "{words}");
    assert!(said(&kit(&folder, &["make"])).contains("`make` isn't something"));
}

#[test]
fn a_key_is_made_once() {
    let place = tempfile::tempdir().unwrap();
    let first = said(&kit(place.path(), &["key", "--name", "Ann Berg"]));
    assert!(first.contains("Made a key") && first.contains("Ann-Berg\n"), "{first}");
    let second = said(&kit(place.path(), &["key", "--name", "Bo"]));
    assert!(first.ends_with(&second), "{first}\n{second}");
    let file = place.path().join("keys/mine");
    assert!(key::make(&file, "Bo").is_err());
    let key = key::read(&file).unwrap();
    assert!(second.contains(&key::fingerprint(&key)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(second.contains("Ann-Berg\n"), "{second}");
    let other = place.path().join("other");
    assert_eq!(key::make(&other, " Åse \"Bø\" ").unwrap().public().name(), "Ase-Bo");
    assert!(key::make(&place.path().join("none"), "安").is_err());
    std::fs::write(&file, "Ann\nnothing\n").unwrap();
    assert!(key::read(&file).is_err());
}

/// Whatever else lies in the folder stays there.
#[test]
fn a_package_has_what_belongs_to_it() {
    let place = tempfile::tempdir().unwrap();
    let new = New {
        sdk: Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../plugin-sdk"))),
        ..ann("notes")
    };
    let folder = new::write(place.path(), &new).unwrap();
    // The same versions as here, so that nothing is downloaded.
    let lock = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock");
    std::fs::copy(lock, folder.join("Cargo.lock")).unwrap();
    std::fs::write(folder.join("LICENSE"), "MIT").unwrap();
    std::fs::write(folder.join("secrets.txt"), "x").unwrap();
    std::fs::write(folder.join("elements/hello/.DS_Store"), "x").unwrap();
    let target = concat!(env!("CARGO_TARGET_TMPDIR"), "/plugins");
    let mut kit = Command::new(env!("CARGO_BIN_EXE_componentor-plugin"));
    kit.arg("pack").current_dir(&folder);
    kit.env(key::VARIABLE, place.path().join("key"))
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_NET_OFFLINE", "true");
    // The tool that counts which lines are run puts itself around the compiler, which is wrong for WebAssembly.
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.contains("WRAPPER") || text.contains("LLVM") {
            kit.env_remove(&name);
        }
    }
    let words = said(&kit.output().unwrap());
    assert!(words.contains("notes-1.0.0.tar.gz is ready"), "{words}");
    let archive = std::fs::File::open(folder.join("notes-1.0.0.tar.gz")).unwrap();
    let here = env!("CARGO_PKG_VERSION").parse().unwrap();
    let package = Package::from_archive(archive, here).unwrap();
    let paths: Vec<_> = package.paths().collect();
    let expected = [
        "LICENSE",
        "README.md",
        "elements/hello/element.json",
        "elements/hello/languages/en.ftl",
        "elements/hello/style.css",
        "elements/hello/template.html",
        "plugin.json",
        "plugin.wasm",
    ];
    assert_eq!(paths, expected);
    let key = key::read(&place.path().join("key")).unwrap();
    assert_eq!(package.signed_by, SignedBy::Other(key.public()));
    // Code from elsewhere is only packed, and it must be WebAssembly.
    std::fs::write(folder.join("mine.wasm"), b"\0asm\x01\0\0\0").unwrap();
    let (_, package) = source::pack(&folder, Some(&folder.join("mine.wasm")), &key).unwrap();
    assert_eq!(package.file("plugin.wasm").unwrap().len(), 8);
    assert!(source::pack(&folder, Some(&folder.join("README.md")), &key).is_err());
}
