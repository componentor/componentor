//! The screens of the library of pictures (record 0009, build step 2): what each person sees, and that everything works
//! without scripts. What the scripts do is in `tests/browser`.

use app::changes;
use componentor_core::content::Relation;
use componentor_core::ports::Storage as _;
use componentor_core::record::{Kind, Scalar};
use componentor_core::{Actor, Id};
use componentor_store_laravel::LaravelStore;
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value as Json, json};

use crate::media::{keep_files_apart, small};
use crate::photos::{drawing, film, photo};
use crate::support::*;

const LIBRARY: &str = "/dashboard/media";
const TRASH: &str = "/dashboard/media/trash";

fn id(json: &Json) -> &str {
    json["id"].as_str().unwrap()
}

fn page_of(picture: &Json) -> String {
    format!("{LIBRARY}/{}", id(picture))
}

/// The names in the library, from the top.
fn names(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let tiles = text.split("<li class=\"tile\" data-tile").skip(1);
    tiles
        .map(|tile| {
            let name = &tile[tile.find("<b>").unwrap() + 3..];
            name[..name.find('<').unwrap()].to_owned()
        })
        .collect()
}

/// What the page says about what was just done.
fn said(page: &TestResponse) -> String {
    let text = page.text();
    let Some(from) = text.find("<div class=\"notice") else {
        return String::new();
    };
    let notice = &text[from..];
    let notice = &notice[notice.find("<p>").unwrap() + 3..];
    notice[..notice.find("</p>").unwrap()].to_owned()
}

/// As a page does from build step 3 on: `entry` uses `picture`.
async fn use_in(app: &Application, entry: &Json, picture: &Json) {
    app.scope(async || {
        let id = |json: &Json| id(json).parse::<Id>().unwrap();
        let relation = Relation {
            id: changes::new_id().unwrap(),
            from_kind: Kind::Post,
            from_id: id(entry),
            field: "content".into(),
            to_kind: Kind::Media,
            to_id: id(picture),
            position: 0,
        };
        let mut changes = changes::by(Actor::system()).unwrap();
        changes.insert(relation.to_record()).unwrap();
        LaravelStore::new().apply(&changes.build()).await.unwrap();
    })
    .await;
}

impl Browser<'_> {
    /// Send a form with files, as a browser does without scripts.
    pub async fn send_files(&mut self, path: &str, field: &str, files: Vec<(&str, Vec<u8>)>) -> TestResponse {
        let mut request = self.app.post(path);
        for (name, file) in files {
            request = request.attach(field, Attachment::from_data(file, name));
        }
        self.send(request).await
    }

    pub async fn speak_norwegian(&mut self) {
        self.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "dark")])
            .await;
    }
}

/// Every screen, with everything it can have on it, in both languages.
#[laravel::test]
async fn every_screen_opens_in_both_languages(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let empty = ann.get(LIBRARY).await;
    empty.assert_ok().assert_see("No pictures yet");
    let bread = ann.upload("bread.png", photo(1300, 900, 1)).await;
    let snow = ann.upload("snow.gif", film(2)).await;
    let sign = ann.upload("sign.svg", drawing("")).await;
    let gone = ann.upload("gone.png", photo(320, 500, 3)).await;
    let shoes = ann.write("post", "Shoes", "Hello").await;
    use_in(&app, &shoes, &bread).await;
    use_in(&app, &shoes, &gone).await;
    let replaced = ann
        .send_files(
            &format!("{}/replace", page_of(&bread)),
            "file",
            vec![("new.png", photo(900, 700, 4))],
        )
        .await;
    assert!(said(&ann.follow(&replaced).await).starts_with("The picture is replaced."));
    ann.post(&format!("{}/trash", page_of(&gone)), &[]).await;

    for language in ["en", "nb"] {
        for (path, english, norwegian) in [
            (LIBRARY.to_owned(), "No description", "Uten beskrivelse"),
            (format!("{LIBRARY}?show=no-description"), "Moving", "Beveger seg"),
            (
                format!("{LIBRARY}?search=nothing"),
                "No pictures match.",
                "Ingen bilder passer.",
            ),
            (TRASH.to_owned(), "1 page is missing it", "1 side mangler det"),
            (page_of(&bread), "Earlier version", "Tidligere versjon"),
            (page_of(&snow), "Stop the movement", "Stopp bevegelsen"),
            (page_of(&sign), "Visitors get one copy", "Besøkende får én kopi"),
            (page_of(&gone), "gone for good in 30 days", "borte for godt om 30 dager"),
        ] {
            let page = ann.get(&path).await;
            page.assert_ok()
                .assert_see(if language == "en" { english } else { norwegian });
            assert_eq!(page.header("cache-control"), Some("no-store"), "{path}");
        }
        let ask = [("do", "trash"), ("picture", id(&bread)), ("back", "?by=me")];
        let ask = ann.post(LIBRARY, &ask).await;
        ask.assert_ok().assert_see("Shoes").assert_see(if language == "en" {
            "Some of these are in use"
        } else {
            "Noen av disse er i bruk"
        });
        ann.speak_norwegian().await;
    }
}

