use std::process::Command;

use futures_util::TryStreamExt as _;

use super::*;

const PICTURE: &[u8] = b"a picture";

fn key(letter: &str) -> FileKey {
    FileKey::parse(&letter.repeat(43)).unwrap()
}

fn about(holds: Holds) -> About {
    let text = |text: &str| text.to_owned();
    About::new(holds, text("0.1.0"), text("0.1.0"), text("2026-12-23T10:00:00Z"), None)
}

/// A backup of a site with a database of 700 bytes and one picture in two files.
fn whole() -> Vec<u8> {
    let mut writer = Writer::new(Vec::new(), &about(Holds::Site), 1_800_000_000).unwrap();
    let mut file = writer.database(700).unwrap();
    file.write(&[1; 500]).unwrap();
    file.write(&[2; 200]).unwrap();
    file.end().unwrap();
    for (name, content) in [("original", PICTURE), ("320.webp", b"")] {
        let path = key("k").file(name).unwrap();
        let mut file = writer.picture(&path, content.len() as u64).unwrap();
        file.write(content).unwrap();
        file.end().unwrap();
    }
    writer.finish().unwrap()
}

fn on_disk(bytes: &[u8]) -> std::fs::File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file
}

fn check(bytes: &[u8]) -> Result<Archive, Refused> {
    Archive::check(on_disk(bytes))
}

/// Why a file is refused, in words.
fn refused(bytes: &[u8]) -> String {
    check(bytes).unwrap_err().to_string()
}

/// A tar file with anything in it. The checksums are right, so that only what is being tested is wrong.
struct Strange {
    bytes: Vec<u8>,
    checksums: String,
}

impl Strange {
    fn new(holds: Holds) -> Self {
        let mut new = Self {
            bytes: Vec::new(),
            checksums: String::new(),
        };
        let about = serde_json::to_vec(&about(holds)).unwrap();
        new.add(ABOUT, &about);
        new
    }

    fn header(name: &[u8], size: u64) -> Header {
        let mut header = Header::new_ustar();
        header.as_ustar_mut().unwrap().name[..name.len()].copy_from_slice(name);
        header.set_mode(0o600);
        header.set_entry_type(EntryType::Regular);
        header.set_size(size);
        header.set_cksum();
        header
    }

    fn raw(&mut self, header: &Header, content: &[u8]) -> &mut Self {
        self.bytes.extend(header.as_bytes());
        self.bytes.extend(content);
        self.bytes.resize(self.bytes.len().next_multiple_of(512), 0);
        self
    }

    fn add(&mut self, name: &str, content: &[u8]) -> &mut Self {
        self.raw(&Self::header(name.as_bytes(), content.len() as u64), content);
        self.checksums
            .push_str(&format!("{}  {name}\n", hex(&Sha256::digest(content))));
        self
    }

    fn end(&mut self) -> Vec<u8> {
        let checksums = self.checksums.clone();
        self.raw(
            &Self::header(CHECKSUMS.as_bytes(), checksums.len() as u64),
            checksums.as_bytes(),
        );
        self.bytes.extend([0; 1024]);
        self.bytes.clone()
    }
}

#[tokio::test]
async fn what_is_written_can_be_read() {
    let archive = check(&whole()).unwrap();
    assert_eq!(archive.about, about(Holds::Site));
    assert_eq!(archive.pictures.len(), 2);
    let read = async |entry: &Entry| {
        let pieces: Vec<Bytes> = archive.read(entry).try_collect().await.unwrap();
        pieces.concat()
    };
    assert_eq!(
        read(archive.database.as_ref().unwrap()).await,
        [vec![1; 500], vec![2; 200]].concat()
    );
    assert_eq!(read(&archive.pictures[0].entry).await, PICTURE);
    assert_eq!(read(&archive.pictures[1].entry).await, b"");
    assert_eq!(archive.pictures[0].path, key("k").file("original").unwrap());
}

/// Nobody depends on Componentor to get at what is theirs.
#[cfg(unix)]
#[test]
fn ordinary_tools_can_open_it() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("site.tar"), whole()).unwrap();
    let run = |command: &str| {
        let done = Command::new("sh")
            .args(["-c", command])
            .current_dir(&folder)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
        String::from_utf8(done.stdout).unwrap()
    };
    run("tar -xf site.tar");
    let sums = run(
        "if command -v shasum >/dev/null; then shasum -a 256 -c checksums.sha256; \
                    else sha256sum -c checksums.sha256; fi",
    );
    assert_eq!(sums.matches(": OK").count(), 4, "{sums}");
    let picture = folder.path().join(key("k").file("original").unwrap().as_str());
    assert_eq!(std::fs::read(picture).unwrap(), PICTURE);
}

