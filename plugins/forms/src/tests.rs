use componentor_plugin_sdk::pages::Asked;
use componentor_plugin_sdk::testing::Site;
use serde_json::{Value, json};

use super::*;

fn form() -> Inside {
    let one = |id: &str, ty: &str, props: Value, inside: Value| json!({ "id": id, "type": format!("forms/{ty}"), "props": props, "inside": inside });
    let options = |ty: &str| {
        json!([
            one("o", ty, json!({ "text": "Rye" }), json!([])),
            one("p", ty, json!({ "text": "Spelt" }), json!([]))
        ])
    };
    let box_ = json!({ "id": "box", "type": "core/container", "inside": [
        one("mail", "question", json!({ "label": "Email", "kind": "email" }), json!([])),
        one("many", "question", json!({ "label": "How many", "kind": "number" }), json!([])),
    ] });
    let inside = json!([
        one(
            "name",
            "question",
            json!({ "label": "Your name", "required": true }),
            json!([])
        ),
        box_,
        one("bread", "choice", json!({ "label": "Bread" }), options("option")),
        one(
            "size",
            "dropdown",
            json!({ "label": "Size" }),
            options("dropdown-option")
        ),
        one("more", "several", json!({ "label": "More" }), options("check")),
        one("note", "question", json!({ "kind": "long" }), json!([])),
    ]);
    serde_json::from_value(json!({ "id": "form", "type": "forms/form", "inside": inside })).unwrap()
}

fn answered(all: &[(&str, &[&str])]) -> Result<Read, Vec<String>> {
    let fields = all
        .iter()
        .map(|(name, all)| ((*name).to_owned(), all.iter().map(|one| (*one).to_owned()).collect()));
    read(&form(), &fields.collect(), Words::of("en"))
}

#[test]
fn answers_go_with_their_questions() {
    let read = answered(&[
        ("name", &[" Bo "]),
        ("mail", &["Bo@Example.com"]),
        ("bread", &["Rye", "Spelt"]),
        ("size", &["Spelt", "Rye"]),
        ("more", &["Rye", "Spelt", "Cake"]),
        ("note", &["Hi\nthere"]),
        ("other", &["x"]),
    ]);
    let read = read.unwrap();
    let said: Vec<_> = read
        .said
        .iter()
        .map(|(asked, said)| (asked.as_str(), said.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("Your name", "Bo"),
            ("Email", "Bo@Example.com"),
            ("Bread", "Rye"),
            ("Size", "Spelt"),
            ("More", "Rye, Spelt"),
            ("Question", "Hi\nthere")
        ]
    );
    assert_eq!(
        (read.who.as_str(), read.email.as_deref()),
        ("Bo@Example.com", Some("Bo@Example.com"))
    );
    assert_eq!(answered(&[("name", &["Bo"])]).unwrap().who, "Bo");
}

#[test]
fn what_is_wrong_is_said_all_at_once() {
    let wrong = answered(&[
        ("name", &[" "]),
        ("mail", &["bo@home"]),
        ("many", &["some"]),
        ("bread", &["Cake"]),
        ("size", &["Cake"]),
    ]);
    assert_eq!(
        wrong.unwrap_err(),
        [
            "“Your name” must be answered.",
            "The answer to “Email” isn’t in the right form.",
            "The answer to “How many” isn’t in the right form.",
        ]
    );
    let long = "x".repeat(LONGEST + 1);
    let wrong = answered(&[("name", &["Bo"]), ("note", &[&long])]).unwrap_err();
    assert_eq!(wrong, ["“Question” has too long an answer."]);
    let empty = read(&Inside::default(), &BTreeMap::new(), Words::of("nb"));
    assert_eq!(empty.unwrap_err(), ["Ingenting er fylt ut."]);
}

#[test]
fn each_kind_takes_what_people_write() {
    for (kind, said, is_right) in [
        ("email", "a.b+c@example.com", true),
        ("email", "a@b@example.com", false),
        ("email", "a b@example.com", false),
        ("number", "1 200,5", true),
        ("number", "-3", true),
        ("number", "nan", false),
        ("number", "1e999", false),
        ("phone", "+47 22 22 55 55", true),
        ("phone", "none", false),
        ("date", "2027-01-31", true),
        ("date", "soon", false),
        ("text", "anything", true),
    ] {
        assert_eq!(fits(kind, said), is_right, "{kind} {said}");
    }
}

/// Everything together, with a site that isn't one.
#[test]
fn an_answer_is_kept_told_and_shown() {
    let site = Site::new(include_str!("../plugin.json")).setting("to", "ann@example.com");
    let came = |name: &str| Came {
        method: "POST".to_owned(),
        language: "en".to_owned(),
        fields: BTreeMap::from([("name".to_owned(), vec![name.to_owned()])]),
        from: serde_json::from_value(json!({
            "title": "Contact us", "element": form(),
            "entry": { "id": "1", "type": "page", "language": "en", "address": "/contact-us" },
        }))
        .unwrap(),
        ..Came::default()
    };
    assert_eq!(site.run(|| send(came(""))).unwrap().status, 422);
    assert!(site.rows("answers").is_empty() && site.letters().is_empty());
    assert_eq!(site.run(|| send(came("Bo"))).unwrap().status, 200);
    let row = &site.rows("answers")[0];
    assert_eq!((&row["who"], &row["address"]), (&json!("Bo"), &json!("/contact-us")));
    assert!(site.letters()[0].text.contains("Your name\nBo"));

    let query = BTreeMap::from([("row".to_owned(), row["id"].as_str().unwrap().to_owned())]);
    let language = "en".to_owned();
    let page = site.run(|| answers::show(Asked { language, query })).unwrap();
    assert_eq!(page.title.as_deref(), Some("Bo"));
}
