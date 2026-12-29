//! The items of a menu: reading, checking and moving them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::extras::{Extras, SeenBy, texts_from_json, texts_to_json};
use crate::content::media::tidy;
use crate::page::check_href;
use crate::{Error, Id, LanguageTag, Result};

/// How many levels a menu has at most.
pub const MAX_LEVELS: usize = 3;
/// How many items a menu has at most.
pub const MAX_ITEMS: usize = 200;
/// How many characters the name of an item has at most.
pub const MAX_NAME: usize = 200;

/// Where an item leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goes {
    /// To an entry, in the visitor's language. This is its translation group.
    Entry(Id),
    /// To the front page.
    Front,
    /// To an address of one's own.
    Address(String),
    /// Nowhere. It's a heading for what is under it.
    Heading,
}

/// An item, with those under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    /// Its id. It stays the same however often the item is moved and changed.
    pub id: Id,
    /// Where it leads.
    pub to: Goes,
    /// Names of its own, by language. Without one, an entry has its title.
    pub names: BTreeMap<LanguageTag, String>,
    /// Everything else that was chosen for it.
    pub extras: Extras,
    /// The items under it.
    pub items: Vec<Self>,
}

/// An item in the list of all of them, from the top down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    /// The item.
    pub item: &'a MenuItem,
    /// The one that it's under.
    pub parent: Option<Id>,
    /// 0 for those under no other.
    pub level: usize,
    /// How many are before it under the same one.
    pub index: usize,
    /// Whether it's the last under the same one.
    pub is_last: bool,
}

/// Every item from the top down, each before those under it.
#[must_use]
pub fn places(items: &[MenuItem]) -> Vec<Place<'_>> {
    fn add<'a>(items: &'a [MenuItem], parent: Option<Id>, level: usize, all: &mut Vec<Place<'a>>) {
        for (index, item) in items.iter().enumerate() {
            all.push(Place {
                item,
                parent,
                level,
                index,
                is_last: index + 1 == items.len(),
            });
            add(&item.items, Some(item.id), level + 1, all);
        }
    }
    let mut all = Vec::new();
    add(items, None, 0, &mut all);
    all
}

/// The entries that the items lead to, by their translation groups.
pub fn entries(items: &[MenuItem]) -> impl Iterator<Item = Id> {
    places(items).into_iter().filter_map(|place| match place.item.to {
        Goes::Entry(group) => Some(group),
        _ => None,
    })
}

fn levels(items: &[MenuItem]) -> usize {
    items.iter().map(|item| 1 + levels(&item.items)).max().unwrap_or(0)
}

/// Check that this can be a menu.
///
/// # Errors
///
/// Returns [`Error::Invalid`] with what is wrong.
pub fn check(items: &[MenuItem]) -> Result<()> {
    if levels(items) > MAX_LEVELS {
        return Err(Error::Invalid(format!("a menu has {MAX_LEVELS} levels at most")));
    }
    let all = places(items);
    if all.len() > MAX_ITEMS {
        return Err(Error::Invalid(format!("a menu has {MAX_ITEMS} items at most")));
    }
    let mut known = BTreeSet::new();
    for Place { item, .. } in all {
        if !known.insert(item.id) {
            return Err(Error::Invalid(format!("the item {} is there twice", item.id)));
        }
        for name in item.names.values() {
            if name.is_empty() || name.chars().count() > MAX_NAME {
                return Err(Error::Invalid(format!(
                    "the name of an item has 1 to {MAX_NAME} characters"
                )));
            }
        }
        item.extras.check()?;
        if item.to == Goes::Heading && item.names.is_empty() {
            return Err(Error::Invalid(
                "a heading needs a name. Say in `names` what visitors should read".into(),
            ));
        }
        if let Goes::Address(address) = &item.to {
            check_href(address)?;
            if item.names.is_empty() {
                return Err(Error::Invalid(format!(
                    "an address needs a name. Say in `names` what visitors should read for {:?}",
                    address.chars().take(60).collect::<String>()
                )));
            }
        }
    }
    Ok(())
}

