//! The screens for posts, pages and other types: the lists, the page where an entry is written, the history, and
//! the first page. What the script on them does is in `tests/browser`.

use app::changes;
use componentor_core::Actor;
use componentor_core::access::roles;
use componentor_core::content::{FieldGroup, field_group};
use componentor_core::ports::Storage;
use componentor_core::record::{Kind, Record, Scalar};
use componentor_core::schema::{Field, Location};
use componentor_store_laravel::LaravelStore;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::support::*;

fn id(entry: &Value) -> &str {
    entry["id"].as_str().unwrap()
}

/// How a form names an entry that someone saw.
fn seen(entry: &Value) -> String {
    format!("{}:{}", id(entry), entry["version"].as_str().unwrap())
}

fn page_of(entry: &Value) -> String {
    format!("/dashboard/entries/{}", id(entry))
}

/// Do something to an entry with a button on its page, and get the next page.
async fn press(who: &mut Browser<'_>, entry: &Value, action: &str) -> TestResponse {
    let version = entry["version"].as_str().unwrap();
    let answer = who
        .post(&format!("{}/{action}", page_of(entry)), &[("version", version)])
        .await;
    follow(who, answer).await
}

async fn follow(who: &mut Browser<'_>, answer: TestResponse) -> TestResponse {
    let to = answer
        .header("location")
        .unwrap_or_else(|| panic!("{}", answer.text()))
        .to_owned();
    let path = to
        .split_once("://")
        .map_or(to.as_str(), |(_, rest)| &rest[rest.find('/').unwrap()..]);
    who.get(path).await
}

async fn state(who: &mut Browser<'_>, entry: &Value) -> String {
    let now = who.get(&format!("/api/v1/entries/{}", id(entry))).await;
    let now: Value = serde_json::from_str(&now.text()).unwrap();
    now["status"].as_str().unwrap_or("nothing").to_owned()
}

/// The titles in a list, from the top.
fn titles(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let rows = text.split("<th class=\"cell-title\" scope=\"row\"><div>").skip(1);
    rows.map(|row| {
        let title = &row[row.find('>').unwrap() + 1..];
        title[..title.find('<').unwrap()].to_owned()
    })
    .collect()
}

/// Where a link with this `rel` goes.
fn link(page: &TestResponse, rel: &str) -> Option<String> {
    let text = page.text();
    let end = text.find(&format!("\" rel=\"{rel}\""))?;
    let start = text[..end].rfind("href=\"")? + 6;
    Some(text[start..end].replace("&#x2f;", "/").replace("&amp;", "&"))
}

#[laravel::test]
async fn a_list_is_searched_filtered_and_turned_in_the_address(app: Application) {
    let mut ann = ann(&app).await;
    let empty = ann.get("/dashboard/content/post").await;
    empty.assert_ok().assert_see("Nothing here yet");
    for number in 1..=23 {
        ann.write("post", &format!("Loaf {number:02}"), "").await;
    }
    let rolls = ann.write("post", "50% <i>rye</i> rolls", "").await;
    ann.act(&rolls, "publish").await;

    let first = ann.get("/dashboard/content/post").await;
    assert_eq!(titles(&first).len(), 20);
    assert_eq!(titles(&first)[..2], ["50% &lt;i&gt;rye&lt;/i&gt; rolls", "Loaf 23"]);
    assert_eq!(link(&first, "prev"), None);
    let second = ann.get(&link(&first, "next").unwrap()).await;
    assert_eq!(titles(&second), ["Loaf 04", "Loaf 03", "Loaf 02", "Loaf 01"]);
    assert_eq!(link(&second, "next"), None);
    let back = ann.get(&link(&second, "prev").unwrap()).await;
    assert_eq!(titles(&back), titles(&first));
    // What no database can hold is never an error of the server.
    let odd = ann.get("/dashboard/content/post?search=Loaf%0023").await;
    odd.assert_ok();
    for query in [
        "author=%00",
        "language=%00",
        "status=%00",
        "sort=%00",
        "before=%00",
        "after=%00",
    ] {
        let status = ann
            .get(&format!("/dashboard/content/post?{query}"))
            .await
            .status()
            .as_u16();
        assert!(status < 500, "{query}: {status}");
    }
    ann.get("/dashboard/content/%00").await.assert_not_found();

    let found = ann
        .get("/dashboard/content/post?search=50%25&status=published&author=me&sort=created")
        .await;
    assert_eq!(titles(&found).len(), 1);
    // Every filter is still there, for the next search and for the tabs.
    found
        .assert_see("value=\"50%\"")
        .assert_see("name=\"status\" value=\"published\"")
        .assert_see("<option value=\"me\" selected>")
        .assert_see("<option value=\"created\" selected>");
    let none = ann.get("/dashboard/content/post?search=cake").await;
    none.assert_ok().assert_see("Nothing found").assert_see("Show all");
    let drafts = ann.get("/dashboard/content/post?status=draft&search=loaf+1").await;
    assert_eq!(titles(&drafts).len(), 10);

    // What nobody can have chosen.
    for wrong in ["status=odd", "sort=size", "author=x", "language=%3Cb%3E", "after=x"] {
        let page = ann.get(&format!("/dashboard/content/post?{wrong}")).await;
        assert_eq!(page.status().as_u16(), 404, "{wrong}");
    }
    ann.get("/dashboard/content/nothing").await.assert_not_found();
}

