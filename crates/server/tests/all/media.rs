//! The library of pictures over HTTP (record 0009, build step 2): uploads that end well, that are refused and that stop
//! anywhere, what visitors get, and that nothing is left behind.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use app::api::ServerHost;
use app::changes::id;
use app::files::FilesOn;
use app::media::{self, MOST_FOR_A_PERSON, Space, Step, Upload, Uploads, Whose, Wrong};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::access::{Caller, Through};
use componentor_core::content::media::ORIGINAL;
use componentor_core::files::FileKey;
use componentor_core::operations::library::Incoming;
use componentor_core::ports::Files as _;
use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use laravel::axum::body::{Body, Bytes, to_bytes};
use laravel::axum::extract::ConnectInfo;
use laravel::axum::http::{self, HeaderMap};
use laravel::db::{self, col, values};
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value as Json, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::sync::{oneshot, watch};
use tower::ServiceExt as _;

use crate::photos::{drawing, film, photo};
use crate::support::*;

const LIBRARY: &str = "/api/v1/media";

impl Browser<'_> {
    /// Send a file as the dashboard does.
    async fn send_file(&mut self, path: &str, file: Vec<u8>, headers: &[(&str, &str)]) -> TestResponse {
        let mut request = self.app.post(format!("{LIBRARY}{path}"));
        request = request
            .header("content-type", "application/octet-stream")
            .header("sec-fetch-site", "same-origin");
        for (name, value) in headers {
            request = request.header(name, value);
        }
        self.send(request.body(file)).await
    }

    pub async fn upload(&mut self, name: &str, file: Vec<u8>) -> Json {
        let answer = self.send_file(&format!("?name={name}"), file, &[]).await;
        assert_eq!(answer.status(), 201, "{}", answer.text());
        answer.json()["picture"].clone()
    }

    async fn refused_file(&mut self, file: Vec<u8>, status: u16) -> Json {
        let answer = self.send_file("?name=x", file, &[]).await;
        assert_eq!(answer.status(), status, "{}", answer.text());
        answer.json()["error"].clone()
    }

    async fn library(&mut self) -> Vec<Json> {
        let answer = self.get(LIBRARY).await;
        answer.assert_ok();
        answer.json()["pictures"].as_array().unwrap().clone()
    }
}

fn address(picture: &Json, copy: usize) -> String {
    picture["file"]["copies"][copy]["address"].as_str().unwrap().to_owned()
}

fn text(json: &Json) -> &str {
    json.as_str().unwrap()
}

/// How many files are stored, and how many keys are set aside.
pub async fn left(app: &Application) -> (usize, u64) {
    app.scope(async || {
        let disk = storage::default_disk().unwrap();
        // A folder that is deleted while it's read is an error, so then it's read again.
        let files: Vec<_> = loop {
            if let Ok(files) = disk.all_files("media").try_collect().await {
                break files;
            }
        };
        (files.len(), count("unused_files").await)
    })
    .await
}

/// Wait until everything that was given up is gone.
pub async fn until_nothing_is_set_aside(app: &Application) {
    while left(app).await.1 > 0 {
        tokio::task::yield_now().await;
    }
}

/// The files of this test are its own, and gone after it. Call it first.
pub fn keep_files_apart() {
    storage::fake("local").unwrap();
}

