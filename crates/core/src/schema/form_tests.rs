//! Making the fields of a content type.

use std::cell::Cell;

use serde_json::{Value as Json, json};

use super::form::{At, Beside, Form, Lack, has_value, name_from};
use super::{Field, Fields};
use crate::ports::Rng;
use crate::{Error, Result};

/// Counts, so that every id is another one.
#[derive(Default)]
struct Counting(Cell<u64>);

impl Rng for Counting {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        for byte in buffer {
            let next = self
                .0
                .get()
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0.set(next);
            *byte = next.to_be_bytes()[0];
        }
        Ok(())
    }
}

struct Making {
    form: Form,
    beside: Beside,
    rng: Counting,
}

impl Making {
    fn new() -> Self {
        Self {
            form: Form::default(),
            beside: Beside::default(),
            rng: Counting::default(),
        }
    }

    /// What is live has these fields, and so has the form.
    fn of(fields: &Json) -> Self {
        let live = Field::read_new(fields).unwrap();
        let form = Form::of(&live);
        Self {
            beside: Beside {
                taken: form.paths().into_values().collect(),
                live: Fields(live),
            },
            form,
            rng: Counting::default(),
        }
    }

    fn add(&mut self, field: &Json, at: &At) -> String {
        self.form.add(field, at, &self.beside, &self.rng).unwrap()
    }

    fn change(&mut self, name: &str, set: &Json) -> Result<Vec<(String, Json)>> {
        let mut form = self.form.clone();
        let over = form.change(name, set.as_object().unwrap(), None, &self.beside)?;
        self.form = form;
        Ok(over)
    }

    fn names(&self) -> Vec<String> {
        let all = self.form.fields().unwrap();
        all.into_iter().map(|field| field.name).collect()
    }
}

fn end() -> At {
    At::EndOf(None)
}

fn within(name: &str) -> At {
    At::EndOf(Some(name.into()))
}

fn text(label: &str) -> Json {
    json!({ "type": "text", "label": label })
}

#[test]
fn a_label_becomes_a_name_for_code() {
    for (label, name) in [
        ("Phone number", Some("phone_number")),
        ("Blåbær & rømme", Some("blabaer_romme")),
        ("  Größe (cm) ", Some("grosse_cm")),
        ("What's new?", Some("whats_new")),
        ("3 stops", Some("stops")),
        ("24/7", None),
        ("パン", None),
        ("", None),
    ] {
        assert_eq!(name_from(label).as_deref(), name, "{label}");
    }
    assert!(name_from(&"word ".repeat(40)).unwrap().len() <= 40);
}

#[test]
fn a_type_is_made_from_nothing() {
    let mut making = Making::new();
    let days = making.add(&json!({ "type": "repeater", "label": "Days" }), &end());
    assert_eq!(making.form.lacks(), [(days.clone(), Lack::Fields)]);
    assert!(making.form.whole_fields().is_err());
    making.add(&text("Title"), &within(&days));
    let kind = making.add(&json!({ "type": "select", "label": "Kind" }), &At::StartOf(None));
    assert_eq!(making.form.lacks(), [(kind.clone(), Lack::Choices)]);
    making
        .change(
            &kind,
            &json!({ "choices": ["By bus", { "label": "On foot" }, "By bus"] }),
        )
        .unwrap();
    assert!(making.form.lacks().is_empty());
    making.form.whole_fields().unwrap();
    assert_eq!(
        making.form.definitions(),
        json!([
            { "name": "kind", "label": "Kind", "type": "select", "choices": [
                { "value": "by_bus", "label": "By bus" },
                { "value": "on_foot", "label": "On foot" },
                { "value": "by_bus_2", "label": "By bus" },
            ] },
            { "name": "days", "label": "Days", "type": "repeater", "fields": [
                { "name": "title", "label": "Title", "type": "text" },
            ] },
        ])
    );
    // It's read as it was written.
    assert_eq!(Form::from_stored(&making.form.to_stored()).unwrap(), making.form);
}