#[laravel::test]
async fn entries_are_published_trashed_restored_and_deleted_from_the_list(app: Application) {
    let mut ann = ann(&app).await;
    let one = ann.write("page", "About", "").await;
    let other = ann.write("page", "Contact", "").await;
    let base = "/dashboard/content/page";
    let mut send = async |form: Vec<(&str, &str)>| {
        let answer = ann.post(base, &form).await;
        follow(&mut ann, answer).await.text()
    };
    let (first, second) = (seen(&one), seen(&other));
    let said = send(vec![("do", "publish")]).await;
    assert!(said.contains("Select something first."));
    let said = send(vec![("do", "publish"), ("entry", &first), ("entry", &second)]).await;
    assert!(said.contains("2 are published."), "{said}");
    // The versions are old now, and nothing is said twice.
    let said = send(vec![("do", "publish"), ("entry", &first)]).await;
    assert!(said.contains("Someone has changed this since you opened it"), "{said}");
    let trash = format!("trash:{first}");
    let said = send(vec![("one", &trash), ("back", "?status=published")]).await;
    assert!(said.contains("1 is moved to the trash.") && said.contains("Contact") && !said.contains(">About<"));

    let in_trash = ann.get("/dashboard/content/page?status=trash").await;
    assert_eq!(titles(&in_trash), ["About"]);
    in_trash.assert_see("Restore").assert_see("Delete for good");
    // Deleting asks first, and does nothing until then.
    let delete = format!("delete:{first}");
    let ask = ann.post(base, &[("one", &delete), ("back", "?status=trash")]).await;
    ask.assert_ok().assert_see("Delete this for good?").assert_see("About");
    assert_eq!(state(&mut ann, &one).await, "trash");
    let restore = format!("restore:{first}");
    ann.post(base, &[("one", &restore)]).await;
    assert_eq!(state(&mut ann, &one).await, "draft");
    ann.post(base, &[("one", &trash)]).await;
    let gone = ann
        .post(base, &[("do", "delete"), ("entry", &first), ("sure", "yes")])
        .await;
    follow(&mut ann, gone).await.assert_see("1 is deleted for good.");
    assert_eq!(state(&mut ann, &one).await, "nothing");

    for wrong in [
        vec![("do", "burn"), ("entry", first.as_str())],
        vec![("do", "trash"), ("entry", "x")],
    ] {
        ann.post(base, &wrong).await.assert_not_found();
    }
}

#[laravel::test]
async fn something_new_is_a_draft_and_an_untouched_one_is_used_again(app: Application) {
    let mut ann = ann(&app).await;
    let new = async |who: &mut Browser<'_>| {
        let made = who.post("/dashboard/content/post/new", &[]).await;
        made.header("location").unwrap().to_owned()
    };
    let first = new(&mut ann).await;
    assert_eq!(new(&mut ann).await, first);
    let page = ann.get(&first).await;
    page.assert_ok()
        .assert_see("<c-editor")
        .assert_see("Draft")
        .assert_see("No title");
    let entry = first.rsplit('/').next().unwrap();
    let edits = json!({ "version": "1", "edits": [{ "do": "set_title", "title": "Buns" }] });
    ann.api(&format!("/entries/{entry}/edits"), edits).await;
    assert_ne!(new(&mut ann).await, first);
    // Another person gets one of their own.
    let mut bo = invited(&mut ann, BO, "author").await;
    let own = new(&mut bo).await;
    assert_ne!(own, first);
    bo.post("/dashboard/content/page/new", &[]).await.assert_not_found();
}

