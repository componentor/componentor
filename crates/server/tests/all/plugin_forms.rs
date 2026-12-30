//! The forms plugin in a site (record 0018, Decision 47): somebody puts a form on a page, visitors answer, and the answers are in
//! the dashboard. How it reads an answer is tested in `plugins/forms`.

use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::page::Elements;
use componentor_plugin_package::elements::Own;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, forms, install};
use super::support::*;

const PAGE: &str = "/dashboard/plugins/forms/pages/answers";

/// A contact form in a section, with one of each kind of question.
fn contact() -> Value {
    let one = |ty: &str, props: Value| json!({ "type": format!("forms/{ty}"), "props": props });
    let holds = |ty: &str, props: Value, inner: &str| {
        let inside: Vec<_> = ["Rye", "Spelt"].map(|text| one(inner, json!({ "text": text }))).into();
        json!({ "type": format!("forms/{ty}"), "props": props, "slots": { "default": inside } })
    };
    let form = json!({
        "type": "forms/form",
        "props": { "name": "Contact", "button": "Send it", "thanks": "We call you tomorrow." },
        "slots": { "default": [
            one("question", json!({ "label": "Your name", "required": true })),
            one("question", json!({ "label": "Email", "kind": "email", "required": true })),
            { "type": "core/container", "slots": { "default": [
                one("question", json!({ "label": "Message", "kind": "long", "help": "Take your time" })),
            ] } },
            holds("choice", json!({ "label": "Bread" }), "option"),
            holds("several", json!({ "label": "More" }), "check"),
            holds("dropdown", json!({ "label": "Size" }), "dropdown-option"),
        ] },
    });
    json!({ "root": [{ "type": "core/section", "slots": { "default": [form] } }] })
}

/// The texts in an example that people read.
fn texts_in(json: &Value, found: &mut Vec<String>) {
    match json {
        Value::Object(members) => {
            for (name, value) in members {
                match value {
                    Value::String(text) if !["type", "kind"].contains(&name.as_str()) => found.push(text.clone()),
                    other => texts_in(other, found),
                }
            }
        }
        Value::Array(all) => all.iter().for_each(|one| texts_in(one, found)),
        _ => {}
    }
}

/// Nobody has to translate a new form on a Norwegian page.
#[test]
fn a_new_form_is_in_the_language_of_the_page() {
    let own = Own::read(&World::new().of_folder("forms", b"\0asm\x01\0\0\0")).unwrap();
    let folders: Vec<_> = own.folders(false).collect();
    let set = Elements::built_in().with(&folders).unwrap();
    let [english, norwegian] = ["en", "nb"].map(|of_page| {
        let catalog = set.catalog("en", of_page);
        let ours = catalog["elements"].as_array().unwrap().iter();
        let ours = ours.filter(|one| one["type"].as_str().unwrap().starts_with("forms/"));
        let texts = ours.map(|one| {
            let mut texts = Vec::new();
            texts_in(&one["example"], &mut texts);
            assert!(!texts.is_empty(), "{one}");
            (one["type"].as_str().unwrap().to_owned(), texts)
        });
        texts.collect::<Vec<_>>()
    });
    assert_eq!((english.len(), norwegian.len()), (8, 8));
    for ((ty, english), (_, norwegian)) in english.iter().zip(&norwegian) {
        assert_eq!(english.len(), norwegian.len());
        for (one, other) in english.iter().zip(norwegian) {
            // A button to send with is called the same in both.
            assert!(one != other || one == "Send", "{ty}: {one}");
        }
    }
    let form = &norwegian.iter().find(|(ty, _)| ty == "forms/form").unwrap().1;
    for text in ["Kontakt", "Navnet ditt", "E-post", "Hva gjelder det?"] {
        assert!(form.iter().any(|one| one == text), "{text}: {form:?}");
    }
}

/// The values of an attribute, in the order of the page.
fn all_of(html: &str, before: &str) -> Vec<String> {
    let parts = html.split(before).skip(1);
    parts.map(|part| part.split('"').next().unwrap().to_owned()).collect()
}

/// In a database of its own, because MySQL can't undo that a table was made.
#[laravel::test]
async fn a_visitor_answers_and_the_owner_reads_it(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || {
            let world = World::new();
            app.swap(world.plugins("one"));
            let ann = it_goes_all_the_way(app, &world).await;
            what_there_is_about_a_person_can_be_deleted(app, ann).await;
        })
        .await;
    })
    .await
}

