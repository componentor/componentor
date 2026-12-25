//! What a site believes, and what it doesn't.

use componentor_migrations::Release;
use componentor_releases::making::{Draft, SecretKey};
use componentor_releases::{Platform, PublicKey, Refused, Trust};
use serde_json::Value as Json;

fn version(text: &str) -> Release {
    text.parse().unwrap()
}

fn draft(versions: &[&str]) -> Draft {
    let mut draft = Draft::default();
    add(&mut draft, versions);
    draft
}

fn add(draft: &mut Draft, versions: &[&str]) {
    for text in versions {
        let files = [(Platform::Mac, 7, "a".repeat(64))];
        let from = (version("0.1.0"), version("0.1.0"));
        draft
            .add(version(text), "2027-01-15", ("New.", None), false, from, &files)
            .unwrap();
    }
}

fn trust(keys: &[&SecretKey]) -> Trust {
    Trust::new(keys.iter().map(|key| key.public()).collect())
}

/// One letter in the middle of a text becomes another one.
fn change(value: &mut Json) {
    let mut text: Vec<char> = value.as_str().unwrap().chars().collect();
    let middle = text.len() / 2;
    text[middle] = if text[middle] == 'A' { 'B' } else { 'A' };
    *value = text.into_iter().collect::<String>().into();
}

#[test]
fn a_list_that_we_signed_is_read() {
    let key = SecretKey::make("1");
    let list = trust(&[&key])
        .open(&draft(&["0.1.1"]).sign(&key, "2027-01-15"))
        .unwrap();
    assert_eq!((list.number, list.releases.len()), (1, 1));
    assert_eq!(list.releases[0].notes, "New.");
}

#[test]
fn both_signatures_must_be_right() {
    let key = SecretKey::make("1");
    let trust = trust(&[&key]);
    let signed: Json = serde_json::from_str(&draft(&["0.1.1"]).sign(&key, "2027-01-15")).unwrap();
    for one in ["ed25519", "ml_dsa_65"] {
        let mut changed = signed.clone();
        change(&mut changed["signatures"][0][one]);
        assert_eq!(trust.open(&changed.to_string()), Err(Refused::NotSigned), "{one}");
        changed["signatures"][0][one] = "".into();
        assert_eq!(trust.open(&changed.to_string()), Err(Refused::NotSigned), "{one}");
    }
    let mut changed = signed.clone();
    changed["signatures"] = Json::Array(Vec::new());
    assert_eq!(trust.open(&changed.to_string()), Err(Refused::NotSigned));
}

/// Half of each is worth nothing, also when both halves are right.
#[test]
fn two_keys_with_one_right_signature_each_are_not_enough() {
    let (first, second) = (SecretKey::make("1"), SecretKey::make("2"));
    let draft = draft(&["0.1.1"]);
    let mut mixed: Json = serde_json::from_str(&draft.sign(&first, "2027-01-15")).unwrap();
    let other: Json = serde_json::from_str(&draft.sign(&second, "2027-01-15")).unwrap();
    mixed["signatures"][0]["ml_dsa_65"] = other["signatures"][0]["ml_dsa_65"].clone();
    assert_eq!(
        trust(&[&first, &second]).open(&mixed.to_string()),
        Err(Refused::NotSigned)
    );
}

#[test]
fn a_list_that_somebody_changed_is_refused() {
    let key = SecretKey::make("1");
    let signed = draft(&["0.1.1"]).sign(&key, "2027-01-15");
    let changed = signed.replace(&"a".repeat(64), &"b".repeat(64));
    assert_ne!(signed, changed);
    assert_eq!(trust(&[&key]).open(&changed), Err(Refused::NotSigned));
    for not_a_list in ["", "{}", "<html>Not found</html>", &" ".repeat(2 * 1024 * 1024)] {
        assert_eq!(trust(&[&key]).open(not_a_list), Err(Refused::NotAList));
    }
}

