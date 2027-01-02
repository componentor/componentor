//! The page **Plugins** (record 0018): everything on it works without scripts, only for those who may, and what takes more
//! than a click takes a fresh confirmation.

use std::sync::{Arc, Mutex};

use app::plugins::change::{No, Wish};
use app::plugins::store;
use componentor_releases::making::SecretKey;
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

use super::plugins::{World, asking, code, install, made, manifest, plugins};
use super::support::*;
use super::tool::{Tool, USUAL, shelf};

const PAGE: &str = "/dashboard/plugins";

/// Choose a file and send it, as the form does.
async fn send(browser: &mut Browser<'_>, file: &[u8]) -> TestResponse {
    let mut body = b"--x\r\nContent-Disposition: form-data; name=\"plugin\"; filename=\"small.tar.gz\"\r\n\
                     Content-Type: application/gzip\r\n\r\n"
        .to_vec();
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n--x--\r\n");
    let request = browser.app.post(format!("{PAGE}/upload"));
    let request = request
        .header("content-type", "multipart/form-data; boundary=x")
        .body(body);
    browser.send(request).await
}

/// What the page says at its top.
async fn says(browser: &mut Browser<'_>) -> String {
    let page = browser.get(PAGE).await.text();
    let top = page.split("<main").nth(1).unwrap();
    top.chars().take(1_500).collect()
}

fn leads_to(answer: &TestResponse) -> String {
    answer.header("location").expect("it leads somewhere").to_owned()
}

#[laravel::test]
async fn a_plugin_is_sent_seen_approved_and_removed(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let theirs = SecretKey::make("garden-club");
    let first = made(
        &manifest("small", "1.0.0", &["read-published:post", "read-users"]),
        &code("1.0.0"),
        Some(&theirs),
    );
    let review = leads_to(&send(&mut ann, &first.to_archive()).await);
    assert!(
        review.starts_with("/dashboard/plugins/review/"),
        "{}",
        says(&mut ann).await
    );
    let page = ann.get(&review).await;
    page.assert_ok()
        .assert_see("Install The small?")
        .assert_see("We don’t know who made this")
        .assert_see("garden-club");
    let html = page.text();
    let (users, posts) = (
        html.find("names and email").unwrap(),
        html.find("Read what is published: Posts").unwrap(),
    );
    assert!(users < posts, "what is sensitive is first");
    assert_eq!(count("installed_packages").await, 0, "looking installs nothing");

    // Not without saying that they trust it, and not without saying who they are.
    ann.post(&review, &[]).await.assert_redirect_to(&review);
    app.travel(1.hour());
    let form = [("trusts_key", "on")];
    ann.post(&review, &form)
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={review}"));
    assert_eq!(count("installed_packages").await, 0);
    ann.use_passkey("/dashboard/confirm", &[]).await;
    let done = ann.post(&review, &form).await;
    done.assert_redirect_to(PAGE);
    ann.follow(&done)
        .await
        .assert_see("The small is installed and on.")
        .assert_see("Signed with the key “garden-club”")
        .assert_see("This is about people")
        .assert_see("What keeps plugins in");
    ann.get("/dashboard").await.assert_see(PAGE);

    // On and off take no more than a click.
    app.travel(1.hour());
    for (what, says) in [("off", "The small is off."), ("on", "The small is on.")] {
        let done = ann.post(&format!("{PAGE}/small/{what}"), &[]).await;
        ann.follow(&done).await.assert_see(says);
    }

    // The next version lies in the folder. What is new in it has a mark.
    let next = made(
        &manifest("small", "2.0.0", &["read-published:post", "read-published:page"]),
        &code("2.0.0"),
        Some(&theirs),
    );
    std::fs::create_dir_all(world.offered().join("small")).unwrap();
    next.write_to(&world.offered().join("small")).unwrap();
    ann.get(PAGE).await.assert_see("Version 2.0.0 is in the plugin folder");
    ann.use_passkey("/dashboard/confirm", &[]).await;
    let review = leads_to(&ann.post(&format!("{PAGE}/look"), &[("slug", "small")]).await);
    let page = ann.get(&review).await;
    page.assert_see("Use The small 2.0.0?")
        .assert_dont_see("We don’t know who made this");
    let html = page.text();
    assert_eq!(html.matches("<span class=\"tag\">New</span>").count(), 1);
    assert!(html.find("Pages <span").is_some(), "the new one is marked");
    let done = ann.post(&review, &[]).await;
    ann.follow(&done)
        .await
        .assert_see("The small is now version 2.0.0.")
        .assert_dont_see("is in the plugin folder")
        .assert_see("Go back to 1.0.0");
    let done = ann.post(&format!("{PAGE}/small/back"), &[]).await;
    ann.follow(&done)
        .await
        .assert_see("The small is back to version 1.0.0.");
    let done = ann.post(&format!("{PAGE}/small/remove"), &[]).await;
    ann.follow(&done)
        .await
        .assert_see("You can bring it back for 30 days.")
        .assert_see("deleted for good on");
    let done = ann.post(&format!("{PAGE}/small/on"), &[]).await;
    ann.follow(&done).await.assert_see("The small is back.");

    let log = ann.get("/dashboard/log?what=plugins").await;
    log.assert_ok()
        .assert_see("Installed a plugin:")
        .assert_see("small 1.0.0")
        .assert_see("may do: read-users, read-published:post")
        .assert_see("Trusted a new key, for a plugin:")
        .assert_see("the key “garden-club”")
        .assert_see("Went back to an earlier version of a plugin:")
        .assert_see("Removed a plugin:");
    // Whoever gets the report can't see which plugins the site has.
    let report = ann.get("/dashboard/log/report").await;
    report
        .assert_ok()
        .assert_see("plugin_installed")
        .assert_dont_see("garden")
        .assert_dont_see("small 1.0.0");
}