/// Where the pictures are asked for in the right size, and what is known about the file.
#[laravel::test]
async fn a_picture_says_everything_about_itself(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(1300, 900, 1)).await;
    let snow = ann.upload("snow.gif", film(2)).await;
    let shoes = ann.write("post", "Shoes", "Hello").await;
    use_in(&app, &shoes, &bread).await;
    let copies = bread["file"]["copies"].as_array().unwrap();
    let largest = copies.last().unwrap()["address"].as_str().unwrap();

    let library = ann.get(LIBRARY).await;
    assert_eq!(names(&library), ["snow.gif", "bread.png"]);
    let small = copies[0]["address"].as_str().unwrap();
    let library = library.text();
    let image = &library[library.find("bread.png").unwrap() - 900..];
    assert!(image.contains(&format!("src=\"{}\"", small)), "{image}");
    // In the library nothing moves by itself, whatever the browser asks for.
    let moving = snow["file"]["copies"].as_array().unwrap();
    let moving = moving.iter().find(|copy| copy["kind"] == "moving").unwrap()["address"]
        .as_str()
        .unwrap();
    assert!(!library.contains(moving));

    let page = ann.get(&page_of(&bread)).await;
    page.assert_see(largest)
        .assert_see("1300 × 900")
        .assert_see("PNG, ")
        .assert_see("5 sizes for visitors")
        .assert_see("Shoes")
        .assert_see(&format!("/api/v1/media/{}/original", id(&bread)))
        .assert_see(&page_of(&snow));
    let page = ann.get(&page_of(&snow)).await;
    // It stands still from the start for those who asked for that, also without scripts.
    page.assert_see("(prefers-reduced-motion: reduce)")
        .assert_see(moving)
        .assert_see(&page_of(&bread));
}

