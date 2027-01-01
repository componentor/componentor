//! What a page can show of the fields of a type, and a page that shows all of them (record 0015, decisions 15 and 16).
//!
//! | A field | What there is of it |
//! |---|---|
//! | Text, number, date, choice, color | `field.price`, as words |
//! | Yes or no | `field.sold`, as "Yes" or "No", and `field.sold.label`, which is the name of the field and only there for a yes |
//! | Picture, file | `field.map`, a picture |
//! | Link | `field.shop`, an address, and `field.shop.text` |
//! | Text with formatting | `field.story`, for the element that shows one |
//! | One other entry, term or person | `field.baker`, what it's called, and for an entry `field.baker.link` and `field.baker.picture` |
//! | Group | What is in it: `field.address.street`, and `field.address`, which is the name of the group and only there when something in it is |
//! | List, gallery, several others | `field.stops`, for the element that shows its rows. In there: `row.day`, `row.picture`, `row.title` |
//! | Mixed list | The same, with the kind of row in the names: `row.quote.words`. What a row of another kind has isn't there |

use serde_json::{Value as Json, json};

use super::value::{FIELD, ROW};
use super::{Elements, Page};
use crate::Result;
use crate::ports::Rng;
use crate::schema::{
    CONTENT, Field, FieldType, Fields, MAIN_PICTURE, SEARCH_DESCRIPTION, SEARCH_HIDDEN, SEARCH_PICTURE, SEARCH_TITLE,
    Target,
};

/// What takes a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    /// Any text. Of a long one there can be several lines.
    Text { is_long: bool },
    /// A color. It's a text too, but one that says nothing to a visitor.
    Color,
    /// A link.
    Link,
    /// A picture.
    Picture,
    /// The element for a text with formatting.
    Formatted,
    /// The element for the rows of a list, with what there is in each.
    Rows(Vec<Offer>),
}

/// Something that a page can show of a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Its whole name, such as `field.price`.
    pub name: String,
    /// What people call the field. Empty for what every row of its kind has.
    pub label: String,
    /// The groups and kinds of row that it's in, from the outermost.
    pub within: Vec<String>,
    /// What it is of the field: `link`, `picture`, `text`, `label`, `title`, `kind` or `group`. Empty for the field itself.
    pub part: &'static str,
    /// What takes it.
    pub shows: Shows,
}

impl Offer {
    /// All of them for a program that lets somebody choose, each with the element that shows it.
    #[must_use]
    pub fn all_to_json(all: &[Self]) -> Json {
        let one = |offer: &Self| {
            let mut json = offer.to_json();
            json["element"] = element(offer, all, true, 3).into();
            json
        };
        all.iter().map(one).collect()
    }

    fn to_json(&self) -> Json {
        let (shows, rows) = match &self.shows {
            Shows::Text { .. } | Shows::Color => ("text", None),
            Shows::Link => ("link", None),
            Shows::Picture => ("picture", None),
            Shows::Formatted => ("formatted", None),
            Shows::Rows(rows) => ("rows", Some(rows)),
        };
        let within = self.within.iter().map(String::as_str);
        let label: Vec<_> = within
            .chain(Some(self.label.as_str()))
            .filter(|one| !one.is_empty())
            .collect();
        let mut json = json!({ "name": self.name, "label": label.join(": "), "as": shows });
        if !self.part.is_empty() {
            json["part"] = self.part.into();
        }
        if let Some(rows) = rows {
            json["row"] = Self::all_to_json(rows);
        }
        json
    }
}

/// The part of a group that is its name.
const GROUP: &str = "group";

/// Fields that say something about the entry to others, or that have a place of their own on every page.
const OTHERS: [&str; 6] = [
    CONTENT,
    MAIN_PICTURE,
    SEARCH_TITLE,
    SEARCH_DESCRIPTION,
    SEARCH_PICTURE,
    SEARCH_HIDDEN,
];

impl Fields {
    /// What a page can show of them.
    #[must_use]
    pub fn offers(&self) -> Vec<Offer> {
        let own = self.0.iter().filter(|field| !OTHERS.contains(&field.name.as_str()));
        let mut found = Vec::new();
        offers(own, FIELD, &[], &mut found);
        found
    }
}

