//! What a plugin brings to the site besides hooks: elements, addresses, pages in the dashboard and tools for an AI (record
//! 0018, Decisions 38 to 42). What the functions get and answer is in `componentor-plugin-sdk`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::manifest::{Function, LONGEST_NAME, LONGEST_TEXT, WrittenText, is_key, is_slug, line, text, wrong};
use crate::{InOrder, Permission, Text, Wrong};

const MOST_ELEMENTS: usize = 50;
const MOST_ADDRESSES: usize = 50;
const MOST_HEADERS: usize = 10;
const MOST_PAGES: usize = 10;
const MOST_ACTIONS: usize = 30;
const MOST_TOOLS: usize = 20;
const MOST_RESOURCES: usize = 50;
const MOST_TIMES: usize = 20;
const MOST_OFFERS: usize = 50;
/// The shortest and the longest time between two, in minutes.
const EVERY: std::ops::RangeInclusive<u32> = 5..=30 * DAY;
const DAY: u32 = 24 * 60;
const MOST_INPUTS: usize = 20;
/// Of the name that an AI sees, `<plugin>__<tool>`. Many of them take no longer one.
const LONGEST_TOOL: usize = 64;
/// The longest that the site keeps an answer that comes from elsewhere: a day.
const LONGEST_KEPT: u32 = 24 * 60 * 60;
/// The right that is needed when a plugin says nothing.
const USUAL_RIGHT: &str = "manage_options";
/// The rights that a page or a tool can ask for. There's no other way to know who may do what a plugin does.
const RIGHTS: [&str; 9] = [
    USUAL_RIGHT,
    "edit_theme_options",
    "list_users",
    "manage_categories",
    "upload_files",
    "edit_posts",
    "edit_others_posts",
    "edit_pages",
    "edit_others_pages",
];

/// An element for the website builder. Its files are in `elements/<name>/`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brought {
    /// Gives what isn't on the page.
    pub function: Option<String>,
    /// How many seconds an answer is good for that comes from elsewhere.
    pub keeps: Option<u32>,
    /// Every visitor can get something else, so nothing is kept.
    #[serde(default)]
    pub each_visitor: bool,
    /// Those whom the plugin remembers get something of their own, and everybody else gets the same, which is kept.
    #[serde(default)]
    pub remembers: bool,
}

/// Something under `/p/<plugin>/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub does: Does,
    /// The headers of a call that it needs, in small letters, such as the one with a signature.
    pub headers: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Does {
    /// Calls a function with what came.
    Ask { function: String, takes: Takes },
    /// Shows a page of the plugin's own.
    Show(OwnPage),
}

/// A page with elements, in the look of the site. The site knows the elements, so it's the site that looks whether they are right.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnPage {
    pub title: Text,
    pub root: Value,
}

impl Address {
    /// What a visitor or another server sends there, if anything.
    #[must_use]
    pub const fn takes(&self) -> Option<Takes> {
        match &self.does {
            Does::Ask { takes, .. } => Some(*takes),
            Does::Show(_) => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenAddress {
    function: Option<String>,
    takes: Option<Takes>,
    #[serde(default)]
    headers: BTreeSet<String>,
    title: Option<WrittenText>,
    page: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Takes {
    /// A form in one of the plugin's elements.
    Form,
    /// Anything, from anybody.
    Call,
}

/// A page in the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminPage {
    pub key: String,
    pub name: Text,
    /// The name of one of the site's drawings.
    pub icon: Option<String>,
    pub function: String,
    /// The right that somebody must have.
    pub needs: String,
    /// The function of each.
    pub actions: BTreeMap<String, String>,
}

/// A tool for an AI.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    /// For the AI, so it's in English.
    pub description: String,
    pub function: String,
    pub changes: bool,
    pub needs: String,
    pub input: BTreeMap<String, Input>,
}

/// One thing that a tool takes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(rename = "type")]
    pub kind: InputKind,
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    String,
    Integer,
    Number,
    Boolean,
}

/// Something in the site's API, under `/plugins/<plugin>/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    /// The function for those who only read.
    pub reads: Option<String>,
    /// The one for everything else.
    pub changes: Option<String>,
    /// The right that somebody must have. Without one it's for everybody, also for those who aren't signed in.
    pub needs: Option<String>,
}

/// Something that other plugins can tell this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub name: Text,
    pub function: String,
}

/// Something that a plugin does by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Time {
    pub function: String,
    /// In minutes.
    pub every: u32,
    /// In minutes from midnight, on the world's clock (UTC). Then `every` is whole days.
    pub at: Option<u32>,
}

/// What an AI calls a tool of a plugin.
#[must_use]
pub fn tool_name(slug: &str, name: &str) -> String {
    format!("{slug}__{name}")
}