#[laravel::test]
async fn a_photo_goes_from_the_uploader_to_the_visitors(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let file = photo(700, 400, 1);
    let answer = ann.send_file("?name=Br%C3%B8d.png", file.clone(), &[]).await;
    assert_eq!(answer.status(), 201, "{}", answer.text());
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let uploaded = answer.json();
    assert_eq!(
        (&uploaded["already"], &uploaded["left_out"]),
        (&json!(false), &json!([]))
    );
    let picture = &uploaded["picture"];
    assert_eq!(picture["name"], "Brød.png");
    let about = &picture["file"];
    assert_eq!((&about["width"], &about["height"]), (&json!(700), &json!(400)));
    assert_eq!((&about["format"], &about["hidden"]), (&json!("png"), &json!([])));
    let widths: Vec<_> = about["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|copy| &copy["width"])
        .collect();
    assert_eq!(widths, [320, 640, 700]);
    assert_eq!(left(&app).await, (4, 0));

    // Visitors get the copies, and may keep them.
    let copy = app.get(address(picture, 0)).await;
    copy.assert_ok();
    for (name, value) in [
        ("content-type", "image/webp"),
        ("cache-control", "public, max-age=31536000, immutable"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", "default-src 'none'; sandbox"),
    ] {
        assert_eq!(copy.header(name), Some(value), "{name}");
    }
    assert!(copy.header("set-cookie").is_none());
    assert!(copy.bytes().starts_with(b"RIFF"));
    assert_eq!(copy.bytes().len() as u64, about["copies"][0]["bytes"].as_u64().unwrap());
    let tag = copy.header("etag").unwrap().to_owned();
    let again = app.get(address(picture, 0)).header("if-none-match", &tag).await;
    assert_eq!((again.status().as_u16(), again.bytes().len()), (304, 0));

    // The original is a download for those who may change it.
    let id = text(&picture["id"]).to_owned();
    let original = ann.get(&format!("{LIBRARY}/{id}/original")).await;
    original.assert_ok();
    assert_eq!(original.bytes(), &file[..]);
    assert_eq!(original.header("content-type"), Some("application/octet-stream"));
    assert_eq!(original.header("cache-control"), Some("no-store"));
    let saved_as = original.header("content-disposition").unwrap();
    assert!(saved_as.starts_with("attachment; "), "{saved_as}");
    assert!(saved_as.ends_with("''Br%C3%B8d%2Epng"), "{saved_as}");
    let mut bo = invited(&mut ann, BO, "contributor").await;
    let refused = bo.get(&format!("{LIBRARY}/{id}/original")).await;
    assert_eq!(refused.status(), 403);

    // The same file again is the same picture.
    let again = ann.send_file("?name=other.png", file, &[]).await;
    assert_eq!(again.status(), 200);
    assert_eq!(
        (&again.json()["already"], &again.json()["picture"]),
        (&json!(true), picture)
    );
    until_nothing_is_set_aside(&app).await;
    assert_eq!(left(&app).await, (4, 0));
}

/// What came back for a file that was sent over a slow line.
pub struct Sent {
    pub status: u16,
    pub headers: HeaderMap,
    pub text: String,
}

/// Send `file` over a line that brings nothing for 40 seconds in the middle of it, which is more than the half a minute
/// that a page may take. Time goes by only while the server waits for the line. In a test it would otherwise also go by
/// for whoever waits for the only connection to the database.
///
/// That one is free meanwhile: a file that takes long to arrive makes nobody else wait.
pub async fn send_slowly(app: &Application, request: http::request::Builder, file: Vec<u8>) -> Sent {
    let (reached, waits) = oneshot::channel();
    let (go_on, goes_on) = oneshot::channel();
    let (first, rest) = file.split_at(file.len() / 2);
    let [first, rest] = [first, rest].map(|half| Ok::<_, Infallible>(Bytes::copy_from_slice(half)));
    let pause = stream::once(async move {
        reached.send(()).unwrap();
        goes_on.await.unwrap();
        rest
    });
    let visitor = ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 0)));
    let request = request.header("host", "localhost").extension(visitor);
    let body = Body::from_stream(stream::iter([first]).chain(pause));
    let answer = app.clone().into_router().oneshot(request.body(body).unwrap());
    let line = async {
        waits.await.unwrap();
        // The test's own connection, and there is only one.
        app.scope(async || count("users").await).await;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(40)).await;
        tokio::time::resume();
        go_on.send(()).unwrap();
    };
    let (Ok(answer), ()) = tokio::join!(answer, line);
    let (parts, body) = answer.into_parts();
    let text = to_bytes(body, usize::MAX).await.unwrap();
    Sent {
        status: parts.status.as_u16(),
        headers: parts.headers,
        text: String::from_utf8(text.to_vec()).unwrap(),
    }
}

/// A large file on a slow line takes more than the half a minute that a page may.
#[laravel::test]
async fn an_upload_may_take_long(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let from_ann = |path: &str, kind: &str| {
        let request = http::Request::post(path).header("content-type", kind);
        let request = request.header("sec-fetch-site", "same-origin");
        request.header("cookie", ann.cookie.as_ref().unwrap())
    };
    let request = from_ann(&format!("{LIBRARY}?name=a.png"), "application/octet-stream");
    let answer = send_slowly(&app, request, photo(60, 40, 1)).await;
    assert_eq!(answer.status, 201, "{}", answer.text);

    let mut form = b"--x\r\ncontent-disposition: form-data; name=\"files[]\"; filename=\"b.png\"\r\n\r\n".to_vec();
    form.extend(photo(60, 40, 2));
    form.extend(b"\r\n--x--\r\n");
    let request = from_ann("/dashboard/media/upload", "multipart/form-data; boundary=x");
    let answer = send_slowly(&app, request, form).await;
    assert_eq!(answer.status, 303, "{}", answer.text);
    assert_eq!(ann.library().await.len(), 2);
}

/// Whether an address was there once, is about the original or never was: nobody can tell.
#[laravel::test]
async fn an_address_that_leads_nowhere_says_nothing(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let there = ann.upload("a.png", photo(640, 400, 1)).await;
    let gone = ann.upload("b.png", photo(640, 400, 2)).await;
    let id = text(&gone["id"]).to_owned();
    ann.api(&format!("/media/{id}/trash"), json!({})).await;
    let key = |picture: &Json| address(picture, 0).split('/').nth(2).unwrap().to_owned();
    let nowhere = app.get("/nothing-was-ever-here").await;
    assert_eq!(nowhere.status(), 404);
    let headers = |answer: &TestResponse| {
        let headers = [
            "content-type",
            "cache-control",
            "x-robots-tag",
            "etag",
            "content-length",
        ];
        headers.map(|name| answer.header(name).map(str::to_owned))
    };
    for path in [
        address(&gone, 0),
        address(&gone, 1),
        format!("/media/{}/{ORIGINAL}", key(&there)),
        format!("/media/{}/960.webp", key(&there)),
        format!("/media/{}/%2E%2E%2F{}%2F320.webp", key(&there), key(&there)),
        format!("/media/{}/320.webp", key(&there).to_lowercase()),
        format!("/media/{}/320.webp", "A".repeat(43)),
        "/media/x/320.webp".into(),
        format!("/media/{}", key(&there)),
    ] {
        let answer = app.get(&path).await;
        assert_eq!(answer.status(), 404, "{path}");
        assert_eq!(answer.text(), nowhere.text(), "{path}");
        assert_eq!(headers(&answer), headers(&nowhere), "{path}");
    }

    // Those who work here still see it in the trash, at another address, and it comes back to the old one.
    let details = ann.get(&format!("{LIBRARY}/{id}")).await.json();
    let inside = address(&details["picture"], 0);
    assert!(inside.starts_with(LIBRARY), "{inside}");
    assert!(!details.to_string().contains(&key(&gone)));
    let copy = ann.get(&inside).await;
    copy.assert_ok();
    assert_eq!(copy.header("cache-control"), Some("no-store"));
    assert_eq!(app.get(&inside).await.status(), 401);
    ann.api(&format!("/media/{id}/restore"), json!({})).await;
    app.get(address(&gone, 0)).await.assert_ok();
}