#[laravel::test]
async fn a_list_of_pictures_is_searched_filtered_and_turned_in_the_address(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
    bo.upload("butter.png", photo(320, 200, 2)).await;
    ann.api(
        &format!("/media/{}/change", id(&bread)),
        json!({ "version": bread["version"], "description": "On the table <b>" }),
    )
    .await;
    let bo_is = id_of(&app, BO.1).await;
    for (query, expected) in [
        ("", &["butter.png", "bread.png"][..]),
        ("?search=TABLE", &["bread.png"]),
        ("?search=+&by=&show=", &["butter.png", "bread.png"]),
        ("?show=no-description", &["butter.png"]),
        ("?by=me", &["bread.png"]),
        (&format!("?by={bo_is}"), &["butter.png"]),
        (&format!("?by={bo_is}&search=table"), &[]),
    ] {
        let page = ann.get(&format!("{LIBRARY}{query}")).await;
        page.assert_ok();
        assert_eq!(names(&page), expected, "{query}");
    }
    let nonsense = "x".repeat(300);
    for query in [
        "?show=all",
        "?by=nobody",
        "?after=nonsense",
        "?before=nonsense",
        &format!("?search={nonsense}"),
    ] {
        ann.get(&format!("{LIBRARY}{query}")).await.assert_not_found();
    }
    // A page of the library, and what is after it.
    app.scope(async || {
        let store = LaravelStore::new();
        let record = store
            .load(Kind::Media, id(&bread).parse().unwrap())
            .await
            .unwrap()
            .unwrap();
        for number in 0..48 {
            let mut changes = changes::by(Actor::system()).unwrap();
            let mut copy = record.clone();
            copy.id = changes::new_id().unwrap();
            copy = copy.with("file_key", Scalar::Text(format!("{number:A>43}")));
            changes.insert(copy).unwrap();
            store.apply(&changes.build()).await.unwrap();
        }
    })
    .await;
    let first = ann.get(&format!("{LIBRARY}?search=bread")).await;
    assert_eq!(names(&first).len(), 48);
    let next = first.text();
    let end = next.find("\" rel=\"next\"").unwrap();
    let next = &next[next[..end].rfind("href=\"").unwrap() + 6..end];
    let next = next.replace("&amp;", "&");
    assert!(next.contains("search=bread"), "{next}");
    let last = ann.get(&next).await;
    assert_eq!(names(&last).len(), 1);
    last.assert_see("rel=\"prev\"");
}

/// Decision 9, on the screens: what someone may not do isn't there, and trying it anyway is refused.
#[laravel::test]
async fn everyone_sees_what_they_may_do(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let mut eve = invited(&mut ann, ("Eve Example", "eve@example.com"), "contributor").await;
    let mut kim = invited(&mut ann, ("Kim Example", "kim@example.com"), "subscriber").await;
    let anns = ann.upload("bread.png", photo(320, 200, 1)).await;
    let bos = bo.upload("butter.png", photo(320, 200, 2)).await;
    let gone = ann.upload("gone.png", photo(320, 200, 3)).await;
    ann.post(&format!("{}/trash", page_of(&gone)), &[]).await;

    // Whoever has no menu entry gets nothing at the address either.
    kim.get("/dashboard").await.assert_dont_see("Media");
    for path in [LIBRARY.to_owned(), TRASH.to_owned(), page_of(&anns)] {
        kim.get(&path).await.assert_forbidden();
        let nobody = Browser::new(&app).await.get(&path).await;
        assert!(nobody.header("location").unwrap().contains("/dashboard/sign-in?next="));
    }
    // A contributor looks, and nothing more.
    let library = eve.get(LIBRARY).await;
    assert_eq!(names(&library).len(), 2);
    library
        .assert_dont_see("data-uploads")
        .assert_dont_see("type=\"file\"")
        .assert_dont_see("data-row");
    eve.get(&page_of(&anns))
        .await
        .assert_see("readonly")
        .assert_dont_see("commandfor=\"replace\"")
        .assert_dont_see("/original");
    // An author has all of that for their own only.
    let library = bo.get(LIBRARY).await.text();
    assert!(library.contains(&format!("value=\"{}\" data-row", id(&bos))));
    assert!(!library.contains(&format!("value=\"{}\" data-row", id(&anns))));
    bo.get(TRASH)
        .await
        .assert_see("gone.png")
        .assert_dont_see("Restore gone.png")
        .assert_dont_see("empty-trash");
    for (action, form) in [
        ("change", vec![("version", "1"), ("name", "mine")]),
        ("bring-back", vec![("earlier", id(&anns))]),
        ("trash", vec![]),
        ("restore", vec![]),
        ("delete", vec![]),
    ] {
        for who in [&mut bo, &mut eve, &mut kim] {
            let answer = who.post(&format!("{}/{action}", page_of(&anns)), &form).await;
            assert_eq!(answer.status(), 403, "{action}: {}", answer.text());
        }
    }
    for who in [&mut eve, &mut kim] {
        let upload = format!("{LIBRARY}/upload");
        let answer = who
            .send_files(&upload, "files[]", vec![("a.png", photo(9, 9, 9))])
            .await;
        answer.assert_forbidden();
    }
    let replace = format!("{}/replace", page_of(&anns));
    for who in [&mut bo, &mut eve] {
        let answer = who.send_files(&replace, "file", vec![("a.png", photo(9, 9, 9))]).await;
        answer.assert_forbidden();
    }
    let several = [("do", "trash"), ("picture", id(&anns)), ("picture", id(&bos))];
    let answer = bo.post(LIBRARY, &several).await;
    bo.follow(&answer)
        .await
        .assert_see("1 is moved to the trash.")
        .assert_see("Your role doesn’t allow it.");
    // Emptying takes only what is theirs.
    let answer = bo.post(&format!("{TRASH}/empty"), &[]).await;
    bo.follow(&answer)
        .await
        .assert_see("1 is deleted for good.")
        .assert_see("gone.png");
    assert_eq!(names(&ann.get(LIBRARY).await), ["bread.png"]);
}

