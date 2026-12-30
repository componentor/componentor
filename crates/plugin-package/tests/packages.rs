//! Folders and archives: what is read, what is refused, and who has signed it.

use std::fs;
use std::path::Path;

use componentor_migrations::Release;
use componentor_plugin_package::making::package;
use componentor_plugin_package::{MOST_BYTES, MOST_FILES, Package, SIGNATURE, SignedBy, Wrong};
use componentor_releases::making::SecretKey;
use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{Builder, EntryType, Header};

const MANIFEST: &str = r#"{"format":1,"slug":"notes","name":"Notes","description":"Some notes.","version":"1.0.0",
    "author":"Ann","componentor":"0.1.0"}"#;
const CODE: &[u8] = b"\0asm and so on";

fn here() -> Release {
    "0.4.0".parse().unwrap()
}

fn notes(key: Option<&SecretKey>) -> Package {
    let files: [(&str, &[u8]); 3] = [
        ("plugin.json", MANIFEST.as_bytes()),
        ("plugin.wasm", CODE),
        ("assets/leaf.svg", b"<svg/>"),
    ];
    package(&files, key, here()).unwrap()
}

/// An archive with these paths, written straight into the header because the library refuses the bad ones.
fn packed(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
    let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let good = [
        ("notes/plugin.json", EntryType::Regular, MANIFEST.as_bytes()),
        ("notes/plugin.wasm", EntryType::Regular, CODE),
    ];
    for (name, kind, content) in good.iter().chain(entries) {
        let mut header = Header::new_ustar();
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(*kind);
        header.set_size(content.len() as u64);
        header.set_mode(0o777);
        if *kind == EntryType::Symlink {
            header.set_link_name("/etc").unwrap();
        }
        header.set_cksum();
        builder.append(&header, *content).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

fn read(archive: &[u8]) -> Result<Package, Wrong> {
    Package::from_archive(archive, here())
}

fn on_the_disk(package: &Package, at: &Path) -> std::path::PathBuf {
    let folder = at.join("notes");
    package.write_to(&folder).unwrap();
    folder
}

#[test]
fn an_archive_and_a_folder_give_the_same() {
    let key = SecretKey::make("ann");
    let made = notes(Some(&key));
    let from_archive = read(&made.to_archive()).unwrap();
    assert_eq!(from_archive, made);
    assert_eq!(from_archive.signed_by, SignedBy::Other(key.public()));
    assert_eq!(from_archive.file("assets/leaf.svg"), Some(&b"<svg/>"[..]));

    let place = tempfile::tempdir().unwrap();
    let folder = on_the_disk(&made, place.path());
    // What a Mac leaves in every folder.
    fs::write(folder.join(".DS_Store"), "x").unwrap();
    let from_folder = Package::from_folder(&folder, here()).unwrap();
    assert_eq!(from_folder, made);
}

#[test]
fn only_what_is_in_the_program_is_ours_and_it_needs_no_signature() {
    let plain = notes(None).to_archive();
    assert_eq!(read(&plain).unwrap().signed_by, SignedBy::Nobody);
    let inside = Package::from_program(plain.as_slice(), here()).unwrap();
    assert_eq!(inside.signed_by, SignedBy::Us);
    assert_eq!(inside.digest(), read(&plain).unwrap().digest());
    // Whatever a key calls itself, it's somebody else's.
    let key = SecretKey::make("1");
    let signed = notes(Some(&key)).to_archive();
    assert_eq!(read(&signed).unwrap().signed_by, SignedBy::Other(key.public()));
    assert_eq!(Package::from_program(signed.as_slice(), here()), Err(Wrong::Signature));
}

#[test]
fn a_file_that_was_changed_added_or_taken_away_breaks_the_signature() {
    let key = SecretKey::make("ann");
    let made = notes(Some(&key));
    let archive = made.to_archive();
    let mut unpacked = tar::Archive::new(flate2::read::GzDecoder::new(archive.as_slice()));
    let place = tempfile::tempdir().unwrap();
    unpacked.unpack(place.path()).unwrap();
    let folder = place.path().join("notes");
    let read = || Package::from_folder(&folder, here());
    assert_eq!(read().unwrap().signed_by, SignedBy::Other(key.public()));

    fs::write(folder.join("more.txt"), "x").unwrap();
    assert_eq!(read(), Err(Wrong::Signature));
    fs::remove_file(folder.join("more.txt")).unwrap();
    fs::write(folder.join("plugin.wasm"), b"\0asm and so off").unwrap();
    assert_eq!(read(), Err(Wrong::Signature));
    fs::write(folder.join("plugin.wasm"), CODE).unwrap();
    assert!(read().is_ok());
    fs::remove_file(folder.join("assets/leaf.svg")).unwrap();
    assert_eq!(read(), Err(Wrong::Signature));
    // Half a signature, and none that can be read.
    fs::write(folder.join(SIGNATURE), "{}").unwrap();
    assert_eq!(read(), Err(Wrong::Signature));
}

#[test]
fn both_halves_of_a_signature_count() {
    let (one, other) = (SecretKey::make("a"), SecretKey::make("a"));
    let files = "the same files";
    let (first, second) = (one.sign_plugin(files), other.sign_plugin(files));
    assert!(one.public().has_signed_plugin(files, &first));
    let mut mixed = first.clone();
    mixed.ml_dsa_65.clone_from(&second.ml_dsa_65);
    assert!(!one.public().has_signed_plugin(files, &mixed));
    let mut mixed = first.clone();
    mixed.ed25519 = second.ed25519;
    assert!(!one.public().has_signed_plugin(files, &mixed));
    assert!(!one.public().has_signed_plugin("other files", &first));
}

#[test]
fn only_plain_files_in_one_folder_are_read() {
    assert!(read(&packed(&[])).is_ok());
    assert!(read(&packed(&[("notes/._plugin.json", EntryType::Regular, b"x")])).is_ok());
    for bad in [
        ("notes/../evil", EntryType::Regular, &b"x"[..]),
        ("/etc/evil", EntryType::Regular, b"x"),
        ("other/file", EntryType::Regular, b"x"),
        ("notes/link", EntryType::Symlink, b""),
        ("notes/link", EntryType::Link, b""),
        ("notes/pipe", EntryType::Fifo, b""),
        ("notes/a b", EntryType::Regular, b"x"),
        ("notes/a/b/c/d/e/f/g", EntryType::Regular, b"x"),
        ("notes/plugin.json", EntryType::Regular, b"twice"),
        ("notes/Plugin.JSON", EntryType::Regular, b"twice on a Mac"),
    ] {
        assert!(matches!(read(&packed(&[bad])), Err(Wrong::NotAPackage(_))), "{}", bad.0);
    }
    let whole = packed(&[]);
    for no_archive in [&whole[..whole.len() / 2], b"nothing", b""] {
        assert!(read(no_archive).is_err());
    }
}

#[test]
fn a_package_has_an_end() {
    let zeros = vec![0; usize::try_from(MOST_BYTES).unwrap()];
    assert_eq!(
        read(&packed(&[("notes/big", EntryType::Regular, &zeros)])),
        Err(Wrong::TooLarge)
    );
    let names: Vec<_> = (0..MOST_FILES).map(|number| format!("notes/{number}")).collect();
    let many: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), EntryType::Regular, &b""[..]))
        .collect();
    assert_eq!(read(&packed(&many)), Err(Wrong::TooLarge));
}