#[laravel::test]
async fn a_drawing_and_a_film_keep_what_they_are(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let sent = ann
        .send_file(
            "?name=sign.svg",
            drawing("<a href='https://example.com'><circle r='4'/></a>"),
            &[],
        )
        .await
        .json();
    assert_eq!(sent["left_out"], json!(["links"]));
    let sign = &sent["picture"];
    let copy = app.get(address(sign, 0)).await;
    copy.assert_ok();
    for (name, value) in componentor_pictures::svg::HEADERS {
        assert_eq!(copy.header(&name.to_lowercase()), Some(value));
    }
    assert!(!copy.text().contains("example.com"));

    let film = ann.upload("bread.gif", film(9)).await;
    let kinds: Vec<_> = film["file"]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|copy| &copy["kind"])
        .collect();
    assert_eq!(kinds, ["first_frame", "moving"]);
    assert!(address(&film, 0).ends_with("/still.webp"));
}

/// Nobody gets a file in who may not, and nothing is kept of what is refused.
#[laravel::test]
async fn what_is_refused_leaves_nothing(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "contributor").await;
    let error = bo.refused_file(photo(10, 10, 1), 403).await;
    assert_eq!(
        (&error["code"], &error["action"]),
        (&json!("refused"), &json!("upload_picture"))
    );
    let mut stranger = Browser::new(&app).await;
    assert_eq!(stranger.refused_file(photo(10, 10, 1), 401).await["code"], "signed_out");

    // Another site can make a browser send something, but not in the name of whoever is signed in.
    for from in ["cross-site", "same-site"] {
        let request = app.post(LIBRARY).header("content-type", "image/png");
        let answer = ann
            .send(request.header("sec-fetch-site", from).body(photo(10, 10, 1)))
            .await;
        assert_eq!(answer.status(), 401, "{from}");
    }
    for ty in ["text/plain", "multipart/form-data", "application/json", "text/html"] {
        let request = app.post(LIBRARY).header("content-type", ty);
        let request = request.header("sec-fetch-site", "same-origin").body(photo(10, 10, 1));
        let answer = ann.send(request).await;
        assert_eq!(answer.status(), 415, "{ty}");
        assert_eq!(answer.json()["error"]["code"], "not_a_file");
    }

    let page = b"<!doctype html><script>alert(1)</script>".to_vec();
    let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec();
    let mut cut = photo(300, 300, 1);
    cut.truncate(cut.len() / 2);
    for (file, kind) in [
        (Vec::new(), "not_a_picture"),
        (page, "not_a_picture"),
        (heic, "not_supported"),
        (cut, "cut_off"),
    ] {
        let error = ann.refused_file(file, 422).await;
        assert_eq!(
            (&error["code"], &error["picture"]["kind"]),
            (&json!("picture"), &json!(kind))
        );
        assert!(error["message"].as_str().unwrap().len() > 10);
    }
    let unknown = ann.send_file("/not-an-id/replace", photo(10, 10, 1), &[]).await;
    assert_eq!(unknown.status(), 404);

    until_nothing_is_set_aside(&app).await;
    let files = left(&app).await.0;
    let kept: usize = ann
        .library()
        .await
        .iter()
        .map(|picture| 1 + picture["file"]["copies"].as_array().unwrap().len())
        .sum();
    assert_eq!(files, kept);
}

/// What the uploader is told about a drawing: what was found, the line and its text, in the language of the screen.
#[laravel::test]
async fn a_blocked_drawing_says_what_was_found(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    // What someone chose in their profile comes before what their browser asks for.
    ann.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "dark")])
        .await;
    let file =
        drawing("\n<g/>\n  <script href=\"https://cdn.example/x.js\"/>\n<image href='https://spy.example/a.png'/>");
    let answer = ann
        .send_file("?name=logo.svg", file, &[("accept-language", "en")])
        .await;
    assert_eq!(answer.status(), 422);
    let error = answer.json()["error"].clone();
    assert_eq!(error["message"], "Den har et skript inni seg, på linje 3");
    assert_eq!(
        error["advice"],
        "Vi lar være å ta med slikt for å holde de besøkende trygge. Lagre tegningen på nytt uten skript, eller spør den \
         som laget den."
    );
    let found = error["picture"]["found"].as_array().unwrap();
    assert_eq!(
        found[0],
        json!({
            "what": "script", "line": 3, "text": "<script href=\"https://cdn.example/x.js\"/>",
            "message": "Den har et skript inni seg, på linje 3",
        })
    );
    assert_eq!((&found[1]["what"], &found[1]["line"]), (&json!("external"), &json!(4)));
    assert!(ann.library().await.is_empty());
}