/// A name as somebody wrote it, on one line.
#[must_use]
pub fn tidy_name(name: &str) -> String {
    tidy(name).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An address as somebody wrote it. `example.com` is a website and `me@example.com` an email address, also when nothing
/// says so. Everything else stays as it is, and is checked like any address.
#[must_use]
pub fn tidy_address(address: &str) -> String {
    let address = address.trim();
    if address.contains(':') || address.starts_with(['/', '#']) {
        return address.to_owned();
    }
    let host = address.split(['/', '?', '#']).next().unwrap_or_default();
    match host.split_once('@') {
        Some((name, at)) if host == address && !name.is_empty() && at.contains('.') => format!("mailto:{address}"),
        None if host.contains('.') && !host.starts_with('.') && !host.ends_with('.') => format!("https://{address}"),
        _ => address.to_owned(),
    }
}

/// One step for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Before the one above it.
    Up,
    /// After the one below it.
    Down,
    /// Under the one above it.
    In,
    /// Out of the one it's under, and right after it.
    Out,
}

impl Step {
    /// Every step.
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::In, Self::Out];

    /// Its name in the dashboard.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

/// Take an item out, with those under it.
pub fn take(items: &mut Vec<MenuItem>, id: Id) -> Option<MenuItem> {
    if let Some(index) = items.iter().position(|item| item.id == id) {
        return Some(items.remove(index));
    }
    items.iter_mut().find_map(|item| take(&mut item.items, id))
}

fn find(items: &mut [MenuItem], id: Id) -> Option<&mut MenuItem> {
    items.iter_mut().find_map(|item| {
        if item.id == id {
            Some(item)
        } else {
            find(&mut item.items, id)
        }
    })
}

/// Put an item in under `parent`, with `index` others before it, or as the last.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when there is no such parent.
pub fn put(items: &mut Vec<MenuItem>, parent: Option<Id>, index: usize, item: MenuItem) -> Result<()> {
    let under = match parent {
        None => items,
        Some(parent) => {
            let parent =
                find(items, parent).ok_or_else(|| Error::Invalid("there's no such item to be under".into()))?;
            &mut parent.items
        }
    };
    under.insert(index.min(under.len()), item);
    Ok(())
}

/// The last place under an item, for [`put`].
pub const ANYWHERE: usize = usize::MAX;

/// Where something new comes in a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    /// Before everything else.
    First,
    /// After everything else.
    Last,
    /// Right after an item, on its level.
    Below(Id),
    /// Under an item, after those that are there.
    Under(Id),
}

/// Put an item in, and give the tree with it. `None` when what it should be beside or under isn't there.
#[must_use]
pub fn put_at(items: &[MenuItem], at: Where, item: MenuItem) -> Option<Vec<MenuItem>> {
    let (parent, index) = match at {
        Where::First => (None, 0),
        Where::Last => (None, ANYWHERE),
        Where::Below(beside) => {
            let beside = places(items).into_iter().find(|place| place.item.id == beside)?;
            (beside.parent, beside.index + 1)
        }
        Where::Under(parent) => (Some(parent), ANYWHERE),
    };
    let mut after = items.to_vec();
    put(&mut after, parent, index, item).ok()?;
    Some(after)
}

/// The same items as new ones, each with an id of its own.
pub(crate) fn copied(items: &[MenuItem], new_id: &impl Fn() -> Result<Id>) -> Result<Vec<MenuItem>> {
    let one = |item: &MenuItem| {
        Ok(MenuItem {
            id: new_id()?,
            items: copied(&item.items, new_id)?,
            ..item.clone()
        })
    };
    items.iter().map(one).collect()
}

