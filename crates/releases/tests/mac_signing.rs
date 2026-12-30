//! `release/sign-for-mac.sh` without a certificate, Apple or a network: a stand-in answers for each of them, and writes down
//! when it was asked.
#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

const ARM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const INTEL: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn script(path: &Path, lines: &str) {
    fs::write(path, format!("#!/bin/sh\n{lines}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Signed {
    said: Output,
    /// Who was asked, in the order that it happened.
    asked: Vec<String>,
    is_replaced: bool,
}

/// Sign an archive. Apple's service knows a program of `arm` or `intel` from the time that it's asked so often, or never.
fn sign(arm: Option<u32>, intel: Option<u32>) -> Signed {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    for name in ["bin", "release", "files", "componentor-1.0.0"] {
        fs::create_dir(at(name)).unwrap();
    }
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release");
    for name in [
        "sign-for-mac.sh",
        "find-apple-approval.sh",
        "pack.py",
        "mac-exceptions.plist",
    ] {
        fs::copy(ours.join(name), at("release").join(name)).unwrap();
    }
    let log = at("log");
    let log = log.display();
    script(&at("release/check-mac-program.sh"), &format!("echo check >> '{log}'"));
    script(&at("bin/xcrun"), &format!("echo \"$1\" >> '{log}'"));
    script(&at("bin/sleep"), ":");
    script(&at("bin/spctl"), "exit 1");
    let hashes = format!(
        "case \"$*\" in *--display*arm64*) echo CDHash={ARM} >&2 ;; *--display*x86_64*) echo CDHash={INTEL} >&2 ;; esac"
    );
    script(&at("bin/codesign"), &hashes);
    let from = |time: Option<u32>| time.unwrap_or(9_999);
    script(
        &at("bin/curl"),
        &format!(
            r#"case "$*" in *2/2/{ARM}*) hash={ARM} from={} ;; *2/2/{INTEL}*) hash={INTEL} from={} ;; *) exit 2 ;; esac
echo "$hash" >> '{log}'
if [ "$(grep -c "$hash" '{log}')" -ge "$from" ]; then
  echo '{{"records":[{{"recordName":"2/2/'"$hash"'","fields":{{"signedTicket":{{"value":"abc"}}}}}}]}}'
else
  echo '{{"records":[{{"recordName":"2/2/'"$hash"'","reason":"Record not found","serverErrorCode":"NOT_FOUND"}}]}}'
fi"#,
            from(arm),
            from(intel)
        ),
    );
    fs::write(at("componentor-1.0.0/componentor-server"), "a program").unwrap();
    let archive = "componentor-1.0.0-mac.tar.gz";
    let run = |command: &mut Command| {
        let path = format!("{}:/usr/bin:/bin:/usr/sbin", at("bin").display());
        command.env("PATH", path).current_dir(folder.path()).output().unwrap()
    };
    let pack =
        format!("tar -czf files/{archive} componentor-1.0.0 && cd files && shasum -a 256 {archive} > SHA256SUMS");
    assert!(run(Command::new("sh").args(["-c", &pack])).status.success());
    let before = fs::read(at("files").join(archive)).unwrap();
    let mut signing = Command::new("sh");
    signing.args(["release/sign-for-mac.sh", "files"]);
    let said = run(signing.env("SIGN_AS", "Nobody").env("NOTARY_PROFILE", "none"));
    let log = fs::read_to_string(at("log")).unwrap_or_default();
    Signed {
        said,
        asked: log.lines().map(str::to_owned).collect(),
        is_replaced: fs::read(at("files").join(archive)).unwrap() != before,
    }
}

/// A Mac that starts a program too early remembers that it wasn't approved.
#[test]
fn the_program_is_only_started_when_apple_has_approved_it_for_both_processors() {
    let signed = sign(Some(1), Some(3));
    assert!(signed.said.status.success(), "{:?}", signed.said);
    assert_eq!(signed.asked, ["notarytool", ARM, INTEL, INTEL, INTEL, "check"]);
    assert!(signed.is_replaced);
}

#[test]
fn without_an_approval_for_each_processor_nothing_is_signed() {
    for (arm, intel, tries) in [(None, Some(1), 30), (Some(1), None, 31)] {
        let signed = sign(arm, intel);
        assert!(!signed.said.status.success());
        let says = String::from_utf8_lossy(&signed.said.stderr).into_owned();
        assert!(says.contains("can't be found") && says.contains("NOT_FOUND"), "{says}");
        assert_eq!(signed.asked.len(), 1 + tries, "it doesn't ask for ever");
        assert!(!signed.asked.contains(&"check".to_owned()) && !signed.is_replaced);
    }
}
