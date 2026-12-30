use std::collections::BTreeSet;

use serde_json::{Map, Value as Json, json};

use super::rows::{self, Difference, RowPlace};
use super::{Field, Fields, Moment};
use crate::page::BlockId;

const A: &str = "aaaaaaaaaa";
const B: &str = "bbbbbbbbbb";
const C: &str = "cccccccccc";
const D: &str = "dddddddddd";
const ID: &str = "0197a5c0-0000-7000-8000-000000000001";
const OTHER: &str = "0197a5c0-0000-7000-8000-000000000002";

fn values(json: Json) -> Map<String, Json> {
    json.as_object().unwrap().clone()
}

fn steps(rows: &[(&str, &str)]) -> Map<String, Json> {
    let rows: Json = rows
        .iter()
        .map(|(id, text)| json!({ "_id": id, "text": text }))
        .collect();
    values(json!({ "steps": rows }))
}

fn differ(was: &Map<String, Json>, now: &Map<String, Json>) -> Vec<String> {
    let name = |one| match one {
        Difference::At(place) => place,
        Difference::Order(place) => format!("order of {place}"),
    };
    rows::differences(was, now).into_iter().map(name).collect()
}

fn ids(values: &Map<String, Json>, place: &str) -> Vec<String> {
    serde_json::from_value(rows::order(values, place)).unwrap()
}

#[test]
fn what_differs_is_told_at_the_innermost_place() {
    let was = values(json!({
        "price": 1,
        "address": { "street": "Quay 1", "city": "Bergen" },
        "link": { "url": "/a", "text": "A" },
        "steps": [{ "_id": A, "text": "Mix" }, { "_id": B, "parts": [{ "_id": C, "grams": 5 }] }],
        "photos": [{ "_id": D, "picture": ID }],
    }));
    let mut now = was.clone();
    now["address"]["street"] = "Quay 2".into();
    now["link"]["text"] = "B".into();
    now["steps"][1]["parts"][0]["grams"] = 6.into();
    now["photos"][0]["description"] = "A loaf".into();
    assert_eq!(
        differ(&was, &now),
        [
            "address.street".to_owned(),
            "link".into(),
            format!("photos.#{D}"),
            format!("steps.#{B}.parts.#{C}.grams"),
        ]
    );
    assert_eq!(differ(&was, &values(json!({ "price": 1 }))).len(), 6);
    assert_eq!(
        differ(&steps(&[(A, "1"), (B, "2")]), &steps(&[(C, "3"), (B, "2"), (A, "1")])),
        [format!("steps.#{C}"), "order of steps".into()]
    );
    // A row of another kind is another row.
    let of = |layout: &str| values(json!({ "steps": [{ "_id": A, "layout": layout, "text": "Mix" }] }));
    assert_eq!(differ(&of("one"), &of("two")), [format!("steps.#{A}")]);
}

#[test]
fn what_differs_can_be_taken_over_part_by_part() {
    let was = values(json!({
        "address": { "street": "Quay 1" },
        "steps": [{ "_id": A, "text": "Mix" }, { "_id": B }, { "_id": C, "parts": [{ "_id": D, "grams": 5 }] }],
    }));
    let now = values(json!({
        "address": { "city": "Bergen" },
        "price": 5,
        "steps": [{ "_id": C, "parts": [] }, { "_id": "eeeeeeeeee", "text": "New" }, { "_id": A, "text": "Stir" }],
    }));
    for (from, to) in [(&was, &now), (&now, &was)] {
        let mut made = from.clone();
        for one in rows::differences(from, to) {
            rows::take(&mut made, &one, to);
            assert!(rows::is_same(&made, to, &one), "{one:?} in {made:?}");
        }
        assert_eq!(differ(&made, to), Vec::<String>::new());
    }
}

#[test]
fn a_row_that_goes_or_moves_leaves_the_others_as_they_are() {
    let start = steps(&[(A, "1"), (B, "2"), (C, "3")]);
    let row = |id: &str| format!("steps.#{id}");
    let mut now = start.clone();
    assert_eq!(
        rows::move_to(&mut now, &row(C), &RowPlace::Before(row(A))).unwrap(),
        row(C)
    );
    assert_eq!(ids(&now, "steps"), [C, A, B]);
    rows::move_to(&mut now, &row(C), &RowPlace::EndOf("steps".into())).unwrap();
    assert_eq!(now, start);
    rows::insert(&mut now, json!({ "_id": D }), &RowPlace::After(row(A))).unwrap();
    assert_eq!(ids(&now, "steps"), [A, D, B, C]);
    for id in [A, B, C, D] {
        rows::remove(&mut now, &row(id)).unwrap();
    }
    assert_eq!(now, Map::new());
    for error in [
        rows::remove(&mut now, &row(A)).unwrap_err(),
        rows::set(&mut now, &format!("{}.text", row(A)), "x".into()).unwrap_err(),
    ] {
        assert!(matches!(error, crate::Error::ReadAgain(_)), "{error:?}");
    }
    rows::insert(&mut now, json!({ "_id": D }), &RowPlace::EndOf("box.steps".into())).unwrap();
    assert_eq!(ids(&now, "box.steps"), [D]);
}