/// Move an item one step. `None` when it can't go there.
#[must_use]
pub fn step(items: &[MenuItem], id: Id, step: Step) -> Option<Vec<MenuItem>> {
    let all = places(items);
    let place = all.iter().find(|place| place.item.id == id)?;
    let (parent, index) = match step {
        Step::Up => (place.parent, place.index.checked_sub(1)?),
        Step::Down if place.is_last => return None,
        Step::Down => (place.parent, place.index + 1),
        Step::In => {
            let above = place.index.checked_sub(1)?;
            let above = all
                .iter()
                .find(|other| other.parent == place.parent && other.index == above)?;
            if place.level + 1 + levels(std::slice::from_ref(place.item)) > MAX_LEVELS {
                return None;
            }
            (Some(above.item.id), ANYWHERE)
        }
        Step::Out => {
            let parent = all.iter().find(|other| Some(other.item.id) == place.parent)?;
            (parent.parent, parent.index + 1)
        }
    };
    let mut moved = items.to_vec();
    let item = take(&mut moved, id)?;
    put(&mut moved, parent, index, item).ok()?;
    Some(moved)
}

/// The id of an entry that never was.
const NOWHERE: Id = Id::from_bytes([0; 16]);

/// Where an item leads, as a member of its JSON.
fn leads_to_json(to: &Goes) -> (&'static str, Json) {
    match to {
        Goes::Entry(group) => ("entry", group.to_string().into()),
        Goes::Front => ("front", true.into()),
        Goes::Address(address) => ("address", address.clone().into()),
        Goes::Heading => ("heading", true.into()),
    }
}

/// Versions up to 0.3.1 leave out what they don't know, so they would show a hidden item to everyone, and have no
/// headings. Those items are stored as leading to an entry that never was, which visitors don't get from any version,
/// and where they really lead is in `leads`. The same goes for what is under a hidden item.
fn item_to_json(item: &MenuItem, is_hidden: bool) -> Json {
    let is_hidden = is_hidden || item.extras.seen_by != SeenBy::Everyone;
    let mut json = json!({ "id": item.id.to_string() });
    let (name, to) = leads_to_json(&item.to);
    if is_hidden || item.to == Goes::Heading {
        json["entry"] = NOWHERE.to_string().into();
        json["leads"] = json!({ name: to });
    } else {
        json[name] = to;
    }
    json["names"] = texts_to_json(&item.names);
    item.extras.write_into(&mut json);
    json["items"] = item.items.iter().map(|item| item_to_json(item, is_hidden)).collect();
    json
}

/// The items as they are stored.
pub(crate) fn items_to_json(items: &[MenuItem]) -> Json {
    items.iter().map(|item| item_to_json(item, false)).collect()
}

fn item_from_json(json: &Json) -> Option<Result<MenuItem>> {
    let id = |json: &Json| json.as_str()?.parse::<Id>().ok();
    let leads = json.get("leads").unwrap_or(json);
    let to = match (leads.get("entry"), leads.get("address")) {
        (Some(entry), None) => Goes::Entry(id(entry)?),
        (None, Some(address)) => Goes::Address(address.as_str()?.to_owned()),
        _ if leads["front"] == true => Goes::Front,
        _ if leads["heading"] == true => Goes::Heading,
        _ => return None,
    };
    let (id, names, extras) = (
        id(&json["id"])?,
        texts_from_json(&json["names"])?,
        Extras::from_json(json)?,
    );
    Some(items_from_json(&json["items"]).map(|items| MenuItem {
        id,
        to,
        names,
        extras,
        items,
    }))
}

