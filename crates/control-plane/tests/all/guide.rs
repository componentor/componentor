//! The guide for the first test version (record 0008, Decision 22). That its commands work is tested in
//! `crates/server/tests/browser/guide`, and that its links lead somewhere in `src/guide.rs`.

use crate::support::stand_in;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const PAGES: [&str; 4] = [
    "/guide/install",
    "/guide/first-page",
    "/guide/ai-tools",
    "/guide/backup-and-upgrade",
];

/// Addresses that can't be anybody's.
const SETTINGS: [(&str, &str); 4] = [
    ("GUIDE_OPEN", "true"),
    ("NEWEST_VERSION", "0.1.0"),
    ("DOWNLOADS_FROM", "https://downloads.example/files/"),
    ("IMAGE_FROM", "images.example/componentor"),
];

fn with(settings: &[(&'static str, &'static str)]) -> Application {
    app::testing::configure().with_envs(settings.iter().copied()).create()
}

fn open() -> Application {
    with(&SETTINGS)
}

/// What tells two answers apart, without what is another one for every request.
fn seen(answer: &TestResponse) -> (u16, Vec<String>, String) {
    let headers = answer.headers().iter().filter(|(name, _)| *name != "x-request-id");
    let headers = headers.map(|(name, value)| format!("{name}: {}", value.to_str().unwrap()));
    (answer.status().as_u16(), headers.collect(), answer.text())
}

async fn assert_closed(app: &Application) {
    let nowhere = seen(&app.get("/no-such-page").await);
    assert_eq!(nowhere.0, 404);
    for path in PAGES.into_iter().chain(["/guide", "/guide.css", "/guide.js"]) {
        assert_eq!(seen(&app.get(path).await), nowhere, "{path}");
    }
}

#[laravel::test]
async fn from_the_start_the_guide_is_like_any_other_address_that_is_not_there(app: Application) {
    assert_closed(&app).await;
}

#[laravel::test]
async fn it_stays_closed_until_it_can_say_where_to_download_from(app: Application) {
    drop(app);
    for missing in 0..SETTINGS.len() {
        let mut settings = SETTINGS.to_vec();
        settings.remove(missing);
        assert_closed(&with(&settings)).await;
    }
    let mut settings = SETTINGS;
    settings[2].1 = "http://downloads.example/files";
    assert_closed(&with(&settings)).await;
}