#[test]
fn a_row_is_found_where_somebody_else_has_put_it() {
    let mut now = values(json!({ "days": [
        { "_id": A, "talks": [{ "_id": C, "title": "Bread" }] },
        { "_id": B },
    ] }));
    let (from, to) = (format!("days.#{A}.talks.#{C}"), format!("days.#{B}.talks"));
    rows::move_to(&mut now, &from, &RowPlace::EndOf(to.clone())).unwrap();
    assert_eq!(
        now["days"],
        json!([{ "_id": A }, { "_id": B, "talks": [{ "_id": C, "title": "Bread" }] }])
    );
    let title = format!("{from}.title");
    assert_eq!(rows::now(&now, &title), Some(format!("{to}.#{C}.title")));
    assert_eq!(rows::now(&now, &format!("days.#{D}.title")), None);
    let into_itself = rows::move_to(&mut now, &format!("days.#{B}"), &RowPlace::EndOf(to));
    assert!(into_itself.unwrap_err().to_string().contains("can't go into itself"));
}

#[test]
fn rows_get_ids_and_keep_them() {
    let give = |value: &mut Json, was: Option<&Json>| rows::with_ids(value, was, "steps", &mut BTreeSet::new());
    let mut first = json!([{ "text": "Mix", "parts": [{ "grams": 1 }] }, { "text": "Bake" }]);
    let mut again = first.clone();
    give(&mut first, None);
    give(&mut again, None);
    assert_eq!(first, again, "the same list has the same ids each time");
    let all = rows::ids(&values(json!({ "steps": first })));
    assert_eq!(all.len(), 3);
    // Somebody sends the whole list without them, with one more.
    let mut whole = json!([{ "text": "Stir" }, { "text": "Bake" }, { "text": "Eat" }]);
    give(&mut whole, Some(&first));
    assert_eq!(
        [&whole[0]["_id"], &whole[1]["_id"]],
        [&first[0]["_id"], &first[1]["_id"]]
    );
    // A copy has none that is there already.
    let mut copy = first[0].clone();
    let mut taken = all.clone();
    rows::as_copy(&mut copy, D.parse::<BlockId>().unwrap(), &mut taken);
    assert_eq!(copy["_id"], D);
    assert!(!all.contains(&copy["parts"][0]["_id"].as_str().unwrap().parse().unwrap()));
}

#[test]
fn two_lists_become_one() {
    let both = |base: Json, mine: Json, theirs: Json| rows::lists_together(&base, &mine, &theirs).unwrap();
    assert_eq!(
        both(json!([1, 2]), json!([1, 2, 3]), json!([4, 1, 2])),
        json!([4, 1, 2, 3])
    );
    assert_eq!(both(json!([1, 2]), json!([2]), json!([1, 2, 5])), json!([2, 5]));
    assert_eq!(both(json!([1, 2]), json!([2, 1]), json!([1])), json!([1]));
    assert_eq!(both(Json::Null, json!([1]), json!([2])), json!([2, 1]));
    assert_eq!(both(json!([1]), Json::Null, json!([1])), Json::Null);
}

fn schema() -> Fields {
    let fields = json!([
        { "name": "file", "type": "file" },
        { "name": "photos", "type": "gallery" },
        { "name": "steps", "type": "repeater", "fields": [
            { "name": "grams", "type": "number", "required": true },
            { "name": "picture", "type": "image" },
        ] },
        { "name": "parts", "type": "flexible_content", "layouts": [
            { "name": "quote", "fields": [{ "name": "text", "type": "text" }] },
        ] },
    ]);
    Fields(Field::read_new(&fields).unwrap())
}

const DRAFT: Moment = Moment {
    new: false,
    complete: false,
    was_complete: false,
};