/// Whoever wants to follow an upload is told each step, and the end is the same answer.
#[laravel::test]
async fn an_upload_can_be_followed(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let follow = [("accept", "text/event-stream")];
    let events = |answer: &TestResponse| -> Vec<(String, Json)> {
        assert_eq!(answer.status(), 200);
        let text = answer.text();
        let events = text.split("\n\n").filter(|event| event.contains("event:"));
        let part = |event: &str, name: &str| {
            let line = event.lines().find_map(|line| line.strip_prefix(name)).unwrap();
            line.trim().to_owned()
        };
        events
            .map(|event| {
                (
                    part(event, "event:"),
                    serde_json::from_str(&part(event, "data:")).unwrap(),
                )
            })
            .collect()
    };
    let answer = ann.send_file("?name=a.png", photo(100, 80, 1), &follow).await;
    let told = events(&answer);
    let (last, done) = told.last().unwrap();
    assert_eq!((last.as_str(), &done["already"]), ("done", &json!(false)));
    assert_eq!(done["picture"]["name"], "a.png");
    assert!(
        told[..told.len() - 1].iter().all(|(name, _)| name == "making"),
        "{told:?}"
    );

    let answer = ann.send_file("", drawing("<script/>"), &follow).await;
    let (last, failed) = events(&answer).pop().unwrap();
    assert_eq!((last.as_str(), &failed["error"]["code"]), ("failed", &json!("picture")));
    // What is wrong before the file is here has a status of its own, as always.
    let answer = ann.send_file("?wrong=1", photo(10, 10, 1), &follow).await;
    assert_eq!(answer.status(), 422);
}

pub fn small() -> Application {
    app::testing::configure()
        .with_env("PICTURE_MAX_MEGABYTES", "1")
        .with_env("PICTURE_TOTAL_MAX_MEGABYTES", "1")
        .create()
}

/// Noise can't be made smaller, so this file is about as large as its pixels.
fn noise(side: u32, seed: u32) -> Vec<u8> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state.to_be_bytes()[0]
    };
    let picture = image::RgbImage::from_fn(side, side, |_, _| image::Rgb([next(), next(), next()]));
    let mut file = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut file, image::ImageFormat::Png).unwrap();
    file.into_inner()
}

#[laravel::test(app = small)]
async fn the_sizes_are_limits(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let error = ann.refused_file(vec![0; (1 << 20) + 1], 413).await;
    assert_eq!(error["picture"], json!({ "kind": "too_large", "most": 1 << 20 }));
    assert!(text(&error["message"]).contains("1 MB"));
    let before = ann.get(&format!("{LIBRARY}/space")).await.json();
    assert_eq!((&before["used"], &before["most"]), (&json!(0), &json!(1 << 20)));

    ann.upload("a.png", noise(320, 1)).await;
    let mut added = 1;
    let error = loop {
        let answer = ann.send_file("?name=b.png", noise(320, 1 + added), &[]).await;
        if answer.status() != 201 {
            assert_eq!(answer.status(), 507);
            break answer.json()["error"].clone();
        }
        added += 1;
    };
    assert_eq!(error["code"], "no_room");
    until_nothing_is_set_aside(&app).await;
    let after = ann.get(&format!("{LIBRARY}/space")).await.json();
    assert!(after["used"].as_u64() <= after["most"].as_u64());
    assert_eq!(after["pictures"], added);
    assert_eq!(ann.library().await.len(), usize::try_from(added).unwrap());
}

