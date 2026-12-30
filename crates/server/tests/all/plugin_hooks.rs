//! What plugins do at the hooks (record 0018, Decisions 8, 9 and 11 to 17). Each hook that there is comes by here once. The
//! plugin is the one in `crates/plugin-host/tests/plugin`.

use app::changes;
use app::plugins::change::Wish;
use app::plugins::hooks::actions::waiting;
use app::plugins::store;
use componentor_core::content::language::{self, Language};
use componentor_core::content::{FieldGroup, field_group};
use componentor_core::ports::Storage as _;
use componentor_core::schema::{Field, Location};
use componentor_core::{Actor, ActorKind, Kind, Scalar};
use componentor_plugin_sdk::hooks::Hook;
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, manifest, plugins};
use super::support::*;

/// Install a plugin that has these functions at these hooks.
async fn hook(app: &Application, world: &World, slug: &str, hooks: Value) {
    let mut manifest = manifest(slug, "1.0.0", &[]);
    manifest["hooks"] = hooks;
    manifest["functions"] = json!({});
    let version = store::take_in(&world.ours(&manifest, asking())).await.unwrap();
    let wish = Wish::Install {
        version,
        trusts_key: false,
    };
    change(app, wish).await;
}

async fn change(app: &Application, wish: Wish) {
    plugins(app).await.change(wish, None).await.unwrap().unwrap();
}

#[laravel::test]
async fn filters_change_what_visitors_get_and_never_break_it(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let mut preview = String::new();
    for (title, text) in [("Bread", "Rye from here"), ("Cake", "With cream")] {
        let entry = ann.write("post", title, text).await;
        ann.act(&entry, "publish").await;
        preview = format!("/dashboard/entries/{}/preview", entry["id"].as_str().unwrap());
    }
    let before = app.get("/post/bread").await.text();
    // The numbers decide, and not the names.
    hook(
        &app,
        &world,
        "a-last",
        json!({ "the_title": { "function": "title!", "order": 20 } }),
    )
    .await;
    let all = json!({
        "the_title": { "function": "title?", "order": 5 }, "the_excerpt": { "function": "excerpt" },
        "the_content": { "function": "content" }, "document_title": { "function": "tab" },
        "head_tags": { "function": "head" },
    });
    hook(&app, &world, "b-first", all).await;
    let page = app.get("/post/bread").await;
    page.assert_ok()
        .assert_see("<h1>Bread?!</h1>")
        .assert_see("Rye &amp; &lt;b&gt;spelt&lt;/b&gt; from here</p>")
        .assert_see("<meta property=\"og:title\" content=\"Bread?!\">")
        .assert_see("<meta name=\"robots\" content=\"noindex\">")
        .assert_see(r#"<script type="application/ld+json">{"@type":"Bakery","name":"\u003c/script\u003e"}</script>"#)
        .assert_dont_see("og:type");
    let html = page.text();
    let part = |html: &str, from: &str| {
        html.split(from)
            .nth(1)
            .unwrap()
            .split(['<', '"'])
            .next()
            .unwrap()
            .to_owned()
    };
    let tab = part(&html, "<title>");
    assert!(tab.starts_with("Bread?! · ") && tab.ends_with("/post/bread"), "{tab}");
    let description = part(&html, "name=\"description\" content=\"");
    assert!(
        description.ends_with("spelt&lt;/b&gt; from here (post)"),
        "{description}"
    );
    let front = app.get("/").await;
    front
        .assert_see(">Bread?!</a>")
        .assert_see(">Cake?!</a>")
        .assert_see("With cream (post)")
        .assert_see("noindex");

    // One that answers something else than it should. The others go on.
    let bad = json!({
        "the_title": { "function": "one title", "order": 10 }, "head_tags": { "function": "bad head" },
    });
    hook(&app, &world, "c-wrong", bad).await;
    app.get("/")
        .await
        .assert_see(">Bread?!</a>")
        .assert_dont_see("only one")
        .assert_dont_see("stylesheet");
    app.get("/post/bread")
        .await
        .assert_see("<h1>only one!</h1>")
        .assert_see("Bakery");
    // A preview says that it's shown without them.
    ann.sign_in().await;
    let page = ann.get(&preview).await;
    page.assert_see("With cream</p>")
        .assert_see("Your plugins may change this page");
    // Who does what is on the page, in order.
    let html = ann.get("/dashboard/plugins").await.text();
    let order = html
        .split("id=\"order\"")
        .nth(1)
        .unwrap()
        .split("</section>")
        .next()
        .unwrap();
    let titles = order
        .split("Change titles")
        .nth(1)
        .unwrap()
        .split("</ol>")
        .next()
        .unwrap();
    let places: Vec<_> = ["b-first", "c-wrong", "a-last"]
        .map(|name| titles.find(name).unwrap())
        .into();
    assert!(places.is_sorted(), "{titles}");

    // As if nothing had been.
    for slug in ["a-last", "b-first", "c-wrong"] {
        change(&app, Wish::Off(slug.into())).await;
    }
    assert_eq!(app.get("/post/bread").await.text(), before);
}

/// An entry that is published in two languages, with a field that both have. The Norwegian one has a secret in it.
async fn soup(ann: &mut Browser<'_>) -> (Value, Value) {
    let storage = LaravelStore::new();
    let mut builder = changes::by(Actor::system()).unwrap();
    let mut nb = Language::new(changes::new_id().unwrap(), "nb".parse().unwrap(), "Norsk");
    nb.visible = true;
    language::add(&storage, &mut builder, &nb).await.unwrap();
    let mut group = FieldGroup::new(changes::new_id().unwrap(), "season", "Season");
    group.locations = vec![Location::PostType("post".into())];
    let season = json!([{ "name": "season", "type": "text", "label": "Season", "same_in_every_language": true }]);
    group.fields = Field::read_new(&season).unwrap();
    field_group::create(&storage, &mut builder, group).await.unwrap();
    storage.apply(&builder.build()).await.unwrap();

    let soup = ann.write("post", "Soup", "Hot").await;
    let soup = ann.act(&soup, "publish").await;
    let content = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "A secret" } }] });
    let new = json!({ "title": "Suppe", "language": "nb", "translation_of": soup["id"], "content": content });
    let suppe = ann.api("/content/post", new).await;
    (soup, ann.act(&suppe, "publish").await)
}

