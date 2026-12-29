//! Reads what callers send. What they leave out stays as it was.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use crate::content::menu::{
    Extras, ExtrasEdit, Goes, MAX_ITEMS, MenuItem, Texts, places, put_over, tidy_address, tidy_name,
};
use crate::{Error, Id, LanguageTag, Result};

/// An item as somebody wants it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemEdit {
    /// The item, if it's one that the menu has.
    pub id: Option<Id>,
    /// Where it leads. An entry is given by the id of any of its versions. A new item needs it.
    pub to: Option<Goes>,
    /// Names, by language. An empty one is taken away, and those of other languages stay.
    pub names: BTreeMap<LanguageTag, String>,
    /// Everything else of it.
    pub extras: ExtrasEdit,
    /// The items under it. `None` for those that it has.
    pub items: Option<Vec<Self>>,
}

/// What to change of a menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MenuEdit {
    /// What people call it.
    pub name: Option<String>,
    /// All its items, in their order. One that isn't there is removed.
    pub items: Option<Vec<ItemEdit>>,
}

/// A menu to make.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewMenu {
    /// What people call it.
    pub name: String,
    /// Its items.
    pub items: Vec<ItemEdit>,
    /// Whether it begins with the pages that the header shows by itself.
    pub from_pages: bool,
}

fn wrong(says: &str) -> Error {
    Error::Invalid(says.into())
}

impl ItemEdit {
    fn from_json(json: &Json, level: usize) -> Result<Self> {
        let members = json.as_object().ok_or_else(|| wrong("an item must be an object"))?;
        let mut item = Self::default();
        let mut leads = Vec::new();
        for (name, value) in members {
            let text = || {
                value
                    .as_str()
                    .ok_or_else(|| Error::Invalid(format!("`{name}` must be text")))
            };
            let id = || {
                let id = text()?.parse();
                id.map_err(|_| Error::Invalid(format!("`{name}` must be an id")))
            };
            match name.as_str() {
                "id" => item.id = Some(id()?),
                "entry" => leads.push(Goes::Entry(id()?)),
                "front" if *value == true => leads.push(Goes::Front),
                "heading" if *value == true => leads.push(Goes::Heading),
                "front" | "heading" => return Err(Error::Invalid(format!("`{name}` must be `true`, or left out"))),
                "address" => leads.push(Goes::Address(tidy_address(text()?))),
                "names" => item.names = texts(name, value)?,
                // Deeper than any menu, so nothing has to be read any further.
                "items" if level > 10 => return Err(wrong("there are too many levels")),
                "items" => item.items = Some(Self::list(value, level + 1)?),
                _ if item.extras.read(name, value, |json| texts(name, json))? => {}
                _ => {
                    return Err(Error::Invalid(format!(
                        "an item has nothing called {:?}. It has `id`, `entry`, `front`, `address`, `heading`, `names`, \
                         `items`, {}",
                        name.chars().take(60).collect::<String>(),
                        ExtrasEdit::NAMES,
                    )));
                }
            }
        }
        if leads.len() > 1 {
            return Err(wrong("an item is one of `entry`, `front`, `address` and `heading`"));
        }
        item.to = leads.pop();
        Ok(item)
    }

    fn list(json: &Json, level: usize) -> Result<Vec<Self>> {
        let items = json.as_array().ok_or_else(|| wrong("`items` must be a list"))?;
        items.iter().map(|item| Self::from_json(item, level)).collect()
    }

    /// A whole tree as it is, to change something in it.
    #[must_use]
    pub fn whole(items: &[MenuItem]) -> Vec<Self> {
        let one = |item: &MenuItem| Self {
            id: Some(item.id),
            items: Some(Self::whole(&item.items)),
            ..Self::default()
        };
        items.iter().map(one).collect()
    }

