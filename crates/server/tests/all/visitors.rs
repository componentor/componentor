//! What visitors get: published entries at their addresses, and nothing else.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

use crate::support::*;

/// A page of the site, with what every one of them must keep to.
async fn page(app: &Application, path: &str) -> TestResponse {
    let page = app.get(path).await;
    let policy = page.header("content-security-policy").unwrap_or_default().to_owned();
    assert!(
        policy.starts_with("default-src 'none';"),
        "{path}: {policy} {}",
        page.text()
    );
    assert!(!policy.contains("http") && !policy.contains("unsafe"), "{policy}");
    page.assert_header_missing("set-cookie")
        .assert_dont_see("<script")
        .assert_dont_see(" style=")
        .assert_dont_see("<style");
    page
}

/// What someone sees who has no idea what is on the site.
async fn nothing(app: &Application, path: &str) {
    let unknown = page(app, "/post/there-never-was-one").await;
    let answer = page(app, path).await;
    assert_eq!(answer.status().as_u16(), 404, "{path}");
    assert_eq!(answer.text(), unknown.text(), "{path}");
    assert_eq!(answer.header("x-robots-tag"), Some("noindex"));
    assert_eq!(answer.header("etag"), None);
}

#[laravel::test]
async fn a_published_post_has_an_address_and_a_draft_has_none(app: Application) {
    let mut ann = ann(&app).await;
    app.get("/").await.assert_see("It has no content yet.");
    let draft = ann.write("post", "Rye <b>bread</b>", "Good & dark.").await;
    let at = "/post/rye-b-bread-b";
    nothing(&app, at).await;
    let live = ann.act(&draft, "publish").await;
    assert_eq!(live["slug"], "rye-b-bread-b");

    let shown = page(&app, at).await;
    shown
        .assert_ok()
        .assert_header("cache-control", "public, no-cache")
        .assert_header_missing("x-robots-tag")
        .assert_see("<html lang=\"en\" dir=\"ltr\">")
        .assert_see("<title>Rye &lt;b&gt;bread&lt;/b&gt; · The Shop</title>")
        .assert_see("<meta name=\"description\" content=\"Good &amp; dark.\">")
        .assert_see("<p>Good &amp; dark.</p>")
        .assert_dont_see("noindex")
        .assert_dont_see("data-block");
    let text = shown.text();
    let canonical = text.split("rel=\"canonical\" href=\"").nth(1).unwrap();
    let canonical = canonical.split('"').next().unwrap().replace("&#x2f;", "/");
    assert!(canonical.ends_with(at) && canonical.starts_with("http"), "{canonical}");

    // Kept by browsers, and asked about each time.
    let tag = shown.header("etag").unwrap().to_owned();
    let again = app.get(at).header("if-none-match", &tag).await;
    assert_eq!((again.status().as_u16(), again.text().as_str()), (304, ""));

    // What is changed after publishing is nobody's business yet.
    let id = live["id"].as_str().unwrap();
    let edits = json!({ "version": live["version"], "edits": [{ "do": "set_title", "title": "Secret" }] });
    let edited = ann.api(&format!("/entries/{id}/edits"), edits).await["entry"].clone();
    for path in [at, "/"] {
        page(&app, path).await.assert_ok().assert_dont_see("Secret");
    }
    ann.act(&edited, "publish").await;
    app.get(at)
        .header("if-none-match", &tag)
        .await
        .assert_ok()
        .assert_see("Secret");

    ann.act(&live, "unpublish").await;
    nothing(&app, at).await;
    let now = ann.act(&live, "trash").await;
    nothing(&app, at).await;
    assert_eq!(now["status"], "trash");
    for path in ["/post", "/page", "/%ff", "//", "/post//x", "/post/%00", "/a/../b"] {
        let answer = page(&app, path).await;
        assert_eq!(answer.status().as_u16(), 404, "{path}");
    }
}