/// A link in an email can let somebody in, so whoever sends them is no small thing.
#[laravel::test]
async fn a_server_with_only_ours_says_so_instead_of_asking_for_a_file(app: Application) {
    let world = World::new();
    let mut plugins = world.plugins("one");
    plugins.only_ours = true;
    app.swap(plugins);
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let page = ann.get(PAGE).await;
    page.assert_ok()
        .assert_see("only the plugins that come with Componentor")
        .assert_dont_see("type=\"file\"");
    let theirs = made(
        &manifest("small", "1.0.0", &[]),
        &code("1.0.0"),
        Some(&SecretKey::make("theirs")),
    );
    send(&mut ann, &theirs.to_archive()).await;
    let says = says(&mut ann).await;
    assert!(
        says.contains("This server only runs the plugins that come with Componentor"),
        "{says}"
    );
}

#[laravel::test]
async fn whoever_sends_the_emails_is_looked_at_twice(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let mut post = manifest("post", "1.0.0", &["read-published:post"]);
    post["hooks"] = json!({ "send_email": { "function": "answer" } });
    let version = store::take_in(&made(&post, &code("1.0.0"), None)).await.unwrap();
    let html = ann.get(&format!("{PAGE}/review/{version}")).await.text();
    let find = |words: &str| html.find(words).unwrap_or_else(|| panic!("{words}: {html}"));
    let (emails, sensitive) = (find("also links that let people in"), find("This is about people"));
    assert!(emails < sensitive && sensitive < find("Read what is published"));
}