    /// Put `edit` over the item that it's for. Whether that was there.
    pub(super) fn put_over(items: &mut [Self], edit: &Self) -> bool {
        items.iter_mut().any(|item| {
            if item.id == edit.id {
                item.to.clone_from(&edit.to);
                item.names.clone_from(&edit.names);
                item.extras.clone_from(&edit.extras);
                return true;
            }
            Self::put_over(item.items.as_deref_mut().unwrap_or_default(), edit)
        })
    }

    /// The ids of the menu's own items in it. Each can be there once: it brings those under it along, so whoever repeats
    /// it could make a tree of any size with a short request.
    fn ids(items: &[Self]) -> Result<BTreeSet<Id>> {
        let mut found = BTreeSet::new();
        let mut count = 0;
        let mut rest: Vec<_> = items.iter().collect();
        while let Some(item) = rest.pop() {
            count += 1;
            if count > MAX_ITEMS {
                return Err(Error::Invalid(format!("a menu has {MAX_ITEMS} items at most")));
            }
            if let Some(id) = item.id
                && !found.insert(id)
            {
                return Err(Error::Invalid(format!("the item {id} is there twice")));
            }
            rest.extend(item.items.iter().flatten());
        }
        Ok(found)
    }
}

fn texts(name: &str, json: &Json) -> Result<Texts> {
    let says = || {
        Error::Invalid(format!(
            "`{name}` must be an object with a text for each language, such as `{{\"en\": \"About\"}}`"
        ))
    };
    let texts: &Map<String, Json> = json.as_object().ok_or_else(says)?;
    let one = |(tag, text): (&String, &Json)| {
        let text = match text {
            Json::Null => "",
            text => text.as_str().ok_or_else(says)?,
        };
        Ok((tag.parse()?, tidy_name(text)))
    };
    texts.iter().map(one).collect()
}

fn text(json: &Json, name: &str) -> Result<String> {
    let text = json.as_str().map(str::to_owned);
    text.ok_or_else(|| Error::Invalid(format!("`{name}` must be text")))
}

impl MenuEdit {
    /// Read what to change, with the version that somebody saw.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with what is wrong.
    pub fn from_json(json: &Json) -> Result<(u64, Self)> {
        let members = json
            .as_object()
            .ok_or_else(|| wrong("send an object with `version` and what to change"))?;
        let (mut seen, mut edit) = (None, Self::default());
        for (name, value) in members {
            match name.as_str() {
                "version" => seen = Some(value.as_u64().ok_or_else(|| wrong("`version` must be a number"))?),
                "name" => edit.name = Some(text(value, name)?),
                "items" => edit.items = Some(ItemEdit::list(value, 1)?),
                _ => return Err(Error::Invalid(format!("a menu has nothing called {name:?} to change"))),
            }
        }
        let seen = seen.ok_or_else(|| wrong("send the `version` that you looked at"))?;
        Ok((seen, edit))
    }
}

impl NewMenu {
    /// Read a menu to make.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with what is wrong.
    pub fn from_json(json: &Json) -> Result<Self> {
        let members = json.as_object().ok_or_else(|| wrong("send an object with `name`"))?;
        let mut new = Self::default();
        for (name, value) in members {
            match name.as_str() {
                "name" => new.name = text(value, name)?,
                "items" => new.items = ItemEdit::list(value, 1)?,
                "from_pages" => {
                    new.from_pages = value
                        .as_bool()
                        .ok_or_else(|| wrong("`from_pages` must be `true` or `false`"))?;
                }
                _ => return Err(Error::Invalid(format!("a new menu has nothing called {name:?}"))),
            }
        }
        Ok(new)
    }
}

/// The tree that somebody wants, who looked at `seen`. The entries are still as they were given.
pub(super) fn wanted(seen: &[MenuItem], edits: &[ItemEdit], new_id: &impl Fn() -> Result<Id>) -> Result<Vec<MenuItem>> {
    // Before anything is copied.
    let named = ItemEdit::ids(edits)?;
    let known: BTreeMap<Id, &MenuItem> = places(seen).iter().map(|place| (place.item.id, place.item)).collect();
    build(edits, &known, &named, new_id)
}

