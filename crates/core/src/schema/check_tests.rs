//! Tests of definitions and of the values checked against them.

use serde_json::{Map, Value as Json, json};

use super::check::{MAX_BYTES, MAX_PROBLEMS, color, how_many_wrong, is_address};
use super::definition::{MAX_DEPTH, MAX_FIELDS, MAX_ROWS};
use super::{Field, Fields, Moment};
use crate::{Error, Id};

const DRAFT: Moment = moment(false, false, false);
const NEW: Moment = moment(true, false, false);
const PUBLISHING: Moment = moment(false, true, false);
const PUBLISHED: Moment = moment(false, true, true);

const fn moment(new: bool, complete: bool, was_complete: bool) -> Moment {
    Moment {
        new,
        complete,
        was_complete,
    }
}

fn fields(json: Json) -> Fields {
    Fields(Field::read_new(&json).unwrap())
}

fn map(json: Json) -> Map<String, Json> {
    json.as_object().unwrap().clone()
}

fn check(fields: &Fields, was: Json, now: Json, moment: Moment) -> Result<Json, String> {
    match fields.check(&map(was), &map(now), "the post type `recipe`", moment) {
        Ok(checked) => Ok(Json::Object(checked.values)),
        Err(error) => Err(error.to_string()),
    }
}

/// What one value of a field of this type is stored as, `null` for nothing, or what is wrong.
fn one(definition: Json, value: Json) -> Result<Json, String> {
    let mut definition = map(definition);
    definition.insert("name".into(), "x".into());
    let fields = fields(json!([definition]));
    check(&fields, json!({}), json!({ "x": value }), DRAFT).map(|values| values["x"].clone())
}

const ID: &str = "0193f0e2-0000-7000-8000-000000000001";

#[test]
fn values_get_one_form() {
    for (definition, value, stored) in [
        (json!({ "type": "text" }), json!("Hi"), json!("Hi")),
        (json!({ "type": "text" }), json!(""), json!(null)),
        (
            json!({ "type": "text", "multiline": true }),
            json!("a\r\nb\rc"),
            json!("a\nb\nc"),
        ),
        (json!({ "type": "text", "max_length": 3 }), json!("æøå"), json!("æøå")),
        (
            json!({ "type": "rich_text" }),
            json!("<paragraph id=\"k3v9x2m7qa\">a\nb</paragraph>"),
            json!({ "_text": [{ "id": "k3v9x2m7qa", "type": "core/paragraph", "version": 1, "props": { "text": "a b" } }] }),
        ),
        (json!({ "type": "number" }), json!(5.0), json!(5)),
        (json!({ "type": "number" }), json!(-0.0), json!(0)),
        (json!({ "type": "number" }), json!(" 12.5 "), json!(12.5)),
        (json!({ "type": "number" }), json!("  "), json!(null)),
        (json!({ "type": "number" }), json!(0.1 + 0.2), json!(0.3)),
        (json!({ "type": "number" }), json!(1.0 / 3.0), json!(0.333333333333333)),
        (json!({ "type": "number" }), json!(1.5e-20), json!(1.5e-20)),
        (
            json!({ "type": "number" }),
            json!(9_007_199_254_740_990_i64),
            json!(9_007_199_254_740_990_i64),
        ),
        (json!({ "type": "number", "min": 1, "max": 2 }), json!(2), json!(2)),
        (json!({ "type": "date" }), json!("2026-12-22"), json!("2026-12-22")),
        (
            json!({ "type": "date", "time": true }),
            json!("2026-12-22T10:00+01:00"),
            json!("2026-12-22T09:00:00Z"),
        ),
        (
            json!({ "type": "select", "choices": ["a", "b"] }),
            json!("b"),
            json!("b"),
        ),
        (
            json!({ "type": "select", "choices": ["a", "b"], "multiple": true }),
            json!("b"),
            json!(["b"]),
        ),
        (
            json!({ "type": "select", "choices": ["a", "b"], "multiple": true }),
            json!([]),
            json!(null),
        ),
        (json!({ "type": "true_false" }), json!(false), json!(false)),
        (json!({ "type": "image" }), json!(""), json!(null)),
        (json!({ "type": "image" }), json!({ "picture": null }), json!(null)),
        (
            json!({ "type": "image" }),
            json!(ID.to_uppercase()),
            json!({ "picture": ID }),
        ),
        (
            json!({ "type": "image" }),
            json!({ "picture": ID, "description": "A\nloaf", "decorative": false }),
            json!({ "picture": ID, "description": "A loaf" }),
        ),
        (
            json!({ "type": "image" }),
            json!({ "picture": ID, "description": "", "decorative": true }),
            json!({ "picture": ID, "decorative": true }),
        ),
        (
            json!({ "type": "image" }),
            json!({ "picture": ID, "only_shared": true, "decorative": false }),
            json!({ "picture": ID, "only_shared": true }),
        ),
        (
            json!({ "type": "image" }),
            json!({ "picture": ID, "only_shared": false }),
            json!({ "picture": ID }),
        ),
        (json!({ "type": "color" }), json!("#C0f"), json!("#cc00ff")),
        (json!({ "type": "color" }), json!("#C0392B80"), json!("#c0392b80")),
        (json!({ "type": "link" }), json!(" /about "), json!({ "url": "/about" })),
        (
            json!({ "type": "link" }),
            json!({ "url": "https://example.com", "text": "Hi", "new_tab": false }),
            json!({ "url": "https://example.com", "text": "Hi" }),
        ),
        (
            json!({ "type": "relation", "to": "posts" }),
            json!(ID.to_uppercase()),
            json!(ID),
        ),
        (
            json!({ "type": "relation", "to": "users", "multiple": true }),
            json!([ID]),
            json!([ID]),
        ),
        (
            json!({ "type": "group", "fields": [{ "name": "a", "type": "text" }] }),
            json!({ "a": "", "gone": null }),
            json!(null),
        ),
        (
            json!({ "type": "repeater", "fields": [{ "name": "a", "type": "number" }] }),
            json!([{ "a": "1" }, {}]),
            json!([{ "a": 1 }, {}]),
        ),
    ] {
        assert_eq!(
            one(definition.clone(), value.clone()),
            Ok(stored),
            "{definition}: {value}"
        );
    }
}