/// Everything about one picture after the upload: described, replaced, brought back, thrown away and gone.
#[laravel::test]
async fn a_picture_lives_and_goes(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let first = ann.upload("bread.png", photo(640, 400, 1)).await;
    let id = text(&first["id"]).to_owned();
    let at = |rest: &str| format!("/media/{id}{rest}");
    let changed = ann
        .api(
            &at("/change"),
            json!({ "version": 1, "description": "A loaf", "name": "Loaf" }),
        )
        .await;
    assert_eq!(
        (&changed["description"], &changed["version"]),
        (&json!("A loaf"), &json!(2))
    );
    let (status, late) = ann
        .try_api(&at("/change"), json!({ "version": 1, "description": "Bread" }))
        .await;
    assert_eq!((status, &late["error"]["code"]), (409, &json!("read_again")));

    let answer = ann.send_file(&format!("/{id}/replace"), photo(640, 400, 2), &[]).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let second = answer.json()["picture"].clone();
    assert_eq!(
        (&second["name"], &second["description"]),
        (&json!("Loaf"), &json!("A loaf"))
    );
    app.get(address(&second, 0)).await.assert_ok();
    assert_eq!(app.get(address(&first, 0)).await.status(), 404);
    let details = ann.get(&format!("/api/v1{}", at(""))).await.json();
    let earlier = &details["earlier"][0];
    ann.get(text(&earlier["file"]["copies"][0]["address"]))
        .await
        .assert_ok();
    let path = format!("{}?earlier={}", at("/original"), text(&earlier["id"]));
    assert_eq!(
        ann.get(&format!("/api/v1{path}")).await.bytes(),
        &photo(640, 400, 1)[..]
    );
    let back = ann.api(&at("/bring-back"), json!({ "earlier": earlier["id"] })).await;
    assert_eq!(back["file"], first["file"]);

    // After 30 days, the file that was replaced is gone, also from the disk.
    assert_eq!(left(&app).await.0, 6);
    app.travel(31.days());
    ann.sign_in().await;
    app.scope(async || media::clean_up().await.unwrap()).await;
    assert_eq!(left(&app).await, (3, 0));
    ann.api(&at("/trash"), json!({})).await;
    app.travel(29.days());
    app.scope(async || media::clean_up().await.unwrap()).await;
    assert_eq!(left(&app).await.0, 3);
    app.travel(2.days());
    app.scope(async || media::clean_up().await.unwrap()).await;
    assert_eq!(left(&app).await, (0, 0));
    ann.sign_in().await;
    assert_eq!(ann.get(&format!("/api/v1{}", at(""))).await.status(), 404);

    // For good and at once, also when nothing is left of the disk: this makes room.
    let other = ann.upload("cake.png", photo(100, 80, 3)).await;
    let path = format!("/media/{}", text(&other["id"]));
    app.swap(app::limits::Room::on_a_disk_with(Space {
        free: 1_000_000,
        whole: 2_000_000_000,
    }));
    ann.api(&format!("{path}/trash"), json!({})).await;
    let emptied = ann.api("/media/trash/empty", json!({})).await;
    assert_eq!(emptied, json!({ "deleted": 1, "more": false }));
    until_nothing_is_set_aside(&app).await;
    assert_eq!(left(&app).await, (0, 0));

    let log = ann.get("/dashboard/log").await.text();
    for line in [
        "Uploaded a picture:",
        "Moved a picture to the trash:",
        "Deleted a picture for good:",
    ] {
        assert!(log.contains(line), "{line}");
    }
}

/// Ann, as the core knows her, without a browser.
async fn caller(app: &Application) -> Caller {
    Caller {
        user: id(id_of(app, ANN.1).await),
        through: Through::Dashboard,
    }
}

fn pieces(file: Vec<u8>) -> impl futures_util::Stream<Item = laravel::Result<Bytes>> + Send + 'static {
    let pieces: Vec<_> = file
        .chunks(1000)
        .map(|piece| Ok(Bytes::copy_from_slice(piece)))
        .collect();
    stream::iter(pieces)
}

/// An upload that stops at each point: nothing is in the library, and nothing is left of its files.
async fn stops_anywhere(app: &Application) {
    let ann = caller(app).await;
    app.scope(async || {
        let uploads = Arc::new(Uploads::default());
        let host = Arc::new(ServerHost::start().unwrap());
        let begin = async || {
            let new = Incoming::New("a.png".into());
            let begun = Upload::begin(&uploads, Arc::clone(&host), ann.clone(), new, None).await;
            begun.unwrap()
        };
        // Before the first byte.
        drop(begin().await);
        until_nothing_is_set_aside(app).await;

        // In the middle: the connection breaks.
        let broken = pieces(photo(200, 200, 1)).take(1);
        let broken = broken.chain(stream::once(async { Err(laravel::Error::msg("gone")) }));
        let wrong = begin().await.receive(broken).await.unwrap_err();
        assert!(matches!(wrong, Wrong::Broken), "{wrong:?}");
        until_nothing_is_set_aside(app).await;
        assert_eq!(left(app).await, (0, 0));

        // In the middle: whoever receives it stops. It has a piece, and waits for the next.
        let (arrived, mut has_arrived) = watch::channel(());
        let never = pieces(photo(200, 200, 1)).take(1).chain(stream::once(async move {
            arrived.send_replace(());
            std::future::pending().await
        }));
        let receiving = begin().await.receive(never);
        tokio::select! {
            _ = receiving => panic!("it never ends"),
            seen = has_arrived.changed() => seen.unwrap(),
        }
        until_nothing_is_set_aside(app).await;

        // The whole file is here.
        let received = begin().await.receive(pieces(photo(200, 200, 1))).await.unwrap();
        assert_eq!(left(app).await, (1, 1));
        drop(received);
        until_nothing_is_set_aside(app).await;
        assert_eq!(left(app).await, (0, 0));

        // While the copies are made.
        let received = begin().await.receive(pieces(photo(200, 200, 1))).await.unwrap();
        let steps = watch::Sender::new(Step::Received);
        let mut news = steps.subscribe();
        tokio::select! {
            _ = received.finish(&steps) => {}
            seen = news.wait_for(|step| *step == Step::Making) => drop(seen.unwrap()),
        }
        until_nothing_is_set_aside(app).await;
        assert_eq!(count("media").await, 0);
        assert_eq!(left(app).await, (0, 0));

        // To the end, and then it stays.
        let received = begin().await.receive(pieces(photo(200, 200, 1))).await.unwrap();
        let done = received.finish(&steps).await.unwrap();
        assert!(!done.saved.already);
        assert_eq!((count("media").await, left(app).await), (1, (2, 0)));
        let copy = &done.saved.view.picture.file;
        let copy = copy.key.file(&copy.copies[0].name).unwrap();
        FilesOn::chosen().unwrap().size(&copy).await.unwrap();
    })
    .await;
}