fn build(
    edits: &[ItemEdit],
    known: &BTreeMap<Id, &MenuItem>,
    named: &BTreeSet<Id>,
    new_id: &impl Fn() -> Result<Id>,
) -> Result<Vec<MenuItem>> {
    let one = |edit: &ItemEdit| {
        let before = match edit.id {
            None => None,
            Some(id) => Some(*known.get(&id).ok_or_else(|| {
                Error::Invalid(format!("this menu had no item {id}. Leave out the `id` of a new item"))
            })?),
        };
        let to = edit.to.clone().or_else(|| before.map(|item| item.to.clone()));
        let to = to.ok_or_else(|| wrong("a new item needs `entry`, `front`, `address` or `heading`"))?;
        let mut names = before.map(|item| item.names.clone()).unwrap_or_default();
        put_over(&mut names, &edit.names);
        let extras = edit.extras.over(before.map_or(&Extras::default(), |item| &item.extras));
        let items = match (&edit.items, before) {
            (Some(items), _) => build(items, known, named, new_id)?,
            (None, Some(before)) => without(&before.items, named),
            (None, None) => Vec::new(),
        };
        Ok(MenuItem {
            id: match edit.id {
                Some(id) => id,
                None => new_id()?,
            },
            to,
            names,
            extras,
            items,
        })
    };
    edits.iter().map(one).collect()
}