impl Tool {
    /// As a JSON Schema.
    #[must_use]
    pub fn schema(&self) -> Value {
        let properties: Map<_, _> = self
            .input
            .iter()
            .map(|(name, input)| {
                let mut one = json!({ "type": input.kind.name() });
                if let Some(description) = &input.description {
                    one["description"] = description.as_str().into();
                }
                if !input.choices.is_empty() {
                    one["enum"] = json!(input.choices);
                }
                (name.clone(), one)
            })
            .collect();
        let required = self.input.iter().filter(|(_, input)| input.required);
        let required: Vec<_> = required.map(|(name, _)| name).collect();
        json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
    }

    /// Whether these can be given to the function.
    ///
    /// # Errors
    ///
    /// Says what is wrong with them, for the AI.
    pub fn check(&self, arguments: &Map<String, Value>) -> Result<(), String> {
        if let Some(other) = arguments.keys().find(|name| !self.input.contains_key(*name)) {
            let other: String = other.chars().take(60).collect();
            return Err(format!("it takes no `{}`", other.escape_debug()));
        }
        for (name, input) in &self.input {
            let value = arguments.get(name).filter(|value| !value.is_null());
            let Some(value) = value else {
                if input.required {
                    return Err(format!("it needs `{name}`"));
                }
                continue;
            };
            let fits = match input.kind {
                InputKind::String => value.is_string(),
                InputKind::Integer => value.is_i64(),
                InputKind::Number => value.is_number(),
                InputKind::Boolean => value.is_boolean(),
            };
            if !fits {
                return Err(format!("`{name}` must be of the type {}", input.kind.name()));
            }
            let is_a_choice = |text: &str| input.choices.iter().any(|choice| choice == text);
            if !input.choices.is_empty() && !value.as_str().is_some_and(is_a_choice) {
                return Err(format!("`{name}` must be one of {}", input.choices.join(", ")));
            }
        }
        Ok(())
    }
}

