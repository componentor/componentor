//! What `release/publish.sh --list` looks at before it sends a list, with the program itself.

use std::fs;
use std::path::Path;
use std::process::Command;

use componentor_releases::making::{Draft, SecretKey};

fn put(folder: &Path, name: &str, number: usize, why: &str) -> String {
    let key = SecretKey::read("1", &fs::read_to_string(folder.join("secret")).unwrap()).unwrap();
    let trust = componentor_releases::Trust::new(vec![key.public()]);
    let files: Vec<_> = componentor_releases::Platform::ALL
        .into_iter()
        .map(|platform| (platform, 7, "ab".repeat(32)))
        .collect();
    let version = "0.2.0".parse().unwrap();
    let mut draft = Draft::default();
    draft
        .add(version, "2027-01-15", ("New", None), false, (version, version), &files)
        .unwrap();
    let mut list = draft.sign(&key, "2027-01-15");
    for _ in 1..number {
        let mut draft = Draft::after(&list, &trust).unwrap();
        if draft.withdraw(version, "2027-01-16", why, None).is_err() {
            // It's withdrawn already.
        }
        list = draft.sign(&key, "2027-01-16");
    }
    let path = folder.join(name);
    fs::write(&path, list).unwrap();
    path.to_str().unwrap().to_owned()
}

/// Whether the list may be sent, and what it said.
fn new(folder: &Path, list: &str, out: Option<&str>) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_componentor-sign"))
        .args(["new", folder.to_str().unwrap(), list])
        .args(out)
        .output()
        .unwrap();
    let said = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(said).unwrap())
}

#[test]
fn a_list_is_only_sent_after_the_one_that_is_out() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let key = SecretKey::make("1");
    fs::write(folder.join("1.pub"), key.public().to_text()).unwrap();
    fs::write(folder.join("secret"), &*key.to_secret_text()).unwrap();
    let first = put(folder, "first", 1, "");
    let second = put(folder, "second", 2, "It loses pictures.");
    let another = put(folder, "another", 2, "It loses posts.");
    // Signed again, so its bytes are others.
    let again = put(folder, "again", 2, "It loses pictures.");

    assert_eq!(new(folder, &first, None), (true, "0.2.0\n".into()));
    // It only withdraws something, so nothing has to be looked at.
    assert_eq!(new(folder, &second, Some(&first)), (true, String::new()));
    assert_eq!(new(folder, &second, Some(&second)), (true, String::new()));
    assert_eq!(new(folder, &again, Some(&second)), (true, String::new()));
    let (may, said) = new(folder, &another, Some(&second));
    assert!(!may && said.contains("another list 2 is out already"), "{said}");
    let (may, said) = new(folder, &first, Some(&second));
    assert!(!may && said.contains("list 2 is out already"), "{said}");
}