async fn it_goes_all_the_way<'a>(app: &'a Application, world: &World) -> Browser<'a> {
    install(app, &world.of_folder("forms", forms())).await.unwrap();
    let mut ann = ann(app).await;
    let plugins = ann.get("/dashboard/plugins").await;
    plugins
        .assert_see("8 elements for your pages")
        .assert_see("A page here in the dashboard")
        .assert_see("<q><bdi>Answers</bdi></q>")
        .assert_see("It takes what visitors send in its forms")
        .assert_see("It keeps something about people");
    // An address for emails, on a site where nothing sends any. That loses no answer.
    let form = [("set-to", "ann@example.com")];
    let settings = "/dashboard/plugins/forms/settings";
    ann.post(settings, &form).await.assert_redirect_to(settings);
    ann.get(PAGE).await.assert_ok().assert_see("Nobody has answered yet.");
    let entry = ann
        .api("/content/page", json!({ "title": "Contact us", "content": contact() }))
        .await;
    ann.act(&entry, "publish").await;

    let html = app.get("/contact-us").await.text();
    let (_, form) = html.split_once("<form").unwrap();
    for part in [
        "action=\"/p/forms/send\"",
        "<span>Your name</span><input type=\"text\"",
        "type=\"email\"",
        "<small>Take your time</small>",
        "<textarea",
        "<legend>Bread",
        "<option value=\"\">Choose…</option><option value=\"Rye\"",
        "(optional)",
        "Send it</button>",
    ] {
        assert!(form.contains(part), "{part}: {form}");
    }
    let from = all_of(form, "name=\"_from\" value=\"").remove(0);
    let names: Vec<_> = all_of(form, " name=\"")
        .into_iter()
        .filter(|name| name.len() == 10)
        .collect();
    // The names of the choices are the same for each of them.
    let [name, email, message, bread, _, more, _, size] = names.as_slice() else {
        panic!("{names:?}")
    };
    let send = async |form: &[(&str, &str)]| -> TestResponse {
        let form = [&[("_from", from.as_str())], form].concat();
        app.post("/p/forms/send")
            .form(&form)
            .header("sec-fetch-site", "same-origin")
            .await
    };

    let wrong = send(&[(name, ""), (email, "bo")]).await;
    assert_eq!(wrong.status().as_u16(), 422);
    wrong
        .assert_see("“Your name” must be answered.")
        .assert_see("Email")
        .assert_see("Contact us");
    // A program fills in everything, and hears nothing else than a person.
    let trap = send(&[("leave-empty", "x"), (name, "Bot"), (email, "bot@example.com")]).await;
    trap.assert_ok().assert_see("We call you tomorrow.");
    ann.get(PAGE).await.assert_see("Nobody has answered yet.");

    let answered = [
        (name.as_str(), "Bo <b>"),
        (email, "Bo@Example.com"),
        (message, "Hi\r\nTwo lines"),
        (bread, "Rye"),
        (more, "Rye"),
        (more, "Spelt"),
        (size, "Spelt"),
    ];
    let thanks = send(&answered).await;
    thanks
        .assert_ok()
        .assert_see("Thank you")
        .assert_see("We call you tomorrow.");
    let page = ann.get(PAGE).await;
    page.assert_ok()
        .assert_see("Bo@Example.com")
        .assert_see("All answers")
        .assert_see("<time");
    let html = page.text();
    let row = all_of(&html, "pages/answers?row=").remove(0);
    let one = format!("{PAGE}?row={row}");
    let page = ann.get(&one).await;
    page.assert_ok()
        .assert_see("Bo &lt;b&gt;")
        .assert_see("Rye, Spelt")
        .assert_see("Two lines")
        .assert_see("Contact us")
        .assert_see("deleted for good");
    let done = ann.post(&one, &[("action", "delete"), ("row", &row)]).await;
    done.assert_redirect_to(PAGE);
    ann.follow(&done)
        .await
        .assert_see("The answer is deleted.")
        .assert_see("Nobody has answered yet.");
    let again = ann.post(&one, &[("action", "delete"), ("row", &row)]).await;
    ann.follow(&again).await.assert_see("isn’t there any more");
    ann
}

const PERSON: &str = "/dashboard/personal-data";