#[test]
fn a_wrong_value_says_what_is_wrong() {
    for (definition, value, message) in [
        (json!({ "type": "text" }), json!(5), "must be text, not a number"),
        (json!({ "type": "text" }), json!("a\nb"), "must be on one line"),
        (
            json!({ "type": "text" }),
            json!("a\0"),
            "contains a character that can't be stored (NUL)",
        ),
        (
            json!({ "type": "text", "max_length": 2 }),
            json!("æøå"),
            "holds at most 2 characters, and this has 3",
        ),
        (
            json!({ "type": "number" }),
            json!("many"),
            "must be a number, not `many`",
        ),
        (
            json!({ "type": "number" }),
            json!("0x10"),
            "must be a number, not `0x10`",
        ),
        (json!({ "type": "number" }), json!([1]), "must be a number, not a list"),
        (
            json!({ "type": "number", "whole": true }),
            json!(1.5),
            "must be a whole number, not 1.5",
        ),
        (
            json!({ "type": "number", "min": 1 }),
            json!(0),
            "must be at least 1, not 0",
        ),
        (
            json!({ "type": "number", "max": 1 }),
            json!(2),
            "must be at most 1, not 2",
        ),
        (
            json!({ "type": "number" }),
            json!(9_007_199_254_740_993_i64),
            "must be between -9007199254740991 and 9007199254740991, not 9007199254740993",
        ),
        (
            json!({ "type": "date" }),
            json!("22.12.2026"),
            "must be a date that exists, such as `2026-12-22`, not `22.12.2026`",
        ),
        (
            json!({ "type": "select", "choices": ["a", "b"] }),
            json!("c"),
            "must be one of `a`, `b`, not `c`",
        ),
        (
            json!({ "type": "select", "choices": ["a"] }),
            json!(["a"]),
            "holds only one, not a list",
        ),
        (
            json!({ "type": "select", "choices": ["a"], "multiple": true }),
            json!(["a", "a"]),
            "has \"a\" twice",
        ),
        (
            json!({ "type": "true_false" }),
            json!("yes"),
            "must be true or false, not text",
        ),
        (
            json!({ "type": "gallery" }),
            json!(ID),
            "must be a list of rows, not text",
        ),
        (
            json!({ "type": "file" }),
            json!("menu.pdf"),
            "must be the id of a file in the media library, not text",
        ),
        (
            json!({ "type": "image" }),
            json!("/media/a.webp"),
            "must be like {\"picture\": id, \"description\": \"A loaf\", \"decorative\": false}, with the id of a picture",
        ),
        (
            json!({ "type": "image" }),
            json!({ "picture": ID, "src": "/a" }),
            "holds `picture`, `description`, and `decorative` and `only_shared`, which are true or false",
        ),
        (
            json!({ "type": "color" }),
            json!("red"),
            "must be a color such as `#c0392b`, not `red`",
        ),
        (
            json!({ "type": "relation", "to": "posts" }),
            json!("bread"),
            "must be the id of an entry, not `bread`",
        ),
        (
            json!({ "type": "relation", "to": "posts", "multiple": true, "max": 1 }),
            json!([ID, ID]),
            "holds at most 1, and this has 2",
        ),
    ] {
        let error = one(definition.clone(), value.clone()).unwrap_err();
        assert_eq!(error, format!("`x` {message}"), "{definition}: {value}");
    }
    for bad in [
        json!(1),
        json!({ "text": "no address" }),
        json!({ "url": "/", "text": 5 }),
        json!({ "url": "/", "color": "red" }),
        json!("javascript:alert(1)"),
    ] {
        assert!(one(json!({ "type": "link" }), bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn a_problem_inside_rows_says_where() {
    let fields = fields(json!([
        { "name": "ingredients", "label": "Ingredients", "type": "repeater", "max": 2, "fields": [
            { "name": "grams", "label": "Grams", "type": "number" },
        ]},
        { "name": "parts", "label": "Parts", "type": "flexible_content", "layouts": [
            { "name": "quote", "fields": [{ "name": "text", "type": "text" }] },
            { "name": "line" },
        ]},
    ]));
    let wrong = |now| check(&fields, json!({}), now, DRAFT).unwrap_err();
    assert_eq!(
        wrong(json!({ "ingredients": [{ "grams": 1 }, { "grams": "some", "name": "Flour" }] })),
        "Ingredients, row 2, Grams (`ingredients.1.grams`) must be a number, not `some`. \
         Ingredients, row 2, name (`ingredients.1.name`) is not a field of this part. Its fields are `grams`"
    );
    assert!(wrong(json!({ "ingredients": [{}, {}, {}] })).ends_with("has 3 rows, and the most is 2"));
    assert!(wrong(json!({ "ingredients": {} })).contains("a list of rows, not an object"));
    assert!(wrong(json!({ "ingredients": [5] })).contains("row 1 (`ingredients.0`) must be an object"));
    assert!(wrong(json!({ "parts": [{ "layout": "video" }] })).contains("one of `quote`, `line`"));
    assert!(wrong(json!({ "parts": [{ "layout": "line", "text": "x" }] })).contains("which has none"));
    assert_eq!(
        wrong(json!({ "prise": 1 })),
        "`prise` is not a field of the post type `recipe`. Its fields are `ingredients`, `parts`"
    );
    let good = json!({ "parts": [{ "layout": "quote", "text": "Hi" }, { "layout": "line" }] });
    assert_eq!(check(&fields, json!({}), good.clone(), DRAFT), Ok(good));
}

#[test]
fn what_is_required_matters_once_it_is_published() {
    let fields = fields(json!([
        { "name": "price", "type": "number", "required": true },
        { "name": "kind", "type": "select", "choices": ["event", "news"] },
        { "name": "day", "type": "date", "required": true, "show_when": { "field": "kind", "is": ["event"] } },
        { "name": "open", "type": "true_false" },
        { "name": "why", "type": "text", "required": true, "show_when": { "field": "open", "is": [false] } },
        { "name": "seo", "type": "group", "fields": [{ "name": "title", "type": "text", "required": true }] },
        { "name": "rows", "type": "repeater", "min": 2, "fields": [
            { "name": "a", "type": "text", "required": true }
        ]},
    ]));
    let problems = |was: Json, now: Json, moment| match fields.check(&map(was), &map(now), "x", moment) {
        Ok(_) => vec![],
        Err(Error::Fields(problems)) => problems.into_iter().map(|problem| problem.field).collect(),
        Err(error) => panic!("{error}"),
    };
    let nothing: [&str; 0] = [];
    assert_eq!(problems(json!({}), json!({ "rows": [{}] }), DRAFT), nothing);
    assert_eq!(
        problems(json!({}), json!({}), PUBLISHING),
        ["price", "why", "seo.title"]
    );
    let rows = json!({ "price": 1, "open": true, "kind": "event", "seo": { "title": "x" }, "rows": [{}] });
    let missing = ["rows", "rows.0.a", "day"];
    assert_eq!(problems(json!({}), rows.clone(), PUBLISHING), missing);
    assert_eq!(
        problems(rows.clone(), rows.clone(), PUBLISHING),
        missing,
        "also when only the status changes"
    );
    assert_eq!(
        problems(rows.clone(), rows, PUBLISHED),
        nothing,
        "an edit of something else goes through"
    );
    assert_eq!(problems(json!({}), json!({ "open": true }), PUBLISHED), nothing);
    assert_eq!(
        problems(json!({ "price": 1 }), json!({ "price": "" }), PUBLISHED),
        ["price"]
    );
    assert_eq!(problems(json!({ "price": 1 }), json!({}), PUBLISHED), ["price"]);
    assert_eq!(
        problems(json!({ "price": 1 }), json!({ "price": "x" }), PUBLISHED),
        ["price"],
        "once"
    );
}

#[test]
fn a_new_entry_gets_defaults() {
    let fields = fields(json!([
        { "name": "color", "type": "color", "default": "#FFF" },
        { "name": "size", "type": "number", "default": 5, "required": true },
    ]));
    let given = |now, moment| check(&fields, json!({}), now, moment).unwrap();
    assert_eq!(given(json!({}), NEW), json!({ "color": "#ffffff", "size": 5 }));
    assert_eq!(
        given(json!({ "color": null }), NEW),
        json!({ "size": 5 }),
        "emptied on purpose"
    );
    assert_eq!(given(json!({}), DRAFT), json!({}));
    assert_eq!(given(json!({}), moment(true, true, false))["size"], json!(5));
}

/// Changing a definition never loses a value.
#[test]
fn values_from_before_a_change_are_kept_until_someone_changes_them() {
    let fields = fields(json!([
        { "name": "price", "type": "number" },
        { "name": "author", "type": "relation", "to": "users" },
    ]));
    let old = json!({ "price": "cheap", "color": "red", "author": "Ada" });
    assert_eq!(check(&fields, old.clone(), old.clone(), PUBLISHING), Ok(old.clone()));
    let mut left = fields.left_behind(&map(old.clone()));
    left.sort();
    assert_eq!(left, ["author", "color", "price"]);
    assert_eq!(fields.pointers(&map(old.clone())), []);

    let mut now = old.clone();
    now["price"] = json!(5);
    assert_eq!(check(&fields, old.clone(), now.clone(), DRAFT), Ok(now));
    for change in [json!({ "price": "dear" }), json!({ "color": "blue" })] {
        assert!(check(&fields, old.clone(), change, DRAFT).is_err());
    }
    assert_eq!(
        check(&fields, old, json!({ "color": null }), DRAFT),
        Ok(json!({})),
        "taken away on purpose"
    );
}

#[test]
fn a_type_from_a_newer_version_keeps_its_values() {
    let stored = json!([{ "name": "map", "type": "map", "zoom": 5 }, { "name": "a", "type": "text", "new": 1 }]);
    let fields = Fields(Field::read_stored(&stored).unwrap());
    let old = json!({ "map": [1, 2] });
    assert_eq!(check(&fields, old.clone(), old.clone(), PUBLISHING), Ok(old.clone()));
    let error = check(&fields, old, json!({ "map": [1] }), DRAFT).unwrap_err();
    assert!(error.contains("Upgrade to change it"), "{error}");
}

#[test]
fn everything_together_has_a_limit() {
    let fields = fields(json!([{ "name": "a", "type": "text", "multiline": true }, { "name": "b", "type": "text" }]));
    let big = json!({ "a": "x".repeat(MAX_BYTES) });
    assert!(
        check(&fields, json!({}), big.clone(), DRAFT)
            .unwrap_err()
            .contains("the most is 1048576")
    );
    let smaller = json!({ "a": "x".repeat(MAX_BYTES - 1) });
    assert!(check(&fields, big, smaller, DRAFT).is_ok(), "it shrinks");
    assert!(check(&fields, json!({}), json!({ "a": "x".repeat(MAX_BYTES - 7) }), DRAFT).is_err());
    assert!(check(&fields, json!({}), json!({ "a": "x".repeat(MAX_BYTES - 8) }), DRAFT).is_ok());
}

#[test]
fn pointers_name_their_field_without_the_rows() {
    let fields = fields(json!([
        { "name": "chef", "type": "relation", "to": "users" },
        { "name": "rows", "type": "repeater", "fields": [
            { "name": "product", "type": "relation", "to": "posts", "only": ["product"], "multiple": true }
        ]},
        { "name": "parts", "type": "flexible_content", "layouts": [
            { "name": "tip", "fields": [{ "name": "more", "type": "relation", "to": "terms" }] }
        ]},
    ]));
    let values = json!({
        "chef": ID,
        "rows": [{}, { "product": [ID] }],
        "parts": [{ "layout": "tip", "more": ID }],
    });
    let found = fields.pointers(&map(values.clone()));
    let found: Vec<_> = found
        .iter()
        .map(|one| (one.field.as_str(), one.place.as_str()))
        .collect();
    let expected = [
        ("chef", "chef"),
        ("rows.product", "rows.1.product"),
        ("parts.tip.more", "parts.0.more"),
    ];
    assert_eq!(found, expected);

    let other = "0193f0e2-0000-7000-8000-000000000002";
    let mut now = values.clone();
    now["rows"] = json!([{ "product": [other, ID] }]);
    let checked = fields.check(&map(values), &map(now), "x", DRAFT).unwrap();
    let new: Vec<Id> = checked.new_pointers.iter().map(|pointer| pointer.id).collect();
    assert_eq!(new, [other.parse().unwrap()], "only what it didn't point at before");
}

#[test]
fn addresses_and_colors() {
    for good in [
        "https://a.no",
        "HTTP://a",
        "mailto:a@b.no",
        "tel:+47",
        "/",
        "/a?b#c",
        "#top",
    ] {
        assert!(is_address(good), "{good}");
    }
    for bad in [
        "",
        "a.no",
        "//evil.no",
        "/\\evil.no",
        "javascript:x",
        "data:x",
        "https://",
        "https://a b",
        "/a\tb",
        "é",
    ] {
        assert!(!is_address(bad), "{bad:?}");
    }
    for bad in ["#12", "#12345", "123456", "#ggg", "#ééé", ""] {
        assert_eq!(color(bad), None, "{bad:?}");
    }
}

#[test]
fn a_wrong_definition_says_what_is_wrong() {
    for (definition, message) in [
        (json!({}), "the fields must be a list, not an object"),
        (json!([5]), "a field must be an object, not 5"),
        (json!([{ "type": "text" }]), "a field needs a `name`"),
        (
            json!([{ "name": "Price", "type": "text" }]),
            "`Price` can't be a field's name",
        ),
        (
            json!([{ "name": "a" }]),
            "the field `a`: needs a `type`: text, rich_text",
        ),
        (
            json!([{ "name": "a", "type": "txt" }]),
            "the field `a`: `txt` is not a type",
        ),
        (
            json!([{ "name": "a", "type": "text", "size": 1 }]),
            "the field `a`: doesn't have a setting `size`",
        ),
        (
            json!([{ "name": "a", "type": "text", "min": 1 }]),
            "doesn't have a setting `min`",
        ),
        (
            json!([{ "name": "a", "type": "text", "required": 1 }]),
            "`required` must be true or false",
        ),
        (
            json!([{ "name": "a", "type": "text" }, { "name": "a", "type": "text" }]),
            "two fields are called `a`",
        ),
        (
            json!([{ "name": "a", "type": "number", "min": 2, "max": 1 }]),
            "`min` is larger than `max`",
        ),
        (
            json!([{ "name": "a", "type": "number", "default": "x" }]),
            "the default doesn't fit: it must be a number",
        ),
        (
            json!([{ "name": "a", "type": "relation", "to": "posts", "default": ID }]),
            "can't have a default",
        ),
        (json!([{ "name": "a", "type": "select" }]), "needs a list of `choices`"),
        (
            json!([{ "name": "a", "type": "select", "choices": ["b", "b"] }]),
            "has the choice `b` twice",
        ),
        (
            json!([{ "name": "a", "type": "relation", "to": "pages" }]),
            "`to` must be `posts`, `terms` or `users`",
        ),
        (
            json!([{ "name": "a", "type": "relation", "to": "users", "only": ["x"] }]),
            "`only` is for posts",
        ),
        (json!([{ "name": "a", "type": "group" }]), "needs `fields`"),
        (
            json!([{ "name": "a", "type": "group", "fields": [] }]),
            "needs at least one field",
        ),
        (
            json!([{ "name": "a", "type": "group", "fields": [{ "name": "b", "type": "x" }] }]),
            "the field `a.b`: `x` is not a type",
        ),
        (
            json!([{ "name": "a", "type": "group", "fields": [
                { "name": "b", "type": "text", "same_in_every_language": true }
            ] }]),
            "only a field that isn't inside another",
        ),
        (
            json!([{ "name": "a", "type": "flexible_content" }]),
            "needs a list of `layouts`",
        ),
        (
            json!([{ "name": "a", "type": "flexible_content", "layouts": [
                { "name": "b", "fields": [{ "name": "layout", "type": "text" }] }
            ] }]),
            "can't be called `layout`",
        ),
        (
            json!([{ "name": "a", "type": "text", "show_when": { "field": "b", "is": ["x"] } }]),
            "must name a text, number, select or true_false field next to it, not `b`",
        ),
        (
            json!([{ "name": "a", "type": "text", "show_when": { "field": "a", "is": ["x"] } }]),
            "next to it, not `a`",
        ),
        (
            json!([{ "name": "a", "type": "text", "show_when": true }]),
            "`show_when` must be like",
        ),
    ] {
        let error = Field::read_new(&definition).unwrap_err().to_string();
        assert!(error.contains(message), "{definition}: {error}");
    }

    let nested = |levels| {
        (1..levels).fold(
            json!([{ "name": "a", "type": "text" }]),
            |inside, _| json!([{ "name": "a", "type": "repeater", "fields": inside }]),
        )
    };
    assert!(Field::read_new(&nested(MAX_DEPTH)).is_ok());
    assert!(Field::read_new(&nested(MAX_DEPTH + 1)).is_err());
    let many = |count| {
        (0..count)
            .map(|n| json!({ "name": format!("a{n}"), "type": "text" }))
            .collect::<Json>()
    };
    assert!(Field::read_new(&many(MAX_FIELDS)).is_ok());
    assert!(Field::read_new(&many(MAX_FIELDS + 1)).is_err());
}

/// SplitMix64, for the random definitions and values below.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let word = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((word ^ (word >> 31)) >> 33).unwrap() % limit
    }

    fn pick<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())].clone()
    }

    fn name(&mut self) -> String {
        self.pick(&["a", "b", "c", "d", "layout", "type", "é", "Bad name", ""])
            .into()
    }

    /// Anything at all, with a taste for what is nearly right.
    fn json(&mut self, depth: usize) -> Json {
        match self.below(if depth > 0 { 14 } else { 10 }) {
            0 => json!(null),
            1 => json!(self.below(2) == 0),
            2 => json!(self.pick(&[0, 1, -1, 5, i64::MAX, i64::MIN, 9_007_199_254_740_991])),
            3 => json!(self.pick(&[0.1, -0.0, 1e300, 5e-324, 1.5, 0.30000000000000004, 1e19])),
            4..=8 => json!(self.pick(&[
                "",
                " ",
                "a",
                "b",
                "text",
                "a\r\nb",
                "é\0",
                "12.5",
                "-0",
                "1e2",
                "2026-12-22",
                "2026-12-22T10:00:00.5+01:00",
                "æ026-12-22",
                "2026-1æ-22",
                "#abc",
                "#c0392b",
                "/a",
                "https://a.no",
                "javascript:1",
                ID,
                "🥪",
                "posts",
            ])),
            9 => json!([]),
            10 | 11 => (0..self.below(4)).map(|_| self.json(depth - 1)).collect(),
            _ => Json::Object(
                (0..self.below(5))
                    .map(|_| (self.name(), self.json(depth - 1)))
                    .collect(),
            ),
        }
    }

    fn definitions(&mut self, depth: usize) -> Json {
        (0..=self.below(3)).map(|_| self.definition(depth)).collect()
    }

    fn definition(&mut self, depth: usize) -> Json {
        let types = [
            "text",
            "rich_text",
            "number",
            "date",
            "select",
            "true_false",
            "image",
            "gallery",
            "file",
            "link",
            "color",
            "relation",
            "group",
            "repeater",
            "flexible_content",
            "map",
        ];
        let ty = self.pick(&types[..if depth > 0 { 16 } else { 12 }]);
        let mut out = json!({ "name": self.pick(&["a", "b", "c", "d"]), "type": ty });
        let own: &[&str] = match ty {
            "text" => &["multiline", "max_length"],
            "number" => &["min", "max", "whole"],
            "date" => &["time"],
            "select" => &["choices", "multiple"],
            "relation" => &["to", "only", "multiple", "max"],
            "group" => &["fields"],
            "repeater" => &["fields", "min", "max"],
            "flexible_content" => &["layouts", "min", "max"],
            _ => &[],
        };
        let common = [
            "label",
            "help",
            "required",
            "default",
            "same_in_every_language",
            "show_when",
        ];
        for key in common.iter().chain(own).copied() {
            let needed = matches!(key, "choices" | "to" | "fields" | "layouts");
            if !needed && self.below(4) > 0 {
                continue;
            }
            out[key] = match key {
                _ if self.below(40) == 0 => self.json(2),
                "min" => json!(1),
                "max" | "max_length" => json!(1 + self.below(3)),
                "choices" => json!(["a", "b", "text"]),
                "to" => json!(self.pick(&["posts", "terms", "users"])),
                "only" => json!([]),
                "show_when" => json!({ "field": self.pick(&["a", "b"]), "is": ["a", true, 1.0] }),
                "fields" => self.definitions(depth.saturating_sub(1)),
                "layouts" => json!([{ "name": "a", "fields": self.definitions(depth.saturating_sub(1)) }]),
                "label" | "help" => json!(self.pick(&["", "Name", "æ"])),
                "default" => self.value(&json!({ "type": ty })),
                _ => json!(true),
            };
        }
        if self.below(60) == 0 {
            out["zoom"] = json!(1);
        }
        out
    }

    /// A value that mostly fits.
    fn value(&mut self, field: &Json) -> Json {
        if self.below(8) == 0 {
            return self.json(3);
        }
        match field["type"].as_str().unwrap_or_default() {
            "number" => json!(self.pick(&[1.0, 2.5, 0.1, 3.0])),
            "date" => json!(self.pick(&["2026-12-22", "2026-12-22T10:00Z"])),
            "true_false" => json!(true),
            "color" => json!("#ABC"),
            "relation" => json!(ID),
            "link" => json!({ "url": "/a", "text": "a" }),
            "group" => self.values(&field["fields"]),
            "repeater" => (0..self.below(4)).map(|_| self.values(&field["fields"])).collect(),
            "flexible_content" => {
                let mut row = self.values(&field["layouts"][0]["fields"]);
                row["layout"] = json!("a");
                json!([row])
            }
            _ => json!(self.pick(&["a", "b", "text"])),
        }
    }

    fn values(&mut self, fields: &Json) -> Json {
        let mut out = json!({});
        for field in fields.as_array().into_iter().flatten() {
            if let Some(name) = field["name"].as_str()
                && self.below(4) > 0
            {
                out[name] = self.value(field);
            }
        }
        out
    }
}

