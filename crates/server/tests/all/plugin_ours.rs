//! The plugins that come inside the program (record 0018, Decision 43): they're installed with a click and nobody can pass
//! for them, and an installed one goes along when the program changes, forward and back.

use app::contact::VERSION;
use app::plugins::change::{No, Wish};
use app::plugins::{Inside, store};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Package;
use componentor_releases::making::SecretKey;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, change, code, install, made, manifest, now, plugins};
use super::support::*;

const PAGE: &str = "/dashboard/plugins";

/// The site starts with a program that has these inside it.
async fn starts_with(app: &Application, world: &World, inside: &[&Package]) {
    let mut plugins = world.plugins("one");
    plugins.inside = inside.iter().copied().map(Inside::of).collect();
    app.swap(plugins);
    follow(app).await;
}

async fn follow(app: &Application) {
    let plugins = plugins(app).await;
    plugins.now().await;
    plugins.follow_program().await.unwrap();
}

/// What the site has of a plugin now: its state, its version and the one before.
async fn has(slug: &str) -> (String, String, Option<String>) {
    let all = store::installed().await.unwrap();
    let one = all.into_iter().find(|one| one.slug == slug).unwrap();
    let number = async |id| store::version(id).await.unwrap().map(|version| version.version);
    let before = match one.before_id {
        Some(id) => number(id).await,
        None => None,
    };
    (one.status, number(one.version_id).await.unwrap(), before)
}

fn is(status: &str, version: &str, before: Option<&str>) -> (String, String, Option<String>) {
    (status.to_owned(), version.to_owned(), before.map(str::to_owned))
}

async fn ask(app: &Application, question: Value) -> Value {
    let set = now(app).await;
    let ready = set.plugin("notes").expect("it's on");
    ready.call(None, Purpose::Background, "ask", &question).await.unwrap()
}

fn quiet(version: &str, permissions: &[&str]) -> Value {
    let mut all = manifest("notes", version, permissions);
    all["functions"] = json!({ "ask": { "example": { "ask": "now" } } });
    all
}

/// The same, and it keeps something.
fn notes(version: &str, permissions: &[&str]) -> Value {
    let mut all = quiet(version, permissions);
    all["tables"] = json!({ "notes": { "columns": { "text": { "kind": "text" } } } });
    all
}

fn leads_to(answer: &TestResponse) -> String {
    answer.header("location").expect("it leads somewhere").to_owned()
}

/// Each release changes the number of both, or a site would go on with the old one.
#[laravel::test]
async fn those_in_the_program_have_its_version(app: Application) {
    let world = World::new();
    let mut plugins = world.plugins("one");
    plugins.inside = Inside::of_this_program();
    let all = plugins.all_inside().await.unwrap();
    let all: Vec<_> = all
        .iter()
        .map(|one| (one.slug.as_str(), one.version.to_string()))
        .collect();
    assert_eq!(
        all,
        ["email", "forms", "shop", "stripe"].map(|slug| (slug, VERSION.to_owned()))
    );
    drop(app);
}

/// In a database of its own, because MySQL can't undo that a table was made.
#[laravel::test]
async fn ours_are_installed_from_the_page_and_go_along_with_the_program(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || {
            let world = World::new();
            installed_from_the_page_without_a_file(app, &world).await;
            one_goes_along_with_the_program_and_back(app, &world).await;
        })
        .await;
    })
    .await
}

async fn installed_from_the_page_without_a_file(app: &Application, world: &World) {
    let mut plugins = world.plugins("one");
    plugins.inside = Inside::of_this_program();
    app.swap(plugins);
    follow(app).await;
    let mut ann = ann(app).await;
    ann.sign_in().await;
    ann.get("/dashboard").await.assert_see(PAGE);
    let page = ann.get(PAGE).await;
    page.assert_ok()
        .assert_see("No plugins yet")
        .assert_see("Comes with Componentor")
        .assert_see("Install Email")
        .assert_see("Install Forms")
        .assert_see("Install Shop")
        .assert_see("Install Stripe");
    assert_eq!(
        count("package_versions").await,
        0,
        "looking and starting install nothing"
    );
    for (slug, name) in [("email", "Email"), ("forms", "Forms")] {
        let review = leads_to(
            &ann.post(&format!("{PAGE}/look"), &[("slug", slug), ("ours", "on")])
                .await,
        );
        ann.get(&review)
            .await
            .assert_see(&format!("Install {name}?"))
            .assert_see("Comes with Componentor")
            .assert_dont_see("We don’t know who made this")
            .assert_dont_see("This isn’t the");
        let done = ann.post(&review, &[]).await;
        ann.follow(&done)
            .await
            .assert_see(&format!("{name} is installed and on."))
            .assert_dont_see(&format!("Install {name}<"));
        assert_eq!(has(slug).await, is("on", VERSION, None));
    }
    let set = now(app).await;
    assert!(set.plugins().all(|ready| ready.running().is_some()), "both run");
    let missing = ann
        .post(&format!("{PAGE}/look"), &[("slug", "rake"), ("ours", "on")])
        .await;
    missing.assert_not_found();
}

