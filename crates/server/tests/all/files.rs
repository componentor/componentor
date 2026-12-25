//! Files on the server's own disk and in S3-compatible storage: the same promises for both.
//!
//! The S3 server is a small one that runs inside the test (`s3s`). It checks the signature of every request, as a
//! real one does, and keeps its files in a temporary folder.

use std::path::Path;
use std::process::Command;

use app::files::FilesOn;
use componentor_core::files::{FileKey, FilePath};
use componentor_core::ports::Files;
use componentor_core::{Error, Result as CoreResult, ports::Rng};
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use laravel::config::filesystems::{LocalDisk, S3Disk};
use laravel::storage;
use laravel::testing::prelude::*;
use s3s::auth::SimpleAuth;
use s3s::service::S3ServiceBuilder;
use s3s_fs::FileSystem;
use tempfile::TempDir;

use crate::support::run_program;

const MANY: u64 = u64::MAX;
const BUCKET: &str = "pictures";

struct Random;

impl Rng for Random {
    fn fill_bytes(&self, buffer: &mut [u8]) -> CoreResult<()> {
        getrandom::fill(buffer).unwrap();
        Ok(())
    }
}

fn path(name: &str) -> FilePath {
    FileKey::generate(&Random).unwrap().file(name).unwrap()
}

fn on_disk() -> (FilesOn, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let disk = storage::build(LocalDisk::new(folder.path())).unwrap();
    (FilesOn::disk(disk), folder)
}

/// A storage of its own, and what to connect to it with.
pub async fn s3() -> (S3Disk, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(BUCKET)).unwrap();
    let mut service = S3ServiceBuilder::new(FileSystem::new(folder.path()).unwrap());
    service.set_auth(SimpleAuth::from_single("the-key", "the-secret"));
    let service = service.build();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let service = service.clone();
            tokio::spawn(async move {
                let connection = Builder::new(TokioExecutor::new());
                let _ = connection.serve_connection(TokioIo::new(socket), service).await;
            });
        }
    });
    let disk = S3Disk::new(BUCKET, "eu-north-1")
        .endpoint(format!("http://{address}"))
        .path_style()
        .credentials("the-key", "the-secret");
    (disk, folder)
}