#[test]
fn the_field_at_a_place() {
    let values = values(json!({ "parts": [{ "_id": A, "layout": "quote" }] }));
    let name = |place: &str| schema().at(&values, place).map(|field| field.name.clone());
    assert_eq!(name("file").as_deref(), Some("file"));
    assert_eq!(name(&format!("steps.#{A}.grams")).as_deref(), Some("grams"));
    assert_eq!(name(&format!("parts.#{A}.text")).as_deref(), Some("text"));
    assert_eq!(name(&format!("parts.#{B}.text")), None);
    assert_eq!(name(&format!("steps.#{A}")), None);
}

#[test]
fn galleries_and_files_hold_what_is_in_the_library() {
    let now = values(json!({ "file": ID, "photos": [ID, { "_id": A, "picture": OTHER, "description": "A loaf" }] }));
    let checked = schema().check(&Map::new(), &now, "a recipe", DRAFT).unwrap();
    assert_eq!(
        checked.values["photos"],
        json!([{ "picture": ID }, { "_id": A, "picture": OTHER, "description": "A loaf" }])
    );
    let places: Vec<&str> = checked
        .new_pointers
        .iter()
        .map(|pointer| pointer.place.as_str())
        .collect();
    assert_eq!(places, ["file", "photos.0", "photos.1"]);
    let mut left = checked.values;
    schema().lose(&mut left, &[ID.parse().unwrap()].into());
    assert_eq!(
        Json::Object(left),
        json!({ "photos": [{ "_id": A, "picture": OTHER, "description": "A loaf" }] })
    );
    for wrong in [
        json!([{ "description": "None" }]),
        json!([{ "_id": "x", "picture": ID }]),
    ] {
        assert!(
            schema()
                .check(&Map::new(), &values(json!({ "photos": wrong })), "a recipe", DRAFT)
                .is_err()
        );
    }
}

/// So a field that is gone from the definition stands in nobody's way.
#[test]
fn what_is_as_it_was_in_a_row_is_kept() {
    let was = values(json!({ "steps": [{ "_id": A, "grams": 1, "old": "kept" }, { "_id": B, "grams": "many" }] }));
    let mut now = was.clone();
    now["steps"][0]["grams"] = 2.into();
    assert_eq!(schema().check(&was, &now, "a recipe", DRAFT).unwrap().values, now);
    now["steps"][0]["old"] = "changed".into();
    assert!(schema().check(&was, &now, "a recipe", DRAFT).is_err());
    // What is required is still missed when the entry must be complete.
    let was = values(json!({ "steps": [{ "_id": A, "grams": 1 }, { "_id": B }] }));
    let mut now = was.clone();
    now["steps"][0]["grams"] = 2.into();
    let live = Moment {
        complete: true,
        was_complete: true,
        ..DRAFT
    };
    let crate::Error::Fields(problems) = schema().check(&was, &now, "a recipe", live).unwrap_err() else {
        panic!("something is required");
    };
    assert_eq!(problems[0].field, "steps.1.grams");
}

/// The dashboard works out the edits, and tests that they are the ones in this file.
#[test]
fn the_edits_of_the_dashboard_make_one_version_into_the_other() {
    let place = |json: &Json| {
        let (how, place) = json.as_object().unwrap().iter().next().unwrap();
        let place = place.as_str().unwrap().to_owned();
        match how.as_str() {
            "after" => RowPlace::After(place),
            "start_of" => RowPlace::StartOf(place),
            other => panic!("{other} isn't sent"),
        }
    };
    let cases: Json = serde_json::from_str(include_str!("rows.json")).unwrap();
    for case in cases.as_array().unwrap() {
        for edits in ["edits", "atOnce"] {
            let mut now = values(case["base"].clone());
            for edit in case[edits].as_array().unwrap() {
                let row = edit["row"].as_str().unwrap_or_default();
                match edit["do"].as_str().unwrap() {
                    "set_field" => {
                        let field = rows::now(&now, edit["field"].as_str().unwrap()).unwrap();
                        rows::set(&mut now, &field, edit["value"].clone()).unwrap();
                    }
                    "add_row" => drop(rows::insert(&mut now, edit["row"].clone(), &place(&edit["at"])).unwrap()),
                    "move_row" => drop(rows::move_to(&mut now, row, &place(&edit["at"])).unwrap()),
                    "remove_row" => drop(rows::remove(&mut now, row).unwrap()),
                    other => panic!("{other} isn't about fields"),
                }
            }
            assert_eq!(Json::Object(now), case["next"], "{edits} of {case}");
        }
    }
}