#[laravel::test]
async fn nobody_else_passes_for_one_of_ours(app: Application) {
    let world = World::new();
    let ours = world.small("email", "1.0.0");
    starts_with(&app, &world, &[&ours]).await;
    let mut ann = ann(&app).await;
    // Somebody whose key is trusted already, with the same name and with one that looks like it.
    let club = SecretKey::make("garden-club");
    let theirs = |slug: &str, version: &str| made(&manifest(slug, version, &[]), &code(version), Some(&club));
    for (package, needs_word) in [(theirs("rake", "1.0.0"), true), (theirs("emails", "1.0.0"), false)] {
        let version = store::take_in(&package).await.unwrap();
        let first = change(
            &app,
            Wish::Install {
                version,
                trusts_key: false,
            },
        )
        .await;
        assert_eq!(first == Err(No::KeyFirst), needs_word, "{first:?}");
        let page = ann.get(&format!("{PAGE}/review/{version}")).await.text();
        assert_eq!(
            page.contains("that comes with Componentor"),
            package.manifest.slug == "emails"
        );
        change(
            &app,
            Wish::Install {
                version,
                trusts_key: true,
            },
        )
        .await
        .unwrap();
    }
    let version = store::take_in(&theirs("email", "9.0.0")).await.unwrap();
    let no = change(
        &app,
        Wish::Install {
            version,
            trusts_key: false,
        },
    )
    .await;
    assert_eq!(no, Err(No::KeyFirst), "the name is ours");
    let review = format!("{PAGE}/review/{version}");
    ann.get(&review)
        .await
        .assert_see("This isn’t the The email that comes with Componentor")
        .assert_see("We don’t know who made this")
        .assert_see("Signed with the key “garden-club”");
    // With ours installed, the page says that this is from somebody else, and nothing takes its place by itself.
    install(&app, &ours).await.unwrap();
    ann.get(&review).await.assert_see("Somebody else made this version");
    let no = change(
        &app,
        Wish::Install {
            version,
            trusts_key: false,
        },
    )
    .await;
    assert_eq!(no, Err(No::KeyFirst));
    // Whoever does want it has it, and ours doesn't push it away when the program changes.
    change(
        &app,
        Wish::Install {
            version,
            trusts_key: true,
        },
    )
    .await
    .unwrap();
    starts_with(&app, &world, &[&world.small("email", "10.0.0")]).await;
    assert_eq!(has("email").await, is("on", "9.0.0", Some("1.0.0")));
    let page = ann.get(PAGE).await;
    page.assert_see("Signed with the key “garden-club”")
        .assert_see("Install The email");
}