impl InputKind {
    const fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenPage {
    key: String,
    name: WrittenText,
    icon: Option<String>,
    function: String,
    needs: Option<String>,
    #[serde(default)]
    actions: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenTool {
    description: String,
    function: String,
    #[serde(default)]
    changes: bool,
    needs: Option<String>,
    #[serde(default)]
    input: BTreeMap<String, Input>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenResource {
    reads: Option<String>,
    changes: Option<String>,
    needs: Option<String>,
    #[serde(default)]
    open: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenTime {
    function: String,
    every: Option<u32>,
    at: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenOffer {
    name: WrittenText,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenHeard {
    name: WrittenText,
    function: String,
}

/// The site calls each function once before it uses the plugin, so all of them need an example.
pub(crate) fn is_there(functions: &BTreeMap<String, Function>, whose: &str, name: &str) -> Result<(), Wrong> {
    if functions.contains_key(name) {
        return Ok(());
    }
    let name = name.escape_debug();
    Err(wrong(format!("{whose} calls `{name}`, which isn't in `functions`")))
}

fn right(whose: &str, needs: Option<String>) -> Result<String, Wrong> {
    let needs = needs.unwrap_or_else(|| USUAL_RIGHT.to_owned());
    if RIGHTS.contains(&needs.as_str()) {
        return Ok(needs);
    }
    Err(Wrong::Newer(format!("the right `{}` of {whose}", needs.escape_debug())))
}

pub(crate) fn elements(
    written: InOrder<Brought>,
    functions: &BTreeMap<String, Function>,
    permissions: &[Permission],
) -> Result<InOrder<Brought>, Wrong> {
    if written.len() > MOST_ELEMENTS {
        return Err(wrong("it has too many elements"));
    }
    for (name, element) in written.iter() {
        let whose = format!("the element `{}`", name.escape_debug());
        if !is_slug(name) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        match &element.function {
            Some(function) => is_there(functions, &whose, function)?,
            None if element.keeps.is_some() || element.each_visitor || element.remembers => {
                return Err(wrong(format!("{whose} has no function that gives it something")));
            }
            None => {}
        }
        if element.keeps.is_some_and(|keeps| !(1..=LONGEST_KEPT).contains(&keeps)) {
            return Err(wrong(format!("{whose} keeps for 1 to {LONGEST_KEPT} seconds")));
        }
        if element.keeps.is_some() && element.each_visitor {
            return Err(wrong(format!("{whose} keeps nothing with `each_visitor`")));
        }
        if element.remembers && (element.each_visitor || !permissions.contains(&Permission::RememberVisitors)) {
            return Err(wrong(format!(
                "{whose} needs the permission `remember-visitors` for `remembers`, and can't have `each_visitor` too"
            )));
        }
    }
    Ok(written)
}

/// Whether a plugin can ask for this header. Never for one that lets somebody in.
fn can_be_told(name: &str) -> bool {
    let is_name = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit() || matches!(one, '-' | '_');
    let lets_in =
        ["authorization", "cookie", "x-csrf-token", "x-by-itself"].contains(&name) || name.starts_with("proxy-");
    (1..=64).contains(&name.len()) && name.chars().all(is_name) && !lets_in
}

pub(crate) fn addresses(
    written: BTreeMap<String, WrittenAddress>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, Address>, Wrong> {
    if written.len() > MOST_ADDRESSES {
        return Err(wrong("it has too many addresses"));
    }
    let read = |(name, address): (String, WrittenAddress)| {
        let whose = format!("the address `{}`", name.escape_debug());
        if !is_slug(&name) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        let does = match (address.function, address.takes, address.page) {
            (Some(function), Some(takes), None) if address.title.is_none() => {
                is_there(functions, &whose, &function)?;
                Does::Ask { function, takes }
            }
            (None, None, Some(root)) => {
                let title = address
                    .title
                    .ok_or_else(|| wrong(format!("{whose} is a page, which needs a `title`")))?;
                let title = text("title", title, LONGEST_NAME)?;
                Does::Show(OwnPage { title, root })
            }
            _ => {
                return Err(wrong(format!(
                    "{whose} needs a `function` and what it `takes`, or a `title` and a `page`"
                )));
            }
        };
        let is_call = matches!(&does, Does::Ask { takes: Takes::Call, .. });
        if !is_call && !address.headers.is_empty() {
            return Err(wrong(format!("{whose} takes no call, so it has no headers")));
        }
        if address.headers.len() > MOST_HEADERS {
            return Err(wrong(format!("{whose} needs too many headers")));
        }
        if let Some(header) = address.headers.iter().find(|name| !can_be_told(name)) {
            let header = header.escape_debug();
            return Err(wrong(format!("{whose} can't get the header `{header}`")));
        }
        let headers = address.headers;
        Ok((name, Address { does, headers }))
    };
    written.into_iter().map(read).collect()
}

pub(crate) fn pages(
    written: Vec<WrittenPage>,
    functions: &BTreeMap<String, Function>,
) -> Result<Vec<AdminPage>, Wrong> {
    if written.len() > MOST_PAGES {
        return Err(wrong("it has too many pages"));
    }
    let mut keys = BTreeSet::new();
    let read = |page: WrittenPage| {
        let whose = format!("the page `{}`", page.key.escape_debug());
        if !is_slug(&page.key) || !keys.insert(page.key.clone()) {
            return Err(wrong(format!("{whose} must have a key of its own")));
        }
        is_there(functions, &whose, &page.function)?;
        if page.actions.len() > MOST_ACTIONS || !page.actions.keys().all(|name| is_key(name)) {
            return Err(wrong(format!(
                "{whose} has actions that can't be called that, or too many"
            )));
        }
        page.actions
            .values()
            .try_for_each(|function| is_there(functions, &whose, function))?;
        Ok(AdminPage {
            name: text(&whose, page.name, LONGEST_NAME)?,
            icon: page.icon.filter(|icon| is_slug(icon)),
            function: page.function,
            needs: right(&whose, page.needs)?,
            actions: page.actions,
            key: page.key,
        })
    };
    written.into_iter().map(read).collect()
}

pub(crate) fn tools(
    slug: &str,
    written: BTreeMap<String, WrittenTool>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, Tool>, Wrong> {
    if written.len() > MOST_TOOLS {
        return Err(wrong("it has too many tools"));
    }
    let read = |(name, tool): (String, WrittenTool)| {
        let whose = format!("the tool `{}`", name.escape_debug());
        if !is_key(&name) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        if tool_name(slug, &name).len() > LONGEST_TOOL {
            return Err(wrong(format!(
                "{whose} has a name that is too long for an AI, together with that of the plugin"
            )));
        }
        is_there(functions, &whose, &tool.function)?;
        line(&whose, &tool.description, LONGEST_TEXT)?;
        let are_right = tool.input.len() <= MOST_INPUTS
            && tool.input.iter().all(|(name, input)| {
                is_key(name)
                    && (input.choices.is_empty() || input.kind == InputKind::String)
                    && input.choices.len() <= 50
            });
        if !are_right {
            return Err(wrong(format!("{whose} has an input that can't be like this")));
        }
        for text in tool
            .input
            .values()
            .flat_map(|input| input.description.iter().chain(&input.choices))
        {
            line(&whose, text, LONGEST_TEXT)?;
        }
        let tool = Tool {
            description: tool.description,
            function: tool.function,
            changes: tool.changes,
            needs: right(&whose, tool.needs)?,
            input: tool.input,
        };
        Ok((name, tool))
    };
    written.into_iter().map(read).collect()
}

pub(crate) fn api(
    written: BTreeMap<String, WrittenResource>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, Resource>, Wrong> {
    if written.len() > MOST_RESOURCES {
        return Err(wrong("it has too much in `api`"));
    }
    let read = |(name, one): (String, WrittenResource)| {
        let whose = format!("`{}` in `api`", name.escape_debug());
        if !is_slug(&name.replace('_', "-")) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        if one.reads.is_none() && one.changes.is_none() {
            return Err(wrong(format!("{whose} has no function")));
        }
        for function in one.reads.iter().chain(&one.changes) {
            is_there(functions, &whose, function)?;
        }
        if one.open && one.needs.is_some() {
            return Err(wrong(format!("{whose} is `open`, so nobody needs a right for it")));
        }
        let resource = Resource {
            needs: if one.open {
                None
            } else {
                Some(right(&whose, one.needs)?)
            },
            reads: one.reads,
            changes: one.changes,
        };
        Ok((name, resource))
    };
    written.into_iter().map(read).collect()
}

pub(crate) fn times(
    written: BTreeMap<String, WrittenTime>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, Time>, Wrong> {
    if written.len() > MOST_TIMES {
        return Err(wrong("it has too much in `times`"));
    }
    let read = |(name, one): (String, WrittenTime)| {
        let whose = format!("`{}` in `times`", name.escape_debug());
        if !is_key(&name) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        is_there(functions, &whose, &one.function)?;
        let at = one.at.as_deref().map(|at| {
            of_the_day(at).ok_or_else(|| wrong(format!("{whose} has an `at` that isn't a time, such as 03:30")))
        });
        let at = at.transpose()?;
        let every = one.every.or(at.map(|_| DAY));
        let every = every.ok_or_else(|| wrong(format!("{whose} doesn't say when: write `every` or `at`")))?;
        if !EVERY.contains(&every) || (at.is_some() && every % DAY != 0) {
            return Err(wrong(format!(
                "{whose} can be every 5 minutes to every 30 days, and with `at` only whole days"
            )));
        }
        let function = one.function;
        Ok((name, Time { function, every, at }))
    };
    written.into_iter().map(read).collect()
}

/// `03:30` in minutes.
fn of_the_day(at: &str) -> Option<u32> {
    let (hour, minute) = at.split_once(':')?;
    let two = |text: &str| {
        let is_two = text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
        is_two.then(|| text.parse::<u32>().ok()).flatten()
    };
    let (hour, minute) = (two(hour)?, two(minute)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub(crate) fn offers(written: BTreeMap<String, WrittenOffer>) -> Result<BTreeMap<String, Text>, Wrong> {
    if written.len() > MOST_OFFERS {
        return Err(wrong("it has too much in `offers`"));
    }
    let read = |(name, one): (String, WrittenOffer)| {
        if !is_key(&name) {
            let name = name.escape_debug();
            return Err(wrong(format!("the hook `{name}` can't be called that")));
        }
        Ok((name, text("name", one.name, LONGEST_NAME)?))
    };
    written.into_iter().map(read).collect()
}

pub(crate) fn hears(
    written: BTreeMap<String, WrittenHeard>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, Heard>, Wrong> {
    if written.len() > MOST_OFFERS {
        return Err(wrong("it has too much in `hears`"));
    }
    let read = |(name, one): (String, WrittenHeard)| {
        let whose = format!("`{}` in `hears`", name.escape_debug());
        if !is_key(&name) {
            return Err(wrong(format!("{whose} can't be called that")));
        }
        is_there(functions, &whose, &one.function)?;
        let (name_of, function) = (text("name", one.name, LONGEST_NAME)?, one.function);
        Ok((
            name,
            Heard {
                name: name_of,
                function,
            },
        ))
    };
    written.into_iter().map(read).collect()
}

/// What it tells others, as `<plugin>:<name>`.
pub(crate) fn tells(written: Vec<String>, slug: &str) -> Result<BTreeSet<String>, Wrong> {
    if written.len() > MOST_OFFERS {
        return Err(wrong("it has too much in `tells`"));
    }
    let is_one = |one: &str| {
        let parts = one.split_once(':');
        parts.is_some_and(|(plugin, name)| is_slug(plugin) && is_key(name) && plugin != slug)
    };
    if let Some(bad) = written.iter().find(|one| !is_one(one)) {
        let bad = bad.escape_debug();
        return Err(wrong(format!(
            "`{bad}` in `tells` isn't the name of a plugin, a colon and what it hears"
        )));
    }
    Ok(written.into_iter().collect())
}
