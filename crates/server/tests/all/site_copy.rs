//! The whole site as one file, from the dashboard (record 0011, Decision 14).

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use app::limits::Room;
use app::media::Space;
use laravel::db;
use laravel::time::ToSpan;

use crate::backup::{Site, is_another_database, tar};
use crate::support::*;
use componentor_migrations::testing::execute;

const PAGE: &str = "/dashboard/settings/copy";
const BO: (&str, &str) = ("Bo", "bo@example.com");

/// What comes is what `backup` makes: another site begins with it and has everything. Nothing stays behind on the disk.
#[tokio::test]
async fn an_administrator_can_take_the_whole_site_along() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let before = site.beside();
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.sign_in_with(ANN.1, PASSWORD).await;
    ann.get(PAGE).await.assert_see("Download the site");
    let answer = ann.post(PAGE, &[]).await;
    answer.assert_ok();
    assert_eq!(answer.header("content-type"), Some("application/x-tar"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let name = answer.header("content-disposition").unwrap();
    assert!(name.starts_with("attachment; filename=\"localhost-") && name.ends_with(".tar\""));
    let bytes = answer.bytes().to_vec();
    assert_eq!(answer.header("content-length"), Some(bytes.len().to_string().as_str()));
    assert_eq!(app.scope(async || logged("site_downloaded").await).await, 1);
    // An answer holds the app too.
    drop(answer);
    drop(ann);
    drop(app);
    site.closed().await;
    assert_eq!(site.beside(), before);

    let folder = tempfile::tempdir().unwrap();
    std::fs::write(tar(&folder), bytes).unwrap();
    let other = Site::new();
    let restoring = format!("restore {} --force", tar(&folder).display());
    other.run(&restoring).await.assert_successful();
    assert_eq!(other.content().await, site.content().await);
}

#[tokio::test]
async fn it_takes_the_right_a_fresh_check_and_room_on_the_disk() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.sign_in_with(ANN.1, PASSWORD).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get(PAGE).await.assert_status(403);
    bo.post(PAGE, &[]).await.assert_status(403);
    let mut nobody = Browser::new(&app).await;
    nobody.post(PAGE, &[]).await.assert_redirect_to("/dashboard/sign-in");

    // The file would take the room that the rest of the site needs.
    app.swap(Room::on_a_disk_with(Space {
        free: 55_000_000,
        whole: 1_000_000_000,
    }));
    let answer = ann.post(PAGE, &[]).await;
    answer.assert_redirect_to(PAGE);
    ann.follow(&answer).await.assert_see("there isn’t so much room");

    app.travel(1.hour());
    let confirm = format!("/dashboard/confirm?next={PAGE}");
    ann.post(PAGE, &[]).await.assert_redirect_to(confirm);
}

const OK: &str = "HTTP/1.1 200";

/// Asks the real program for the copy, and gives the beginning of the answer and the connection, with nearly all of it
/// unread.
fn begin(port: u16, cookie: &str) -> (String, TcpStream) {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let request = format!(
        "POST {PAGE} HTTP/1.1\r\nhost: localhost\r\ncookie: {cookie}\r\nsec-fetch-site: same-origin\r\n\
         content-type: application/x-www-form-urlencoded\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    );
    connection.write_all(request.as_bytes()).unwrap();
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        connection.read_exact(&mut byte).unwrap();
        head.extend(byte);
    }
    (String::from_utf8(head).unwrap(), connection)
}

fn soon<T>(what: &str, mut is: impl FnMut() -> Option<T>) -> T {
    let since = Instant::now();
    loop {
        if let Some(it) = is() {
            return it;
        }
        assert!(since.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Stops with the test, also when the test fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whoever breaks off gives back the disk and the turn at once. And a site can be stopped while somebody downloads it, and
/// is then nobody's any more: that is what stopping, upgrading and copying a hosted site need.
#[tokio::test]
async fn a_download_that_is_broken_off_leaves_nothing_behind() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.sign_in_with(ANN.1, PASSWORD).await;
    let cookie = ann.cookie.clone().unwrap();
    // More than what fits in the connection.
    app.scope(async || {
        let db = db::default_connection().unwrap();
        execute(&db, "CREATE TABLE ballast (it BLOB)".into()).await;
        execute(&db, "INSERT INTO ballast VALUES (zeroblob(40000000))".into()).await;
    })
    .await;
    drop(ann);
    drop(app);
    site.closed().await;
    let before = site.beside();

    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let log = tempfile::NamedTempFile::new().unwrap();
    let mut serve = site.program(&["serve"]);
    serve
        // In production, the cookie has another name.
        .env("APP_ENV", "local")
        .env("SERVER_HOST", "127.0.0.1")
        .env("SERVER_PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(log.reopen().unwrap());
    let mut server = Running(start_program(&mut serve).await);
    soon("the site answers", || TcpStream::connect(("127.0.0.1", port)).ok());

    let (head, connection) = begin(port, &cookie);
    assert!(head.starts_with(OK), "{head}");
    // While that one waits, there's no second one.
    let (head, _) = begin(port, &cookie);
    assert!(head.contains(&format!("location: {PAGE}\r\n")), "{head}");
    drop(connection);
    let mut whole = soon("the turn is given back", || {
        let (head, connection) = begin(port, &cookie);
        head.starts_with(OK).then_some(connection)
    });
    let mut rest = Vec::new();
    whole.read_to_end(&mut rest).unwrap();
    assert!(rest.len() > 40_000_000);

    let (_, _connection) = soon("another one can begin", || {
        let begun = begin(port, &cookie);
        begun.0.starts_with(OK).then_some(begun)
    });
    let pid = server.0.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    soon("the site stops", || server.0.try_wait().unwrap());
    site.closed().await;
    assert_eq!(site.beside(), before);
    assert_eq!(site.run_for_real(&["backup", "after.tar"]).await.status.code(), Some(0));
}