#[laravel::test]
async fn an_entry_is_published_changed_and_taken_back_on_its_page(app: Application) {
    let mut ann = ann(&app).await;
    let draft = ann.write("post", "Rye", "Dark & <b>good</b>").await;
    let page = ann.get(&page_of(&draft)).await;
    page.assert_ok()
        .assert_see("Dark &amp; &lt;b&gt;good")
        .assert_dont_see("Take off the site");
    // The entry is there for the script, as data that can't end its element.
    let text = page.text();
    let data = text.split("<script type=\"application/json\">").nth(1).unwrap();
    let data = &data[..data.find('<').unwrap()];
    let data: Value = serde_json::from_str(data).unwrap();
    assert_eq!(
        data["entry"]["content"]["root"][0]["props"]["text"],
        "Dark & <b>good</b>"
    );
    press(&mut ann, &draft, "publish")
        .await
        .assert_see("It’s published.")
        .assert_see("/post/rye");
    app.get("/post/rye").await.assert_ok();
    // The version that was seen is the old one.
    press(&mut ann, &draft, "publish")
        .await
        .assert_see("Someone has changed this since you opened it");

    let live: Value = serde_json::from_str(&ann.get(&format!("/api/v1/entries/{}", id(&draft))).await.text()).unwrap();
    let edits = json!({ "version": live["version"], "edits": [{ "do": "set_title", "title": "Wheat" }] });
    let changed = ann.api(&format!("/entries/{}/edits", id(&draft)), edits).await["entry"].clone();
    ann.get(&page_of(&draft))
        .await
        .assert_see(">Changed<")
        .assert_see("Throw away the changes?");
    // The preview shows it, in the look of the site.
    let preview = ann.get(&format!("{}/preview", page_of(&draft))).await;
    its_look(&preview);
    preview
        .assert_ok()
        .assert_see("<h1>Wheat</h1>")
        .assert_see("Preview.")
        .assert_header("cache-control", "no-store");
    press(&mut ann, &changed, "discard")
        .await
        .assert_see("The changes are thrown away.")
        .assert_see(">Rye</");
    press(&mut ann, &draft, "unpublish")
        .await
        .assert_see("It’s off the site");
    app.get("/post/rye").await.assert_not_found();
    press(&mut ann, &draft, "trash").await.assert_see("It’s in the trash.");
    ann.get(&page_of(&draft))
        .await
        .assert_dont_see("<c-editor")
        .assert_see("Restore it to change it.");
    press(&mut ann, &draft, "restore")
        .await
        .assert_see("It’s a draft again.");
    ann.post(&format!("{}/burn", page_of(&draft)), &[])
        .await
        .assert_not_found();
}