fn offers<'a>(fields: impl IntoIterator<Item = &'a Field>, before: &str, within: &[String], found: &mut Vec<Offer>) {
    let inside = |fields: &[Field]| {
        let mut row = Vec::new();
        offers(fields, ROW, &[], &mut row);
        row
    };
    for field in fields {
        let mut put = |part: &'static str, shows: Shows| {
            let dot = if part.is_empty() { "" } else { "." };
            found.push(Offer {
                name: format!("{before}{}{dot}{part}", field.name),
                label: field.label.clone(),
                within: within.to_vec(),
                part,
                shows,
            });
        };
        let words = Shows::Text { is_long: false };
        match &field.ty {
            FieldType::Text { multiline, .. } => put("", Shows::Text { is_long: *multiline }),
            FieldType::Number { .. } | FieldType::Date { .. } | FieldType::Select { .. } => put("", words),
            FieldType::Color => put("", Shows::Color),
            FieldType::TrueFalse => {
                put("", words.clone());
                put("label", words);
            }
            FieldType::Link => {
                put("", Shows::Link);
                put("text", words);
            }
            FieldType::Image | FieldType::File => put("", Shows::Picture),
            FieldType::RichText => put("", Shows::Formatted),
            FieldType::Gallery => put("", Shows::Rows(vec![of_row("picture", Shows::Picture)])),
            FieldType::Relation { to, multiple: true, .. } => {
                let mut row = vec![of_row("title", words)];
                if *to == Target::Posts {
                    row.extend([of_row("link", Shows::Link), of_row("picture", Shows::Picture)]);
                }
                put("", Shows::Rows(row));
            }
            FieldType::Relation { to, .. } => {
                put("", words);
                if *to == Target::Posts {
                    put("link", Shows::Link);
                    put("picture", Shows::Picture);
                }
            }
            FieldType::Repeater { fields, .. } => put("", Shows::Rows(inside(fields))),
            FieldType::FlexibleContent { layouts, .. } => {
                let mut rows = vec![of_row("kind", words)];
                for layout in layouts {
                    let before = format!("{ROW}{}.", layout.name);
                    offers(&layout.fields, &before, std::slice::from_ref(&layout.label), &mut rows);
                }
                put("", Shows::Rows(rows));
            }
            FieldType::Group(fields) => {
                found.push(Offer {
                    name: format!("{before}{}", field.name),
                    label: field.label.clone(),
                    within: within.to_vec(),
                    part: GROUP,
                    shows: words,
                });
                let within: Vec<_> = within.iter().chain([&field.label]).cloned().collect();
                offers(fields, &format!("{before}{}.", field.name), &within, found);
            }
            FieldType::Page | FieldType::Newer(_) => {}
        }
    }
}

/// What every row of a kind has, whatever the field is called.
fn of_row(part: &'static str, shows: Shows) -> Offer {
    Offer {
        name: format!("{ROW}{part}"),
        label: String::new(),
        within: Vec::new(),
        part,
        shows,
    }
}

/// The most texts of a row that are beside each other.
const BESIDE: usize = 3;

/// An element that is filled in by itself.
fn filled(ty: &str, props: Json, from: Json) -> Json {
    json!({ "type": ty, "props": props, "style": { "from": from } })
}

/// The label in front of a value. A brace in it would begin another value.
fn label(offer: &Offer) -> String {
    plain(&offer.label)
}

fn plain(name: &str) -> String {
    name.replace(['{', '}'], "").trim().to_owned()
}

/// What to put on a page to show one thing. `level` is that of the headings in it. `None` for what goes with something else, or isn't to look at.
fn element(offer: &Offer, all: &[Offer], is_labelled: bool, level: u8) -> Option<Json> {
    let value = format!("{{{}}}", offer.name);
    let has = |part: &str| all.iter().any(|other| other.name == format!("{}.{part}", offer.name));
    let label = label(offer);
    let text = |text: String| filled("core/paragraph", json!({ "text": "" }), json!({ "text": text }));
    Some(match (&offer.shows, offer.part) {
        // The name of a yes or no says it, and only when it's so.
        (Shows::Text { .. }, "") if has("label") => return None,
        (Shows::Text { .. }, "label" | "title") => text(value),
        (Shows::Text { .. }, GROUP) => filled(
            "core/heading",
            json!({ "level": level, "text": "" }),
            json!({ "text": value }),
        ),
        (Shows::Text { .. }, "") => {
            let is_long = offer.shows == Shows::Text { is_long: true };
            let says = if is_labelled && !is_long && !label.is_empty() {
                format!("{label}: {value}")
            } else {
                value
            };
            if has("link") {
                let link = format!("{{{}.link}}", offer.name);
                filled("core/link", json!({}), json!({ "text": says, "link": link }))
            } else {
                text(says)
            }
        }
        (Shows::Color, _) => text(value),
        (Shows::Link, "") => {
            let words = format!("{{{}.text}}", offer.name);
            filled(
                "core/button",
                json!({ "text": label }),
                json!({ "text": words, "link": value }),
            )
        }
        (Shows::Picture, "") => filled("core/picture", json!({}), json!({ "picture": value })),
        (Shows::Picture, "picture") if offer.label.is_empty() => {
            let mut picture = filled("core/picture", json!({}), json!({ "picture": value }));
            picture["style"]["base"] = json!({ "ratio": "3:2" });
            picture
        }
        (Shows::Formatted, _) => json!({ "type": "core/formatted", "props": { "field": offer.name } }),
        (Shows::Rows(row), _) => rows(offer, row, level),
        _ => return None,
    })
}