/// Wherever it ends too early, and whichever byte is another one, it's noticed.
#[test]
fn damage_is_found_anywhere() {
    let whole = whole();
    for length in 0..whole.len() {
        assert!(check(&whole[..length]).is_err(), "only {length} bytes");
    }
    for at in 0..whole.len() {
        let mut damaged = whole.clone();
        damaged[at] ^= 1;
        assert!(check(&damaged).is_err(), "byte {at}");
    }
    let at = whole.windows(PICTURE.len()).position(|part| part == PICTURE).unwrap();
    let mut damaged = whole;
    damaged[at] ^= 1;
    let name = key("k").file("original").unwrap();
    assert_eq!(
        refused(&damaged),
        format!("The backup is damaged, so it can't be restored: `{name}` isn't what its checksum says.")
    );
}

#[test]
fn something_else_is_no_backup() {
    let mut other = Strange {
        bytes: Vec::new(),
        checksums: String::new(),
    };
    let other = other.add("readme.txt", b"hello").end();
    let huge = {
        let mut bytes = Strange::header(ABOUT.as_bytes(), 1 << 30).as_bytes().to_vec();
        bytes.resize(1 << 20, b' ');
        bytes
    };
    let foreign = {
        let mut file = Strange {
            bytes: Vec::new(),
            checksums: String::new(),
        };
        file.add(ABOUT, br#"{"format":"other","format_version":1}"#).end()
    };
    for bytes in [
        &b""[..],
        b"hello",
        &[0; 4096],
        b"SQLite format 3\0",
        &other,
        &huge,
        &foreign,
    ] {
        assert_eq!(refused(bytes), "This file isn't a backup of a Componentor site.");
    }
}

#[test]
fn a_later_layout_says_so() {
    let mut file = Strange {
        bytes: Vec::new(),
        checksums: String::new(),
    };
    let bytes = file
        .add(
            ABOUT,
            br#"{"format":"componentor-backup","format_version":2,"new":true}"#,
        )
        .end();
    assert!(refused(&bytes).contains("newer version"));
}

/// What a stranger wrote is never given to the terminal as it is.
#[test]
fn a_backup_can_t_write_on_the_screen() {
    let mut file = Strange {
        bytes: Vec::new(),
        checksums: String::new(),
    };
    let about = br#"{"format":"componentor-backup","format_version":1,"holds":"\u001b[2J\u001b]0;gone\u0007"}"#;
    let said = refused(&file.add(ABOUT, about).end());
    assert!(said.contains("gone"), "{said}");
    assert!(!said.chars().any(char::is_control), "{said:?}");
}

#[test]
fn names_never_lead_anywhere_else() {
    let k = "k".repeat(43);
    for name in [
        "../database.sqlite",
        "/etc/passwd",
        "./database.sqlite",
        "media/../../secret",
        &format!("media/{k}/../original"),
        &format!("media/{k}/a/b"),
        &format!("media/{k}/"),
        &format!("media/{k}"),
        &format!("media/{k}/.hidden"),
        &format!("media/{k}/A.webp"),
        &format!("media/{}/original", "k".repeat(42)),
        "media\\x",
        "database.sqlite-wal",
        ".env",
        "",
    ] {
        let bytes = Strange::new(Holds::Pictures).add(name, b"x").end();
        assert!(
            refused(&bytes).contains("doesn't belong in it"),
            "{name}: {}",
            refused(&bytes)
        );
    }
    let mut strange = Strange::new(Holds::Pictures);
    strange.raw(&Strange::header(b"media/\xff", 1), b"x");
    assert!(refused(&strange.end()).contains("can't be read"));
}

#[test]
fn only_files_are_let_in() {
    let name = key("k").file("original").unwrap();
    for (kind, at) in [
        (EntryType::Symlink, name.as_str()),
        (EntryType::Link, name.as_str()),
        (EntryType::Directory, "media/"),
        (EntryType::Char, name.as_str()),
        (EntryType::Block, name.as_str()),
        (EntryType::Fifo, name.as_str()),
        (EntryType::GNUSparse, name.as_str()),
        (EntryType::GNULongName, "././@LongLink"),
        (EntryType::XHeader, "PaxHeader"),
        (EntryType::XGlobalHeader, "PaxHeader"),
    ] {
        let mut header = Strange::header(at.as_bytes(), 0);
        header.set_entry_type(kind);
        header.set_link_name("/etc/passwd").unwrap();
        header.set_cksum();
        let bytes = Strange::new(Holds::Pictures).raw(&header, b"").end();
        assert!(
            refused(&bytes).contains("isn't a file"),
            "{kind:?}: {}",
            refused(&bytes)
        );
    }
}

/// None of them is believed, so none makes us read or reserve what isn't there.
#[test]
fn sizes_that_lie_are_refused() {
    let name = key("k").file("original").unwrap();
    for size in [2_000, 1 << 40, u64::MAX, u64::MAX - 511] {
        let mut strange = Strange::new(Holds::Pictures);
        strange.raw(&Strange::header(name.as_str().as_bytes(), size), b"x");
        let refused = refused(&strange.end());
        let expected = ["ends in the middle", "can't be read", "its end is missing"];
        assert!(expected.iter().any(|text| refused.contains(text)), "{size}: {refused}");
    }
    // A list of checksums that is as long as the disk.
    let mut strange = Strange::new(Holds::Pictures);
    let mut bytes = strange
        .raw(&Strange::header(CHECKSUMS.as_bytes(), 1 << 20), &vec![b'a'; 1 << 20])
        .bytes
        .clone();
    bytes.extend([0; 1024]);
    assert!(refused(&bytes).contains("for other files"));
}

#[test]
fn nothing_can_be_smuggled_in() {
    let name = key("k").file("original").unwrap();
    let twice = Strange::new(Holds::Pictures)
        .add(name.as_str(), b"x")
        .add(name.as_str(), b"y")
        .end();
    assert!(refused(&twice).contains("twice"));

    let late = Strange::new(Holds::Site)
        .add(name.as_str(), b"x")
        .add(DATABASE, b"x")
        .end();
    assert!(refused(&late).contains("not at this place"));
    let two = Strange::new(Holds::Site).add(DATABASE, b"x").add(DATABASE, b"x").end();
    assert!(refused(&two).contains("not at this place"));

    let mut after = whole();
    after.extend(whole());
    assert!(refused(&after).contains("after its end"));
    // Other programs fill the end up with empty blocks, which is fine.
    let mut longer = whole();
    longer.extend([0; 5_000]);
    assert!(check(&longer).is_ok());

    let mut hidden = whole();
    let at = hidden.windows(PICTURE.len()).position(|part| part == PICTURE).unwrap();
    hidden[at + PICTURE.len()] = b'x';
    assert!(refused(&hidden).contains("hidden"));
}

#[test]
fn it_must_hold_what_it_says() {
    let name = key("k").file("original").unwrap();
    for bytes in [
        Strange::new(Holds::Site).add(name.as_str(), b"x").end(),
        Strange::new(Holds::Database).end(),
        Strange::new(Holds::Database)
            .add(DATABASE, b"x")
            .add(name.as_str(), b"x")
            .end(),
        Strange::new(Holds::Pictures).add(DATABASE, b"x").end(),
    ] {
        assert!(refused(&bytes).contains("doesn't hold what it says"));
    }
}

#[test]
fn a_file_that_changes_while_it_is_written_stops_the_backup() {
    let mut writer = Writer::new(Vec::new(), &about(Holds::Site), 0).unwrap();
    let mut short = writer.database(10).unwrap();
    short.write(b"12345").unwrap();
    assert!(short.end().unwrap_err().to_string().contains("changed"));
    let mut long = writer.database(3).unwrap();
    assert!(long.write(b"12345").is_err());
}

/// The backup is on somebody's disk, and can become another one between the check and the reading.
#[tokio::test]
async fn a_backup_that_changes_after_the_check_is_noticed() {
    let mut file = on_disk(&whole());
    let archive = Archive::check(file.try_clone().unwrap()).unwrap();
    let mut bytes = Vec::new();
    file.rewind().unwrap();
    file.read_to_end(&mut bytes).unwrap();
    let at = bytes.windows(PICTURE.len()).position(|part| part == PICTURE).unwrap();
    file.seek(SeekFrom::Start(at as u64)).unwrap();
    file.write_all(b"X").unwrap();
    let read: Result<Vec<Bytes>, _> = archive.read(&archive.pictures[0].entry).try_collect().await;
    assert!(read.unwrap_err().to_string().contains("changed"));
}

/// Pictures of more than 8 GB don't exist, but databases do.
#[test]
fn a_size_beyond_the_old_limit_of_tar_is_written_and_read() {
    let mut writer = Writer::new(Vec::new(), &about(Holds::Site), 0).unwrap();
    let size = 20 << 30;
    drop(writer.database(size).unwrap());
    let header = Header::from_byte_slice(&writer.to[writer.to.len() - 512..]);
    assert_eq!(header.entry_size().unwrap(), size);
}