#[laravel::test]
async fn the_screens_show_and_do_only_what_someone_may(app: Application) {
    let mut ann = ann(&app).await;
    let secret = ann.write("post", "Secret plans", "Nobody knows").await;
    let page = ann.write("page", "About", "").await;
    let mut bo = invited(&mut ann, BO, "contributor").await;

    let home = bo.get("/dashboard").await;
    home.assert_ok()
        .assert_see("/dashboard/content/post")
        .assert_dont_see("/dashboard/content/page")
        .assert_dont_see("Secret");
    bo.get("/dashboard/content/post").await.assert_dont_see("Secret");
    bo.get("/dashboard/content/page").await.assert_not_found();
    // Someone else's draft looks like one that doesn't exist.
    for entry in [id(&secret), id(&page), "019a0000-0000-7000-8000-000000000000", "x"] {
        for rest in ["", "/preview", "/history", "/history?change=x"] {
            let answer = bo.get(&format!("/dashboard/entries/{entry}{rest}")).await;
            answer
                .assert_not_found()
                .assert_dont_see("Secret")
                .assert_dont_see("Nobody knows");
        }
        for action in ["publish", "discard", "unpublish", "trash", "restore", "undo"] {
            let form = [("version", "1"), ("change", id(&secret))];
            bo.post(&format!("/dashboard/entries/{entry}/{action}"), &form)
                .await
                .assert_not_found();
        }
    }
    let secret_seen = seen(&secret);
    bo.post("/dashboard/content/post", &[("do", "trash"), ("entry", &secret_seen)])
        .await;
    assert_eq!(state(&mut ann, &secret).await, "draft");

    // A contributor writes, and doesn't publish. There is no button, and it doesn't work without one either.
    let own = bo.write("post", "My first", "").await;
    bo.get(&page_of(&own))
        .await
        .assert_ok()
        .assert_see("<c-editor")
        .assert_dont_see("data-publish");
    bo.get("/dashboard/content/post")
        .await
        .assert_dont_see("value=\"publish:");
    let version = own["version"].as_str().unwrap();
    let refused = bo
        .post(&format!("{}/publish", page_of(&own)), &[("version", version)])
        .await;
    assert_eq!(refused.status().as_u16(), 403);
    let own_seen = seen(&own);
    let said = bo
        .post("/dashboard/content/post", &[("do", "publish"), ("entry", &own_seen)])
        .await;
    follow(&mut bo, said)
        .await
        .assert_see("role=\"alert\"")
        .assert_dont_see("published.</p>");
    assert_eq!(state(&mut ann, &own).await, "draft");
    // What others published can be read on the site, and not here.
    ann.act(&secret, "publish").await;
    let listed = bo.get("/dashboard/content/post").await;
    let listed = listed.assert_see("Secret plans").text().replace("&#x2f;", "/");
    assert!(listed.contains("href=\"/post/secret-plans\""), "{listed}");
    assert_eq!(bo.get(&page_of(&secret)).await.status().as_u16(), 403);

    let mut cy = invited(&mut ann, ("Cy", "cy@example.com"), "subscriber").await;
    cy.get("/dashboard")
        .await
        .assert_ok()
        .assert_dont_see("/dashboard/content/");
    cy.get("/dashboard/content/post").await.assert_not_found();
}

#[laravel::test]
async fn another_site_can_not_press_the_buttons(app: Application) {
    let mut ann = ann(&app).await;
    let draft = ann.write("post", "Rye", "").await;
    for path in [
        format!("{}/publish", page_of(&draft)),
        format!("{}/undo", page_of(&draft)),
        "/dashboard/content/post".to_owned(),
        "/dashboard/content/post/new".to_owned(),
    ] {
        let request = app
            .post(&path)
            .header("sec-fetch-site", "cross-site")
            .header("origin", "https://evil.example")
            .form([("version", "1"), ("do", "trash"), ("entry", &seen(&draft))]);
        let status = ann.send(request).await.status().as_u16();
        assert!([403, 419].contains(&status), "{path}: {status}");
    }
    assert_eq!(state(&mut ann, &draft).await, "draft");
}

#[laravel::test]
async fn the_history_says_who_did_what_and_takes_it_back(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let made = ann.write("post", "Bread", "We bake on Mondays").await;
    let block = made["content"]["root"][0]["id"].as_str().unwrap().to_owned();
    let write = async |who: &mut Browser<'_>, from: &Value, text: &str| {
        let edits =
            json!({ "version": from["version"], "edits": [{ "do": "replace_text", "block": block, "text": text }] });
        who.api(&format!("/entries/{}/edits", id(from)), edits).await["entry"].clone()
    };
    let second = write(&mut bo, &made, "We bake on <Fridays>").await;
    let base = format!("{}/history", page_of(&made));
    let history = ann.get(&base).await;
    history
        .assert_ok()
        .assert_see("Edited")
        .assert_see("Bo · ")
        .assert_see("Made")
        .assert_dont_see("Fridays");

    // Past the end there is nothing, however far.
    ann.get(&format!("{base}?skip={}", usize::MAX)).await.assert_ok();
    let list = ann.get(&format!("/api/v1/entries/{}/history", id(&made))).await;
    let list: Value = serde_json::from_str(&list.text()).unwrap();
    let change = list["changes"][0]["change"]
        .as_str()
        .unwrap_or_else(|| panic!("{list}"))
        .to_owned();
    let open = ann.get(&format!("{base}?change={change}")).await;
    open.assert_see("<del>Mondays</del>")
        .assert_see("<ins>&lt;Fridays&gt;</ins>")
        .assert_see("Take back this change");

    // Something newer is in the way, so both are shown and nothing is changed.
    write(&mut ann, &second, "We bake every day").await;
    let refused = ann
        .post(&format!("{}/undo", page_of(&made)), &[("change", &change)])
        .await;
    assert_eq!(refused.status().as_u16(), 409);
    refused
        .assert_see("This can’t be taken back by itself")
        .assert_see("We bake every day")
        .assert_see("We bake on Mondays");
    // The newest can be taken back, and that is a change too.
    let list = ann.get(&format!("/api/v1/entries/{}/history", id(&made))).await;
    let list: Value = serde_json::from_str(&list.text()).unwrap();
    let newest = list["changes"][0]["change"].as_str().unwrap();
    let undone = ann
        .post(&format!("{}/undo", page_of(&made)), &[("change", newest)])
        .await;
    follow(&mut ann, undone)
        .await
        .assert_see("It’s taken back.")
        .assert_see("Took back a change");
    ann.get(&page_of(&made)).await.assert_see("We bake on &lt;Fridays&gt;");
    // Now everything from one sitting.
    let undone = ann
        .post(
            &format!("{}/undo", page_of(&made)),
            &[("change", &change), ("all", "yes")],
        )
        .await;
    follow(&mut ann, undone).await.assert_see("It’s taken back.");
    ann.get(&page_of(&made)).await.assert_see("We bake on Mondays");
}

