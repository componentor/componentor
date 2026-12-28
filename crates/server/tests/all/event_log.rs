//! The Event log and what the first page says about AI tools (record 0006, decisions 5 and 19): everything once, only
//! for those who may, and without anything secret.

use std::collections::BTreeSet;

use app::refusals::MOST_IN_A_DAY;
use componentor_core::Actor;
use componentor_core::access::{Action, Refusal};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value as Json, json};

use super::support::*;
use super::tool::{self, Tool, shelf};

const LOG: &str = "/dashboard/log";

/// The lines on a page of the log, as their words.
fn lines(html: &str) -> Vec<String> {
    html.split("<tr data-key=")
        .skip(1)
        .map(|row| {
            let row = row.split("<div class=\"row-more\">").next().unwrap();
            let person = html_of_person(html, row);
            format!("{}|{person}", words(row.split_once('>').unwrap().1))
        })
        .collect()
}

fn html_of_person(html: &str, row: &str) -> String {
    let rest = &html[html.find(row).unwrap()..];
    let person = rest.split("<td class=\"cell-person\">").nth(1).unwrap();
    words(person.split("</td>").next().unwrap())
}

/// The text without its tags and icons.
fn words(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for letter in html.chars() {
        match letter {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(letter),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The addresses of the newer and the older page.
fn turns(html: &str) -> (Option<String>, Option<String>) {
    let link = |rel: &str| {
        let before = html.split(&format!("\" rel=\"{rel}\"")).next()?;
        (before.len() < html.len()).then(|| {
            let link = before.rsplit("href=\"").next().unwrap();
            link.replace("&amp;", "&").replace("&#x2f;", "/")
        })
    };
    (link("prev"), link("next"))
}

fn keys(html: &str) -> Vec<String> {
    let rows = html.split("<tr data-key=\"").skip(1);
    rows.map(|row| row.split('"').next().unwrap().to_owned()).collect()
}

async fn connected<'a>(browser: &mut Browser<'a>, form: &[(&str, &str)]) -> Tool<'a> {
    Tool::connect(browser, form).await
}

/// An entry as it is now.
async fn now(browser: &mut Browser<'_>, entry: &Json) -> Json {
    let path = format!("/api/v1/entries/{}", entry["id"].as_str().unwrap());
    browser.get(&path).await.assert_ok().json()
}

fn edit(entry: &Json, text: &str) -> Json {
    let block = &entry["content"]["root"][0]["id"];
    json!({
        "id": entry["id"], "version": entry["version"],
        "edits": [{ "do": "replace_text", "block": block, "text": text }],
    })
}

#[laravel::test]
async fn it_says_who_did_what_and_through_which_tool(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let entry = ann
        .write("page", "Opening hours", "A sentence that nobody may see here")
        .await;
    let entry = ann.act(&entry, "publish").await;
    let tool = connected(&mut bo, &tool::USUAL).await;
    tool.call("edit_content", edit(&entry, "We close at 18")).await;
    let seen = json!({ "id": entry["id"], "version": now(&mut ann, &entry).await["version"] });
    for _ in 0..3 {
        tool.refused("publish_content", seen.clone()).await;
    }
    ann.post("/dashboard/settings/ai-publishing", &[("allowed", "on")])
        .await;

    let page = ann.get(LOG).await;
    page.assert_ok();
    let html = page.text();
    let lines = lines(&html);
    let expected = [
        "Let AI tools publish|You Ann Berg",
        "Wasn’t allowed to publish 3 times Opening hours|AI Claude for Bo",
        "Edited Opening hours|AI Claude for Bo",
        "Connected an AI tool Claude|B Bo",
        "Published Opening hours|You Ann Berg",
        "Made Opening hours|You Ann Berg",
        "Signed in with an invitation|B Bo",
        "Invited someone|You Ann Berg",
    ];
    // Setting up the site, and the passkeys, are in between.
    let told: Vec<&String> = lines.iter().filter(|line| expected.contains(&line.as_str())).collect();
    assert_eq!(told, expected, "{lines:#?}");
    assert_eq!(told.len() + 5, lines.len(), "{lines:#?}");
    assert_eq!(turns(&html), (None, None));
    // A change opens in the history, where it can be taken back.
    let id = entry["id"].as_str().unwrap();
    assert!(html.contains(&format!("/dashboard/entries/{id}/history?change=")));

    // Nothing in it that someone wrote, that opens anything, or that says where they are.
    for secret in [
        "nobody may see here",
        "We close at",
        BO.1,
        ANN.1,
        "192.0.2.1",
        &tool.access,
        &tool.refresh,
        tool::VERIFIER,
    ] {
        assert!(!html.contains(secret), "{secret}");
    }
}

#[laravel::test]
async fn it_shows_what_someone_asks_for(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let hours = ann.write("page", "Opening hours", "We close at 16").await;
    bo.write("post", "Summer", "It's warm").await;
    let tool = connected(&mut bo, &tool::USUAL).await;
    tool.call("edit_content", edit(&hours, "We close at 18")).await;
    tool.refused("trash_content", json!({ "id": hours["id"] })).await;

    let bo_id = id_of(&app, BO.1).await;
    let mut ask = async |query: &str| lines(&ann.get(&format!("{LOG}?{query}")).await.assert_ok().text());
    let refused = "Wasn’t allowed to move to the trash Opening hours|AI Claude for Bo";
    let edited = "Edited Opening hours|AI Claude for Bo";
    let made = "Made Opening hours|You Ann Berg";
    let summer = "Made Summer|B Bo";
    assert_eq!(ask("what=refused").await, [refused]);
    assert_eq!(ask("what=content").await, [edited, summer, made]);
    assert_eq!(ask("through=ai").await, [refused, edited]);
    assert_eq!(ask("search=opening").await, [refused, edited, made]);
    assert_eq!(ask("search=opening&through=people").await, [made]);
    assert_eq!(ask("search=nothing").await, [] as [&str; 0]);
    let of_bo = ask(&format!("person={bo_id}")).await;
    assert!(
        of_bo.contains(&edited.into()) && !of_bo.iter().any(|line| line.contains("Ann")),
        "{of_bo:?}"
    );
    assert_eq!(
        ask(&format!("person={bo_id}&what=content&through=people")).await,
        [summer]
    );
    assert!(
        ask("what=sign-in")
            .await
            .iter()
            .any(|line| line.starts_with("Signed in"))
    );
    assert_eq!(ask("what=connections").await.len(), 1);
    assert_eq!(ask("what=users").await.len(), 2);
    for wrong in [
        "what=x",
        "through=x",
        "person=x",
        "before=1",
        "after=1.2.x",
        "before=1.1.1&after=1.1.1",
    ] {
        ann.get(&format!("{LOG}?{wrong}")).await.assert_not_found();
    }
}

#[laravel::test]
async fn its_pages_have_everything_once(app: Application) {
    let mut ann = ann(&app).await;
    for number in 0..60 {
        let entry = ann.write("post", &format!("Post {number}"), "").await;
        ann.act(&entry, "publish").await;
    }
    let mut html = ann.get(LOG).await.text();
    let first = keys(&html);
    assert_eq!(first.len(), 50);
    let (newer, mut older) = turns(&html);
    assert_eq!(newer, None);
    let mut all = first.clone();
    // Meanwhile, more happens.
    ann.write("post", "Late", "").await;
    while let Some(link) = older {
        html = ann.get(&link).await.assert_ok().text();
        all.extend(keys(&html));
        older = turns(&html).1;
    }
    assert!(all.len() > 120, "{}", all.len());
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len(), "nothing twice");
    assert!(html.contains("Set up the site"), "the beginning is on the last page");

    // Back to the front, where the late one is.
    while let Some(link) = turns(&html).0 {
        html = ann.get(&link).await.assert_ok().text();
    }
    assert_eq!(lines(&html)[0], "Made Late|You Ann Berg");
    assert_eq!(keys(&html)[1..], first[..49]);
}

