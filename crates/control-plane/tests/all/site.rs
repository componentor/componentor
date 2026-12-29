use laravel::testing::prelude::*;

#[laravel::test]
async fn the_health_check_answers(app: Application) {
    app.get("/up").await.assert_ok();
}

#[laravel::test]
async fn both_pages_are_complete_for_search_engines_and_set_no_cookies(app: Application) {
    for (path, canonical, heading) in [
        ("/", "https://componentor.com/", "built <span class=\"pick\">for AI"),
        ("/download", "https://componentor.com/download", "Nothing to</span>"),
    ] {
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", "text/html")
            .assert_header_contains("content-security-policy", "default-src 'none'")
            .assert_header_missing("set-cookie")
            .assert_see(heading)
            .assert_see(&format!(r#"<link rel="canonical" href="{canonical}">"#))
            .assert_see(r#"<meta name="description""#)
            .assert_see(r#"content="https://componentor.com/social.png""#)
            .assert_see("application/ld+json")
            .assert_see(r#"From Norway, for the open web. <span>Siglar Development AS, org. no. 912&nbsp;000&nbsp;621. <a href="mailto:post@siglar.no">post@siglar.no</a>"#)
            .assert_see(r#"<a class="button button-solid" href="/download""#)
            .assert_dont_see("noindex")
            // Without a provider nobody can sign in, so nothing leads there.
            .assert_dont_see(r#"href="/sign-in""#)
            // The policy blocks inline styles, so markup must not rely on them.
            .assert_dont_see(" style=");
    }
}

fn with_analytics() -> Application {
    app::testing::configure()
        .with_env("GOOGLE_ANALYTICS_ID", "G-TEST123456")
        .create()
}

#[laravel::test(app = with_analytics)]
async fn the_pages_ask_before_analytics_and_never_load_it_themselves(app: Application) {
    for path in ["/", "/download", "/ai", "/no-such-page"] {
        app.get(path)
            .await
            .assert_header_contains(
                "content-security-policy",
                "script-src 'self' https://www.googletagmanager.com;",
            )
            .assert_see(r#"data-ga-id="G-TEST123456""#)
            .assert_see(r#"id="cookies" aria-label="Cookies" tabindex="-1" hidden"#)
            .assert_see(r#"data-answer="yes">Accept"#)
            .assert_see(r#"data-answer="no">Decline"#)
            .assert_see("data-cookie-settings")
            .assert_dont_see("googletagmanager.com");
    }
}

/// Whoever runs this app without the setting must not report to our Google Analytics, or to anybody's.
#[laravel::test]
async fn without_an_id_there_is_no_analytics_no_question_and_no_way_to_google(app: Application) {
    for path in ["/", "/download", "/ai", "/no-such-page"] {
        let page = app.get(path).await;
        let policy = page.header("content-security-policy").unwrap_or_default().to_owned();
        assert!(policy.starts_with("default-src 'none'"), "{policy}");
        assert!(!policy.contains("http"), "{policy}");
        let html = page.text().to_lowercase();
        for never in [
            "ga.js",
            "ga-id",
            "gtag",
            "googletagmanager",
            "google analytics",
            "cookie",
        ] {
            assert!(!html.contains(never), "{path} has {never}");
        }
    }
}

#[test]
#[should_panic(expected = "`GOOGLE_ANALYTICS_ID` is set to `UA-12345-6`, which is invalid")]
fn an_analytics_id_that_cannot_be_right_stops_the_app() {
    app::testing::configure()
        .with_env("GOOGLE_ANALYTICS_ID", "UA-12345-6")
        .create();
}

#[laravel::test]
async fn the_policy_allows_no_inline_code(app: Application) {
    let page = app.get("/").await;
    let policy = page.header("content-security-policy").unwrap_or_default().to_owned();
    assert!(!policy.contains("unsafe"), "{policy}");
}

/// Nothing planned may look finished: before there is something to download, the only thing marked as in use is the
/// connection itself.
#[laravel::test]
async fn the_page_says_which_security_is_in_use_and_which_is_planned(app: Application) {
    let page = app.get("/").await.text();
    assert_eq!(page.matches("In use on this site").count(), 1);
    let (_, section) = page
        .split_once(r#"id="security""#)
        .expect("the page has a security section");
    let (section, _) = section.split_once("</section>").expect("the section ends");
    let (connection, plans) = section.split_once("<dl").expect("the plans follow the connection");
    assert!(connection.contains("In use on this site"));
    assert_eq!(plans.matches("<dt>").count(), plans.matches("Planned</p>").count());
}

/// Browsers remember this header for a year, so it must never reach a local site.
#[laravel::test]
async fn browsers_are_told_to_keep_to_https_only_in_production(local: Application) {
    const HEADER: &str = "strict-transport-security";
    local.get("/").await.assert_header_missing(HEADER);

    let with = |env, url| {
        app::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("APP_ENV", env), ("APP_URL", url), ("APP_DEBUG", "false")])
            .create()
    };
    let live = with("production", "https://componentor.com");
    for path in ["/", "/download", "/ai", "/site.css", "/no-such-page"] {
        let response = live.get(path).header("host", "componentor.com").await;
        response.assert_header(HEADER, "max-age=31536000");
    }
    for (env, url) in [
        ("production", "http://componentor.com"),
        ("local", "https://componentor.com"),
    ] {
        with(env, url)
            .get("/")
            .header("host", "componentor.com")
            .await
            .assert_ok()
            .assert_header_missing(HEADER);
    }
}

#[laravel::test]
async fn the_site_files_are_served_with_their_types(app: Application) {
    for (path, content_type) in [
        ("/enter.js", "text/javascript"),
        ("/ga.js", "text/javascript"),
        ("/site.js", "text/javascript"),
        ("/site.css", "text/css"),
        ("/fonts/instrument-sans.woff2", "font/woff2"),
        ("/favicon.svg", "image/svg+xml"),
        ("/social.png", "image/png"),
    ] {
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", content_type);
    }
    app.get("/robots.txt")
        .await
        .assert_ok()
        .assert_see("Sitemap: https://componentor.com/sitemap.xml");
    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_see("<loc>https://componentor.com/</loc>")
        .assert_see("<loc>https://componentor.com/download</loc>");
    app.get("/llms.txt").await.assert_ok().assert_see("early alpha");
}

#[laravel::test]
async fn unknown_paths_are_a_real_404_that_search_engines_skip(app: Application) {
    app.get("/no-such-page")
        .await
        .assert_status(404)
        .assert_see("noindex")
        .assert_dont_see("canonical");
}

/// Laravel serves whatever is in `public/` when no route matches. Every file must have our route
/// instead, which carries its cache rules and works without the folder.
#[laravel::test]
async fn every_public_file_goes_through_our_handler(app: Application) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let address = format!("/{}", path.strip_prefix(&root).unwrap().display());
                app.get(&address)
                    .await
                    .assert_ok()
                    .assert_header_contains("cache-control", "public, max-age=");
            }
        }
    }
}