#[test]
fn a_key_that_is_not_built_in_counts_for_nothing() {
    let (ours, theirs) = (SecretKey::make("1"), SecretKey::make("1"));
    let signed = draft(&["0.1.1"]).sign(&theirs, "2027-01-15");
    assert_eq!(trust(&[&ours]).open(&signed), Err(Refused::NotSigned));
    assert_eq!(Trust::default().open(&signed), Err(Refused::NotSigned));
}

#[test]
fn the_next_key_counts_too_and_can_go_on_from_the_same_list() {
    let (now, next) = (SecretKey::make("1"), SecretKey::make("2"));
    let trust = trust(&[&now, &next]);
    let first = draft(&["0.1.1"]).sign(&now, "2027-01-15");
    let mut draft = Draft::after(&first, &trust).unwrap();
    add(&mut draft, &["0.1.2"]);
    let list = trust.open(&draft.sign(&next, "2027-02-15")).unwrap();
    assert_eq!((list.number, list.releases.len()), (2, 2));
}

#[test]
fn a_patch_that_changes_the_database_is_never_signed() {
    let mut draft = draft(&[]);
    let files = [(Platform::Mac, 7, "a".repeat(64))];
    let mut add = |of: &str, database: &str| {
        draft.add(
            version(of),
            "2027-01-15",
            ("New.", None),
            false,
            (version("0.1.0"), version(database)),
            &files,
        )
    };
    assert!(add("0.1.1", "0.1.1").is_err());
    // Nor what comes after one.
    assert!(add("0.1.2", "0.1.1").is_err());
    assert!(add("0.2.0", "0.2.0").is_ok());
    assert!(add("0.2.0", "0.2.0").is_err());
}

#[test]
fn a_key_is_the_same_after_it_was_written_down() {
    let key = SecretKey::make("1");
    let again = SecretKey::read("1", &format!("{}\n", key.to_secret_text())).unwrap();
    assert_eq!(again.public(), key.public());
    assert_eq!(PublicKey::read(&key.public().to_text()), Some(key.public()));
    assert!(SecretKey::read("1", "too short").is_none());
    assert!(!format!("{key:?}").contains(&key.to_secret_text()));
}

/// Which keys are in a program is seen without running it.
#[test]
fn the_keys_in_a_program_are_found() {
    let (one, two) = (SecretKey::make("1").public(), SecretKey::make("2").public());
    let mut program = b"\x7fELF name name 1\ned25519 AAAA\nml-dsa-65 \n\0".to_vec();
    assert!(Trust::found_in(&program).is_empty());
    // A Mac program is two programs, so each key is in it twice.
    for _ in 0..2 {
        for key in [&two, &one] {
            program.extend_from_slice(key.to_text().as_bytes());
            program.extend_from_slice(b"\xff\0name ");
        }
    }
    let found = Trust::found_in(&program);
    let trust = Trust::new(vec![one.clone(), two.clone()]);
    assert!(trust.is_exactly(&found));
    assert_eq!(Trust::new(found.clone()).names(), ["1", "2"]);
    assert!(!Trust::new(vec![one]).is_exactly(&found), "one too many");
    assert!(!trust.is_exactly(&found[..1]), "one too few");
}

#[test]
fn a_release_is_withdrawn_with_a_reason() {
    let key = SecretKey::make("1");
    let mut draft = draft(&["0.1.1", "0.1.2"]);
    assert!(draft.withdraw(version("0.1.3"), "2027-01-16", "Bad.", None).is_err());
    assert!(draft.withdraw(version("0.1.2"), "2027-01-16", "", None).is_err());
    draft
        .withdraw(version("0.1.2"), "2027-01-16", "Bad.", Some("Dårlig."))
        .unwrap();
    let list = trust(&[&key]).open(&draft.sign(&key, "2027-01-16")).unwrap();
    assert_eq!(list.key, "1");
    assert_eq!(
        list.withdrawn(version("0.1.2")).unwrap().why_nb.as_deref(),
        Some("Dårlig.")
    );
    assert_eq!(list.patch_after(version("0.1.0")).unwrap().version, version("0.1.1"));
}