#[laravel::test(app = open)]
async fn the_pages_are_complete_for_search_engines_and_set_no_cookies(app: Application) {
    app.get("/guide").await.assert_redirect_to(PAGES[0]);
    for path in PAGES {
        let page = app.get(path).await;
        page.assert_ok()
            .assert_header_contains("content-type", "text/html")
            .assert_header_contains("content-security-policy", "default-src 'none'")
            .assert_header_missing("set-cookie")
            .assert_see(&format!(
                r#"<link rel="canonical" href="https://componentor.com{path}">"#
            ))
            .assert_see(&format!(r#"href="{path}" aria-current="page""#))
            .assert_dont_see("noindex")
            // The policy blocks inline styles and scripts, so markup must not rely on them.
            .assert_dont_see(" style=");
        assert_eq!(page.text().matches("<h1>").count(), 1, "{path}");
    }
}

/// The texts are here before the version is out. Nobody can use what they tell about until then.
#[laravel::test(app = open)]
async fn how_updates_work_is_shown_when_there_is_a_version_with_them(app: Application) {
    let update = "/guide/update";
    let nowhere = seen(&app.get("/no-such-page").await);
    assert_eq!(seen(&app.get(update).await), nowhere);
    app.get(PAGES[3])
        .await
        .assert_see("Updating is done by hand for now")
        .assert_dont_see(update);
    app.get("/download")
        .await
        .assert_see("Updating is done by hand for now")
        .assert_dont_see("GitHub about new versions");
    app.get("/llms.txt")
        .await
        .assert_see("Updating is done by hand for now")
        .assert_dont_see("<!--");
    app.get(PAGES[0]).await.assert_dont_see("COMPONENTOR_UPDATES");
    let mut settings = SETTINGS;
    settings[1].1 = "0.2.0";
    let app = with(&settings);
    app.get(update)
        .await
        .assert_ok()
        .assert_see("From version 0.1.0")
        .assert_see("COMPONENTOR_UPDATES=off");
    app.get(PAGES[3])
        .await
        .assert_dont_see("done by hand for now")
        .assert_see("/guide/update");
    app.get("/download")
        .await
        .assert_dont_see("done by hand for now")
        .assert_see("Small updates install themselves")
        .assert_see("It also asks GitHub about new versions")
        .assert_see(update);
    app.get("/llms.txt")
        .await
        .assert_dont_see("done by hand for now")
        .assert_dont_see("<!--")
        .assert_see("Small updates install themselves");
    app.get(PAGES[0]).await.assert_see("COMPONENTOR_UPDATES=off");
}

/// The same for menus.
#[laravel::test(app = open)]
async fn the_page_about_menus_waits_for_the_version_with_them(app: Application) {
    let menus = "/guide/menus";
    app.get(menus).await.assert_status(404);
    let mut settings = SETTINGS;
    settings[1].1 = "0.2.0";
    let app = with(&settings);
    app.get(menus).await.assert_status(404);
    app.get(PAGES[1]).await.assert_dont_see(menus);
    // What the public pages say of menus, and of passwords for whoever has no passkey.
    app.get("/download")
        .await
        .assert_see("Themes and menus")
        .assert_see("a passkey instead of a password");
    app.get("/")
        .await
        .assert_see("Sign in without a password")
        .assert_see("has no menus, themes or plugins yet");
    app.get("/llms.txt").await.assert_see("- Themes and menus");
    settings[1].1 = "0.3.0";
    let app = with(&settings);
    app.get(menus).await.assert_ok().assert_see("Make the menu");
    app.get(PAGES[1]).await.assert_see(menus);
    app.get("/download")
        .await
        .assert_see("Menus, and pictures with a library")
        .assert_see("Sign-in with a passkey, or a password")
        .assert_dont_see("Themes and menus");
    app.get("/")
        .await
        .assert_see("Sign in with a passkey")
        .assert_see("you can choose a password")
        .assert_see("has no themes or plugins yet")
        .assert_dont_see("Themes and menus");
    app.get("/llms.txt")
        .await
        .assert_see("a passkey or a password")
        .assert_see("- Themes\n")
        .assert_see("A website builder for version 0.4.0")
        .assert_dont_see("<!--");
}

/// The front page says of updates and the website builder what is true of the version that people get.
#[laravel::test(app = open)]
async fn the_front_page_follows_the_version_there_is(app: Application) {
    drop(app);
    for version in [None, Some("0.1.0"), Some("0.3.1"), Some("0.4.0")] {
        let mut settings = SETTINGS;
        settings[0].1 = if version.is_some() { "true" } else { "false" };
        settings[1].1 = version.unwrap_or("0.1.0");
        let page = with(&settings).get("/").await.text();
        let is_from = |from: &str| version.is_some_and(|version| version >= from);
        // What was there before stays, and what is new comes beside it.
        assert!(page.contains("Every plugin signed twice"), "{version:?}");
        assert!(page.contains("Every update signed twice"), "{version:?}");
        assert_eq!(
            page.contains("The program checks both before it installs a new version"),
            is_from("0.2.0"),
            "{version:?}"
        );
        assert_eq!(
            page.contains("website builder, for 0.4.0"),
            version.is_some() && !is_from("0.4.0"),
            "{version:?}"
        );
    }
}

/// How far each thing is, as the page itself says it: with nothing to download, and for each version that brought something.
#[laravel::test(app = open)]
async fn the_pages_about_one_thing_say_how_far_it_is(app: Application) {
    drop(app);
    let test = "In the test version";
    let states = [
        (None, "Works in development", "Works in development", "Being built"),
        (Some("0.1.0"), test, "Being built", "Coming in 0.4.0"),
        (Some("0.2.0"), test, test, "Coming in 0.4.0"),
        (Some("0.3.1"), test, test, "Coming in 0.4.0"),
        (Some("0.4.0"), test, test, test),
    ];
    for (version, dashboard, updates, builder) in states {
        let mut settings = SETTINGS;
        settings[0].1 = if version.is_some() { "true" } else { "false" };
        settings[1].1 = version.unwrap_or("0.1.0");
        let app = with(&settings);
        // What the state after some words on a page is.
        let state = async |path: &str, words: &str| {
            let page = app.get(path).await.text();
            let (_, rest) = page
                .split_once(words)
                .unwrap_or_else(|| panic!("{path} has no {words}"));
            let (_, state) = rest.split_once("<p class=\"state state-").unwrap();
            state.split_once('>').unwrap().1.split('<').next().unwrap().to_owned()
        };
        assert_eq!(
            state("/why", "The first day is the easy part").await,
            dashboard,
            "{version:?}"
        );
        assert_eq!(state("/why", "Nobody has to ask").await, dashboard, "{version:?}");
        assert_eq!(
            state("/ai", "You choose what it may do").await,
            dashboard,
            "{version:?}"
        );
        assert_eq!(
            state("/fast", "Visitors get a finished page").await,
            dashboard,
            "{version:?}"
        );
        assert_eq!(
            state("/security", "An update needs two signatures").await,
            updates,
            "{version:?}"
        );
        assert_eq!(state("/website-builder", "<h1").await, builder, "{version:?}");
        // Plugins aren't in any version yet.
        assert_eq!(state("/plugins", "<h1").await, "Being built", "{version:?}");
        // What people can download is told apart from what we have here: menus and updates came later.
        let why = app.get("/why").await.text();
        let is_there = |from: &str| version.is_none_or(|version| version >= from);
        assert_eq!(why.contains("it installs itself"), is_there("0.2.0"), "{version:?}");
        assert_eq!(why.contains("media, menus, users"), is_there("0.3.0"), "{version:?}");
    }
}

#[laravel::test(app = open)]
async fn the_commands_say_where_to_download_from(app: Application) {
    app.get(PAGES[0])
        .await
        .assert_see("curl -fLO https://downloads.example/files/componentor-0.1.0-mac.tar.gz")
        .assert_see("images.example/componentor:0.1.0");
}

/// On the front page and in the summary for AI tools: what is no longer true once there is something to download.
const BEFORE: [&str; 21] = [
    "there is nothing to install yet",
    "there is nothing to install or sign up for yet",
    "will be free, because",
    "will be released under",
    "Everything will work by hand",
    "designing for Claude, ChatGPT and Gemini first",
    "isn’t available to use yet",
    "The dashboard isn’t built yet",
    "gets the same actions as the dashboard",
    "Every save already keeps",
    "The dashboard will show you",
    "will get access for 15 minutes",
    "You’ll use a passkey",
    "Works in development",
    "A revision for every save",
    "Undo and restore",
    "Themes, menus and publishing",
    "Not ready yet.",
    "will be announced on the download page",
    "See the download plan",
    "nothing can be downloaded or installed yet",
];

#[laravel::test]
async fn what_is_no_longer_true_goes_when_the_download_opens(app: Application) {
    drop(app);
    let mut before = String::new();
    // The front page says more where people can sign in.
    for sign_in in [&[][..], &stand_in::SETTINGS] {
        let closed = with(&[&SETTINGS[1..], sign_in].concat());
        let open = with(&[&SETTINGS[..], sign_in].concat());
        for path in ["/", "/llms.txt"] {
            let (was, now) = (closed.get(path).await, open.get(path).await);
            for header in ["content-type", "cache-control"] {
                assert_eq!(was.headers().get(header), now.headers().get(header), "{path}");
            }
            for sentence in BEFORE {
                now.assert_dont_see(sentence);
            }
            was.assert_dont_see("test version can be downloaded")
                .assert_dont_see("In the test version")
                .assert_dont_see("Works today");
            now.assert_see("test version can be downloaded")
                .assert_see("not for real websites yet")
                .assert_see("Claude Code");
            before += &was.text();
        }
    }
    for sentence in BEFORE {
        assert!(before.contains(sentence), "{sentence}");
    }
}

#[laravel::test(app = open)]
async fn the_download_page_opens_together_with_the_guide(app: Application) {
    let closed = with(&SETTINGS[1..]);
    closed
        .get("/download")
        .await
        .assert_ok()
        .assert_see("When there’s a version worth installing")
        .assert_dont_see("downloads.example")
        .assert_dont_see("/guide");
    let page = app.get("/download").await;
    page.assert_ok()
        .assert_header_missing("set-cookie")
        .assert_see(r#"<link rel="canonical" href="https://componentor.com/download">"#)
        .assert_dont_see("When there’s a version worth installing")
        .assert_see("not for real websites yet")
        // What the founder asked it to say.
        .assert_see("Claude on the web, ChatGPT and Gemini")
        .assert_see("Real phones, both iPhone and Android")
        .assert_see("A screen reader")
        .assert_see("no program of its own yet")
        .assert_see("images.example/componentor:0.1.0")
        // The files are from somewhere else than GitHub, so nothing leads to the source code.
        .assert_see("isn’t public yet")
        .assert_dont_see("github.com");
    for file in [
        "componentor-0.1.0-mac.tar.gz",
        "componentor-0.1.0-linux-x86_64.tar.gz",
        "componentor-0.1.0-linux-arm64.tar.gz",
        "SHA256SUMS",
    ] {
        page.assert_see(&format!(r#"href="https://downloads.example/files/{file}""#));
    }
    // Every link into the guide has a part there.
    let text = page.text();
    let links: Vec<_> = text.split("href=\"/guide").skip(1).collect();
    assert!(links.len() >= 6, "{}", links.len());
    for link in links {
        let link = link.split('"').next().unwrap();
        let (path, part) = link.split_once('#').unwrap_or((link, ""));
        let there = app.get(format!("/guide{path}")).await;
        there.assert_ok();
        if !part.is_empty() {
            there.assert_see(&format!("id=\"{part}\""));
        }
    }
}

fn from_github() -> Application {
    let mut settings = SETTINGS;
    settings[2].1 = "https://github.com/someone/something/releases/download/v0.1.0";
    with(&settings)
}

#[laravel::test(app = from_github)]
async fn beside_a_release_on_github_is_the_source_code(app: Application) {
    app.get("/download")
        .await
        .assert_see(r#"href="https://github.com/someone/something""#)
        .assert_see(r#"href="https://github.com/someone/something/issues/new/choose""#)
        .assert_see("MIT License")
        .assert_dont_see("isn’t public yet");
    app.get("/")
        .await
        .assert_see("On GitHub, under the MIT license.")
        .assert_dont_see("Nowhere yet.");
    app.get("/llms.txt")
        .await
        .assert_see("The source code is public, at https://github.com/someone/something.")
        .assert_dont_see("{source}");
}

#[laravel::test(app = open)]
async fn without_an_address_for_the_source_code_nothing_says_that_it_is_open(app: Application) {
    app.get("/")
        .await
        .assert_see("Nowhere yet. The repository isn’t public.");
    app.get("/llms.txt")
        .await
        .assert_see("The source repository is not public yet.")
        .assert_dont_see("{source}");
}

/// From 0.5.0 on, the header, templates, lists and the sitemap are in what people download. Before it, nothing says so.
#[laravel::test]
async fn what_goes_around_the_pages_is_in_the_test_version_from_0_5_0_on(app: Application) {
    drop(app);
    let sitemap = "A sitemap and structured data for search engines";
    for (version, is_out) in [("0.4.1", false), ("0.5.0", true), ("0.6.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        let builder = app.get("/website-builder").await.text();
        assert_eq!(
            builder.contains("The whole site, not only the pages"),
            is_out,
            "{version}"
        );
        assert_eq!(builder.contains("What comes after"), !is_out, "{version}");
        assert_eq!(builder.contains("state-now"), !is_out, "{version}");
        let fast = app.get("/fast").await.text();
        assert_eq!(fast.contains("structured data are planned"), !is_out, "{version}");
        assert_eq!(fast.contains("keeps a sitemap up to date"), is_out, "{version}");
        let home = app.get("/").await.text();
        assert_eq!(home.matches(sitemap).count(), 1, "{version}");
        let planned = home.split("Planned</h3>").nth(1).unwrap_or_default();
        assert_eq!(planned.contains(sitemap), !is_out, "{version}");
        assert_eq!(app.get("/download").await.text().contains(sitemap), is_out, "{version}");
    }
}

/// From 0.6.0 on, the same goes for plugins.
#[laravel::test]
async fn plugins_are_in_the_test_version_from_0_6_0_on(app: Application) {
    drop(app);
    for (version, is_out) in [("0.5.0", false), ("0.6.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        let page = app.get("/plugins").await.text();
        assert_eq!(
            page.contains("Email and Forms come with the test version"),
            is_out,
            "{version}"
        );
        assert_eq!(page.contains("state-now"), !is_out, "{version}");
        let home = app.get("/").await.text();
        assert_eq!(
            home.contains("Each plugin runs in its own sandbox"),
            is_out,
            "{version}"
        );
        let planned = home.split("Being built now</h3>").nth(1).unwrap_or_default();
        assert_eq!(
            planned.contains("Plugins, each in its own sandbox"),
            !is_out,
            "{version}"
        );
        let download = app.get("/download").await.text();
        assert_eq!(download.contains("Emails from your site"), !is_out, "{version}");
        assert_eq!(app.get("/guide/plugins").await.status() == 200, is_out, "{version}");
    }
}

/// From 0.9.0 on, there is a shop, and nobody is told that it takes real cards.
#[laravel::test]
async fn the_shop_is_in_the_test_version_from_0_9_0_on(app: Application) {
    drop(app);
    for (version, is_out) in [("0.8.0", false), ("0.9.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        for (page, before, after) in [
            (
                "/plugins",
                "Email and Forms come with the test version",
                "Email, Forms and a shop come with the test version",
            ),
            (
                "/plugins",
                "The other two are planned",
                "cards can only be tried with Stripe’s test keys",
            ),
            (
                "/why",
                "nothing to sell with yet",
                "Cards can only be tried with Stripe’s test keys",
            ),
            (
                "/",
                "with emails and forms among them",
                "with emails, forms and a shop among them",
            ),
            (
                "/download",
                "with emails and forms among them",
                "with emails, forms and a shop among them",
            ),
        ] {
            let text = app.get(page).await.text();
            assert_eq!(text.contains(before), !is_out, "{version} {page}");
            assert_eq!(text.contains(after), is_out, "{version} {page}");
        }
        let said = app.get("/llms.txt").await.text();
        assert_eq!(said.contains("A shop as a plugin"), is_out, "{version}");
    }
}

/// From 0.7.0 on, people can make content types whose fields visitors see.
#[laravel::test]
async fn content_types_are_in_the_test_version_from_0_7_0_on(app: Application) {
    drop(app);
    for (version, is_out) in [("0.6.0", false), ("0.7.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        let home = app.get("/").await.text();
        assert_eq!(home.contains("drag the fields into a form"), is_out, "{version}");
        assert_eq!(
            home.contains("visitors don’t see their fields yet"),
            !is_out,
            "{version}"
        );
        assert_eq!(
            app.get("/guide/content-types").await.status() == 200,
            is_out,
            "{version}"
        );
        let said = app.get("/llms.txt").await.text();
        assert_eq!(
            said.contains("made by dragging fields into a form"),
            is_out,
            "{version}"
        );
    }
}

/// From 0.10.0 on, a site has fonts and CSS of its own.
#[laravel::test]
async fn css_and_fonts_are_in_the_test_version_from_0_10_0_on(app: Application) {
    drop(app);
    for (version, is_out) in [("0.9.0", false), ("0.10.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        assert_eq!(
            app.get("/guide/css-and-fonts").await.status() == 200,
            is_out,
            "{version}"
        );
        let said = app.get("/guide/ai-tools").await.text();
        assert_eq!(said.contains("/guide/css-and-fonts"), is_out, "{version}");
        for (address, words) in [
            ("/", "Your own fonts, your own CSS"),
            ("/download", "Your own fonts and your own CSS"),
            ("/website-builder", "<dt>Your own CSS</dt>"),
            ("/llms.txt", "Fonts and CSS of your own"),
        ] {
            let said = app.get(address).await.text();
            assert_eq!(said.contains(words), is_out, "{version} {address}");
        }
    }
}

/// From 0.8.0 on, what is on a page can move.
#[laravel::test]
async fn motion_is_in_the_test_version_from_0_8_0_on(app: Application) {
    drop(app);
    for (version, is_out) in [("0.7.0", false), ("0.8.0", true)] {
        let mut settings = SETTINGS;
        settings[1].1 = version;
        let app = with(&settings);
        for (address, words) in [
            ("/", "Motion on your pages"),
            ("/llms.txt", "Motion in the website builder"),
        ] {
            let said = app.get(address).await.text();
            assert_eq!(said.contains(words), is_out, "{version} {address}");
        }
        assert_eq!(app.get("/guide/motion").await.status() == 200, is_out, "{version}");
    }
}