#[laravel::test]
async fn checks_can_say_no_and_nothing_gets_past_them(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let early = ann.write("post", "Early", "A secret").await;
    let early = ann.act(&early, "publish").await;
    let early = ann.act(&early, "unpublish").await;
    let (soup, suppe) = soup(&mut ann).await;
    let id = early["id"].as_str().unwrap();
    let checks = json!({
        "pre_publish_post": { "function": "no secrets" }, "pre_trash_post": { "function": "keep bread" },
    });
    hook(&app, &world, "guard", checks).await;
    let publish = async |ann: &mut Browser<'_>, entry: &Value| {
        let path = format!("/entries/{}/publish", entry["id"].as_str().unwrap());
        ann.try_api(&path, json!({ "version": entry["version"] })).await
    };
    let (status, said) = publish(&mut ann, &early).await;
    assert_eq!((status, &said["error"]["code"]), (422, &json!("stopped")));
    let why = json!([{ "name": "guard", "why": "“Early” has a secret in it.", "about": null }]);
    assert_eq!(said["error"]["plugins"], why);
    // Undoing brings it back to visitors as well.
    let history = ann.get_api(&format!("/entries/{id}/history")).await;
    let changes = history["changes"].as_array().unwrap();
    let taken_off = changes.iter().find(|change| change["action"] == "unpublish").unwrap();
    let undo = json!({ "change": taken_off["change"] });
    let (status, said) = ann.try_api(&format!("/entries/{id}/undo"), undo).await;
    assert_eq!((status, &said["error"]["code"]), (422, &json!("stopped")), "{said}");
    app.get("/post/early").await.assert_status(404);

    let bread = ann.write("post", "Bread", "Rye").await;
    let bread = ann.act(&bread, "publish").await;
    let trash = format!("/entries/{}/trash", bread["id"].as_str().unwrap());
    let (status, said) = ann.try_api(&trash, json!({})).await;
    assert_eq!(
        (status, &said["error"]["plugins"][0]["why"]),
        (422, &json!("We need bread."))
    );
    app.get("/post/bread").await.assert_ok();
    // The page says it too.
    ann.sign_in().await;
    let path = format!("/dashboard/entries/{id}/publish");
    let answer = ann
        .post(&path, &[("version", early["version"].as_str().unwrap())])
        .await;
    ann.follow(&answer)
        .await
        .assert_see("The plugin “guard” says no: “Early” has a secret in it.");

    // The preview says that visitors may see something else, when there is a plugin that could change it.
    let preview = format!("/dashboard/entries/{id}/preview");
    ann.get(&preview).await.assert_dont_see("may change this page");

    // A field that is the same in every language also changes what is published in the others.
    let at = |entry: &Value, what: &str| format!("/entries/{}{what}", entry["id"].as_str().unwrap());
    let edits = json!([{ "do": "set_field", "field": "season", "value": "winter" }]);
    let edits = json!({ "version": soup["version"], "edits": edits });
    let soup = ann.api(&at(&soup, "/edits"), edits).await["entry"].clone();
    let (status, said) = publish(&mut ann, &soup).await;
    let why = json!([{ "name": "guard", "why": "“Suppe” has a secret in it.", "about": "Suppe" }]);
    assert_eq!((status, &said["error"]["plugins"]), (422, &why), "{said}");
    assert_eq!(ann.get_api(&at(&suppe, "")).await["version"], suppe["version"]);
    let seen = [("version", soup["version"].as_str().unwrap())];
    let answer = ann
        .post(&at(&soup, "/publish").replacen("/", "/dashboard/", 1), &seen)
        .await;
    ann.follow(&answer).await.assert_see("This also changes “Suppe”");

    // One that doesn't answer says no as well, and so does one that is paused.
    let broken = ann.write("post", "Broken", "Nothing").await;
    let (_, said) = publish(&mut ann, &broken).await;
    assert_eq!(
        said["error"]["plugins"],
        json!([{ "name": "guard", "why": null, "about": null }])
    );
    let version = store::installed().await.unwrap()[0].version_id;
    let why = "20".to_owned();
    change(&app, Wish::Pause { version, why }).await;
    let cake = ann.write("post", "Cake", "With cream").await;
    assert_eq!(publish(&mut ann, &cake).await.0, 422);
    ann.get("/dashboard/plugins")
        .await
        .assert_see("nothing can be published until it works again")
        .assert_see("So nothing can go there until");
    change(&app, Wish::Off("guard".into())).await;
    assert_eq!(publish(&mut ann, &cake).await.0, 200);
}