/// Every file under a folder, whatever it's called.
fn all_files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap().path();
        if entry.is_dir() {
            found.extend(all_files(&entry));
        } else {
            found.push(entry.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    found.sort();
    found
}

/// What everybody who uses the port may count on.
async fn keeps_its_promises(files: &FilesOn) {
    let (small, other) = (path("320.webp"), path("320.webp"));
    assert_eq!(files.read(&small, MANY).await, Err(Error::NotFound));
    assert_eq!(files.size(&small).await, Err(Error::NotFound));
    files.delete(&small).await.unwrap();

    files.write(&small, b"first".to_vec()).await.unwrap();
    files.write(&other, Vec::new()).await.unwrap();
    assert_eq!(files.read(&small, MANY).await.unwrap(), b"first");
    assert_eq!(files.size(&small).await, Ok(5));
    assert_eq!(files.read(&other, MANY).await.unwrap(), b"");

    files.write(&small, b"the second".to_vec()).await.unwrap();
    assert_eq!(files.read(&small, 10).await.unwrap(), b"the second");
    let refused = files.read(&small, 9).await.unwrap_err();
    assert!(matches!(refused, Error::Port { port: "files", .. }), "{refused}");

    // Larger than what goes to S3 in one piece.
    let large: Vec<u8> = (0..20_000_000_u32).map(|number| (number % 251) as u8).collect();
    files.write(&small, large.clone()).await.unwrap();
    assert_eq!(files.size(&small).await, Ok(20_000_000));
    assert!(files.read(&small, MANY).await.unwrap() == large);

    files.delete(&small).await.unwrap();
    files.delete(&small).await.unwrap();
    assert_eq!(files.read(&small, MANY).await, Err(Error::NotFound));
    assert_eq!(files.read(&other, MANY).await.unwrap(), b"", "the other is still there");
}

#[laravel::test]
async fn files_are_kept_on_the_servers_own_disk(_app: Application) {
    let (files, folder) = on_disk();
    keeps_its_promises(&files).await;
    assert_eq!(all_files(folder.path()), ["320.webp"], "nothing is left behind");
}

#[laravel::test]
async fn files_are_kept_in_s3(_app: Application) {
    let (config, _folder) = s3().await;
    keeps_its_promises(&FilesOn::disk(storage::build(config).unwrap())).await;
}

#[laravel::test]
async fn s3_can_hold_the_files_under_a_folder(_app: Application) {
    let (config, folder) = s3().await;
    let files = FilesOn::disk(storage::build(config.prefix("site-one")).unwrap());
    let file = path("960.webp");
    files.write(&file, b"a picture".to_vec()).await.unwrap();
    let stored = folder.path().join(BUCKET).join("site-one").join(file.as_str());
    assert_eq!(std::fs::read(stored).unwrap(), b"a picture");
    assert_eq!(files.read(&file, MANY).await.unwrap(), b"a picture");
}

/// Also the proof that the server in these tests looks at the signature.
#[laravel::test]
async fn s3_refuses_whoever_has_the_wrong_key(_app: Application) {
    let (config, folder) = s3().await;
    let files = FilesOn::disk(storage::build(config.credentials("the-key", "not-the-secret")).unwrap());
    let file = path("960.webp");
    for refused in [
        files.write(&file, b"a picture".to_vec()).await.unwrap_err(),
        files.read(&file, MANY).await.unwrap_err(),
        files.delete(&file).await.unwrap_err(),
    ] {
        assert!(matches!(refused, Error::Port { port: "files", .. }), "{refused}");
        assert!(!refused.to_string().contains("not-the-secret"), "{refused}");
    }
    assert!(all_files(&folder.path().join(BUCKET)).is_empty());
}

#[laravel::test]
async fn an_s3_that_does_not_answer_is_an_error_and_not_a_missing_file(_app: Application) {
    // Nobody listens there any more.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let config = S3Disk::new(BUCKET, "eu-north-1")
        .endpoint(format!("http://{address}"))
        .path_style()
        .credentials("the-key", "the-secret");
    let files = FilesOn::disk(storage::build(config).unwrap());
    let error = files.read(&path("960.webp"), MANY).await.unwrap_err();
    assert!(matches!(error, Error::Port { port: "files", .. }), "{error}");
}

/// Whoever reads while a file is replaced gets all of the old one or all of the new one.
#[laravel::test]
async fn nobody_sees_half_a_file(_app: Application) {
    let (files, _folder) = on_disk();
    let file = path("960.webp");
    let version = |number: u8| vec![number; 300_000];
    files.write(&file, version(0)).await.unwrap();
    let write = async {
        for number in 1..=40 {
            files.write(&file, version(number)).await.unwrap();
        }
    };
    let read = async {
        for _ in 0..80 {
            let seen = files.read(&file, MANY).await.unwrap();
            assert_eq!(seen.len(), 300_000);
            assert!(seen.iter().all(|byte| *byte == seen[0]), "a mix of two files");
        }
    };
    tokio::join!(write, read, async {
        for _ in 0..80 {
            assert_eq!(files.size(&file).await, Ok(300_000));
        }
    });
}

#[cfg(unix)]
#[laravel::test]
async fn a_folder_that_cannot_be_written_to_is_an_error(_app: Application) {
    use std::os::unix::fs::PermissionsExt;

    let (files, folder) = on_disk();
    let file = path("960.webp");
    files.write(&file, b"old".to_vec()).await.unwrap();
    let inside = folder.path().join(file.as_str()).parent().unwrap().to_owned();
    let allow = |mode| std::fs::set_permissions(&inside, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    // An administrator may write everywhere, also in the containers that run the tests.
    let stopped = std::fs::write(inside.join("probe"), b"").is_err();
    let written = files.write(&file, b"new".to_vec()).await;
    let kept = files.read(&file, MANY).await.unwrap();
    allow(0o700);
    if stopped {
        assert!(matches!(written, Err(Error::Port { port: "files", .. })), "{written:?}");
        assert_eq!(kept, b"old");
    }
}

const FULL: &str = "TEST_WITH_A_FULL_DISK";

/// A program that may not write files larger than 8 MB gets the same kind of answer in the middle of a file as on a
/// disk that is full. The limit holds for a whole program, so the test runs itself again in one of its own.
#[cfg(unix)]
#[laravel::test]
async fn a_full_disk_leaves_the_old_file_and_nothing_else(_app: Application) {
    if std::env::var_os(FULL).is_none() {
        let mut again = Command::new("sh");
        again
            .args(["-c", "trap '' XFSZ; ulimit -f 16384; exec \"$0\" \"$@\""])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "files::a_full_disk_leaves_the_old_file_and_nothing_else"])
            .env(FULL, "1");
        let again = run_program(&mut again).await;
        let said = String::from_utf8_lossy(&again.stdout);
        assert!(again.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let (files, folder) = on_disk();
    let file = path("original");
    files.write(&file, b"old".to_vec()).await.unwrap();
    let full = files.write(&file, vec![7; 20_000_000]).await.unwrap_err();
    assert!(matches!(full, Error::Port { port: "files", .. }), "{full}");
    assert_eq!(files.read(&file, MANY).await.unwrap(), b"old");
    // The half file is removed on another thread, right after the answer.
    for _ in 0..1_000 {
        if all_files(folder.path()) == ["original"] {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("a half file is left: {:?}", all_files(folder.path()));
}

fn with_s3() -> Application {
    app::testing::configure()
        .with_env("FILESYSTEM_DISK", "s3")
        .with_env("AWS_BUCKET", "")
        .create()
}

/// A storage that isn't set up says so, and files don't quietly go somewhere else.
#[laravel::test(app = with_s3)]
async fn the_storage_is_chosen_with_a_setting(_app: Application) {
    let error = FilesOn::chosen().unwrap_err().to_string();
    assert!(error.contains("bucket"), "{error}");
}

/// The framework would serve its own disks on the web. Ours are only for our own code.
#[laravel::test]
async fn no_address_leads_to_the_stored_files(app: Application) {
    FilesOn::chosen().unwrap();
    let filesystems = &laravel::config().filesystems;
    assert_eq!(filesystems.default, "local");
    for (name, disk) in &filesystems.disks {
        if let laravel::config::filesystems::DiskConfig::Local(disk) = disk {
            assert_eq!((disk.mount.as_deref(), disk.public), (None, false), "{name}");
        }
    }
    let disk = storage::default_disk().unwrap();
    assert!(disk.path("a").unwrap().unwrap().ends_with("storage/app/private/a"));
    for address in [
        "/storage/.gitignore",
        "/storage/private/local/.gitignore",
        "/storage/app/private/a",
    ] {
        app.get(address).await.assert_status(404);
    }
}