#[laravel::test]
async fn the_first_page_shows_what_waits_and_what_changed_last(app: Application) {
    let mut ann = ann(&app).await;
    ann.get("/dashboard")
        .await
        .assert_see("New post")
        .assert_dont_see("Last changed");
    let live = ann.write("post", "Out there", "").await;
    ann.act(&live, "publish").await;
    ann.write("page", "", "Not yet").await;
    let home = ann.get("/dashboard").await;
    let text = home.text();
    let (waiting, recent) = text.split_once("Last changed").unwrap();
    let waiting = waiting.split_once("Not published yet").unwrap().1;
    assert!(waiting.contains("No title") && !waiting.contains("Out there"));
    assert!(recent.contains("No title") && recent.contains("Out there"));
}

#[laravel::test]
async fn a_type_of_the_site_itself_has_the_same_screens(app: Application) {
    let mut ann = ann(&app).await;
    let storage = LaravelStore::new();
    own_type(&storage, "recipe", json!({ "plural": "Recipes" }), json!({})).await;
    own_type(
        &storage,
        "stock",
        json!({ "plural": "Stock" }),
        json!({ "hidden": true }),
    )
    .await;
    let mut group = FieldGroup::new(changes::new_id().unwrap(), "recipe", "Recipe");
    group.locations = vec![Location::PostType("recipe".into())];
    group.fields = Field::read_new(&json!([
        { "name": "minutes", "type": "number", "label": "Minutes", "min": 1, "whole": true, "help": "From start to finish" },
        { "name": "kind", "type": "select", "label": "Kind", "choices": [{ "value": "cake", "label": "Cake" }] },
        { "name": "photo", "type": "image", "label": "Photo" },
        { "name": "steps", "type": "repeater", "label": "Steps", "fields": [
            { "name": "what", "type": "text", "label": "What to do" },
        ]},
        { "name": "shots", "type": "gallery", "label": "More photos" },
        { "name": "notes", "type": "rich_text", "label": "Notes" },
    ]))
    .unwrap();
    let mut builder = changes::by(Actor::system()).unwrap();
    field_group::create(&storage, &mut builder, group).await.unwrap();
    storage.apply(&builder.build()).await.unwrap();

    ann.get("/dashboard")
        .await
        .assert_see("Recipes")
        .assert_dont_see("Stock");
    let list = ann.get("/dashboard/content/recipe").await;
    list.assert_ok().assert_see("Search in Recipes");
    ann.get("/dashboard/content/stock").await.assert_not_found();
    let new = ann.post("/dashboard/content/recipe/new", &[]).await;
    let page = follow(&mut ann, new).await;
    page.assert_ok()
        .assert_see("From start to finish")
        .assert_see("type=\"number\" step=\"1\" min=\"1")
        .assert_see("<option value=\"cake\">Cake</option>")
        .assert_see("aria-label=\"Photo\"")
        .assert_see("Add to Steps")
        .assert_see("What to do")
        .assert_see("data-label=\"More photos\"")
        .assert_see("role=\"textbox\" aria-multiline=\"true\"");
}