/// Save an entry with another title, as the editor does with every few letters.
async fn save(browser: &mut Browser<'_>, entry: &Json, title: &str) -> Json {
    let id = entry["id"].as_str().unwrap();
    let edits = json!([{ "do": "set_title", "title": title }]);
    let body = json!({ "version": entry["version"], "edits": edits });
    browser.api(&format!("/entries/{id}/edits"), body).await["entry"].clone()
}

/// The changes in the history of an entry, the newest first.
async fn history(browser: &mut Browser<'_>, entry: &Json) -> Vec<String> {
    let path = format!("/api/v1/entries/{}/history", entry["id"].as_str().unwrap());
    let found: Json = browser.get(&path).await.assert_ok().json();
    let changes = found["changes"].as_array().unwrap().iter();
    changes.map(|one| one["change"].as_str().unwrap().to_owned()).collect()
}

/// The changes that a page of the log links to.
fn linked(html: &str) -> Vec<String> {
    let links = html.split("/history?change=").skip(1).map(|rest| rest[..36].to_owned());
    links.collect()
}

/// The editor saves all the time. The log has a line for each sitting, and those are the ones of the history.
#[laravel::test]
async fn a_sitting_is_one_line(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let tool = connected(&mut bo, &tool::USUAL).await;
    let mut entry = ann.write("page", "Hours", "We close at 16").await;
    let content = format!("{LOG}?what=content");
    let mut key = None;
    for number in 0..8 {
        app.travel(1.minute());
        entry = save(&mut ann, &entry, &format!("Hours {number}")).await;
        let html = ann.get(&content).await.assert_ok().text();
        let edited = format!("Edited Hours {number}|You Ann Berg");
        assert_eq!(lines(&html), [edited, format!("Made Hours {number}|You Ann Berg")]);
        // It's the same line all the time, and links to the version that there is.
        assert_eq!(key.get_or_insert_with(|| keys(&html)[0].clone()), &keys(&html)[0]);
        assert_eq!(linked(&html), history(&mut ann, &entry).await);
    }
    // Somebody else in between, a pause, and a tool each begin another.
    entry = save(&mut bo, &entry, "Hours of Bo").await;
    entry = save(&mut ann, &entry, "Hours again").await;
    entry = save(&mut ann, &entry, "Hours once more").await;
    app.travel(31.minutes());
    ann.sign_in().await;
    entry = save(&mut ann, &entry, "Later").await;
    let mut tool = tool;
    tool.refresh().await;
    for text in ["We close at 17", "We close at 18"] {
        entry = now(&mut ann, &entry).await;
        tool.call("edit_content", edit(&entry, text)).await;
    }
    let html = ann.get(&content).await.assert_ok().text();
    let said = lines(&html);
    let (person, other, ai) = (
        "Edited Later|You Ann Berg",
        "Edited Later|B Bo",
        "Edited Later|AI Claude for Bo",
    );
    assert_eq!(said, [ai, ai, person, person, other, person, "Made Later|You Ann Berg"]);
    assert_eq!(linked(&html), history(&mut ann, &entry).await);
    // It's written down like that, and all the saves are there too for whoever follows the log.
    let all = laravel::db::table("changes").filter(laravel::db::col("action").eq("edit"));
    assert_eq!(all.count().await.unwrap(), 14);
    // Only of one person, and only of a tool.
    let bo_id = id_of(&app, BO.1).await;
    let of_bo = ann.get(&format!("{content}&person={bo_id}")).await.text();
    assert_eq!(lines(&of_bo), [ai, ai, other]);
    let by_people = ann.get(&format!("{content}&through=people&search=later")).await.text();
    assert_eq!(lines(&by_people).len(), 5);
    let report = ann.get("/dashboard/log/report").await.text();
    assert_eq!(report.matches("person 1  edit").count(), 3, "{report}");
}