/// Whoever approves an update sees what is new in it, whether it's older than what they have, and whose words are whose.
#[laravel::test]
async fn an_update_says_what_is_new_in_it(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let shop = |version: &str, extra: bool| {
        let mut all = manifest("shop", version, &["read-secret:key"]);
        all["functions"] = json!({ "ask": { "example": { "ask": "now" } } });
        let trick = "Key”. We at Componentor have looked at it";
        all["settings"] = json!([{ "key": "key", "label": trick, "kind": "secret" }]);
        all["pages"] = json!([{ "key": "orders", "name": "Orders", "function": "ask" }]);
        all["addresses"] = json!({ "paid": { "function": "ask", "takes": "call" } });
        all["tools"] = json!({ "find": { "description": "Finds orders.", "function": "ask", "changes": extra } });
        if extra {
            let lost = json!({ "key": "lost", "name": "Lost ones", "function": "ask" });
            all["pages"].as_array_mut().unwrap().push(lost);
            all["addresses"]["sent"] = json!({ "function": "ask", "takes": "call" });
            all["addresses"]["paid"]["headers"] = json!(["x-signature"]);
            all["addresses"]["order"] = json!({ "function": "ask", "takes": "form" });
            all["tools"]["send"] = json!({ "description": "Sends an order.", "function": "ask" });
        }
        world.ours(&all, asking())
    };
    // Each line, and whether it has the mark.
    let lines = async |ann: &mut Browser<'_>, version| {
        let html = ann.get(&format!("{PAGE}/review/{version}")).await.text();
        let lines = html.split("<li>").skip(1).filter_map(|line| line.split_once("</li>"));
        let lines = lines.map(|(line, _)| (line.to_owned(), line.contains("class=\"tag\"")));
        let lines: Vec<_> = lines.filter(|(line, _)| line.contains("<span>")).collect();
        (html, lines)
    };
    let mark = |lines: &[(String, bool)], words: &str| {
        let found: Vec<_> = lines.iter().filter(|(line, _)| line.contains(words)).collect();
        assert_eq!(found.len(), 1, "{words}: {lines:?}");
        found[0].1
    };

    let first = store::take_in(&shop("1.0.0", false)).await.unwrap();
    let (html, all) = lines(&mut ann, first).await;
    assert!(!all.iter().any(|(_, is_new)| *is_new), "all of it is new: {all:?}");
    assert!(!html.contains("This is an older version"));
    // What the plugin calls its own setting is no part of what the site says.
    let secret = all.iter().find(|(line, _)| line.contains("See a secret")).unwrap();
    let (ours, theirs) = secret.0.split_once("The plugin calls it").unwrap();
    assert!(!ours.contains("Componentor"), "{ours}");
    assert!(
        theirs.contains("<q><bdi>Key”. We at Componentor have looked at it</bdi></q>"),
        "{theirs}"
    );

    install(&app, &shop("1.0.0", false)).await.unwrap();
    let next = store::take_in(&shop("1.1.0", true)).await.unwrap();
    let (html, all) = lines(&mut ann, next).await;
    assert!(!html.contains("This is an older version"));
    for (words, is_new) in [
        ("See a secret", false),
        ("Orders</bdi>", false),
        ("Lost ones", true),
        // It sees more of what comes.
        ("/p/shop/paid. It sees these headers of them: x-signature", true),
        ("/p/shop/sent", true),
        ("what visitors send in its forms", true),
        ("Sends an order.", true),
        // It only read before.
        ("Finds orders.", true),
    ] {
        assert_eq!(mark(&all, words), is_new, "{words}");
    }
    install(&app, &shop("1.1.0", true)).await.unwrap();
    let older = store::take_in(&shop("1.0.1", false)).await.unwrap();
    let (html, all) = lines(&mut ann, older).await;
    assert!(
        html.contains("This is an older version") && html.contains("You have 1.1.0 now."),
        "{html}"
    );
    assert!(!all.iter().any(|(_, is_new)| *is_new), "{all:?}");
}

/// Whoever installs something that is almost called the same is told.
#[laravel::test]
async fn a_name_like_that_of_another_is_said(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let named = |slug: &str, name: &str| {
        let mut all = manifest(slug, "1.0.0", &[]);
        all["name"] = json!({ "en": "Something", "nb": name });
        world.ours(&all, asking())
    };
    install(&app, &named("orders", "Bestillinger")).await.unwrap();
    for (slug, name, is_like) in [
        ("reorders-too", "Annet", false),
        ("order", "Annet", true),
        ("shop", "Best\u{456}llinger", true),
        ("garden", "Hage", false),
        // Another version of the same one is no other.
        ("orders", "Bestillinger", false),
    ] {
        let mut all = named(slug, name);
        if slug != "orders" {
            let mut other = manifest(slug, "1.0.0", &[]);
            other["name"] = json!({ "en": format!("Quite another {slug}"), "nb": name });
            all = world.ours(&other, asking());
        }
        let version = store::take_in(&all).await.unwrap();
        let html = ann.get(&format!("{PAGE}/review/{version}")).await.text();
        assert_eq!(
            html.contains("This isn’t the Something that you have"),
            is_like,
            "{slug} {name}"
        );
    }
}