/// Lists that are built, what is around a page, and what search engines hear.
#[laravel::test]
async fn hooks_reach_what_is_built_and_what_search_engines_see(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let rye = ann.write("post", "Rye", "All about it").await;
    let rye = ann.act(&rye, "publish").await;
    let words = json!([
        { "type": "core/heading", "props": { "level": 3 }, "style": { "from": { "text": "{entry.title}" } } },
        { "type": "core/paragraph", "style": { "from": { "text": "{entry.start}" } } },
    ]);
    let list = json!({ "type": "core/entries", "props": { "type": "post" }, "slots": { "default": words } });
    let section = |inside: Value| json!({ "root": [{ "type": "core/section", "slots": { "default": inside } }] });
    let page = json!({ "title": "Bread", "content": section(json!([list])) });
    let page = ann.api("/content/page", page).await;
    ann.act(&page, "publish").await;
    let all = json!({
        "the_title": { "function": "title!" }, "the_excerpt": { "function": "excerpt" },
        "head_tags": { "function": "no head" }, "pre_publish_post": { "function": "always no" },
        "pre_trash_post": { "function": "always no" },
    });
    hook(&app, &world, "all", all).await;
    app.get("/bread")
        .await
        .assert_see(">Rye!</a></h3>")
        .assert_see("All about it (post)")
        .assert_dont_see("og:title");

    // Nobody but the site decides that a page is hidden, and that's said also when a plugin takes everything away.
    let hidden = json!([{ "do": "set_field", "field": "search_hidden", "value": true }]);
    change(&app, Wish::Off("all".into())).await;
    let edits = json!({ "version": rye["version"], "edits": hidden });
    let path = format!("/entries/{}/edits", rye["id"].as_str().unwrap());
    let rye = ann.api(&path, edits).await["entry"].clone();
    ann.act(&rye, "publish").await;
    change(&app, Wish::On("all".into())).await;
    app.get("/post/rye")
        .await
        .assert_see("<h1>Rye!</h1>")
        .assert_header("x-robots-tag", "noindex")
        .assert_see("content=\"noindex\"");

    // One that says no to everything can't keep anybody from the look of the site.
    let words = json!([{ "type": "core/paragraph", "props": { "text": "Open 7 to 16" } }]);
    let footer = json!({ "title": "Ours", "fields": { "part": "footer" }, "content": section(words) });
    let footer = ann.api("/content/_template", footer).await;
    let footer = ann.act(&footer, "publish").await;
    app.get("/bread").await.assert_see("Open 7 to 16");
    let path = format!("/entries/{}/trash", footer["id"].as_str().unwrap());
    ann.api(&path, json!({})).await;
    app.get("/bread").await.assert_dont_see("Open 7 to 16");
}