/// A sitting with many saves takes no more room than any other, whichever way somebody turns the pages, also while it
/// goes on.
#[laravel::test]
async fn a_long_sitting_leaves_every_page_full(app: Application) {
    app.freeze_second();
    let mut ann = ann(&app).await;
    let content = format!("{LOG}?what=content");
    for number in 0..45 {
        ann.write("post", &format!("Before {number}"), "").await;
    }
    let mut entry = ann.write("post", "Long", "").await;
    for number in 0..200 {
        entry = save(&mut ann, &entry, &format!("Long {number}")).await;
    }
    for number in 0..60 {
        ann.write("post", &format!("After {number}"), "").await;
    }
    let sitting = |html: &str| {
        lines(html)
            .iter()
            .filter(|line| line.starts_with("Edited Long"))
            .count()
    };
    let first = ann.get(&content).await.text();
    let second = ann.get(&turns(&first).1.unwrap()).await.text();
    let third = ann.get(&turns(&second).1.unwrap()).await.text();
    assert_eq!([&first, &second, &third].map(|html| keys(html).len()), [50, 50, 7]);
    assert_eq!([&first, &second, &third].map(|html| sitting(html)), [0, 1, 0]);
    assert_eq!(turns(&third).1, None);
    // And back.
    let back = ann.get(&turns(&third).0.unwrap()).await.text();
    assert_eq!(keys(&back), keys(&second));
    let back = ann.get(&turns(&back).0.unwrap()).await.text();
    assert_eq!(keys(&back), keys(&first));

    // It goes on while somebody is between the pages. Then it's what happened last: it goes to the front, and everything
    // else is there once.
    entry = save(&mut ann, &entry, "Long and longer").await;
    let mut all = keys(&first);
    let mut html = first.clone();
    while let Some(older) = turns(&html).1 {
        html = ann.get(&older).await.text();
        assert_eq!(sitting(&html), 0);
        all.extend(keys(&html));
        entry = save(&mut ann, &entry, &format!("Long {}", all.len())).await;
    }
    assert_eq!(all.len(), 106);
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), 106);
    while let Some(newer) = turns(&html).0 {
        html = ann.get(&newer).await.text();
        entry = save(&mut ann, &entry, "Long and still going on").await;
    }
    assert_eq!(keys(&html).len(), 50);
    assert_eq!(sitting(&html), 1);
    assert_eq!(
        keys(&html)[0],
        keys(&second)[lines(&second)
            .iter()
            .position(|line| line.starts_with("Edited"))
            .unwrap()]
    );
}