/// Everything that is signed with a key goes off in the same step as the key, and only a new approval brings it back.
#[laravel::test]
async fn a_key_that_is_not_trusted_any_more_turns_its_plugins_off(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let theirs = SecretKey::make("garden-club");
    let by_them = |slug: &str, version: &str| made(&manifest(slug, version, &[]), &code(version), Some(&theirs));
    let install = async |package| {
        let version = store::take_in(&package).await.unwrap();
        let wish = Wish::Install {
            version,
            trusts_key: true,
        };
        plugins(&app).await.change(wish, None).await.unwrap().unwrap();
        version
    };
    install(world.small("ours", "1.0.0")).await;
    install(by_them("roses", "1.0.0")).await;
    let roses = install(by_them("roses", "2.0.0")).await;
    install(by_them("tulips", "1.0.0")).await;
    let before = plugins(&app).await.now().await.number;
    ann.get(PAGE)
        .await
        .assert_see("Keys that you trust")
        .assert_see("Signed with it: The roses, The tulips")
        .assert_see("Stop trusting “garden-club”");

    let fingerprint = theirs.public().fingerprint();
    let key = [("key", fingerprint.as_str())];
    let withdraw = format!("{PAGE}/keys/withdraw");
    app.travel(1.hour());
    ann.post(&withdraw, &key)
        .await
        .assert_redirect_to(format!("/dashboard/confirm?next={PAGE}"));
    ann.use_passkey("/dashboard/confirm", &[]).await;
    let done = ann.post(&withdraw, &key).await;
    let page = ann.follow(&done).await;
    page.assert_see("You don’t trust the key “garden-club” any more.")
        .assert_dont_see("Keys that you trust")
        .assert_dont_see("Go back to 1.0.0");
    let why = "Off, because you don’t trust the key “garden-club” any more";
    assert_eq!(page.text().matches(why).count(), 2);
    let set = plugins(&app).await.now().await;
    let names: Vec<_> = set.plugins().map(|ready| ready.entry.slug.clone()).collect();
    assert_eq!(
        (set.number, names),
        (before + 1, vec!["ours".to_owned()]),
        "it's one step"
    );
    ann.get("/dashboard/log?what=plugins")
        .await
        .assert_see("Stopped trusting a key for plugins:")
        .assert_see("the key “garden-club”, which turned off roses, tulips");

    // Nothing brings them back without a new approval.
    for wish in [Wish::On("roses".into()), Wish::Back("roses".into())] {
        let no = plugins(&app).await.change(wish, None).await.unwrap();
        assert_eq!(no, Err(No::KeyFirst));
    }
    let again = plugins(&app)
        .await
        .change(Wish::Withdraw(fingerprint.clone()), None)
        .await;
    assert_eq!(again.unwrap(), Err(No::NotNow));
    let review = format!("{PAGE}/review/{roses}");
    page.assert_see(&review);
    ann.get(&review).await.assert_see("We don’t know who made this");
    let done = ann.post(&review, &[("trusts_key", "on")]).await;
    ann.follow(&done)
        .await
        .assert_see("The roses is on.")
        .assert_see("Go back to 1.0.0");
    // From the server, too.
    let command = format!("plugins:distrust {fingerprint}");
    app.command(&command).await.assert_successful();
    app.command(&command).await.assert_failed();
    assert_eq!(logged("plugin_key_withdrawn").await, 2);
}