/// The whole life of a picture with nothing but forms.
#[laravel::test]
async fn everything_works_without_scripts(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let upload = format!("{LIBRARY}/upload");
    let script = drawing("\n<script>alert(1)</script>");
    let files = vec![
        ("bread.png", photo(400, 300, 1)),
        ("again.png", photo(400, 300, 1)),
        ("logo.svg", script),
        ("notes.txt", b"Hello".to_vec()),
        ("snow.gif", film(1)),
    ];
    let answer = ann.send_files(&upload, "files[]", files).await;
    let page = ann.follow(&answer).await;
    assert_eq!(
        said(&page),
        "2 pictures are uploaded. again.png: Already here, as “bread.png”. logo.svg: It has a script inside, on line \
         2. We leave these out to keep your visitors safe. Save the drawing again without scripts, or ask whoever \
         made it. notes.txt: We couldn’t find a picture in this file. JPEG, PNG, WebP, GIF and SVG work."
    );
    assert_eq!(names(&page), ["snow.gif", "bread.png"]);
    let nothing = ann.send_files(&upload, "files[]", vec![]).await;
    ann.follow(&nothing).await.assert_see("Select something first.");

    let bread = ann.get("/api/v1/media?search=bread").await.json()["pictures"][0].clone();
    let here = page_of(&bread);
    let at = |action: &str| format!("{here}/{action}");
    // A description, and one that is written by someone else at the same time.
    let form = |version: &'static str, description: &'static str| {
        [
            ("version", version),
            ("name", "Bread"),
            ("description", description),
            ("caption", ""),
        ]
    };
    let answer = ann.post(&at("change"), &form("1", "On the table")).await;
    let page = ann.follow(&answer).await;
    page.assert_see("Saved").assert_see("On the table</textarea>");
    // Nothing that was typed is lost, and it says what is there now.
    ann.post(&at("change"), &form("1", "Under it"))
        .await
        .assert_ok()
        .assert_see("Someone else has changed this in the meantime, so nothing is saved yet.")
        .assert_see("Under it</textarea>")
        .assert_see("<bdi>On the table</bdi>");
    let mut decoration = form("2", "Text that stayed in its field").to_vec();
    decoration.push(("decorative", "yes"));
    ann.post(&at("change"), &decoration).await;
    let now = ann.get(&format!("/api/v1/media/{}", id(&bread))).await.json();
    assert_eq!(
        (&now["picture"]["description"], &now["picture"]["decorative"]),
        (&json!(""), &json!(true))
    );

    // Another file, one that isn't one, and the way back.
    let answer = ann
        .send_files(&at("replace"), "file", vec![("x.txt", b"x".to_vec())])
        .await;
    ann.follow(&answer)
        .await
        .assert_see("We couldn’t find a picture in this file.");
    let answer = ann.send_files(&at("replace"), "file", vec![]).await;
    ann.follow(&answer).await.assert_see("Select something first.");
    let answer = ann
        .send_files(&at("replace"), "file", vec![("new.png", photo(500, 300, 5))])
        .await;
    let page = ann.follow(&answer).await;
    page.assert_see("500 × 300").assert_see("30 days left");
    let earlier = page.text();
    let earlier = &earlier[earlier.find("name=\"earlier\" value=\"").unwrap() + 22..][..36];
    let answer = ann.post(&at("bring-back"), &[("earlier", earlier)]).await;
    ann.follow(&answer)
        .await
        .assert_see("The earlier version is back.")
        .assert_see("400 × 300");

    // The trash asks first when a page uses it, and gives it back.
    let shoes = ann.write("post", "Shoes", "Hello").await;
    use_in(&app, &shoes, &bread).await;
    let ask = ann
        .post(LIBRARY, &[("do", "trash"), ("picture", id(&bread)), ("back", "?by=me")])
        .await;
    ask.assert_ok()
        .assert_see("Shoes")
        .assert_see(&format!("name=\"picture\" value=\"{}\"", id(&bread)));
    assert_eq!(names(&ann.get(LIBRARY).await).len(), 2);
    let sure = [
        ("do", "trash"),
        ("picture", id(&bread)),
        ("back", "?by=me"),
        ("sure", "yes"),
    ];
    let answer = ann.post(LIBRARY, &sure).await;
    assert!(answer.header("location").unwrap().ends_with("/dashboard/media?by=me"));
    ann.follow(&answer).await.assert_see("1 is moved to the trash.");
    app.travel(27.days());
    ann.sign_in().await;
    ann.get(TRASH).await.assert_see("3 days left").assert_see("is-soon");
    let answer = ann.post(&at("restore"), &[("back", "trash")]).await;
    ann.follow(&answer)
        .await
        .assert_see("The picture is back in the library.")
        .assert_see("The trash is empty.");
    ann.post(&at("trash"), &[]).await;
    ann.get(&here)
        .await
        .assert_see("30 days")
        .assert_dont_see("commandfor=\"replace\"");
    let answer = ann.post(&at("delete"), &[]).await;
    ann.follow(&answer).await.assert_see("The picture is deleted for good.");
    ann.get(&here).await.assert_not_found();

    // What makes no sense changes nothing.
    ann.post(LIBRARY, &[("do", "delete")]).await.assert_not_found();
    let nothing = ann.post(LIBRARY, &[("do", "trash")]).await;
    ann.follow(&nothing).await.assert_see("Select something first.");
    for action in ["change", "bring-back", "explode"] {
        ann.post(&at(action), &[]).await.assert_not_found();
    }
    ann.get(&format!("{LIBRARY}/nonsense")).await.assert_not_found();
}