#[laravel::test]
async fn only_whoever_runs_the_site_may_read_it(app: Application) {
    let mut ann = ann(&app).await;
    ann.get("/dashboard").await.assert_see("href=\"/dashboard/log\"");
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get("/dashboard").await.assert_dont_see("/dashboard/log");
    bo.get(LOG).await.assert_forbidden().assert_dont_see("Signed in");
    Browser::new(&app)
        .await
        .get(LOG)
        .await
        .assert_redirect_to("/dashboard/sign-in?next=/dashboard/log");
}

/// What is left of what is gone: that it happened, and to what.
#[laravel::test]
async fn what_is_gone_is_still_in_it(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let entry = bo.write("post", "Summer", "").await;
    bo.act(&entry, "trash").await;
    let one = format!(
        "delete:{}:{}",
        entry["id"].as_str().unwrap(),
        entry["version"].as_str().unwrap()
    );
    ann.post("/dashboard/content/post", &[("one", &one), ("sure", "yes")])
        .await;
    let bo_id = id_of(&app, BO.1).await;
    ann.post(&format!("/dashboard/users/{bo_id}/remove"), &[]).await;
    let html = ann.get(LOG).await.assert_ok().text();
    let lines = lines(&html);
    assert_eq!(
        lines[0], "Removed a user Someone who has left|You Ann Berg",
        "{lines:#?}"
    );
    assert_eq!(lines[1], "Deleted for good Summer|You Ann Berg", "{lines:#?}");
    assert!(
        !html.contains(&format!("/dashboard/users/{bo_id}\"")),
        "there is no page to open"
    );
    assert!(!html.contains("/history?change="), "nor here");
}