#[laravel::test]
async fn an_upload_that_stops_leaves_nothing_on_the_disk(app: Application) {
    keep_files_apart();
    ann(&app).await;
    stops_anywhere(&app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upload_that_stops_leaves_nothing_in_s3() {
    let (disk, _folder) = super::files::s3().await;
    let configure = move || {
        let disk = disk.clone();
        app::testing::make_copies();
        app::configure().with_config(move |config, _| {
            let mut disks = config.section::<laravel::config::filesystems::Filesystems>().clone();
            disks.add_disk("s3", disk.clone());
            disks.default = "s3".into();
            config.set(disks);
        })
    };
    with_two_copies(configure, env!("CARGO_MANIFEST_DIR"), async |one, _| {
        let mut browser = ann(one).await;
        stops_anywhere(one).await;
        let picture = browser.library().await.remove(0);
        one.get(address(&picture, 0)).await.assert_ok();
        assert_eq!(
            one.get(address(&picture, 0).replace("200.webp", ORIGINAL))
                .await
                .status(),
            404
        );
    })
    .await
    .unwrap();
}

/// One person can't take all the places, and whoever has too many is told when to come back.
#[laravel::test]
async fn a_person_has_only_so_many_uploads_at_once(app: Application) {
    keep_files_apart();
    let mut browser = ann(&app).await;
    let person = caller(&app).await;
    let begun = app
        .scope(async || {
            let uploads: Arc<Uploads> = laravel::resolve::<Uploads>().await.unwrap().into();
            let host = Arc::new(ServerHost::start().unwrap());
            let mut begun = Vec::new();
            for _ in 0..MOST_FOR_A_PERSON {
                let new = Incoming::New("a.png".into());
                begun.push(
                    Upload::begin(&uploads, Arc::clone(&host), person.clone(), new, None)
                        .await
                        .unwrap(),
                );
            }
            begun
        })
        .await;
    let answer = browser.send_file("", photo(10, 10, 1), &[]).await;
    assert_eq!(
        (answer.status().as_u16(), answer.header("retry-after")),
        (429, Some("5"))
    );
    assert_eq!(answer.json()["error"]["code"], "no_place");
    // The files of a form are on the disk just the same.
    let files = vec![("b.png", photo(10, 10, 1))];
    let answer = browser.send_files("/dashboard/media/upload", "files[]", files).await;
    let page = browser.follow(&answer).await;
    page.assert_see("You already have many pictures on their way.");
    // Nothing else that they do is held up.
    assert!(browser.library().await.is_empty());
    drop(begun);
    browser.upload("a.png", photo(10, 10, 1)).await;
    until_nothing_is_set_aside(&app).await;
}

/// A few people with many large files can't fill the disk. They read that there's no room, and nothing is lost.
#[laravel::test]
async fn a_disk_that_is_nearly_full_takes_no_more_files(app: Application) {
    const MB: u64 = 1_000_000;
    keep_files_apart();
    let mut browser = ann(&app).await;
    let person = caller(&app).await;
    // A tenth of it is for the rest of the site.
    app.swap(Uploads::on_a_disk_that_has(|_| {
        Some(Space {
            free: 204_000_000,
            whole: 1_000 * MB,
        })
    }));
    // One of the largest files is on its way, and that is over a quarter of the room.
    let begun = app
        .scope(async || {
            let uploads: Arc<Uploads> = laravel::resolve::<Uploads>().await.unwrap().into();
            let host = Arc::new(ServerHost::start().unwrap());
            let begin = async || {
                let new = Incoming::New("a.png".into());
                Upload::begin(&uploads, Arc::clone(&host), person.clone(), new, Some(25 << 20)).await
            };
            let begun = begin().await.unwrap();
            assert!(matches!(begin().await, Err(Wrong::DiskFull)));
            begun
        })
        .await;
    let answer = browser.send_file("", photo(1_500, 1_500, 1), &[]).await;
    let (status, wait) = (answer.status().as_u16(), answer.header("retry-after"));
    assert_eq!((status, wait), (507, Some("600")), "{}", answer.text());
    assert_eq!(answer.json()["error"]["code"], "disk_full");
    let files = vec![("b.png", photo(1_500, 1_500, 1))];
    let answer = browser.send_files("/dashboard/media/upload", "files[]", files).await;
    let page = browser.follow(&answer).await;
    page.assert_see("b.png: The server’s disk is almost full");
    // Everything else goes on, and so do uploads when there's room.
    assert!(browser.library().await.is_empty());
    drop(begun);
    browser.upload("a.png", photo(1_500, 1_500, 1)).await;
    until_nothing_is_set_aside(&app).await;
}

/// Whoever sends a file reads the answer when all of it is sent. If the server closed the connection before that, they would
/// only see that it broke, and not that the disk is full. This needs a real connection.
#[laravel::test]
async fn a_disk_that_gets_full_while_a_file_arrives_still_gives_an_answer(app: Application) {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    keep_files_apart();
    let mut browser = ann(&app).await;
    browser.get("/dashboard").await.assert_ok();
    let cookie = browser.cookie.take().unwrap();
    // There's room when each file begins, and none a moment later.
    app.swap(Uploads::on_a_disk_that_has(|_| {
        let free = [10_000_000_000, 0][ASKED.fetch_add(1, Ordering::SeqCst) % 2];
        Some(Space {
            free,
            whole: 10_000_000_000,
        })
    }));
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let send = async |path: &str, kind: &str, body: Vec<u8>| {
        let mut stream = loop {
            match TcpStream::connect(("127.0.0.1", port)).await {
                Ok(stream) => break stream,
                Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        };
        let head = format!(
            "POST {path} HTTP/1.1\r\nhost: localhost\r\ncookie: {cookie}\r\nsec-fetch-site: same-origin\r\n\
             content-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        for piece in body.chunks(1 << 20) {
            stream.write_all(piece).await.unwrap();
            // So that the server is ahead of what is sent.
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    };
    let file = || vec![0; 20_000_000];
    let all = async {
        let answer = send(LIBRARY, "application/octet-stream", file()).await;
        assert!(
            answer.starts_with("HTTP/1.1 507") && answer.contains("disk_full"),
            "{answer}"
        );
        ASKED.store(0, Ordering::SeqCst);
        let mut form = b"--x\r\ncontent-disposition: form-data; name=\"files[]\"; filename=\"a.png\"\r\n\r\n".to_vec();
        form.extend(file());
        form.extend(b"\r\n--x--\r\n");
        let answer = send("/dashboard/media/upload", "multipart/form-data; boundary=x", form).await;
        assert!(answer.starts_with("HTTP/1.1 303"), "{answer}");
    };
    tokio::select! {
        ended = app.serve(("127.0.0.1", port)) => panic!("{ended:?}"),
        () = all => {}
    }
}

/// Files that keep the server busy until they are stopped don't keep it busy all day. Nobody else notices.
#[laravel::test]
async fn whoever_has_two_files_that_never_end_has_a_break(app: Application) {
    keep_files_apart();
    let mut browser = ann(&app).await;
    let whose = Whose::of(&caller(&app).await);
    let stuck = async || {
        app.scope(async || laravel::resolve::<Uploads>().await.unwrap().got_stuck(whose))
            .await;
    };
    stuck().await;
    browser.upload("a.png", photo(10, 10, 1)).await;
    stuck().await;
    let answer = browser.send_file("", photo(10, 10, 2), &[]).await;
    assert_eq!(answer.status(), 429);
    let error = &answer.json()["error"];
    assert_eq!(error["code"], "paused");
    assert!((3_500..=3_600).contains(&error["wait"].as_u64().unwrap()), "{error}");
    assert!(error["message"].as_str().unwrap().contains("60 minutes"), "{error}");
    let files = vec![("b.png", photo(10, 10, 2))];
    let answer = browser.send_files("/dashboard/media/upload", "files[]", files).await;
    let page = browser.follow(&answer).await;
    page.assert_see("uploading takes a break");
    until_nothing_is_set_aside(&app).await;
}

/// The files of a form go straight to where they stay. A copy of each in the system's folder for temporary files would
/// fill the disk twice as fast.
#[laravel::test]
async fn the_files_of_a_form_are_written_once(app: Application) {
    keep_files_apart();
    let mut browser = ann(&app).await;
    let boundary = "a-boundary";
    let file = photo(300, 200, 1);
    let mut form =
        format!("--{boundary}\r\ncontent-disposition: form-data; name=\"files[]\"; filename=\"a.png\"\r\n\r\n")
            .into_bytes();
    form.extend(&file[..file.len() / 2]);
    // It stops in the middle of the second file, and the first is whole.
    let mut all = Vec::new();
    all.extend_from_slice(&form[..form.len() - file.len() / 2]);
    all.extend(&file);
    all.extend(b"\r\n");
    all.extend(&form);
    let request = app
        .post("/dashboard/media/upload")
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .header("sec-fetch-site", "same-origin")
        .body(all);
    let answer = browser.send(request).await;
    let page = browser.follow(&answer).await;
    page.assert_see("The connection was lost before the whole file was here.");
    assert_eq!(browser.library().await.len(), 1, "the first one is kept");
    until_nothing_is_set_aside(&app).await;
    assert_eq!(left(&app).await.0, 2);
}

#[laravel::test]
async fn a_person_uploads_only_so_much_a_day(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let me = id_of(&app, ANN.1).await;
    let fine = photo(10, 10, 1);
    ann.upload("a.png", fine.clone()).await;
    assert_eq!(sent(&app, "uploaded").await, fine.len() as i64);
    app.scope(async || {
        let since = componentor_accounts::session::now().as_second() - 60;
        let most = 10_i64 << 30;
        db::table("amounts")
            .insert(values! { person_id: me, what: "uploaded", since: since, amount: most - 10 - fine.len() as i64 })
            .await
            .unwrap();
    })
    .await;
    // There's still a little left, so one more is taken, whatever its size. Then it's enough.
    ann.upload("b.png", photo(10, 10, 2)).await;
    let error = ann.refused_file(photo(10, 10, 3), 429).await;
    assert_eq!(error["code"], "too_much");
    let used_up = sent(&app, "uploaded").await;
    assert!(used_up > 10 << 30, "{used_up}");
    until_nothing_is_set_aside(&app).await;
    assert_eq!(left(&app).await.0, 4);
}

/// What was sent today by everyone, as it's counted.
async fn sent(app: &Application, what: &str) -> i64 {
    let amounts = async || db::table("amounts").filter(col("what").eq(what)).pluck("amount").await;
    let amounts: Vec<i64> = app.scope(amounts).await.unwrap();
    amounts.iter().sum()
}

/// A file costs the server as much when nothing comes of it, so whoever keeps sending those is stopped as well.
#[laravel::test]
async fn what_is_refused_counts_for_the_day(app: Application) {
    keep_files_apart();
    ann(&app).await;
    let person = caller(&app).await;
    app.scope(async || {
        let uploads = Arc::new(Uploads::default());
        let host = Arc::new(ServerHost::start().unwrap());
        let begin = async || {
            let new = Incoming::New("a.png".into());
            Upload::begin(&uploads, Arc::clone(&host), person.clone(), new, None)
                .await
                .unwrap()
        };
        let mut expected = 0;
        let mut counts = async |more: i64| {
            expected += more;
            assert_eq!(sent(&app, "uploaded").await, expected);
        };
        // No picture.
        let received = begin().await.receive(pieces(vec![b'x'; 5_000])).await.unwrap();
        received.finish(&watch::Sender::new(Step::Received)).await.unwrap_err();
        counts(5_000).await;

        // Too large: up to the piece that was too much.
        let piece = Bytes::from(vec![0; 10 << 20]);
        let endless = stream::repeat_with(move || Ok::<_, laravel::Error>(piece.clone()));
        begin().await.receive(endless).await.unwrap_err();
        counts(30 << 20).await;

        // The connection breaks.
        let broken = pieces(vec![0; 3_000]).chain(stream::once(async { Err(laravel::Error::msg("gone")) }));
        begin().await.receive(broken).await.unwrap_err();
        counts(3_000).await;

        // Whoever receives it is gone, as when someone closes the page.
        let (arrived, mut has_arrived) = watch::channel(());
        let never = pieces(vec![0; 2_000]).chain(stream::once(async move {
            arrived.send_replace(());
            std::future::pending().await
        }));
        let receiving = begin().await.receive(never);
        tokio::select! {
            _ = receiving => panic!("it never ends"),
            seen = has_arrived.changed() => seen.unwrap(),
        }
        while sent(&app, "uploaded").await == 5_000 + (30 << 20) + 3_000 {
            tokio::task::yield_now().await;
        }
        counts(2_000).await;
    })
    .await;
    until_nothing_is_set_aside(&app).await;
}

/// Two copies of the server, one database and one folder: the same file at the same moment is one picture, and two
/// clean-ups at once delete only what nobody uses.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_copies_of_the_server_share_a_library() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    let configure = move || {
        let path = path.clone();
        app::testing::make_copies();
        app::configure().with_config(move |config, _| {
            let mut disks = config.section::<laravel::config::filesystems::Filesystems>().clone();
            disks.add_disk("local", laravel::config::filesystems::LocalDisk::new(path.clone()));
            config.set(disks);
        })
    };
    with_two_copies(configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let mut here = ann(one).await;
        let mut there = here.another();
        there.app = two;
        there.sign_in().await;
        for color in 0..5 {
            let file = photo(100, 80, color);
            let (first, second) = tokio::join!(
                here.send_file("?name=a.png", file.clone(), &[]),
                there.send_file("?name=b.png", file, &[]),
            );
            let statuses = [first.status().as_u16(), second.status().as_u16()];
            assert!(statuses == [200, 201] || statuses == [201, 200], "{statuses:?}");
            assert_eq!(first.json()["picture"]["id"], second.json()["picture"]["id"]);
        }
        until_nothing_is_set_aside(one).await;
        assert_eq!(left(one).await.0, 10);

        // Files whose upload stopped with the server, a day ago.
        one.scope(async || {
            let host = ServerHost::start().unwrap();
            for _ in 0..30 {
                let key = FileKey::generate(&host).unwrap();
                let files = FilesOn::chosen().unwrap();
                files.write(&key.file(ORIGINAL).unwrap(), vec![1]).await.unwrap();
                let since = laravel::now() - 1.hour();
                db::table("unused_files")
                    .insert(values! { file_key: key.as_str(), unused_at: since, deleting: false })
                    .await
                    .unwrap();
            }
        })
        .await;
        assert_eq!(left(one).await, (40, 30));
        let clean = async |app: &Application| app.scope(async || media::clean_up().await).await.unwrap();
        tokio::join!(clean(one), clean(two));
        assert_eq!(left(two).await, (10, 0));
    })
    .await
    .unwrap();
}