/// Bo is a user, and has sent the form twice. Eva has once.
async fn what_there_is_about_a_person_can_be_deleted(app: &Application, mut ann: Browser<'_>) {
    let mut bo = invited(&mut ann, BO, "author").await;
    let html = app.get("/contact-us").await.text();
    let from = all_of(&html, "name=\"_from\" value=\"").remove(0);
    let names: Vec<_> = all_of(&html, " name=\"")
        .into_iter()
        .filter(|name| name.len() == 10)
        .collect();
    for (name, email) in [("Bo", "BO@example.com"), ("Bo", BO.1), ("Eva", "eva@example.com")] {
        let form = [("_from", from.as_str()), (&names[0], name), (&names[1], email)];
        let sent = app
            .post("/p/forms/send")
            .form(form)
            .header("sec-fetch-site", "same-origin");
        sent.await.assert_ok();
    }

    // Whoever isn't an administrator finds nobody.
    for answer in [
        bo.get(PERSON).await,
        bo.post(PERSON, &[("email", "eva@example.com")]).await,
        bo.post(&format!("{PERSON}/copy"), &[]).await,
        bo.post(&format!("{PERSON}/delete"), &[]).await,
    ] {
        assert_eq!(answer.status().as_u16(), 403);
    }

    // The dashboard says so when a user is deleted, and shows the way.
    let id = id_of(app, BO.1).await;
    let done = ann.post(&format!("/dashboard/users/{id}/remove"), &[]).await;
    let page = ann.follow(&done).await;
    page.assert_see("Plugins still have something about Bo")
        .assert_see("Forms. It isn’t deleted")
        .assert_see(PERSON);
    ann.get("/dashboard/users")
        .await
        .assert_dont_see("still have something");
    let page = ann.get(PERSON).await;
    page.assert_ok()
        .assert_see(BO.1)
        .assert_see("2 things about this person")
        .assert_see("Delete it");
    let html = page.text();
    let names: Vec<_> = html
        .split("<dt>")
        .skip(1)
        .take(7)
        .map(|part| part.split('<').next().unwrap())
        .collect();
    let order = [
        "What they wrote",
        "Form",
        "Page",
        "Address of the page",
        "When",
        "From",
        "Email",
    ];
    assert_eq!(names, order);
    // The day and the time, and not only what is short.
    assert!(html.contains("<time datetime=") && !html.contains("data-day"), "{html}");
    page.assert_see("<dt>What they wrote</dt>")
        .assert_see("<small>Your name</small> Bo</li>")
        .assert_dont_see("eva@");
    let file = ann.post(&format!("{PERSON}/copy"), &[]).await;
    file.assert_ok()
        .assert_header("content-disposition", "attachment; filename=\"personal-data.json\"");
    let file: Value = file.json();
    assert_eq!(file["found"].as_array().unwrap().len(), 2);
    assert_eq!(
        (&file["email"], &file["found"][0]["plugin"]),
        (&json!(BO.1), &json!("forms"))
    );
    // The names are there for the person who gets it.
    let first = &file["found"][0];
    assert_eq!(
        (&first["plugin_name"], &first["table_name"]),
        (&json!("Forms"), &json!("Answers"))
    );
    let values = first["values"].as_array().unwrap();
    let names: Vec<_> = values.iter().map(|one| one["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "What they wrote",
            "Form",
            "Page",
            "Address of the page",
            "When",
            "From",
            "Email"
        ]
    );
    assert_eq!(
        (&values[0]["column"], &values[0]["value"][0]),
        (&json!("said"), &json!({ "name": "Your name", "value": "Bo" }))
    );
    let when = values[4]["value"].as_str().unwrap();
    assert!(when.starts_with("20") && when.ends_with('Z'), "{when}");
    let done = ann.post(&format!("{PERSON}/delete"), &[]).await;
    done.assert_redirect_to(PERSON);
    ann.follow(&done)
        .await
        .assert_see("2 things are deleted.")
        .assert_see("nothing about this person");
    assert_eq!(
        (
            logged("personal_data_copied").await,
            logged("personal_data_deleted").await
        ),
        (1, 1)
    );

    // Anybody can be looked for, and no address of a page says who.
    ann.post(PERSON, &[("email", "")]).await.assert_redirect_to(PERSON);
    ann.get(PERSON).await.assert_see("Email address");
    let wrong = ann.post(PERSON, &[("email", "eva")]).await;
    assert_eq!(wrong.status().as_u16(), 422);
    wrong.assert_see("isn’t an email address");
    let found = ann.post(PERSON, &[("email", "Eva@Example.com")]).await;
    found.assert_redirect_to(PERSON);
    ann.follow(&found).await.assert_see("one thing about this person");
    // Not without a fresh sign-in.
    app.travel(1.hour());
    let done = ann.post(&format!("{PERSON}/delete"), &[]).await;
    done.assert_redirect_to(format!("/dashboard/confirm?next={PERSON}"));
    ann.get("/dashboard/plugins/forms/pages/answers")
        .await
        .assert_see("eva@example.com");
}