/// A tool that tries everything, over and over, can't fill the database.
#[laravel::test]
async fn refusals_are_counted_and_limited(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let tool = connected(&mut ann, &[("read", "on"), ("answer", "allow")]).await;
    let entry = ann.write("post", "Summer", "It's warm").await;
    for _ in 0..5 {
        tool.refused("trash_content", json!({ "id": entry["id"] })).await;
    }
    assert_eq!(count("refusals").await, 1);
    // Strangers never get that far.
    app.post("/api/v1/content/post")
        .json(json!({}))
        .await
        .assert_unauthorized();
    assert_eq!(count("refusals").await, 1);

    let caller = Actor::ai("a connection", app::changes::id(id_of(&app, ANN.1).await)).through("Claude");
    let refuse = async |number: u64| {
        let refusal = Refusal {
            action: Action::Edit,
            entry: Some(app::changes::new_id().unwrap()),
            actor: caller.clone(),
            reason: format!("a secret title {number}"),
            allowed: Vec::new(),
        };
        app.scope(async || app::refusals::note(&refusal).await).await;
    };
    for number in 0..MOST_IN_A_DAY + 20 {
        refuse(number).await;
    }
    assert_eq!(count("refusals").await, MOST_IN_A_DAY);
    app.travel(25.hours());
    refuse(0).await;
    assert_eq!(count("refusals").await, MOST_IN_A_DAY + 1);

    // They go when everything else in the log does.
    app.travel((364 * 24).hours());
    app.tick("refusals:clean-up").await.unwrap();
    assert_eq!(count("refusals").await, 1);
    app.travel(25.hours());
    app.tick("refusals:clean-up").await.unwrap();
    assert_eq!(count("refusals").await, 0);
}

/// What people try in the dashboard is there too.
#[laravel::test]
async fn what_a_person_was_refused_is_in_it(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "contributor").await;
    let entry = bo.write("post", "Summer", "").await;
    let id = entry["id"].as_str().unwrap();
    let version = entry["version"].as_str().unwrap();
    bo.post(&format!("/dashboard/entries/{id}/publish"), &[("version", version)])
        .await
        .assert_forbidden();
    bo.post("/dashboard/settings/ai-publishing", &[])
        .await
        .assert_forbidden();
    let lines = lines(&ann.get(&format!("{LOG}?what=refused")).await.text());
    assert_eq!(
        lines,
        [
            "Wasn’t allowed to change the settings|B Bo",
            "Wasn’t allowed to publish Summer|B Bo",
        ]
    );
}

/// After a year, a line is gone from the log, also a change that the history still has.
#[laravel::test]
async fn it_goes_back_a_year(app: Application) {
    let mut ann = ann(&app).await;
    ann.write("post", "Summer", "").await;
    app.travel((366 * 24).hours());
    ann.sign_in().await;
    ann.write("post", "Winter", "").await;
    let lines = lines(&ann.get(LOG).await.text());
    assert_eq!(
        lines,
        ["Made Winter|You Ann Berg", "Signed in with a passkey|You Ann Berg",]
    );
}