/// Read the items as they are stored.
pub(crate) fn items_from_json(json: &Json) -> Result<Vec<MenuItem>> {
    let wrong = || Error::Invalid("the items of a menu aren't what they should be".into());
    let items = json.as_array().ok_or_else(wrong)?;
    items
        .iter()
        .map(|item| item_from_json(item).ok_or_else(wrong)?)
        .collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn id(number: u8) -> Id {
        Id::from_bytes([number; 16])
    }

    /// `1(2 3(4)) 5`: the front page a few times, by their numbers.
    pub fn tree(text: &str) -> Vec<MenuItem> {
        fn read(text: &mut std::iter::Peekable<std::vec::IntoIter<String>>) -> Vec<MenuItem> {
            let mut items = Vec::new();
            while let Some(next) = text.next() {
                match next.as_str() {
                    ")" => break,
                    "(" => items
                        .last_mut()
                        .map(|item: &mut MenuItem| item.items = read(text))
                        .unwrap(),
                    number => items.push(MenuItem {
                        id: id(number.parse().unwrap()),
                        to: Goes::Front,
                        names: BTreeMap::new(),
                        extras: Extras::default(),
                        items: Vec::new(),
                    }),
                }
            }
            items
        }
        let spaced = text.replace('(', " ( ").replace(')', " ) ");
        let words: Vec<String> = spaced.split_whitespace().map(str::to_owned).collect();
        read(&mut words.into_iter().peekable())
    }

    pub fn text(items: &[MenuItem]) -> String {
        let one = |item: &MenuItem| {
            let number = item.id.as_bytes()[0];
            if item.items.is_empty() {
                number.to_string()
            } else {
                format!("{number}({})", text(&item.items))
            }
        };
        items.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn an_item_moves_one_step_at_a_time() {
        let items = tree("1 2(3 4) 5");
        for (item, to, after) in [
            (1, Step::Up, None),
            (1, Step::Down, Some("2(3 4) 1 5")),
            (1, Step::In, None),
            (1, Step::Out, None),
            (2, Step::Up, Some("2(3 4) 1 5")),
            (2, Step::In, Some("1(2(3 4)) 5")),
            (3, Step::Up, None),
            (3, Step::Down, Some("1 2(4 3) 5")),
            (3, Step::Out, Some("1 2(4) 3 5")),
            (4, Step::In, Some("1 2(3(4)) 5")),
            (4, Step::Down, None),
            (5, Step::In, Some("1 2(3 4 5)")),
            (5, Step::Down, None),
            (9, Step::Up, None),
        ] {
            let moved = step(&items, id(item), to).map(|items| text(&items));
            assert_eq!(moved.as_deref(), after, "{item} {to:?}");
        }
        // It would be on a fourth level, or something under it.
        assert_eq!(step(&tree("1(2(3 4))"), id(4), Step::In), None);
        assert_eq!(step(&tree("1 2(3(4))"), id(2), Step::In), None);
    }

    #[test]
    fn something_new_comes_where_it_should() {
        let items = tree("1 2(3 4) 5");
        for (at, after) in [
            (Where::First, Some("9 1 2(3 4) 5")),
            (Where::Last, Some("1 2(3 4) 5 9")),
            (Where::Below(id(2)), Some("1 2(3 4) 9 5")),
            (Where::Below(id(3)), Some("1 2(3 9 4) 5")),
            (Where::Under(id(2)), Some("1 2(3 4 9) 5")),
            (Where::Under(id(1)), Some("1(9) 2(3 4) 5")),
            (Where::Below(id(8)), None),
            (Where::Under(id(8)), None),
        ] {
            let put = put_at(&items, at, tree("9").remove(0)).map(|items| text(&items));
            assert_eq!(put.as_deref(), after, "{at:?}");
        }
    }

    #[test]
    fn a_copy_shares_no_id_with_what_it_is_of() {
        let next = std::cell::Cell::new(10);
        let new_id = || {
            next.set(next.get() + 1);
            Ok(id(next.get()))
        };
        let copy = copied(&tree("1 2(3(4)) 5"), &new_id).unwrap();
        assert_eq!(text(&copy), "11 12(13(14)) 15");
    }

    #[test]
    fn a_menu_has_an_end() {
        check(&tree("1(2(3)) 4")).unwrap();
        assert!(check(&tree("1(2(3(4)))")).is_err());
        assert!(check(&tree("1 2(1)")).is_err());
        let many = |count: usize| -> Vec<MenuItem> {
            let one = |number: usize| MenuItem {
                id: Id::from_bytes((number as u128).to_be_bytes()),
                ..tree("1").remove(0)
            };
            (0..count).map(one).collect()
        };
        check(&many(MAX_ITEMS)).unwrap();
        assert!(check(&many(MAX_ITEMS + 1)).is_err());
    }

    #[test]
    fn only_safe_addresses_with_a_name_are_items() {
        let to = |address: &str, name: Option<&str>| {
            let mut items = tree("1");
            items[0].to = Goes::Address(tidy_address(address));
            items[0].names = name
                .map(|name| ("en".parse().unwrap(), name.to_owned()))
                .into_iter()
                .collect();
            check(&items)
        };
        let list: Json = serde_json::from_str(include_str!("../../page/links.json")).unwrap();
        for good in list["good"].as_array().unwrap() {
            to(good.as_str().unwrap(), Some("There")).unwrap();
        }
        for bad in list["bad"].as_array().unwrap() {
            // What only lacks its beginning, or has a space after it, is meant well.
            let tidied = tidy_address(bad.as_str().unwrap());
            assert!(
                tidied != bad.as_str().unwrap() || to(&tidied, Some("There")).is_err(),
                "{bad}"
            );
        }
        assert!(to("/about", None).is_err());
        assert!(to("/about", Some("")).is_err());
        assert!(to("/about", Some(&"a".repeat(MAX_NAME + 1))).is_err());
        assert!(to("javascript:alert(1)", Some("There")).is_err());
    }

    #[test]
    fn a_heading_needs_a_name() {
        let mut items = tree("1(2)");
        items[0].to = Goes::Heading;
        assert!(check(&items).is_err());
        items[0].names = [("en".parse().unwrap(), "Bread".to_owned())].into();
        check(&items).unwrap();
        items[0].extras.seen_by = SeenBy::Roles(BTreeSet::new());
        assert!(check(&items).is_err());
    }

    #[test]
    fn a_menu_from_before_there_were_extras_is_read() {
        let json = json!([{ "id": id(1).to_string(), "front": true, "names": {}, "items": [
            { "id": id(2).to_string(), "entry": id(3).to_string(), "names": { "en": "Bread" }, "items": [] },
        ] }]);
        let items = items_from_json(&json).unwrap();
        assert_eq!(items[0].items[0].to, Goes::Entry(id(3)));
        assert_eq!(items[0].extras, Extras::default());
        assert_eq!(items_to_json(&items), json, "nothing is added to it");
    }

    /// Version 0.3.1 reads `entry`, `address` and `front`, shows nothing for an entry that isn't there, and shows what is
    /// under it all the same.
    #[test]
    fn an_older_version_never_shows_what_is_hidden() {
        let mut items = tree("1(2(3)) 4(5)");
        items[0].extras.seen_by = SeenBy::SignedIn;
        items[0].items[0].to = Goes::Address("/inside".into());
        items[0].items[0].names = [("en".parse().unwrap(), "Inside".to_owned())].into();
        items[1].to = Goes::Heading;
        let json = items_to_json(&items);
        let old = |json: &Json| {
            (
                json["entry"] == NOWHERE.to_string(),
                json["address"].is_string(),
                json["front"] == true,
            )
        };
        for hidden in [
            &json[0],
            &json[0]["items"][0],
            &json[0]["items"][0]["items"][0],
            &json[1],
        ] {
            assert_eq!(old(hidden), (true, false, false), "{hidden}");
        }
        assert_eq!(old(&json[1]["items"][0]), (false, false, true));
        assert_eq!(items_from_json(&json).unwrap(), items);
    }

    #[test]
    fn an_address_gets_the_beginning_it_lacks() {
        for (typed, meant) in [
            (" example.com ", "https://example.com"),
            ("example.com/a?b#c", "https://example.com/a?b#c"),
            ("me@example.com", "mailto:me@example.com"),
            ("/about", "/about"),
            ("#top", "#top"),
            ("tel:+4712345678", "tel:+4712345678"),
            ("about", "about"),
            ("bank.example@evil.example/", "bank.example@evil.example/"),
            ("javascript:alert(1)", "javascript:alert(1)"),
            ("../a", "../a"),
        ] {
            assert_eq!(tidy_address(typed), meant);
        }
    }
}