/// Private and scheduled ones can't be made in the dashboard yet, but they can be in the database.
#[laravel::test]
async fn only_what_is_published_for_everyone_is_shown(app: Application) {
    use laravel::db::{self, values};
    let mut ann = ann(&app).await;
    let entry = ann.write("post", "Bread", "Text").await;
    ann.act(&entry, "publish").await;
    page(&app, "/post/bread").await.assert_ok();
    for status in ["private", "future", "pending", "draft", "trash"] {
        app.scope(async || db::table("posts").update(values! { status: status }).await)
            .await
            .unwrap();
        nothing(&app, "/post/bread").await;
        page(&app, "/").await.assert_dont_see("Bread");
    }
}

#[laravel::test]
async fn each_page_has_one_address(app: Application) {
    let mut ann = ann(&app).await;
    let about = ann.write("page", "Om åpent", "Text").await;
    let about = ann.act(&about, "publish").await;
    let history = json!({ "title": "History", "parent": about["id"] });
    let history = ann.api("/content/page", history).await;
    ann.act(&history, "publish").await;
    let at = "/om-%C3%A5pent";
    page(&app, at).await.assert_ok().assert_see("aria-current=\"page\"");
    page(&app, &format!("{at}/history")).await.assert_ok();
    for (other, to) in [
        (format!("{at}/"), at.to_owned()),
        ("/om-%c3%a5pent".into(), at.to_owned()),
        (format!("{at}/history/"), format!("{at}/history")),
    ] {
        let moved = app.get(&other).await;
        assert_eq!(moved.status().as_u16(), 301, "{other}");
        moved.assert_header("location", &to).assert_header_missing("set-cookie");
    }
    nothing(&app, "/history").await;
    // The page that is open is only that one.
    page(&app, "/").await.assert_ok().assert_see("Om åpent");
    // Nobody can send anything here.
    assert_eq!(app.post(at).await.status().as_u16(), 404);
}

#[laravel::test]
async fn the_front_page_lists_the_newest_posts(app: Application) {
    let mut ann = ann(&app).await;
    for number in 1..=12 {
        let entry = ann.write("post", &format!("Post number {number}."), "Text").await;
        ann.act(&entry, "publish").await;
    }
    let first = page(&app, "/").await;
    let text = first.text();
    assert_eq!(text.matches("<h2>").count(), 10);
    first.assert_see("<h1 class=\"name\">The Shop</h1>");
    let older = text
        .split("<a href=\"")
        .filter(|link| link.contains("?older="))
        .last()
        .unwrap();
    let older = older.split('"').next().unwrap().replace("&#x2f;", "/");
    let second = page(&app, &older).await;
    assert_eq!(second.assert_ok().text().matches("<h2>").count(), 2);
    let all = format!("{text}{}", second.text());
    for number in 1..=12 {
        assert_eq!(all.matches(&format!("Post number {number}.<")).count(), 1, "{number}");
    }
    page(&app, "/?older=nonsense").await.assert_status(404);
}

/// The site's own look is built in, and its address changes with it.
#[laravel::test]
async fn the_look_can_be_kept_for_good(app: Application) {
    let mut ann = ann(&app).await;
    let entry = ann.write("post", "Bread", "Text").await;
    ann.act(&entry, "publish").await;
    let text = page(&app, "/").await.text();
    let style = text.split("rel=\"stylesheet\" href=\"").nth(1).unwrap();
    let style = style.split('"').next().unwrap().replace("&#x2f;", "/");
    app.get(&style)
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/css")
        .assert_header_contains("cache-control", "immutable")
        .assert_header_missing("set-cookie");
    // A page from another version has a style too, but nobody keeps this one for that.
    let other = app.get("/site/0000000000000000.css").await;
    other.assert_ok().assert_header("cache-control", "no-cache");
    for wrong in [
        "/site/000000000000000.css",
        "/site/0000000000000000",
        "/site/000000000000000g.css",
    ] {
        assert_eq!(app.get(wrong).await.status().as_u16(), 404, "{wrong}");
    }
}