/// Templates belong to the look of the site, so plugins hear nothing of them.
#[laravel::test]
async fn nobody_is_told_of_templates(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let hooks = json!({ "save_post": { "function": "saved" }, "publish_post": { "function": "published" } });
    hook(&app, &world, "listener", hooks).await;
    let footer = json!({ "title": "Ours", "fields": { "part": "footer" }, "content": { "root": [] } });
    let footer = ann.api("/content/_template", footer).await;
    ann.act(&footer, "publish").await;
    // It would fail for whatever it hears that isn't called so.
    tell(&app).await;
    assert_eq!(waiting().await.unwrap().get("listener"), None);
}

/// Tell the plugin what is new, as the server does every now and then.
async fn tell(app: &Application) {
    let plugins = plugins(app).await;
    let set = plugins.now().await;
    plugins.tell(set.plugin("listener").unwrap()).await.unwrap();
}

/// What the plugin couldn't do yet: the hook, and what it said that it heard.
async fn heard() -> Vec<(String, Value)> {
    let rows: Vec<(String, String)> = db::table("package_late")
        .order_by("number")
        .order_by("hook")
        .select(["hook", "why"])
        .get()
        .await
        .unwrap();
    let read = |(hook, why): (String, String)| (hook, serde_json::from_str(&why[why.find('{').unwrap()..]).unwrap());
    rows.into_iter().map(read).collect()
}