/// No input makes it panic, a definition reads back as it was, and what was accepted is accepted
/// again without a change (record 0002, decision 19).
#[test]
fn whatever_comes_in_is_refused_or_gets_one_form() {
    let mut random = Random(20_261_222);
    let (mut defined, mut accepted, mut refused) = (0, 0, 0);
    for _ in 0..6_000 {
        let anything = random.json(4);
        let _ = (Field::read_new(&anything), Field::read_stored(&anything));
        let definitions = random.definitions(2);
        let _ = Field::read_stored(&definitions);
        let Ok(fields) = Field::read_new(&definitions) else {
            continue;
        };
        defined += 1;
        let stored: Json = fields.iter().map(Field::to_json).collect();
        assert_eq!(Field::read_new(&stored).as_ref(), Ok(&fields), "{definitions}");
        assert_eq!(Field::read_stored(&stored).as_ref(), Ok(&fields));

        let fields = Fields(fields);
        for _ in 0..4 {
            let moment = random.pick(&[DRAFT, NEW, PUBLISHING, PUBLISHED, moment(true, true, false)]);
            let was = random.json(3).as_object().cloned().unwrap_or_default();
            let now = random.values(&stored);
            let _ = fields.left_behind(&was);
            match fields.check(&was, &map(now.clone()), "x", moment) {
                Ok(checked) => {
                    accepted += 1;
                    let text = Json::Object(checked.values.clone()).to_string();
                    let read: Json = serde_json::from_str(&text).unwrap();
                    assert_eq!(read, Json::Object(checked.values.clone()), "it reads back");
                    let again = Moment { new: false, ..moment };
                    let again = fields.check(&Map::new(), &checked.values, "x", again);
                    let kept_as_it_was = checked.values.iter().any(|(name, value)| was.get(name) == Some(value));
                    if !kept_as_it_was {
                        assert_eq!(again.map(|again| again.values), Ok(checked.values), "{stored} {now}");
                    }
                }
                Err(Error::Fields(problems)) => {
                    refused += 1;
                    assert!(!problems.is_empty());
                }
                Err(error) => panic!("{error}"),
            }
        }
    }
    assert!(
        defined > 1_000 && accepted > 1_000 && refused > 1_000,
        "{defined} {accepted} {refused}"
    );
}