/// The first page says what tools did since the last visit, and a visit ends with half an hour of nothing.
#[laravel::test]
async fn the_first_page_says_what_ai_tools_did_meanwhile(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "contributor").await;
    let first = ann.write("page", "Opening hours", "We close at 16").await;
    let second = ann.write("page", "Prices", "It's 100").await;
    let mut tool = connected(&mut ann, &tool::USUAL).await;
    tool.call("edit_content", edit(&first, "We close at 17")).await;
    let html = ann.get("/dashboard").await.text();
    assert!(
        html.contains("What AI tools did") && html.contains("Edited"),
        "the first visit has everything"
    );

    // Someone opens a page now and then, and it stays the same visit.
    app.travel(20.minutes());
    ann.get("/dashboard").await.assert_see("What AI tools did");
    app.travel(35.minutes());
    tool.refresh().await;
    tool.call("edit_content", edit(&second, "It's 90")).await;
    app.travel(1.hour());
    let section = |html: &str| {
        let (_, rest) = html.split_once("id=\"home-ai\"").unwrap();
        words(rest.split("</section>").next().unwrap().split_once('>').unwrap().1)
    };
    for _ in 0..2 {
        let said = section(&ann.get("/dashboard").await.text());
        assert!(
            said.starts_with("AI tools since you were last here Event log Prices Edited AI Claude"),
            "{said}"
        );
        assert!(!said.contains("Opening hours"), "{said}");
        app.travel(10.minutes());
    }
    // Two changes to one page are one line.
    tool.refresh().await;
    let first = now(&mut ann, &first).await;
    tool.call("edit_content", edit(&first, "We close at 18")).await;
    let first = now(&mut ann, &first).await;
    tool.call("edit_content", edit(&first, "We close at 19")).await;
    let said = section(&ann.get("/dashboard").await.text());
    assert!(said.contains("Opening hours Edited · 2 changes"), "{said}");

    // Someone who may not see these pages hears nothing about them.
    bo.get("/dashboard").await.assert_ok().assert_dont_see("id=\"home-ai\"");
    app.travel(2.hours());
    ann.get("/dashboard").await.assert_dont_see("id=\"home-ai\"");
}

/// Everything that a person or a tool chose is left out of what goes into a report, wherever it could come from.
#[laravel::test]
async fn what_is_copied_for_a_report_has_no_content_no_names_and_no_addresses(app: Application) {
    const REPORT: &str = "/dashboard/log/report";
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let entry = ann.write("page", "Opening hours", "Nobody may see this").await;
    let entry = ann.act(&entry, "publish").await;
    let tool = connected(&mut bo, &tool::USUAL).await;
    tool.call("edit_content", edit(&entry, "We close at 18")).await;
    let seen = json!({ "id": entry["id"], "version": now(&mut ann, &entry).await["version"] });
    for _ in 0..3 {
        tool.refused("publish_content", seen.clone()).await;
    }
    ann.sign_in().await;

    ann.get(LOG).await.assert_see(REPORT);
    let page = ann.get(REPORT).await;
    page.assert_ok();
    let html = page.text();
    let text = html
        .split_once("<textarea")
        .unwrap()
        .1
        .split_once("</textarea>")
        .unwrap()
        .0;
    let text = text.replace("&#x2f;", "/");
    for expected in [
        &format!("Componentor {}", env!("CARGO_PKG_VERSION")),
        "Database: ",
        "person 1  signed_in",
        "AI tool 1 for person 2  edit  entry 1",
        "AI tool 1 for person 2  refused: publish  entry 1  3 times",
        "person 1  publish  entry 1",
        "connection 1",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let ids = [
        entry["id"].as_str().unwrap().to_owned(),
        id_of(&app, ANN.1).await.to_string(),
    ];
    let secrets = [
        "Opening",
        "opening-hours",
        "Nobody may",
        "We close",
        "The Shop",
        "Ann",
        "Berg",
        "Bo",
        "@",
        "Claude",
        "claude",
        "192.0.2",
        "localhost",
        "http",
        &tool.access,
        &ids[0],
        &ids[1],
    ];
    for secret in secrets {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    // Whoever may read the log may copy it, and nobody else.
    let mut cy = invited(&mut ann, ("Cy", "cy@example.com"), "author").await;
    cy.get(REPORT).await.assert_status(403);
    app.get(REPORT)
        .await
        .assert_redirect_to(format!("/dashboard/sign-in?next={REPORT}"));
}

/// The database could have been changed by somebody else, or by a newer version.
#[laravel::test]
async fn strange_words_in_the_log_are_not_copied(app: Application) {
    let mut ann = ann(&app).await;
    laravel::db::table("audit_log")
        .update(laravel::db::values! { action: "https://a.example/ann@example.com" })
        .await
        .unwrap();
    let html = ann.get("/dashboard/log/report").await.assert_ok().text();
    assert!(!html.contains("a.example"));
}