/// The items that aren't given a place somewhere else.
fn without(items: &[MenuItem], named: &BTreeSet<Id>) -> Vec<MenuItem> {
    let stays = items.iter().filter(|item| !named.contains(&item.id));
    let stays = stays.map(|item| MenuItem {
        items: without(&item.items, named),
        ..item.clone()
    });
    stays.collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::content::menu::Opens;

    const ONE: Id = Id::from_bytes([1; 16]);
    const TWO: Id = Id::from_bytes([2; 16]);
    const NEW: Id = Id::from_bytes([9; 16]);

    fn seen() -> Vec<MenuItem> {
        let item = |id, name: &str| MenuItem {
            id,
            to: Goes::Address(format!("/{name}")),
            names: [("en".parse().unwrap(), name.to_owned())].into(),
            extras: Extras::default(),
            items: Vec::new(),
        };
        let mut one = item(ONE, "one");
        one.items.push(item(TWO, "two"));
        vec![one]
    }

    fn want(items: Json) -> Result<Vec<MenuItem>> {
        let (version, edit) = MenuEdit::from_json(&json!({ "version": 3, "items": items }))?;
        assert_eq!(version, 3);
        wanted(&seen(), &edit.items.unwrap(), &|| Ok(NEW))
    }

    #[test]
    fn what_is_left_out_stays() {
        assert_eq!(want(json!([{ "id": ONE.to_string() }])).unwrap(), seen());
        // Given a place of its own, it isn't in the old one too.
        let moved = want(json!([{ "id": ONE.to_string() }, { "id": TWO.to_string() }])).unwrap();
        assert_eq!((moved.len(), moved[0].items.len()), (2, 0));
        let alone = want(json!([{ "id": ONE.to_string(), "items": [] }])).unwrap();
        assert!(alone[0].items.is_empty());

        let named = want(json!([{ "id": ONE.to_string(), "names": { "nb": " Én  her ", "en": "" } }])).unwrap();
        assert_eq!(named[0].names, [("nb".parse().unwrap(), "Én her".to_owned())].into());
        assert_eq!(named[0].to, seen()[0].to);

        let new = want(json!([{ "address": "example.com", "names": { "en": "There" } }, { "front": true }])).unwrap();
        assert_eq!(new[0].to, Goes::Address("https://example.com".into()));
        assert_eq!((new[0].id, &new[1].to), (NEW, &Goes::Front));

        let mut before = seen();
        before[0].extras.icon = Some("star".into());
        before[0].extras.about = [("nb".parse().unwrap(), "Her".to_owned())].into();
        let edit = json!({ "version": 1, "items": [{
            "id": ONE.to_string(), "heading": true, "opens": "panel", "about": { "en": " In\n here " },
        }] });
        let edit = MenuEdit::from_json(&edit).unwrap().1.items.unwrap();
        let after = wanted(&before, &edit, &|| Ok(NEW)).unwrap();
        let extras = &after[0].extras;
        assert_eq!((&after[0].to, extras.opens), (&Goes::Heading, Opens::Panel));
        assert_eq!(extras.icon.as_deref(), Some("star"));
        let about: Vec<_> = extras.about.values().map(String::as_str).collect();
        assert_eq!(about, ["In here", "Her"]);
    }

    #[test]
    fn what_is_wrong_is_said() {
        for items in [
            json!({}),
            json!([1]),
            json!([{ "id": "x" }]),
            json!([{ "id": NEW.to_string() }]),
            json!([{ "names": { "en": "Nowhere" } }]),
            json!([{ "front": false }]),
            json!([{ "heading": "Bread" }]),
            json!([{ "heading": true, "front": true }]),
            json!([{ "front": true, "about": "text" }]),
            json!([{ "front": true, "icon": "no-such-icon" }]),
            json!([{ "front": true, "address": "/a" }]),
            json!([{ "front": true, "names": ["a"] }]),
            json!([{ "front": true, "names": { "en": 1 } }]),
            json!([{ "front": true, "names": { "not a language": "a" } }]),
            json!([{ "front": true, "title": "a" }]),
        ] {
            assert!(matches!(want(items.clone()), Err(Error::Invalid(_))), "{items}");
        }
        assert!(MenuEdit::from_json(&json!({ "items": [] })).is_err(), "no version");
        assert!(MenuEdit::from_json(&json!({ "version": 1, "live": [] })).is_err());
        assert!(NewMenu::from_json(&json!({ "name": "Main", "version": 1 })).is_err());
        let mut deep = json!([]);
        for _ in 0..500 {
            deep = json!([{ "front": true, "items": deep }]);
        }
        assert!(want(deep).is_err());
    }

    /// An item brings everything under it along. So one that is sent again and again would become a huge tree.
    #[test]
    fn a_repeated_item_is_refused_before_it_is_copied() {
        let mut all = seen();
        all[0].items = (0..199_u128)
            .map(|number| MenuItem {
                id: Id::from_bytes((number + 1_000).to_be_bytes()),
                to: Goes::Address("/a".into()),
                names: [("en".parse().unwrap(), "a".to_owned())].into(),
                extras: Extras::default(),
                items: Vec::new(),
            })
            .collect();
        let edits: Vec<_> = (0..1_000)
            .map(|_| ItemEdit {
                id: Some(ONE),
                ..ItemEdit::default()
            })
            .collect();
        let made = wanted(&all, &edits, &|| Ok(NEW)).map(|items| places(&items).len());
        assert!(made.is_err(), "1,000 short items became {made:?}");
        assert!(wanted(&all, &edits[..2], &|| Ok(NEW)).is_err());
        assert_eq!(places(&wanted(&all, &edits[..1], &|| Ok(NEW)).unwrap()).len(), 200);

        // New ones are counted before any is made.
        let new: Vec<_> = (0..=MAX_ITEMS)
            .map(|_| ItemEdit {
                to: Some(Goes::Front),
                ..ItemEdit::default()
            })
            .collect();
        assert!(wanted(&[], &new, &|| panic!("it was made")).is_err());
        let under = ItemEdit {
            to: Some(Goes::Front),
            items: Some(new[1..].to_vec()),
            ..ItemEdit::default()
        };
        assert!(wanted(&[], &[under], &|| panic!("it was made")).is_err());
    }
}