#[test]
fn the_most_rows_fit() {
    let fields = fields(json!([{ "name": "a", "type": "repeater", "fields": [{ "name": "b", "type": "text" }] }]));
    let rows = |count| json!({ "a": vec![json!({}); count] });
    let most = usize::try_from(MAX_ROWS).unwrap();
    assert!(check(&fields, json!({}), rows(most), DRAFT).is_ok());
    assert!(check(&fields, json!({}), rows(most + 1), DRAFT).is_err());
}

/// The first problems are told and the rest isn't even read, however much there is. What nobody could mean is
/// refused as a whole.
#[test]
fn looking_for_problems_ends_when_there_are_enough() {
    let fields = fields(json!([
        { "name": "kind", "type": "select", "choices": ["event", "news"], "multiple": true },
        { "name": "rows", "type": "repeater", "fields": [
            { "name": "a", "type": "number" },
            { "name": "b", "type": "repeater", "fields": [{ "name": "c", "type": "number", "required": true }] },
        ]},
    ]));
    let problems = |was: Json, now: Json, moment| match fields.check(&map(was), &map(now), "x", moment) {
        Ok(_) => vec![],
        Err(Error::Fields(problems)) => problems,
        Err(error) => panic!("{error}"),
    };
    let unknown = |count: usize| Json::Object((0..count).map(|at| (format!("n{at:06}"), json!(1))).collect());
    let names = |found: &[super::Problem]| found.iter().map(|one| one.field.clone()).collect::<Vec<_>>();

    // Ordinary mistakes each get an answer of their own.
    assert_eq!(
        names(&problems(json!({}), unknown(3), DRAFT)),
        ["n000000", "n000001", "n000002"]
    );
    let many = problems(json!({}), unknown(1_000), DRAFT);
    assert_eq!((many.len(), many[49].field.as_str()), (MAX_PROBLEMS, "n000049"));

    let far = problems(json!({}), unknown(200_000), DRAFT);
    assert_eq!(names(&far), ["fields"]);
    assert_eq!(far[0].message, "hold 200000 values, and x has 2 fields");
    let far = problems(json!({}), json!({ "rows": [{ "a": 1 }, unknown(200_000)] }), DRAFT);
    assert_eq!(names(&far), ["rows.1"]);

    // Hundreds of thousands of wrong rows, and it looks at the first ones.
    let wrong = json!(vec![json!({ "a": "x", "b": vec![json!({ "c": "x" }); 1_000] }); 300]);
    let field = fields.get("rows").unwrap();
    assert_eq!(how_many_wrong(field, &wrong), MAX_PROBLEMS);
    let wrong = json!(vec!["x"; 1_000]);
    assert_eq!(how_many_wrong(fields.get("kind").unwrap(), &wrong), MAX_PROBLEMS);

    // What is missing is found behind any number of old values that no longer fit.
    let mut rows = vec![json!({ "a": "x", "b": [{ "c": 1 }] }); 200];
    rows.push(json!({ "b": [{}] }));
    let old = json!({ "rows": rows });
    assert_eq!(names(&problems(old.clone(), old, PUBLISHING)), ["rows.200.b.0.c"]);
}
