//! Pages of the plugin's own in the dashboard.
//!
//! ```json
//! "pages": [
//!   { "key": "answers", "name": { "en": "Answers", "nb": "Svar" }, "icon": "inbox", "function": "answers",
//!     "actions": { "delete": "delete_answer" } }
//! ]
//! ```
//!
//! A plugin says what is on the page, and the site draws it. So every page looks like the rest of the dashboard, and works
//! with the keyboard, with a screen reader, on a phone and without scripts. Each gets a place in the menu, for those who
//! have the right in `needs`: `manage_options` when it isn't there.
//!
//! ```
//! use componentor_plugin_sdk::pages::{Asked, Number, Page, Part};
//! use componentor_plugin_sdk::{Error, plugin};
//!
//! fn answers(asked: Asked) -> Result<Page, Error> {
//!     Ok(Page::new().with(Part::Numbers(vec![Number::new("Answers", 12)])))
//! }
//!
//! plugin! { "answers" => answers }
//! ```
//!
//! A button, or a form that somebody sends, calls the function of its action with [`Done`], and that says what came of it.
//! All texts come from the plugin, in [`Asked::language`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Who has the page open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// The language of the person, such as `nb`.
    pub language: String,
    /// What stands after the `?` in the address, such as `row` and `after`.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
}

/// [`Asked`] or [`Done`], for a function that is the panel of a content type.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beside<T> {
    #[serde(flatten)]
    pub what: T,
    /// The entry that it's beside. A page of its own is beside none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<About>,
}

/// An entry of one of the plugin's own content types.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub id: String,
    /// The id that all its languages have in common.
    pub group: String,
    /// The name of its type.
    #[serde(rename = "type")]
    pub ty: String,
    pub language: String,
    /// Whether visitors see it.
    pub is_live: bool,
}

/// Somebody has pressed a button or sent a form.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    pub language: String,
    /// The row that the button is in, if it's in one.
    pub row: Option<String>,
    /// What stands in the fields of the form. A switch is `yes` or `no`.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// What stood in the fields for numbers when the person got the form. Something else can have changed the number since, such
    /// as a sale: then add how much the person has changed, and don't write over it.
    #[serde(default)]
    pub seen: BTreeMap<String, String>,
    /// The rows that somebody has chosen in a table with [`Table::picks`].
    #[serde(default)]
    pub picked: Vec<String>,
}

/// What came of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// Shown at the top of the next page.
    pub says: Option<String>,
    /// What then stands after the `?`, such as nothing when the row that was open is gone. It stays as it is otherwise.
    pub goes_to: Option<BTreeMap<String, String>>,
    /// It didn't work, so what it says is a warning.
    #[serde(default)]
    pub is_problem: bool,
    /// What is wrong with which field. Then the form is shown again with what was typed.
    #[serde(default)]
    pub wrong: BTreeMap<String, String>,
}

impl Outcome {
    #[must_use]
    pub fn said(says: impl Into<String>) -> Self {
        Self {
            says: Some(says.into()),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn problem(says: impl Into<String>) -> Self {
        Self {
            is_problem: true,
            ..Self::said(says)
        }
    }
}

/// What is on a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// Instead of the name of the page, such as for one row.
    pub title: Option<String>,
    /// From the top to the bottom.
    pub parts: Vec<Part>,
}

impl Page {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Links to the same page with something else after the `?`, such as one for each state of an order.
    Tabs(Vec<Tab>),
    Heading(String),
    Text(String),
    /// Numbers that people look at first.
    Numbers(Vec<Number>),
    Table(Table),
    /// Names with what they are, such as all of one row.
    Facts(Vec<Fact>),
    Form(Form),
    Buttons(Vec<Button>),
    /// A link to this page with something else after the `?`, such as back to the list.
    Link(Link),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub text: String,
    /// What then stands after the `?`.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    /// How many there are behind it.
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub is_here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Number {
    pub label: String,
    pub number: i64,
}

impl Number {
    pub fn new(label: impl Into<String>, number: i64) -> Self {
        Self {
            label: label.into(),
            number,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// Says what the table is, for a screen reader.
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    /// What the page says when there are no rows.
    pub empty: String,
    /// The words of a link to older rows, and what the page then gets as `after`.
    pub older: Option<Older>,
    /// What people can look for in it.
    #[serde(default)]
    pub filter: Option<Filter>,
    /// What can be done to several rows at once. People choose rows that have [`Row::opens`], and the action gets those in
    /// [`Done::picked`].
    #[serde(default)]
    pub picks: Vec<Button>,
}

/// Fields above a table. What somebody chooses stands after the `?`, by the key of each field, and the page is asked again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    /// The first is what people type, and the others are choices or days.
    pub fields: Vec<Field>,
    /// The words on the button.
    pub button: String,
    /// What also stands after the `?`, such as the tab that somebody is on.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Older {
    pub text: String,
    pub after: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// As many as there are columns.
    pub cells: Vec<Cell>,
    /// The page then gets this as `row`, when somebody opens the first cell.
    pub opens: Option<String>,
    #[serde(default)]
    pub buttons: Vec<Button>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Text(String),
    /// In milliseconds since 1970. The site writes it as a date in the language of the person.
    Time {
        time: i64,
    },
    /// The state of something, with a drawing that goes with it.
    State {
        state: String,
        is: Is,
    },
}

/// How far something has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Is {
    /// Nobody has to do anything yet.
    #[default]
    Waiting,
    /// Somebody has to do something.
    Begun,
    Done,
    /// It came to nothing.
    Off,
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Cell {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub text: String,
    /// One of the `actions` in `plugin.json`.
    pub action: String,
    /// The action then gets this.
    pub row: Option<String>,
    /// What the page asks first, when it can't be undone.
    pub confirm: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub text: String,
    #[serde(default)]
    pub query: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    pub action: String,
    /// The words on the button.
    pub button: String,
    pub row: Option<String>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Small letters, digits and `_`.
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub kind: Kind,
    pub value: Option<String>,
    /// A line below it.
    pub help: Option<String>,
    #[serde(default)]
    pub required: bool,
    /// For a `choice`: what the action gets, and what people see.
    #[serde(default)]
    pub choices: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    LongText,
    Number,
    Email,
    Date,
    Switch,
    Choice,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_page_is_read_as_it_was_written() {
        let page = Page::new().with(Part::Text("Hi".into())).with(Part::Table(Table {
            name: "Answers".into(),
            columns: vec!["From".into(), "When".into()],
            rows: vec![Row {
                cells: vec!["Ann".into(), Cell::Time { time: 5 }],
                ..Row::default()
            }],
            ..Table::default()
        }));
        let json = serde_json::to_value(&page).unwrap();
        assert_eq!(
            json["parts"][1]["table"]["rows"][0]["cells"],
            json!(["Ann", { "time": 5 }])
        );
        assert_eq!(serde_json::from_value::<Page>(json).unwrap(), page);
        let other = json!({ "parts": [{ "html": "<b>" }] });
        assert!(serde_json::from_value::<Page>(other).is_err());
    }
}