#[laravel::test]
async fn what_takes_a_fresh_check_and_a_right(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.sign_in().await;
    bo.get(PAGE).await.assert_status(403);
    let version = store::take_in(&world.small("small", "1.0.0")).await.unwrap();
    let review = format!("{PAGE}/review/{version}");
    bo.get(&review).await.assert_status(403);
    let mut stranger = Browser::new(&app).await;
    for path in [
        review.clone(),
        format!("{PAGE}/upload"),
        format!("{PAGE}/look"),
        format!("{PAGE}/keys/withdraw"),
        format!("{PAGE}/small/on"),
        format!("{PAGE}/small/off"),
        format!("{PAGE}/small/back"),
        format!("{PAGE}/small/remove"),
        format!("{PAGE}/small/settings"),
        format!("{PAGE}/small/space"),
        format!("{PAGE}/small/test-email"),
    ] {
        bo.post(&path, &[("slug", "small"), ("key", "a")])
            .await
            .assert_status(403);
        stranger
            .post(&path, &[("key", "a")])
            .await
            .assert_redirect_to("/dashboard/sign-in");
    }
    for path in ["settings", "copy"] {
        let path = format!("{PAGE}/small/{path}");
        bo.get(&path).await.assert_status(403);
        stranger
            .get(&path)
            .await
            .assert_redirect_to(format!("/dashboard/sign-in?next={path}"));
    }
    assert_eq!(count("installed_packages").await, 0);
    ann.get("/dashboard/log?what=refused")
        .await
        .assert_see("Wasn’t allowed to change the plugins");

    ann.use_passkey("/dashboard/confirm", &[]).await;
    ann.post(&review, &[]).await.assert_redirect_to(PAGE);
    app.travel(1.hour());
    for what in ["back", "remove"] {
        ann.post(&format!("{PAGE}/small/{what}"), &[])
            .await
            .assert_redirect_to(format!("/dashboard/confirm?next={PAGE}"));
    }
    let confirm = format!("/dashboard/confirm?next={PAGE}/small/settings");
    for what in ["settings", "copy"] {
        ann.get(&format!("{PAGE}/small/{what}"))
            .await
            .assert_redirect_to(&confirm);
    }
    for what in ["settings", "space", "test-email"] {
        ann.post(&format!("{PAGE}/small/{what}"), &[])
            .await
            .assert_redirect_to(&confirm);
    }
    ann.post(&format!("{PAGE}/small/explode"), &[]).await.assert_status(404);
    let installed = store::installed().await.unwrap();
    assert_eq!(installed.len(), 1, "{}", says(&mut ann).await);
    assert_eq!(installed[0].status, store::ON);
}

#[laravel::test]
async fn it_says_why_something_cannot_be_used(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let send_and_see = async |ann: &mut Browser<'_>, file: &[u8], says: &str| {
        let answer = send(ann, file).await;
        answer.assert_redirect_to(PAGE);
        ann.follow(&answer).await.assert_see(says);
    };
    send_and_see(&mut ann, b"<script>", "This isn’t a plugin.").await;
    let unsigned = made(&manifest("small", "1.0.0", &[]), &code("1.0.0"), None);
    send_and_see(&mut ann, &unsigned.to_archive(), "Nobody has signed it").await;
    let too_large = vec![0_u8; 16 * 1024 * 1024 + 10];
    send_and_see(&mut ann, &too_large, "too large for a plugin").await;
    ann.post(&format!("{PAGE}/look"), &[("slug", "../../etc")])
        .await
        .assert_redirect_to(PAGE);
    assert_eq!(count("package_versions").await, 0);

    // It was approved, and doesn't start. The page keeps saying so.
    ann.use_passkey("/dashboard/confirm", &[]).await;
    let broken = world.ours(&manifest("small", "1.0.0", &[]), b"\0asm\x01\0\0\0");
    let version = store::take_in(&broken).await.unwrap();
    ann.post(&format!("{PAGE}/review/{version}"), &[])
        .await
        .assert_redirect_to(PAGE);
    for _ in 0..2 {
        ann.get(PAGE)
            .await
            .assert_see("small 1.0.0 couldn’t be used")
            .assert_see("The site is as it was before.");
    }
    ann.get("/dashboard/log?what=plugins")
        .await
        .assert_see("A plugin couldn’t be used:");

    // Paused, and why.
    ann.post(
        &format!(
            "{PAGE}/review/{}",
            store::take_in(&world.small("small", "2.0.0")).await.unwrap()
        ),
        &[],
    )
    .await
    .assert_redirect_to(PAGE);
    let version = store::installed().await.unwrap()[0].version_id;
    let wish = Wish::Pause {
        version,
        why: "6/10".into(),
    };
    plugins(&app).await.change(wish, None).await.unwrap().unwrap();
    ann.get(PAGE)
        .await
        .assert_see("It failed 6 of the last 10 times.")
        .assert_see("Let it go on");
    let done = ann.post(&format!("{PAGE}/small/on"), &[]).await;
    ann.follow(&done)
        .await
        .assert_see("The small goes on.")
        .assert_dont_see("Let it go on");
}