#[laravel::test]
async fn actions_hear_everything_once_it_has_happened(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.write("post", "Before", "Nobody hears of this").await;
    let functions = [
        (Hook::SavePost, "saved"),
        (Hook::PublishPost, "published"),
        (Hook::UnpublishPost, "unpublished"),
        (Hook::TrashedPost, "trashed"),
        (Hook::DeletedPost, "deleted"),
    ];
    let hooks = functions.map(|(hook, function)| (hook.name().to_owned(), json!({ "function": function })));
    hook(&app, &world, "listener", Value::Object(hooks.into_iter().collect())).await;
    tell(&app).await;
    assert_eq!(heard().await, []);

    let bread = ann.write("post", "Bread", "Rye").await;
    let id = bread["id"].as_str().unwrap().to_owned();
    let bread = ann.act(&bread, "publish").await;
    tell(&app).await;
    let first = heard().await;
    let names: Vec<_> = first.iter().map(|(hook, _)| hook.as_str()).collect();
    assert_eq!(names, ["save_post", "publish_post", "save_post"]);
    let (_, published) = &first[1];
    assert_eq!((&published["id"], &published["title"]), (&json!(id), &json!("Bread")));
    assert_eq!(published["entry"]["address"], "/post/bread");
    // Nothing comes twice when nothing is new.
    tell(&app).await;
    assert_eq!(heard().await.len(), 3);

    let bread = ann.act(&bread, "unpublish").await;
    ann.act(&bread, "trash").await;
    let delete = app.delete(format!("/api/v1/entries/{id}")).json(json!({}));
    let deleted = ann.send(delete.header("sec-fetch-site", "same-origin")).await;
    assert!(deleted.status().is_success(), "{deleted:?}");
    tell(&app).await;
    let all = heard().await;
    let names: Vec<_> = all[3..].iter().map(|(hook, _)| hook.as_str()).collect();
    assert_eq!(
        names,
        [
            "save_post",
            "unpublish_post",
            "save_post",
            "trashed_post",
            "deleted_post"
        ]
    );
    let (_, last) = all.last().unwrap();
    assert_eq!(
        (&last["id"], &last["entry"], &last["title"]),
        (&json!(id), &Value::Null, &Value::Null)
    );
    assert_eq!(waiting().await.unwrap()["listener"], all.len());
}

#[laravel::test]
async fn an_action_that_failed_is_tried_again_for_a_day(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    let hooks = json!({ "publish_post": { "function": "published" } });
    hook(&app, &world, "listener", hooks).await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    let cake = ann.write("post", "Cake", "Cream").await;
    ann.act(&cake, "publish").await;
    tell(&app).await;
    let tries = async || -> Vec<i32> {
        db::table("package_late")
            .order_by("number")
            .pluck("tries")
            .await
            .unwrap()
    };
    assert_eq!(tries().await, [1, 1]);
    // Not before it's time.
    tell(&app).await;
    assert_eq!(tries().await, [1, 1]);
    let number = heard().await[0].1["number"].clone();

    // It can do it once the entry is called that. Its own change is nothing that it hears of.
    let mut builder = changes::by(Actor {
        kind: ActorKind::Plugin,
        id: Some("listener".into()),
        acts_for: None,
        tool: None,
    })
    .unwrap()
    .without_field_checks();
    let id = bread["id"].as_str().unwrap().parse().unwrap();
    let before = LaravelStore::new().load(Kind::Post, id).await.unwrap().unwrap();
    let mut after = before.clone();
    after.values.insert("title".into(), Scalar::Text("Heard".into()));
    builder.update(&before, after).unwrap();
    LaravelStore::new().apply(&builder.build()).await.unwrap();
    app.travel(2.minutes());
    tell(&app).await;
    assert_eq!(tries().await, [2]);
    let left = heard().await;
    assert_eq!(left[0].1["title"], "Cake");
    assert!(left[0].1["number"].as_i64() > number.as_i64());

    // While it's paused, it loses nothing.
    let version = store::installed().await.unwrap()[0].version_id;
    let why = "20".to_owned();
    change(&app, Wish::Pause { version, why }).await;
    let pie = ann.write("post", "Pie", "Apples").await;
    ann.act(&pie, "publish").await;
    app.travel(2.days());
    tell(&app).await;
    assert_eq!(tries().await, [2]);
    change(&app, Wish::On("listener".into())).await;
    tell(&app).await;
    // The one from two days ago got its last try, and the new one its first.
    let left = heard().await;
    assert_eq!((left.len(), &left[0].1["title"]), (1, &json!("Pie")));

    // Turned off, it has nothing to come back to.
    change(&app, Wish::Off("listener".into())).await;
    for table in ["package_places", "package_late"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
    change(&app, Wish::On("listener".into())).await;
    tell(&app).await;
    assert_eq!(count("package_late").await, 0);
    let held = db::table("package_places")
        .filter(col("held_by").is_not_null())
        .count()
        .await;
    assert_eq!(held.unwrap(), 0);
}