async fn one_goes_along_with_the_program_and_back(app: &Application, world: &World) {
    let [old, new] = ["1.0.0", "1.1.0"].map(|version| {
        let mut all = notes(version, &["read-published:post"]);
        if version == "1.1.0" {
            // A program from before can't read this one.
            all["tables"]["notes"]["columns"]["more"] = json!({ "kind": "text" });
        }
        world.ours(&all, asking())
    });
    starts_with(app, world, &[&old]).await;
    install(app, &old).await.unwrap();
    let insert = |text: &str| json!({ "ask": "change", "changes": [{ "insert": { "table": "notes", "set": { "values": { "text": text } } } }] });
    let texts = async || -> Vec<String> {
        let rows = ask(
            app,
            json!({ "ask": "rows", "rows": { "table": "notes", "sort": [["text", false]] } }),
        )
        .await;
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["text"].as_str().unwrap().to_owned()).collect()
    };
    ask(app, insert("a")).await;
    assert_eq!(has("notes").await, is("on", "1.0.0", None));

    starts_with(app, world, &[&new]).await;
    assert_eq!(has("notes").await, is("on", "1.1.0", Some("1.0.0")));
    ask(app, insert("b")).await;
    assert_eq!(texts().await, ["a", "b"]);
    starts_with(app, world, &[&old]).await;
    assert_eq!(has("notes").await, is("on", "1.0.0", Some("1.1.0")));
    ask(app, insert("c")).await;
    assert_eq!(texts().await, ["a", "b", "c"]);

    // Whoever chooses another version than the program's keeps it, until the program is another one.
    starts_with(app, world, &[&new]).await;
    change(app, Wish::Back("notes".into())).await.unwrap();
    starts_with(app, world, &[&new]).await;
    assert_eq!(has("notes").await, is("on", "1.0.0", Some("1.1.0")));
    let newest = world.ours(&notes("1.2.0", &[]), asking());
    starts_with(app, world, &[&newest]).await;
    assert_eq!(has("notes").await, is("on", "1.2.0", Some("1.0.0")));
    assert_eq!(texts().await, ["a", "b", "c"]);

    // What is off stays off, and what is removed stays removed.
    change(app, Wish::Off("notes".into())).await.unwrap();
    starts_with(app, world, &[&new]).await;
    assert_eq!(has("notes").await.0, "off");
    change(app, Wish::Remove("notes".into())).await.unwrap();
    starts_with(app, world, &[&newest]).await;
    assert_eq!(has("notes").await, is("removed", "1.2.0", Some("1.1.0")));
    change(app, Wish::On("notes".into())).await.unwrap();
    assert_eq!(texts().await, ["a", "b", "c"]);
}

#[laravel::test]
async fn what_wants_more_waits_for_an_administrator(app: Application) {
    let world = World::new();
    let old = world.ours(&quiet("1.0.0", &[]), asking());
    let mut adds = quiet("1.1.0", &[]);
    adds["pages"] = json!([{ "key": "all", "name": "All notes", "function": "ask" }]);
    let adds = world.ours(&adds, asking());
    let asks = world.ours(&quiet("1.2.0", &["read-users"]), asking());
    starts_with(&app, &world, &[&old]).await;
    install(&app, &old).await.unwrap();
    let mut ann = ann(&app).await;
    for new in [&adds, &asks] {
        starts_with(&app, &world, &[new]).await;
        assert_eq!(has("notes").await, is("on", "1.0.0", None), "the old one goes on");
        assert!(!ask(&app, json!({ "ask": "now" })).await.is_null(), "it answers");
        let page = ann.get(PAGE).await;
        page.assert_see(&format!(
            "Version {} comes with this version of Componentor",
            new.manifest.version
        ))
        .assert_dont_see("couldn’t be used");
    }
    ann.sign_in().await;
    let form = [("slug", "notes"), ("ours", "on")];
    let review = leads_to(&ann.post(&format!("{PAGE}/look"), &form).await);
    ann.get(&review)
        .await
        .assert_see("Use The notes 1.2.0?")
        .assert_see("<span class=\"tag\">New</span>");
    let done = ann.post(&review, &[]).await;
    ann.follow(&done)
        .await
        .assert_see("The notes is now version 1.2.0.")
        .assert_dont_see("comes with this version of Componentor");
    // Back without being asked: less than it has, or what was approved before.
    starts_with(&app, &world, &[&old]).await;
    assert_eq!(has("notes").await, is("on", "1.0.0", Some("1.2.0")));
    starts_with(&app, &world, &[&asks]).await;
    assert_eq!(has("notes").await, is("on", "1.2.0", Some("1.0.0")));
}

/// One that doesn't work with the new program changes nothing, and the page says so.
#[laravel::test]
async fn one_that_fails_leaves_the_old_one(app: Application) {
    let world = World::new();
    let old = world.small("small", "1.0.0");
    starts_with(&app, &world, &[&old]).await;
    install(&app, &old).await.unwrap();
    let broken = world.ours(&manifest("small", "1.1.0", &[]), b"\0asm\x01\0\0\0");
    starts_with(&app, &world, &[&broken]).await;
    assert_eq!(has("small").await, is("on", "1.0.0", None));
    let tries = count("package_sets").await;
    follow(&app).await;
    assert_eq!(count("package_sets").await, tries, "only the next start tries again");
    let mut ann = ann(&app).await;
    ann.get(PAGE).await.assert_see("small 1.1.0 couldn’t be used");
}