/// A list, with everything that is in a row of it. What a long row begins with is what it's called.
fn rows(offer: &Offer, row: &[Offer], level: u8) -> Json {
    // What others are called is enough in a list of them.
    let row: Vec<Offer> = match row {
        [first, ..] if first.part == "title" && first.label.is_empty() => vec![first.clone()],
        all => all.to_vec(),
    };
    let is_short = |one: &&Offer| one.shows == Shows::Text { is_long: false } && !["kind", GROUP].contains(&one.part);
    let is_mixed = row.first().is_some_and(|first| first.part == "kind");
    let is_long = !is_mixed && !row.iter().all(|one| is_short(&one));
    let title = row
        .first()
        .filter(|first| is_long && first.part.is_empty() && is_short(first));
    let all: Vec<&Offer> = row.iter().skip(title.iter().len()).collect();
    let (in_a_group, alone) = by_group(&all);
    let (groups, alone): (Vec<&Offer>, Vec<&Offer>) = alone.into_iter().partition(|one| one.part == GROUP);
    let texts: Vec<_> = alone.iter().copied().filter(is_short).collect();
    let is_labelled = texts.len() > BESIDE;
    let mut inside: Vec<Json> = Vec::new();
    let mut beside: Vec<Json> = Vec::new();
    let is_seen = |one: &&Offer| one.part != "kind" && one.shows != Shows::Color;
    for one in alone.into_iter().filter(is_seen) {
        let Some(element) = element(one, &row, is_labelled, (level + 1).min(6)) else {
            continue;
        };
        if is_short(&one) && !is_labelled && !is_mixed {
            beside.push(element);
        } else {
            inside.push(element);
        }
    }
    let grouped: Vec<&Offer> = groups
        .into_iter()
        .chain(in_a_group.into_iter().filter(is_seen))
        .collect();
    inside.extend(in_groups(&grouped, &row, true, (level + 1).min(6)));
    let is_only_words = inside.is_empty();
    match beside.len() {
        0 => {}
        1 => inside.insert(0, beside.remove(0)),
        _ => inside.insert(
            0,
            json!({ "type": "core/container", "style": { "base": { "direction": "row", "gap": "space.3" } }, "slots": { "default": beside } }),
        ),
    }
    if let Some(title) = title {
        let text = json!({ "text": format!("{{{}}}", title.name) });
        inside.insert(0, filled("core/heading", json!({ "level": level, "text": "" }), text));
    }
    let is_gallery = matches!(row.as_slice(), [one] if one.shows == Shows::Picture);
    let style = if is_gallery {
        json!({ "base": { "columns": 3, "gap": "space.4" }, "phone": { "columns": 2 } })
    } else if is_only_words {
        json!({ "base": { "gap": "space.2" } })
    } else {
        json!({ "base": { "gap": "space.8" } })
    };
    let look = if is_only_words { "dots" } else { "plain" };
    json!({
        "type": "core/rows", "props": { "field": offer.name, "look": look }, "style": style, "slots": { "default": inside },
    })
}

/// Whether something is in this group.
fn is_in(one: &Offer, group: &Offer) -> bool {
    let inside = one.name.strip_prefix(&group.name);
    group.part == GROUP && inside.is_some_and(|inside| inside.starts_with('.'))
}

/// What is in a group that is one of these too, and the others: the groups themselves, and what is in none.
fn by_group<'a>(fields: &[&'a Offer]) -> (Vec<&'a Offer>, Vec<&'a Offer>) {
    let all = fields.iter().copied();
    all.partition(|one| fields.iter().any(|group| is_in(one, group)))
}

/// What is shown of these, one after the other: first what is by itself, and then each group under its name, at this `level`.
/// Something by itself that came after a group would look like a part of it.
fn in_groups(fields: &[&Offer], all: &[Offer], is_labelled: bool, level: u8) -> Vec<Json> {
    let (inside, alone) = by_group(fields);
    let below = (level + 1).min(6);
    let mut found: Vec<Json> = alone
        .iter()
        .filter(|one| one.part != GROUP)
        .filter_map(|one| element(one, all, is_labelled, below))
        .collect();
    for group in alone.into_iter().filter(|one| one.part == GROUP) {
        let its: Vec<&Offer> = inside.iter().copied().filter(|one| is_in(one, group)).collect();
        let shown = in_groups(&its, all, true, below);
        if !shown.is_empty() {
            found.extend(element(group, all, is_labelled, level));
            found.extend(shown);
        }
    }
    found
}