#[test]
fn mixed_rows_have_kinds_and_only_kinds() {
    let mut making = Making::new();
    let parts = making.add(&json!({ "type": "flexible_content", "label": "Parts" }), &end());
    let rng = &making.rng;
    let wrong = making
        .form
        .clone()
        .add(&text("Price"), &within(&parts), &making.beside, rng);
    assert!(wrong.unwrap_err().to_string().contains("kinds of row"));
    let price = making.add(
        &json!({ "label": "Price", "fields": [text("What"), text("What")] }),
        &within(&parts),
    );
    let wrong = making
        .form
        .clone()
        .add(&json!({ "label": "Price" }), &end(), &making.beside, &making.rng);
    assert!(wrong.is_err());
    // This is what a row says its kind under.
    making.add(&text("Layout"), &within(&price));
    let paths: Vec<_> = making.form.paths().into_values().collect();
    for path in ["parts.price.what", "parts.price.what_2", "parts.price.layout_2"] {
        assert!(paths.iter().any(|one| one == path), "{path} in {paths:?}");
        making.form.get(path).unwrap();
    }
    assert!(
        making
            .form
            .clone()
            .add(&text("In"), &within("parts.price.what"), &making.beside, &making.rng)
            .is_err()
    );
}

#[test]
fn a_name_follows_the_label_until_it_is_live_or_given() {
    let mut making = Making::new();
    let phone = making.add(&text("Phone"), &end());
    making.change(&phone, &json!({ "label": "Mobile" })).unwrap();
    assert_eq!(making.names(), ["mobile"]);
    // Two can have the same label, and not the same name.
    let other = making.add(&text("Mobile"), &end());
    assert_eq!(making.names(), ["mobile", "mobile_2"]);
    making.change(&other, &json!({ "name": "cell" })).unwrap();
    making.change(&other, &json!({ "label": "Another" })).unwrap();
    assert_eq!(making.names(), ["mobile", "cell"]);
    assert!(making.change(&other, &json!({ "name": "mobile" })).is_err());
    assert!(making.change(&other, &json!({ "name": "A b" })).is_err());

    let live = making.form.whole_fields().unwrap();
    making.form = making.form.published();
    making.beside.live = Fields(live);
    making.beside.taken = making.form.paths().into_values().collect();
    making
        .change(&phone, &json!({ "label": "Phone at work", "help": "With the country" }))
        .unwrap();
    assert_eq!(making.names(), ["mobile", "cell"]);
    for set in [json!({ "name": "phone" }), json!({ "type": "number" })] {
        assert!(making.change(&phone, &set).unwrap_err().to_string().contains("is live"));
    }
    // What was taken away has its values under its name, so a new one gets another.
    making.form.remove(&phone).unwrap();
    making.add(&text("Mobile"), &end());
    assert_eq!(making.names(), ["cell", "mobile_2"]);
}

#[test]
fn a_field_goes_anywhere_with_everything_in_it() {
    let mut making = Making::of(&json!([
        { "name": "title", "type": "text" },
        { "name": "days", "type": "repeater", "fields": [
            { "name": "title", "type": "text" },
            { "name": "place", "type": "group", "fields": [{ "name": "street", "type": "text" }] },
        ] },
    ]));
    let Making { form, beside, .. } = &mut making;
    form.go("days", &At::Before("title".into()), beside).unwrap();
    assert!(form.go("days", &within("days"), beside).is_err());
    assert!(form.go("days", &within("days.place"), beside).is_err());
    form.go("title", &within("days"), beside).unwrap();
    assert_eq!(form.moved(), [("title".to_owned(), "days.title_2".to_owned())]);
    form.go("days.title_2", &end(), beside).unwrap();
    form.change("title_2", json!({ "name": "title" }).as_object().unwrap(), None, beside)
        .unwrap();
    assert!(form.moved().is_empty());
    form.go("days.place", &end(), beside).unwrap();
    form.go("title", &At::After("place".into()), beside).unwrap();
    assert_eq!(making.names(), ["days", "place", "title"]);
}

#[test]
fn a_copy_is_another_field() {
    let mut making = Making::of(&json!([
        { "name": "days", "label": "Days", "type": "repeater", "fields": [{ "name": "title", "label": "Title", "type": "text" }] },
    ]));
    let copy = making
        .form
        .duplicate("days", None, &making.beside, &making.rng)
        .unwrap();
    assert_eq!(making.names(), ["days", "days_2"]);
    assert_eq!(making.form.paths().len(), 4);
    making.change(&copy, &json!({ "label": "Nights" })).unwrap();
    assert_eq!(making.names(), ["days", "nights"]);
}

