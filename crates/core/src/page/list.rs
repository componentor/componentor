//! Lists of entries on a page: the newest posts, or the pages under this one (record 0005, decision 25).
//!
//! What is inside the element is how one entry looks, and it's shown once for each. Which entries those are is a question to
//! the site, [`EntryList`], and the answer comes with the page, in [`Given`](super::Given). So a page asks once for two lists that
//! are the same, and nothing here knows a database.

use serde_json::{Value as Json, json};

use super::element::{ENTRIES, FORMATTED, ROWS, SECTION};
use super::value::Values;
use super::{BlockId, Element, Page};

/// How many there are when nobody says.
const USUAL: u64 = 6;

/// Which of the entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// All of them.
    All,
    /// Those by whoever wrote the entry that the page is about.
    SameAuthor,
    /// The pages under this one.
    Under,
}

/// How they are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The newest first.
    Newest,
    /// The oldest first.
    Oldest,
    /// By their titles.
    Name,
    /// In the order that somebody put them in, for pages.
    Own,
}

/// What a list asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryList {
    /// The type of the entries.
    pub ty: String,
    /// Which of them.
    pub which: Which,
    /// Only those with this value in this field.
    pub field: Option<(String, String)>,
    /// How they are sorted.
    pub order: Order,
    /// How many at once.
    pub number: u32,
    /// Whether visitors can go on to older ones. Only a list that is sorted by date can do that.
    pub has_more: bool,
}

impl EntryList {
    fn of(element: &Element) -> Option<Self> {
        if element.ty != ENTRIES || !element.is_known() {
            return None;
        }
        let says = |name: &str| element.props.get(name).and_then(Json::as_str).unwrap_or_default();
        let order = match says("order") {
            "oldest" => Order::Oldest,
            "name" => Order::Name,
            "own" => Order::Own,
            _ => Order::Newest,
        };
        let number = element.props.get("number").and_then(Json::as_u64).unwrap_or(USUAL);
        Some(Self {
            ty: says("type").to_owned(),
            which: match says("which") {
                "author" => Which::SameAuthor,
                "under" => Which::Under,
                _ => Which::All,
            },
            field: Some((says("field").trim(), says("is").trim()))
                .filter(|(field, is)| !field.is_empty() && !is.is_empty())
                .map(|(field, is)| (field.to_owned(), is.to_owned())),
            order,
            number: u32::try_from(number).unwrap_or(1).clamp(1, 50),
            has_more: order == Order::Newest && element.props.get("more") == Some(&Json::Bool(true)),
        })
    }

    /// The same question has the same key.
    #[must_use]
    pub fn key(&self) -> String {
        self.to_json().to_string()
    }

    /// For a program that asks the site.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!([
            self.ty,
            match self.which {
                Which::All => "all",
                Which::SameAuthor => "author",
                Which::Under => "under",
            },
            self.field.as_ref().map(|(field, is)| [field, is]),
            match self.order {
                Order::Newest => "newest",
                Order::Oldest => "oldest",
                Order::Name => "name",
                Order::Own => "own",
            },
            self.number,
            self.has_more,
        ])
    }

    /// What [`to_json`](Self::to_json) wrote.
    #[must_use]
    pub fn from_json(json: &Json) -> Option<Self> {
        let text = |json: &Json| json.as_str().map(str::to_owned);
        Some(Self {
            ty: text(&json[0])?,
            which: match json[1].as_str()? {
                "author" => Which::SameAuthor,
                "under" => Which::Under,
                _ => Which::All,
            },
            field: text(&json[2][0]).zip(text(&json[2][1])),
            order: match json[3].as_str()? {
                "oldest" => Order::Oldest,
                "name" => Order::Name,
                "own" => Order::Own,
                _ => Order::Newest,
            },
            number: u32::try_from(json[4].as_u64()?).ok()?.clamp(1, 50),
            has_more: json[5] == true,
        })
    }
}

/// What is in a list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Listed {
    /// The entries, in their order.
    pub entries: Vec<Values>,
    /// The address of the page with the newest ones, when these aren't those.
    pub newest: Option<String>,
    /// The address of the page with those after these.
    pub older: Option<String>,
}

impl Listed {
    pub(super) fn to_json(&self) -> Json {
        json!({
            "entries": self.entries.iter().map(Values::to_json).collect::<Json>(),
            "newest": self.newest,
            "older": self.older,
        })
    }

    pub(super) fn from_json(json: &Json) -> Self {
        let link = |name: &str| json[name].as_str().map(str::to_owned);
        Self {
            entries: json["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Values::from_json)
                .collect(),
            newest: link("newest"),
            older: link("older"),
        }
    }
}

impl Page {
    /// The list that an element is in, which shows it once for each entry.
    #[must_use]
    pub fn list_around(&self, id: BlockId) -> Option<EntryList> {
        fn has(element: &Element, id: BlockId) -> bool {
            element.children().any(|child| child.id == id || has(child, id))
        }
        fn find(element: &Element, id: BlockId) -> Option<EntryList> {
            match EntryList::of(element) {
                Some(list) => has(element, id).then_some(list),
                None => element.children().find_map(|child| find(child, id)),
            }
        }
        self.root.iter().find_map(|element| find(element, id))
    }

    /// What the lists on it ask for, each question once. A list in a list shows nothing, so it asks nothing.
    #[must_use]
    pub fn lists(&self) -> Vec<EntryList> {
        fn find(elements: &[Element], found: &mut Vec<EntryList>) {
            for element in elements {
                match EntryList::of(element) {
                    Some(list) if !found.contains(&list) => found.push(list),
                    Some(_) => {}
                    None => element.slots.values().for_each(|inside| find(inside, found)),
                }
            }
        }
        let mut found = Vec::new();
        find(&self.root, &mut found);
        found
    }
}

impl Element {
    /// What this list asks for.
    pub(super) fn list_key(&self) -> Option<String> {
        EntryList::of(self).map(|list| list.key())
    }

    /// Whether it's a list, or a text from a field, that takes the section around it with it when there is nothing to show.
    pub(super) fn hides_section(&self) -> bool {
        [ENTRIES, ROWS, FORMATTED].contains(&self.ty.as_str())
            && self.is_known()
            && self.props.get("hide-section") == Some(&Json::Bool(true))
    }

    /// The lists in this section that can hide it. One in a section further in is about that one, and one in a list is
    /// there once for each in it.
    pub(super) fn hiding_lists(&self) -> Vec<&Self> {
        let mut found = Vec::new();
        let mut inside: Vec<_> = self.children().collect();
        while let Some(element) = inside.pop() {
            if element.hides_section() {
                found.push(element);
            } else if ![SECTION, ENTRIES, ROWS].contains(&element.ty.as_str()) {
                inside.extend(element.children());
            }
        }
        found
    }
}