/// A page around the entries of a type, with each of its fields in it.
///
/// # Errors
///
/// Returns an error when these elements can't show them.
pub fn design_of_one(offers: &[Offer], elements: &Elements, rng: &impl Rng) -> Result<Page> {
    let is_apart = |one: &&Offer| matches!(one.shows, Shows::Formatted | Shows::Rows(_));
    let mut top = vec![
        filled(
            "core/heading",
            json!({ "level": 1, "text": "" }),
            json!({ "text": "{entry.title}" }),
        ),
        json!({ "type": "core/languages", "style": { "base": { "color": "color.soft" } } }),
        filled("core/picture", json!({}), json!({ "picture": "{entry.picture}" })),
    ];
    // A code such as `#c0392b` is for whoever makes the design.
    let together = offers.iter().filter(|one| !is_apart(one) && one.shows != Shows::Color);
    top.extend(in_groups(&together.collect::<Vec<_>>(), offers, true, 2));
    let mut root = vec![
        json!({
            "type": "core/section", "props": { "width": "text" }, "slots": { "default": top },
            "style": { "base": { "gap": "space.3", "paddingBlockEnd": "space.10" } },
        }),
        json!({ "type": "core/content" }),
    ];
    for one in offers.iter().filter(is_apart) {
        let Some(mut shown) = element(one, offers, true, 3) else {
            continue;
        };
        shown["props"]["hide-section"] = true.into();
        // By itself, the name of a field in a group says too little.
        let within = one.within.iter().map(|name| plain(name));
        let name: Vec<String> = within.chain([label(one)]).filter(|name| !name.is_empty()).collect();
        let heading = json!({ "type": "core/heading", "props": { "level": 2, "text": name.join(": ") } });
        root.push(json!({
            "type": "core/section", "props": { "width": "text" }, "slots": { "default": [heading, shown] },
            "style": { "base": { "gap": "space.4", "paddingBlockStart": "space.10", "paddingBlockEnd": "space.4" } },
        }));
    }
    root.push(json!({ "type": "core/spacer", "style": { "base": { "height": "space.20" } } }));
    Page::from_new_json(&json!({ "root": root }), elements, rng)
}

/// What a new template around the entries of the type `ty` begins as: the page that a plugin has for it, or one with each of its
/// fields.
///
/// # Errors
///
/// As [`design_of_one`].
pub fn design_for(ty: &str, offers: &[Offer], elements: &Elements, rng: &impl Rng) -> Result<Page> {
    match elements.around(ty) {
        Some(page) => Page::from_json(page, elements),
        None => design_of_one(offers, elements, rng),
    }
}