#[cfg(unix)]
#[test]
fn a_folder_has_no_links_and_the_right_name() {
    let place = tempfile::tempdir().unwrap();
    let folder = on_the_disk(&notes(None), place.path());
    let read = |folder: &Path| Package::from_folder(folder, here());
    std::os::unix::fs::symlink("/etc/hosts", folder.join("hosts")).unwrap();
    assert!(matches!(read(&folder), Err(Wrong::NotAPackage(_))));
    fs::remove_file(folder.join("hosts")).unwrap();
    assert!(read(&folder).is_ok());
    let other = place.path().join("others");
    fs::rename(&folder, &other).unwrap();
    assert!(matches!(read(&other), Err(Wrong::Manifest(_))));
}

#[test]
fn without_its_two_files_it_is_no_plugin() {
    let only = |files: &[(&str, &[u8])]| package(files, None, here());
    assert!(matches!(only(&[("plugin.wasm", CODE)]), Err(Wrong::NotAPackage(_))));
    let manifest = ("plugin.json", MANIFEST.as_bytes());
    assert!(matches!(only(&[manifest]), Err(Wrong::NotAPackage(_))));
    let text = ("plugin.wasm", &b"(module)"[..]);
    assert!(matches!(only(&[manifest, text]), Err(Wrong::NotAPackage(_))));
}