/// A page of another site can't send a form in someone's name.
#[laravel::test]
async fn another_site_cannot_upload_or_delete(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
    let cookie = ann.cookie.clone().unwrap();
    for path in [
        format!("{LIBRARY}/upload"),
        format!("{}/replace", page_of(&bread)),
        format!("{}/trash", page_of(&bread)),
        format!("{TRASH}/empty"),
    ] {
        let request = app
            .post(&path)
            .header("cookie", &cookie)
            .header("sec-fetch-site", "cross-site")
            .header("origin", "https://evil.example");
        let answer = request
            .attach("files[]", Attachment::from_data(photo(320, 200, 2), "a.png"))
            .await;
        answer.assert_forbidden();
    }
    assert_eq!(names(&ann.get(LIBRARY).await), ["bread.png"]);
}

/// Too much at once is said on the page, also by a browser that doesn't say how much it sends.
#[laravel::test(app = small)]
async fn a_form_can_only_be_so_large(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let upload = format!("{LIBRARY}/upload");
    let part = |size: usize| vec![7; size << 20];
    // One of them is too large by itself, and the others go through.
    let files = vec![("large.png", part(2)), ("bread.png", photo(320, 200, 1))];
    let answer = ann.send_files(&upload, "files[]", files).await;
    assert_eq!(
        said(&ann.follow(&answer).await),
        "1 picture is uploaded. large.png: A file can have up to 1 MB, and this one has more. \
         Make it a bit smaller, and it will fit."
    );
    let files = vec![
        ("bread.png", photo(320, 200, 2)),
        ("a.png", part(2)),
        ("b.png", part(3)),
    ];
    let answer = ann.send_files(&upload, "files[]", files).await;
    let page = ann.follow(&answer).await;
    page.assert_see("There’s room for 4 MB at a time, and these files have more together.");
    assert_eq!(names(&page), ["bread.png"]);
    let bread = ann.get("/api/v1/media").await.json()["pictures"][0].clone();
    let replace = format!("{}/replace", page_of(&bread));
    let answer = ann.send_files(&replace, "file", vec![("new.png", part(2))]).await;
    ann.follow(&answer).await.assert_see("A file can have up to 1 MB");
}