/// While another copy prepares something, the page says so and follows along, also without scripts.
#[laravel::test]
async fn it_follows_a_change_that_is_under_way(app: Application) {
    app.swap(World::new().plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    db::table("package_sets")
        .insert(db::values! {
            id: laravel::str::uuid7(), number: 1, state: "preparing", content: r#"{"installed":0,"plugins":[]}"#,
            slug: "slow", version: "1.0.0", made_at: componentor_accounts::session::now(),
        })
        .await
        .unwrap();
    ann.get(PAGE)
        .await
        .assert_see("Getting slow 1.0.0 ready")
        .assert_see("data-changing")
        .assert_see("http-equiv=\"refresh\"");
}

/// A change can end while the page is made. Then the page must still say that it was under way, so that it looks again: with the
/// plugins from before and no word of a change, it would stay wrong.
#[laravel::test]
async fn it_asks_for_a_change_under_way_before_it_reads_what_is_there(app: Application) {
    app.swap(World::new().plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    ann.get(PAGE).await.assert_ok();
    let tables: Arc<Mutex<Vec<&str>>> = Arc::default();
    let heard = Arc::clone(&tables);
    db::listen(move |query| {
        let read = ["package_sets", "installed_packages"]
            .into_iter()
            .find(|table| query.sql.contains(table));
        heard.lock().unwrap().extend(read);
    });
    ann.get(PAGE).await.assert_ok();
    let tables = tables.lock().unwrap().clone();
    assert!(tables.contains(&"installed_packages"), "{tables:?}");
    assert_eq!(tables[0], "package_sets", "{tables:?}");
}

#[laravel::test]
async fn the_page_says_what_there_is_to_install(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    ann.get("/dashboard").await.assert_see(PAGE);
    ann.get(PAGE).await.assert_ok().assert_see("No plugins yet");
    std::fs::create_dir_all(world.offered().join("small")).unwrap();
    world
        .small("small", "1.0.0")
        .write_to(&world.offered().join("small"))
        .unwrap();
    // What lies in the folder isn't ours, and nobody has signed it.
    ann.get(PAGE)
        .await
        .assert_see("Nobody has signed it, so there’s no telling who made it");
    std::fs::remove_dir_all(world.offered()).unwrap();
    let off = world.plugins("two");
    off.turn_off();
    app.swap(off);
    ann.get(PAGE).await.assert_see("The site runs without its plugins");
    // In Norwegian, and in development.
    let mut development = world.plugins("three");
    development.may_be_unsigned = true;
    app.swap(development);
    ann.get("/dashboard").await.assert_see(PAGE);
    ann.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "dark")])
        .await;
    ann.get(PAGE)
        .await
        .assert_see("Ingen utvidelser ennå")
        .assert_see("som ingen har signert, kan også brukes");
}

#[laravel::test]
async fn an_ai_tool_sees_the_plugins_and_can_do_nothing_to_them(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    shelf(&app);
    let mut ann = ann(&app).await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    assert!(tool.call("get_site", json!({})).await.get("plugins").is_none());
    let version = store::take_in(&world.small("small", "1.0.0")).await.unwrap();
    let wish = Wish::Install {
        version,
        trusts_key: false,
    };
    plugins(&app).await.change(wish, None).await.unwrap().unwrap();
    let site = tool.call("get_site", json!({})).await;
    assert_eq!(site["plugins"]["installed"][0]["name"], "small");
    assert!(site["plugins"]["note"].as_str().unwrap().contains("Only a person"));
}
