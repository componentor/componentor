//! The content types that a plugin brings (record 0019, Decision 29). The site makes them when the plugin is turned on, and
//! writes their entries as every other entry: with drafts, history and undo.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::content::{post_type, template};
use componentor_core::schema::{CONTENT, Field, Fields};
use serde::Deserialize;
use serde_json::Value;

use crate::manifest::{Function, LONGEST_NAME, WrittenText, is_key, is_slug, line, text, wrong};
use crate::parts::is_there;
use crate::{Text, Wrong};

const MOST_TYPES: usize = 20;
const MOST_SECTIONS: usize = 20;
/// What somebody reads in a definition, and so can be in several languages.
const READ: [&str; 3] = ["label", "help", "add_label"];

/// A content type, as `plugin.json` describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentType {
    /// What people call its entries.
    pub name: Text,
    /// The name of one of the site's drawings.
    pub icon: Option<String>,
    /// Whether its entries can be under each other.
    pub hierarchical: bool,
    /// Whether its entries are only shown inside others, and have no address.
    pub only_inside: bool,
    /// How its fields are put together on the page where an entry is written. What is in none comes first.
    pub sections: Vec<Section>,
    /// The function that is asked before something of an entry becomes live or stops to be. It says what is wrong, or what the
    /// plugin keeps about it in tables of its own. The site writes that together with the entry.
    pub saves: Option<String>,
    /// What the plugin has beside an entry, for what isn't written: numbers that change by themselves, and buttons.
    pub panel: Option<Panel>,
    /// The elements around an entry, until the site has a template for the type. The site knows them, so it's the site that looks
    /// whether they are right.
    pub page: Option<Value>,
    /// The definitions as they are written, with every language.
    fields: Value,
}

/// Fields that are shown together, under a name of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub key: String,
    pub name: Text,
    pub fields: Vec<String>,
}

/// A part of the page where an entry is written that the plugin fills, as it does its own pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    pub name: Text,
    pub function: String,
    /// The function of each.
    pub actions: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPanel {
    name: WrittenText,
    function: String,
    #[serde(default)]
    actions: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    name: WrittenText,
    icon: Option<String>,
    #[serde(default)]
    hierarchical: bool,
    #[serde(default)]
    only_inside: bool,
    #[serde(default)]
    sections: Vec<WrittenSection>,
    saves: Option<String>,
    panel: Option<WrittenPanel>,
    page: Option<Value>,
    #[serde(default)]
    fields: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenSection {
    key: String,
    name: WrittenText,
    fields: Vec<String>,
}

impl ContentType {
    /// Its fields, with what people read of them in this language, or in English.
    #[must_use]
    pub fn fields(&self, tag: &str) -> Fields {
        // It was read in every language when the plugin came.
        Fields(Field::read_new(&in_language(&self.fields, tag)).unwrap_or_default())
    }
}

/// The definitions with one text where there are several.
fn in_language(json: &Value, tag: &str) -> Value {
    match json {
        Value::Array(all) => all.iter().map(|one| in_language(one, tag)).collect(),
        Value::Object(all) => {
            let read = |(name, value): (&String, &Value)| {
                let text = value.as_object().filter(|_| READ.contains(&name.as_str()));
                let text = text.and_then(|each| each.get(tag).or_else(|| each.get("en")));
                (name.clone(), text.cloned().unwrap_or_else(|| in_language(value, tag)))
            };
            Value::Object(all.iter().map(read).collect())
        }
        other => other.clone(),
    }
}

/// Every language that is somewhere in the definitions. Fails when a text has no English, or isn't one.
fn languages<'a>(json: &'a Value, found: &mut BTreeSet<&'a str>) -> Result<(), Wrong> {
    match json {
        Value::Array(all) => all.iter().try_for_each(|one| languages(one, found)),
        Value::Object(all) => all.iter().try_for_each(|(name, value)| match value.as_object() {
            Some(each) if READ.contains(&name.as_str()) => {
                if !each.contains_key("en") {
                    return Err(wrong(format!("a `{name}` has no English text, `en`")));
                }
                for (tag, text) in each {
                    let text = text.as_str().ok_or_else(|| wrong(format!("a `{name}` isn't a text")))?;
                    line(name, text, 1_000)?;
                    found.insert(tag);
                }
                Ok(())
            }
            _ => languages(value, found),
        }),
        _ => Ok(()),
    }
}

pub(crate) fn read(
    written: BTreeMap<String, Written>,
    functions: &BTreeMap<String, Function>,
) -> Result<BTreeMap<String, ContentType>, Wrong> {
    if written.len() > MOST_TYPES {
        return Err(wrong("it has too many content types"));
    }
    let read = |(name, written): (String, Written)| {
        let read = one(&name, written, functions).map_err(|error| match error {
            Wrong::Manifest(why) => wrong(format!("the content type `{}`: {why}", name.escape_debug())),
            other => other,
        })?;
        Ok((name, read))
    };
    written.into_iter().map(read).collect()
}

fn one(name: &str, written: Written, functions: &BTreeMap<String, Function>) -> Result<ContentType, Wrong> {
    let is_ours = name == template::TYPE || post_type::BUILT_IN.iter().any(|(ours, ..)| *ours == name);
    if !post_type::can_be_called(name) || is_ours {
        return Err(wrong(
            "its name must be at most 20 small letters, digits, `-` and `_`, and not one that every site has",
        ));
    }
    let fields = Value::Array(written.fields);
    let mut tags = BTreeSet::from(["en"]);
    languages(&fields, &mut tags)?;
    let mut names = Vec::new();
    for tag in tags {
        let fields = Field::read_new(&in_language(&fields, tag)).map_err(|error| wrong(error.to_string()))?;
        names = fields.into_iter().map(|field| field.name).collect();
    }
    if names.iter().any(|name| name == CONTENT) {
        return Err(wrong(format!("every type has `{CONTENT}` already")));
    }
    if written.sections.len() > MOST_SECTIONS {
        return Err(wrong("it has too many sections"));
    }
    let mut sections: Vec<Section> = Vec::new();
    for WrittenSection { key, name, fields } in written.sections {
        if !is_key(&key) || sections.iter().any(|one| one.key == key) {
            return Err(wrong("the `key` of a section must be small letters, and its own"));
        }
        for field in &fields {
            if !names.contains(field) || sections.iter().any(|one| one.fields.contains(field)) {
                return Err(wrong(format!(
                    "`{}` in the section `{key}` isn't a field, or is in another section too",
                    field.escape_debug()
                )));
            }
        }
        let name = text("name", name, LONGEST_NAME)?;
        sections.push(Section { key, name, fields });
    }
    if let Some(function) = &written.saves {
        is_there(functions, "`saves`", function)?;
    }
    if written.only_inside && written.page.is_some() {
        return Err(wrong("its entries have no page, so there is no `page` around them"));
    }
    let panel = written.panel.map(|panel| {
        is_there(functions, "`panel`", &panel.function)?;
        for (name, function) in &panel.actions {
            if !is_key(name) {
                return Err(wrong("the name of an action must be small letters, digits and `_`"));
            }
            is_there(functions, "`panel`", function)?;
        }
        Ok(Panel {
            name: text("name", panel.name, LONGEST_NAME)?,
            function: panel.function,
            actions: panel.actions,
        })
    });
    Ok(ContentType {
        // As long as every site has room for.
        name: text("name", written.name, 60)?,
        icon: written.icon.filter(|icon| is_slug(icon)),
        hierarchical: written.hierarchical,
        only_inside: written.only_inside,
        sections,
        saves: written.saves,
        panel: panel.transpose()?,
        page: written.page,
        fields,
    })
}