/// What the API says about the picture `at` this path.
async fn picture(ann: &mut Browser<'_>, at: &str) -> Json {
    let found: Json = ann.get(&format!("/api/v1{at}")).await.json();
    found["picture"].clone()
}

/// Without scripts: only what someone changed is saved. What two people changed is shown with both, and nothing that was
/// typed is lost.
#[laravel::test]
async fn what_two_people_write_about_a_picture_is_kept_without_scripts(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
    let (here, change) = (page_of(&bread), format!("{}/change", page_of(&bread)));
    let at = format!("/media/{}", id(&bread));
    let theirs = async |ann: &mut Browser<'_>, edit: Json| {
        let mut edit = edit;
        edit["version"] = picture(ann, &at).await["version"].clone();
        ann.api(&format!("{at}/change"), edit).await["version"].to_string()
    };
    let first = bread["version"].to_string();

    // Someone else wrote a description, and this form is from before it.
    theirs(&mut ann, json!({ "description": "Rye" })).await;
    let sent = [
        ("version", first.as_str()),
        ("name", "Bread"),
        ("description", ""),
        ("caption", "Fresh"),
    ];
    let saved = ann.post(&change, &sent).await;
    assert_eq!(said(&ann.follow(&saved).await), "Saved");
    let now = picture(&mut ann, &at).await;
    assert_eq!(
        [&now["name"], &now["description"], &now["caption"]],
        ["Bread", "Rye", "Fresh"]
    );

    // Both change the description, and each something else.
    let seen = now["version"].to_string();
    let latest = theirs(&mut ann, json!({ "decorative": true, "caption": "Baked today" })).await;
    let sent = [
        ("version", seen.as_str()),
        ("name", "Loaf"),
        ("description", "Rye & <b>seeds</b>"),
        ("caption", "Fresh"),
    ];
    let again = ann.post(&change, &sent).await;
    again
        .assert_ok()
        .assert_see("Rye &amp; &lt;b&gt;seeds")
        .assert_see("Someone else wrote:</b> <bdi>Only decoration</bdi>")
        .assert_see("value=\"Loaf\"")
        .assert_see("value=\"Baked today\"")
        .assert_see(&format!("name=\"version\" value=\"{latest}\""));
    assert_eq!(again.text().matches("Someone else wrote:").count(), 1);
    assert!(said(&again).starts_with("Someone else has changed this in the meantime"));
    let now = picture(&mut ann, &at).await;
    assert_eq!([&now["name"], &now["caption"]], ["Bread", "Baked today"]);
    // Whoever saves again has seen both.
    let sent = [
        ("version", latest.as_str()),
        ("name", "Loaf"),
        ("description", "Rye & seeds"),
        ("caption", "Baked today"),
    ];
    ann.post(&change, &sent).await;
    let now = picture(&mut ann, &at).await;
    assert_eq!([&now["name"], &now["description"]], ["Loaf", "Rye & seeds"]);

    // It went to the trash in the meantime.
    ann.post(&format!("{here}/trash"), &[]).await;
    let seen = now["version"].to_string();
    let sent = [
        ("version", seen.as_str()),
        ("name", "Loaf"),
        ("description", "A long story"),
        ("caption", ""),
    ];
    let kept = ann.post(&change, &sent).await;
    kept.assert_ok().assert_see("A long story");
    assert!(said(&kept).starts_with("It isn’t saved."));
}