/// A page that lists the entries of the type `ty`, which people call `title`.
///
/// # Errors
///
/// As [`design_of_one`].
pub fn design_of_all(ty: &str, title: &str, fields: &Fields, elements: &Elements, rng: &impl Rng) -> Result<Page> {
    let offers = fields.offers();
    let own = offers
        .iter()
        .find(|one| one.shows == Shows::Picture && one.part.is_empty());
    let own = own.filter(|_| fields.get(MAIN_PICTURE).is_none());
    let picture = own.map_or("entry.picture", |one| one.name.as_str());
    let mut picture = filled(
        "core/picture",
        json!({}),
        json!({ "picture": format!("{{{picture}}}") }),
    );
    picture["style"]["base"] = json!({ "ratio": "3:2" });
    let mut card = vec![
        picture,
        filled(
            "core/heading",
            json!({ "level": 2, "text": "" }),
            json!({ "text": "{entry.title}" }),
        ),
    ];
    card[1]["style"]["base"] = json!({ "fontSize": "size.xl" });
    let short = offers
        .iter()
        .filter(|one| one.shows == Shows::Text { is_long: false } && one.part.is_empty() && one.within.is_empty());
    let short = short.filter_map(|one| element(one, &[], true, 3)).take(2);
    card.extend(short.map(|mut one| {
        one["style"]["base"] = json!({ "color": "color.soft", "fontSize": "size.s" });
        one
    }));
    let list = json!({
        "type": "core/entries", "props": { "type": ty, "number": 12, "more": true }, "slots": { "default": card },
        "style": { "base": { "columns": 3, "gap": "space.10" }, "tablet": { "columns": 2 }, "phone": { "columns": 1 } },
    });
    let heading = json!({ "type": "core/heading", "props": { "level": 1, "text": title } });
    let root = json!([{ "type": "core/section", "slots": { "default": [heading, list] }, "style": { "base": { "gap": "space.10" } } }]);
    Page::from_new_json(&json!({ "root": root }), elements, rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::tests::Dice;

    fn fields() -> Fields {
        let json = json!([
            { "name": "price", "label": "Price {kr}", "type": "number" },
            { "name": "story", "label": "Story", "type": "rich_text" },
            { "name": "sold", "label": "Sold out", "type": "true_false" },
            { "name": "shop", "label": "Shop", "type": "link" },
            { "name": "paint", "label": "Paint", "type": "color" },
            { "name": "where", "label": "Where", "type": "group", "fields": [{ "name": "street", "label": "Street", "type": "text" }] },
            { "name": "baker", "label": "Baker", "type": "relation", "to": "users" },
            { "name": "similar", "label": "Similar", "type": "relation", "to": "posts", "multiple": true },
            { "name": "views", "label": "Views", "type": "gallery" },
            { "name": "stops", "label": "Stops", "type": "repeater", "fields": [
                { "name": "day", "label": "Day", "type": "text" },
                { "name": "map", "label": "Map", "type": "image" },
                { "name": "tips", "label": "Tips", "type": "repeater", "fields": [{ "name": "tip", "label": "Tip", "type": "text" }] },
            ] },
            { "name": "parts", "label": "Parts", "type": "flexible_content", "layouts": [
                { "name": "quote", "label": "Quote", "fields": [{ "name": "words", "label": "Words", "type": "text" }] },
            ] },
        ]);
        Fields(Field::read_new(&json).unwrap())
    }

    #[test]
    fn every_field_has_something_to_show() {
        fn names(offers: &[Offer]) -> Vec<String> {
            let mut all = Vec::new();
            for one in offers {
                all.push(one.name.clone());
                if let Shows::Rows(row) = &one.shows {
                    all.extend(names(row).into_iter().map(|name| format!("  {name}")));
                }
            }
            all
        }
        let all = names(&fields().offers()).join("\n");
        assert_eq!(
            all,
            "field.price\nfield.story\nfield.sold\nfield.sold.label\nfield.shop\nfield.shop.text\nfield.paint\nfield.where\nfield.where.street\n\
             field.baker\nfield.similar\n  row.title\n  row.link\n  row.picture\nfield.views\n  row.picture\nfield.stops\n  \
             row.day\n  row.map\n  row.tips\n    row.tip\nfield.parts\n  row.kind\n  row.quote.words"
        );
        let json = fields().offers()[8].to_json();
        assert_eq!(
            json,
            json!({ "name": "field.where.street", "label": "Where: Street", "as": "text" })
        );
    }

    #[test]
    fn a_page_is_made_with_all_of_them_in_it() {
        let (fields, elements) = (fields(), Elements::built_in());
        let page = design_of_one(&fields.offers(), &elements, &Dice::new(1)).unwrap();
        let shown = page.values();
        for one in fields.offers() {
            if one.shows == Shows::Color {
                assert!(!shown.contains(one.name.as_str()), "a code says nothing to a visitor");
                continue;
            }
            // A yes says the name of its field, and nobody reads the text of a link without one.
            let name = if one.name == "field.sold" {
                "field.sold.label"
            } else {
                &one.name
            };
            assert!(shown.contains(name), "{name} is in {shown:?}");
        }
        assert!(
            page.to_text(false).contains("Price kr: {field.price}"),
            "{}",
            page.to_text(false)
        );
        // Visitors see what a group is called, and only when there's something in it.
        let text = page.to_text(false);
        let [sold, group, street] =
            ["{field.sold.label}", "{field.where}", "Street: {field.where.street}"].map(|one| text.find(one).unwrap());
        assert!(sold < group && group < street, "{text}");
        assert_eq!(page.reminders(), []);
        // As text it's the same page.
        let again = Page::from_new_text(&page.to_text(true), &elements, &Dice::new(2)).unwrap();
        assert_eq!(again.to_text(false), page.to_text(false));
        assert!(design_of_one(&[], &elements, &Dice::new(1)).is_ok());

        let page = design_of_all("trip", "Trips <3", &fields, &elements, &Dice::new(1)).unwrap();
        assert_eq!(page.lists()[0].ty, "trip");
        assert!(page.values().contains("field.price"));
        assert!(!page.values().contains("field.paint"));
    }
}