#[laravel::test]
async fn pages_are_built_and_everything_else_is_written(app: Application) {
    let mut ann = ann(&app).await;
    // The setup makes the roles that it's for.
    let storage = LaravelStore::new();
    own_type(&storage, "recipe", json!({ "plural": "Recipes" }), json!({})).await;
    let page = ann.write("page", "About", "We bake").await;
    let build = format!("{}/build", page_of(&page));
    for query in ["", "?from=mail&x=1"] {
        let sent = ann.get(&format!("{}{query}", page_of(&page))).await;
        assert_eq!(sent.status().as_u16(), 303);
        assert_eq!(sent.header("location"), Some(format!("{build}{query}").as_str()));
    }
    ann.get(&build).await.assert_ok().assert_see("<c-builder");
    for ty in ["post", "recipe"] {
        let entry = ann.write(ty, "Bread", "We bake").await;
        ann.get(&page_of(&entry)).await.assert_ok().assert_see("<c-editor");
        let sent = ann.get(&format!("{}/build", page_of(&entry))).await;
        assert_eq!(sent.header("location"), Some(page_of(&entry).as_str()));
    }
    // Whoever may only read gets it to read, and so does everybody in the trash.
    ann.post(
        &format!("{}/trash", page_of(&page)),
        &[("version", page["version"].as_str().unwrap())],
    )
    .await;
    ann.get(&page_of(&page))
        .await
        .assert_ok()
        .assert_see("We bake")
        .assert_dont_see("<c-builder");
    assert_eq!(ann.get(&build).await.header("location"), Some(page_of(&page).as_str()));
}

/// Add a type of the site's own, as an import or a plugin does.
async fn own_type(storage: &LaravelStore, name: &str, labels: Value, settings: Value) {
    let record = Record::new(Kind::PostType, changes::new_id().unwrap())
        .with("name", Scalar::Text(name.into()))
        .with("labels", Scalar::Json(labels))
        .with("settings", Scalar::Json(settings))
        .with("source", Scalar::Text("site".into()))
        .with("schema_version", Scalar::Int(1));
    let mut builder = changes::by(Actor::system()).unwrap();
    builder.insert(record).unwrap();
    roles::add_type(storage, &mut builder, name).await.unwrap();
    storage.apply(&builder.build()).await.unwrap();
}

/// What a field points at is found by its name, but nobody finds an entry or a person that they may not know of.
#[laravel::test]
async fn what_a_field_points_at_is_found_by_name(app: Application) {
    let mut ann = ann(&app).await;
    let mut wim = invited(&mut ann, ("Wim Writes", "wim@example.com"), "contributor").await;
    invited(&mut ann, ("Sue Reads", "sue@example.com"), "subscriber").await;
    let draft = ann.write("post", "Secret bread", "Not yet").await;
    let live = ann.write("post", "Open bread", "Now").await;
    ann.act(&live, "publish").await;
    let sue = id_of(&app, "sue@example.com").await.to_string();
    let asked = async |who: &mut Browser<'_>, query: &str| -> Vec<String> {
        let answer = who.get(&format!("/dashboard/leads?{query}")).await;
        answer.assert_ok();
        let json: Value = serde_json::from_str(&answer.text()).unwrap();
        let names = json["found"].as_array().unwrap().iter();
        names.map(|one| one["name"].as_str().unwrap().to_owned()).collect()
    };
    let (bread, users) = ("to=posts&only=post&find=bread", "to=users&find=s");
    assert_eq!(asked(&mut ann, bread).await, ["Open bread", "Secret bread"]);
    assert_eq!(asked(&mut wim, bread).await, ["Open bread"]);
    ann.get("/dashboard/leads?to=pages").await.assert_status(422);
    assert_eq!(asked(&mut ann, users).await, ["Sue Reads", "Wim Writes"]);
    assert_eq!(asked(&mut wim, users).await, ["Wim Writes"]);
    // What is pointed at already is said to be there, and no more than that.
    for (to, one, name) in [
        ("posts", id(&draft), "Secret bread"),
        ("users", sue.as_str(), "Sue Reads"),
    ] {
        let query = format!("to={to}&ids={one}");
        assert_eq!(asked(&mut ann, &query).await, [name]);
        assert_eq!(asked(&mut wim, &query).await, ["Something you can’t see"]);
    }
    Browser::new(&app)
        .await
        .get("/dashboard/leads?to=users")
        .await
        .assert_status(401);
}
