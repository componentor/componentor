//! Review of record 0012: what an independent review found missing on 2026-12-25.

use componentor_releases::making::SecretKey;
use componentor_releases::{Platform, Trust};

const LIST: &str = include_str!("../../server/database/migrations/mod.rs");

/// Release 0.1.0 is out (GitHub, 2026-12-25) with migrations up to this one. What comes later belongs to another
/// release, or a program that changes the database says that it doesn't, and all three checks of Decision 9 pass it.
#[test]
fn nothing_was_added_to_a_release_that_is_out() {
    let after = LIST
        .split("2026_12_24_120000_add_may_upload_to_connections.rs\",")
        .nth(1)
        .unwrap();
    let of_0_1_0 = after.split(']').next().unwrap().trim();
    assert_eq!(of_0_1_0, "", "these were added to 0.1.0 after it came out");
}

/// Whoever has had the key once can make every later list of ours an old one, also after the key is taken out.
#[test]
fn a_number_far_ahead_is_not_a_list() {
    let key = SecretKey::make("1");
    let list = r#"{"number":9223372036854775807,"made":"2027-01-15","releases":[]}"#;
    assert!(Trust::new(vec![key.public()]).open(&key.sign(list)).is_err());
}

/// Holds: a file for another kind of computer is never taken for this one's.
#[test]
fn a_list_without_this_platform_has_no_file() {
    let key = SecretKey::make("1");
    let list = r#"{"number":1,"made":"2027-01-15","unknown":1,"releases":[{"version":"0.1.1","date":"2027-01-15","notes":"x","from":"0.1.0","database":"0.1.0","files":[{"platform":"linux-arm64","size":5,"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}]}"#;
    let read = Trust::new(vec![key.public()]).open(&key.sign(list)).unwrap();
    assert!(read.releases[0].file(Platform::Mac).is_none());
}
