//! The design page is for a developer's own machine, and nobody else should find it.

use std::collections::{BTreeMap, BTreeSet};

use laravel::testing::prelude::*;

const PAGES: [&str; 11] = [
    "/dev/design",
    "/dev/design/pages",
    "/dev/design/edit",
    "/dev/design/media",
    "/dev/design/media/library",
    "/dev/design/media/uploading",
    "/dev/design/media/empty",
    "/dev/design/media/trash",
    "/dev/design/media/post",
    "/dev/design/media/picture/boots",
    "/dev/design/media/picture/mug",
];
const FILES: [(&str, &str); 7] = [
    ("/dev/design/parts.css", "text/css"),
    ("/dev/design/design.css", "text/css"),
    ("/dev/design/design.js", "text/javascript"),
    ("/dev/design/media.css", "text/css"),
    ("/dev/design/media.js", "text/javascript"),
    ("/dev/design/pictures/boots-480.webp", "image/webp"),
    ("/dev/design/pictures/sign.svg", "image/svg+xml"),
];

/// The real app in an environment, with an empty database.
fn in_environment(name: &str) -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", name),
            ("APP_URL", "http://localhost"),
            ("CACHE_STORE", "memory"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("SESSION_DRIVER", "memory"),
        ])
        .create()
}

fn local() -> Application {
    in_environment("local")
}

fn staging() -> Application {
    in_environment("staging")
}

fn production() -> Application {
    in_environment("production")
}

/// An unknown address is looked up among the pages of the site, so its tables have to be there. In tests they are already.
async fn with_tables(app: Application) -> Application {
    app.command("migrate --force").await.assert_successful();
    app
}

async fn nothing_is_there(app: Application) {
    for path in PAGES.into_iter().chain(FILES.map(|(path, _)| path)) {
        app.get(path).await.assert_status(404).assert_dont_see("/dev/design");
    }
}

#[laravel::test]
async fn the_page_is_unknown_in_tests(app: Application) {
    nothing_is_there(app).await;
}

#[laravel::test(app = staging)]
async fn the_page_is_unknown_in_staging(app: Application) {
    nothing_is_there(with_tables(app).await).await;
}

#[laravel::test(app = production)]
async fn the_page_is_unknown_in_production(app: Application) {
    nothing_is_there(with_tables(app).await).await;
}

#[laravel::test(app = local)]
async fn the_page_and_its_files_are_there_on_a_developers_machine(app: Application) {
    for path in PAGES {
        let page = app.get(path).await;
        let policy = page.header("content-security-policy").unwrap_or_default().to_owned();
        assert!(policy.starts_with("default-src 'none';"), "{policy}");
        assert!(!policy.contains("http") && !policy.contains("unsafe"), "{policy}");
        page.assert_ok()
            .assert_header_contains("content-type", "text/html")
            .assert_header_contains("x-robots-tag", "noindex")
            .assert_header_missing("set-cookie")
            .assert_see(r#"<html lang="en" data-theme="system">"#)
            // The policy blocks both, so markup must not rely on them.
            .assert_dont_see(" style=")
            .assert_dont_see("<script>")
            .assert_dont_see(" onclick=");
    }
    for (path, content_type) in FILES {
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", content_type)
            .assert_header_contains("cache-control", "no-cache");
    }
}

#[laravel::test(app = local)]
async fn language_and_colors_can_be_chosen_and_nothing_else(app: Application) {
    app.get("/dev/design?language=nb&theme=dark")
        .await
        .assert_ok()
        .assert_see(r#"<html lang="nb" data-theme="dark">"#)
        .assert_see("Designspråk");
    app.get("/dev/design?language=%22%3E&theme=%22%3E")
        .await
        .assert_ok()
        .assert_see(r#"<html lang="en" data-theme="system">"#);
}

/// Every sample has a page, and only samples are read from the disk.
#[laravel::test(app = local)]
async fn only_the_sample_pictures_are_there(app: Application) {
    for name in [
        "workshop", "snow", "boots", "buttons", "mug", "threads", "bag", "sign", "fjord", "birches", "tools",
        "evening", "forest", "aurora",
    ] {
        for language in ["en", "nb"] {
            app.get(format!("/dev/design/media/picture/{name}?language={language}"))
                .await
                .assert_ok();
        }
    }
    for path in [
        "/dev/design/media/picture/nothing",
        "/dev/design/pictures/nothing.webp",
        "/dev/design/pictures/boots-9999.webp",
        "/dev/design/pictures/boots.png",
        "/dev/design/pictures/..%2Fdesign.css",
        "/dev/design/pictures/boots-..%2F..%2Fdesign.webp",
    ] {
        app.get(path).await.assert_status(404);
    }
}

/// The page shows states with an attribute instead of a pointer. The real stylesheet has no trace of it.
#[laravel::test(app = local)]
async fn the_states_come_from_the_real_stylesheet(app: Application) {
    app.get("/dashboard/parts.css").await.assert_dont_see("data-show");
    app.get("/dev/design/parts.css")
        .await
        .assert_see(r#".button-solid:is(:hover, [data-show="hover"]) {"#);
}

/// Every text by its name, with the values it needs.
fn texts(file: &str) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut texts = BTreeMap::new();
    let mut name = "";
    for line in file.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
        if !line.starts_with(' ') && !line.starts_with('}') {
            name = line.split_once(" =").expect("a text has a name").0;
            assert!(texts.insert(name, BTreeSet::new()).is_none(), "{name} is there twice");
        }
        let values = line
            .split('$')
            .skip(1)
            .filter_map(|rest| rest.split([' ', '}', ',']).next());
        texts.get_mut(name).unwrap().extend(values);
    }
    texts
}

/// Record 0004, Decision 25: English and Norwegian are both complete, always.
#[test]
fn both_languages_have_the_same_texts() {
    for (english, norwegian) in [
        (
            include_str!("../../languages/en.ftl"),
            include_str!("../../languages/nb.ftl"),
        ),
        (
            include_str!("../../languages/design/en.ftl"),
            include_str!("../../languages/design/nb.ftl"),
        ),
    ] {
        assert!(texts(english).len() > 50);
        assert_eq!(texts(english), texts(norwegian));
    }
}

#[test]
fn a_text_follows_its_values_and_a_missing_one_is_an_error() {
    use app::languages::Language::{English, Norwegian};
    use fluent_bundle::FluentArgs;

    let count = |count: i32| FluentArgs::from_iter([("count", count)]);
    assert_eq!(English.text("review-count", &count(1)).unwrap(), "1 change by AI");
    assert_eq!(English.text("review-count", &count(2)).unwrap(), "2 changes by AI");
    assert_eq!(Norwegian.text("review-count", &count(2)).unwrap(), "2 endringer av KI");
    assert!(English.text("review-count", &FluentArgs::new()).is_err());
    assert!(Norwegian.text("no-such-text", &FluentArgs::new()).is_err());
}