#[test]
fn a_condition_goes_along_with_what_it_is_about() {
    let mut making = Making::new();
    let kind = making.add(
        &json!({ "type": "select", "label": "Kind", "choices": ["Bus", "Boat"] }),
        &end(),
    );
    let mut line = text("Line");
    line["show_when"] = json!({ "field": "kind", "is": ["bus", "boat"] });
    making.add(&line, &end());
    making.change(&kind, &json!({ "label": "Travels by" })).unwrap();
    let choices = json!([{ "value": "bus", "label": "Coach" }, { "value": "boat", "label": "Boat" }]);
    making.change(&kind, &json!({ "choices": choices })).unwrap();
    let when = |making: &Making| making.form.get("line").unwrap().1.get("show_when").cloned();
    assert_eq!(
        when(&making),
        Some(json!({ "field": "travels_by", "is": ["coach", "boat"] }))
    );
    making
        .change(&kind, &json!({ "choices": [{ "value": "boat", "label": "Boat" }] }))
        .unwrap();
    assert_eq!(when(&making), Some(json!({ "field": "travels_by", "is": ["boat"] })));
    making.form.remove(&kind).unwrap();
    assert_eq!(when(&making), None);
}

#[test]
fn choices_that_entries_have_keep_their_values() {
    let mut making = Making::of(&json!([
        { "name": "kind", "type": "select", "choices": [{ "value": "bus", "label": "Bus" }], "default": "bus" },
    ]));
    let set = json!({ "choices": [{ "value": "bus", "label": "Coach" }, { "label": "Bus" }] });
    making.change("kind", &set).unwrap();
    let choices = making.form.get("kind").unwrap().1["choices"].clone();
    assert_eq!(
        (&choices[0]["value"], &choices[1]["value"]),
        (&json!("bus"), &json!("bus_2"))
    );
    // The default goes with the choice.
    making
        .change("kind", &json!({ "choices": [{ "value": "bus_2", "label": "Bus" }] }))
        .unwrap();
    assert!(!making.form.get("kind").unwrap().1.contains_key("default"));
}

#[test]
fn what_somebody_had_not_seen_is_told() {
    let mut making = Making::new();
    let phone = making.add(&text("Phone"), &end());
    let seen = json!({ "help": null, "required": null });
    making.change(&phone, &json!({ "help": "Theirs" })).unwrap();
    let set = json!({ "help": "Mine", "required": true });
    let (set, seen) = (set.as_object().unwrap(), seen.as_object());
    let over = making.form.change(&phone, set, seen, &making.beside).unwrap();
    assert_eq!(over, [("help".to_owned(), json!("Theirs"))]);
}

#[test]
fn what_is_wrong_is_refused_and_what_is_gone_is_read_again() {
    let mut making = Making::new();
    let phone = making.add(&text("Phone"), &end());
    for set in [
        json!({ "colour": 1 }),
        json!({ "fields": [] }),
        json!({ "_live": "x" }),
        json!({ "max_length": 0 }),
    ] {
        let mut form = making.form.clone();
        assert!(
            form.change(&phone, set.as_object().unwrap(), None, &making.beside)
                .is_err(),
            "{set}"
        );
    }
    for field in [
        json!([]),
        json!({ "label": "x" }),
        json!({ "type": "page" }),
        json!({ "type": "nothing" }),
    ] {
        let mut form = making.form.clone();
        assert!(
            form.add(&field, &end(), &making.beside, &making.rng).is_err(),
            "{field}"
        );
    }
    assert!(matches!(making.form.remove("mobile"), Err(Error::ReadAgain(_))));
}

#[test]
fn an_entry_is_asked_for_what_a_field_holds() {
    let values = json!({
        "empty": [],
        "days": [{ "_id": "a", "title": "One" }, { "_id": "b", "place": { "street": "Main" } }],
        "parts": [{ "_id": "c", "layout": "price", "what": 3 }],
        "yes": false,
    });
    let has = |path: &str| has_value(values.as_object().unwrap(), &path.split('.').collect::<Vec<_>>());
    for path in [
        "days",
        "days.title",
        "days.place.street",
        "parts.price",
        "parts.price.what",
        "yes",
    ] {
        assert!(has(path), "{path}");
    }
    for path in ["empty", "none", "days.other", "parts.quote", "parts.quote.what"] {
        assert!(!has(path), "{path}");
    }
}