/// Without scripts a browser sends the lines of a text with other ends than they're kept with. That isn't writing.
#[laravel::test]
async fn lines_that_nobody_touched_are_no_reason_to_choose(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
    let (change, at) = (format!("{}/change", page_of(&bread)), format!("/media/{}", id(&bread)));
    let edit = json!({ "version": bread["version"], "description": "One\ntwo" });
    let seen = ann.api(&format!("{at}/change"), edit).await["version"].clone();
    let edit = json!({ "version": seen, "description": "Three\nfour" });
    ann.api(&format!("{at}/change"), edit).await;
    let seen = seen.to_string();
    let sent = [
        ("version", seen.as_str()),
        ("name", "bread.png"),
        ("description", "One\r\ntwo"),
        ("caption", "Fresh"),
    ];
    ann.post(&change, &sent).await;
    let now = picture(&mut ann, &at).await;
    assert_eq!([&now["description"], &now["caption"]], ["Three\nfour", "Fresh"]);

    // A field for one line shows all the words of a text with more, and leaves it as it is.
    let edit = json!({ "version": now["version"], "caption": "One\ntwo" });
    let seen = ann.api(&format!("{at}/change"), edit).await["version"].to_string();
    ann.get(&page_of(&bread)).await.assert_see("value=\"One two\"");
    let sent = [
        ("version", seen.as_str()),
        ("name", "Bread"),
        ("description", "Three\r\nfour"),
        ("caption", "One two"),
    ];
    ann.post(&change, &sent).await;
    let now = picture(&mut ann, &at).await;
    assert_eq!([&now["name"], &now["caption"]], ["Bread", "One\ntwo"]);
}

/// A field that somebody emptied, a tick that was taken away, and a save of nothing: without scripts, from an old page.
#[laravel::test]
async fn what_was_emptied_on_purpose_is_saved_and_nothing_is_nothing(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
    let (change, at) = (format!("{}/change", page_of(&bread)), format!("/media/{}", id(&bread)));
    let edit = json!({ "version": bread["version"], "decorative": true, "caption": "Fresh" });
    let seen = ann.api(&format!("{at}/change"), edit).await["version"].clone();
    let old = seen.to_string();

    // Nothing was changed, so nothing of somebody else is either.
    let edit = json!({ "version": seen, "name": "Theirs" });
    ann.api(&format!("{at}/change"), edit).await;
    let sent = [
        ("version", old.as_str()),
        ("name", "bread.png"),
        ("description", ""),
        ("decorative", "yes"),
        ("caption", "Fresh"),
    ];
    let before = picture(&mut ann, &at).await;
    ann.post(&change, &sent).await.assert_redirect_to(page_of(&bread));
    assert_eq!(picture(&mut ann, &at).await["version"], before["version"]);

    // The tick is taken away and the caption emptied.
    let sent = [
        ("version", old.as_str()),
        ("name", "bread.png"),
        ("description", ""),
        ("caption", ""),
    ];
    ann.post(&change, &sent).await.assert_redirect_to(page_of(&bread));
    let now = picture(&mut ann, &at).await;
    assert_eq!(
        [&now["name"], &now["caption"], &now["decorative"]],
        [&json!("Theirs"), &json!(""), &json!(false)]
    );

    // A name can't be empty, and that isn't said to be saved.
    let seen = now["version"].to_string();
    let sent = [
        ("version", seen.as_str()),
        ("name", ""),
        ("description", "Rye"),
        ("caption", ""),
    ];
    let kept = ann.post(&change, &sent).await;
    kept.assert_ok().assert_see("Rye</textarea>");
    assert!(said(&kept).starts_with("It isn’t saved."));
}
