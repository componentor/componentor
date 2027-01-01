//! What a plugin puts on a page of the dashboard: on one of its own, and beside an entry of its own type. It says what is there,
//! and the site draws it, in `plugin-drawn.html`.
//!
//! Whoever only looks changes nothing: then the site takes no change from the plugin either.

use std::collections::BTreeMap;
use std::sync::Arc;

use componentor_core::Timestamp;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_sdk::pages::{
    About, Asked, Beside, Button, Cell, Done, Field, Form, Is, Kind, Outcome, Page, Part, Row, Tab, Table,
};
use form_urlencoded::Serializer;
use serde_json::{Value, json};

use super::super::content::{When, caller};
use super::super::visit::Visit;
use crate::plugins::set::{How, Ready};

const MOST_PARTS: usize = 50;
const MOST_ROWS: usize = 200;
const MOST_COLUMNS: usize = 10;
const MOST_FIELDS: usize = 50;
const MOST_TABS: usize = 20;
/// So many things can be done to several rows at once.
const MOST_PICKS: usize = 10;
const LONGEST: usize = 10_000;

/// Where on the dashboard a plugin has something, and who asks.
pub(in super::super) struct Place<'a> {
    pub visit: &'a Visit,
    pub plugin: &'a Arc<Ready>,
    /// Says what is there.
    pub function: &'a str,
    /// The function of each.
    pub actions: &'a BTreeMap<String, String>,
    /// Its address, without what stands after the `?`.
    pub link: &'a str,
    pub query: &'a BTreeMap<String, String>,
    /// What it's beside.
    pub entry: Option<About>,
}

/// What somebody typed in a form, and what the plugin says about it.
pub(in super::super) struct Tried {
    action: String,
    row: Option<String>,
    values: BTreeMap<String, String>,
    seen: BTreeMap<String, String>,
    wrong: BTreeMap<String, String>,
}

/// What came of a button or a form.
pub(in super::super) enum Acted {
    /// There's no such action.
    Missing,
    /// The page to go to. What came of it is said there.
    Done(String),
    /// Something that was typed isn't right.
    Wrong(Tried),
}

impl Place<'_> {
    fn how(&self, only_reads: bool) -> How {
        How {
            person: self.visit.person.as_ref().map(|person| person.id),
            caller: self.visit.person.as_ref().map(caller),
            only_reads,
            ..How::new(Purpose::Saving)
        }
    }

    pub fn at(&self, query: &BTreeMap<String, String>) -> String {
        if query.is_empty() {
            return self.link.to_owned();
        }
        let query = Serializer::new(String::new()).extend_pairs(query).finish();
        format!("{}?{query}", self.link)
    }

    fn beside<T>(&self, what: T) -> Beside<T> {
        Beside {
            what,
            entry: self.entry.clone(),
        }
    }

    /// What is there now. Nothing when the plugin can't say it, which is in the log.
    pub async fn ask(&self) -> laravel::Result<Option<Page>> {
        let asked = self.beside(Asked {
            language: self.visit.language.tag().to_owned(),
            query: self.query.clone(),
        });
        let read = |page: Value| {
            let page: Page = serde_json::from_value(page).map_err(|error| error.to_string())?;
            check(&page, self.actions).map(|()| page)
        };
        let input = serde_json::to_value(&asked)?;
        let page = self
            .plugin
            .ask(self.how(true), self.function, &input, read, |_| {})
            .await;
        if let Err(why) = &page {
            tracing::warn!(plugin = self.plugin.entry.slug, at = self.link, %why, "a page of a plugin failed");
        }
        Ok(page.ok())
    }

    /// Do what somebody has pressed or sent.
    pub async fn act(&self) -> laravel::Result<Acted> {
        let body = self.visit.request.content().map(|body| &body[..]).unwrap_or_default();
        let (mut action, mut row, mut values) = (String::new(), None, BTreeMap::new());
        let (mut seen, mut picked) = (BTreeMap::new(), Vec::new());
        for (name, value) in form_urlencoded::parse(body) {
            match &*name {
                "action" => action = value.into_owned(),
                "row" => row = Some(value.into_owned()),
                "pick" if picked.len() < MOST_ROWS => picked.push(value.into_owned()),
                // A switch that is on comes after the same one that is off.
                _ => {
                    if let Some(key) = name.strip_prefix("do-") {
                        values.insert(key.to_owned(), value.into_owned());
                    } else if let Some(key) = name.strip_prefix("was-") {
                        seen.insert(key.to_owned(), value.into_owned());
                    }
                }
            }
        }
        let Some(function) = self.actions.get(&action) else {
            return Ok(Acted::Missing);
        };
        let done = self.beside(Done {
            language: self.visit.language.tag().to_owned(),
            row: row.clone(),
            values: values.clone(),
            seen: seen.clone(),
            picked,
        });
        let read = |outcome: Value| {
            let outcome: Outcome = serde_json::from_value(outcome).map_err(|error| error.to_string())?;
            if outcome.says.as_ref().is_some_and(|says| says.chars().count() > 500) {
                return Err("it says too much at once".to_owned());
            }
            Ok(outcome)
        };
        let input = serde_json::to_value(&done)?;
        let outcome = match self.plugin.ask(self.how(false), function, &input, read, |_| {}).await {
            Ok(outcome) => outcome,
            Err(why) => {
                tracing::warn!(plugin = self.plugin.entry.slug, at = self.link, action, %why, "a plugin failed");
                self.visit.warn("plugin-page-not-done")?;
                return Ok(Acted::Done(self.at(self.query)));
            }
        };
        match outcome.says {
            Some(says) if outcome.is_problem => self.visit.warn_with(says),
            Some(says) => self.visit.say_text(says),
            None => {}
        }
        Ok(if outcome.wrong.is_empty() {
            Acted::Done(self.at(outcome.goes_to.as_ref().unwrap_or(self.query)))
        } else {
            Acted::Wrong(Tried {
                action,
                row,
                values,
                seen,
                wrong: outcome.wrong,
            })
        })
    }

    /// Its parts, with their links and times as the template writes them.
    pub fn parts(&self, page: &Page, tried: Option<&Tried>) -> Vec<Value> {
        page.parts.iter().map(|part| self.part(part, tried)).collect()
    }

    fn part(&self, part: &Part, tried: Option<&Tried>) -> Value {
        match part {
            Part::Tabs(tabs) => json!({ "tabs": tabs.iter().map(|tab| self.tab(tab)).collect::<Vec<_>>() }),
            Part::Table(table) => json!({ "table": self.table(table) }),
            Part::Link(link) => json!({ "link": { "text": link.text, "href": self.at(&link.query) } }),
            Part::Form(form) => json!({ "form": filled_in(form, tried) }),
            other => json!(other),
        }
    }

    fn tab(&self, tab: &Tab) -> Value {
        json!({ "text": tab.text, "href": self.at(&tab.query), "number": tab.number, "is_here": tab.is_here })
    }

    fn table(&self, table: &Table) -> Value {
        let cell = |cell: &Cell| match cell {
            Cell::Text(text) => json!({ "text": text }),
            Cell::Time { time } => {
                json!({ "when": When::new(self.visit, Timestamp::from_unix_millis(*time)) })
            }
            // The drawings of the states that entries have.
            Cell::State { state, is } => {
                let looks = match is {
                    Is::Waiting => "pending",
                    Is::Begun => "changed",
                    Is::Done => "published",
                    Is::Off => "trash",
                };
                json!({ "text": state, "looks": looks })
            }
        };
        let row = |row: &Row| {
            let id = row.opens.as_ref();
            let opens = id.map(|opens| self.at(&BTreeMap::from([("row".to_owned(), opens.clone())])));
            json!({
                "cells": row.cells.iter().map(cell).collect::<Vec<_>>(), "opens": opens, "id": id, "buttons": row.buttons,
            })
        };
        let older = table.older.as_ref().map(|older| {
            let mut query = self.query.clone();
            query.insert("after".to_owned(), older.after.clone());
            json!({ "text": older.text, "href": self.at(&query) })
        });
        let has_buttons = table.rows.iter().any(|row| !row.buttons.is_empty());
        json!({
            "name": table.name, "columns": table.columns, "rows": table.rows.iter().map(row).collect::<Vec<_>>(),
            "empty": table.empty, "older": older, "has_buttons": has_buttons, "filter": table.filter, "picks": table.picks,
        })
    }
}

fn filled_in(form: &Form, tried: Option<&Tried>) -> Value {
    let tried = tried.filter(|tried| tried.action == form.action && tried.row == form.row);
    let field = |field: &Field| {
        let typed = tried.and_then(|tried| tried.values.get(&field.key));
        let mut one = json!(field);
        one["value"] = json!(typed.or(field.value.as_ref()));
        one["error"] = json!(tried.and_then(|tried| tried.wrong.get(&field.key)));
        if field.kind == Kind::Number {
            // The one that they got the first time still counts.
            let seen = tried.and_then(|tried| tried.seen.get(&field.key));
            one["seen"] = json!(seen.or(field.value.as_ref()));
        }
        one
    };
    json!({
        "action": form.action, "button": form.button, "row": form.row,
        "fields": form.fields.iter().map(field).collect::<Vec<_>>(),
    })
}

/// Whether the site can draw this.
fn check(page: &Page, actions: &BTreeMap<String, String>) -> Result<(), String> {
    let text = |text: &str| match text.len() <= LONGEST {
        true => Ok(()),
        false => Err("a text on the page is too long".to_owned()),
    };
    let action = |name: &str| match actions.contains_key(name) {
        true => Ok(()),
        false => Err(format!(
            "`plugin.json` has no action `{}` for this page",
            name.escape_debug()
        )),
    };
    let button = |button: &Button| {
        if button.text.trim().is_empty() {
            return Err("a button has no words".to_owned());
        }
        action(&button.action)
    };
    let fields = |fields: &[Field]| {
        if fields.len() > MOST_FIELDS {
            return Err(format!("a form has at most {MOST_FIELDS} fields"));
        }
        for field in fields {
            let is_key = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
            if field.key.is_empty() || !field.key.bytes().all(is_key) {
                return Err("the key of a field has small letters, digits and `_`".to_owned());
            }
            if field.label.trim().is_empty() || (field.kind == Kind::Choice) == field.choices.is_empty() {
                return Err(format!(
                    "the field `{}` needs a label, and choices if it's one",
                    field.key
                ));
            }
        }
        Ok(())
    };
    text(page.title.as_deref().unwrap_or_default())?;
    if page.parts.len() > MOST_PARTS {
        return Err(format!("a page has at most {MOST_PARTS} parts"));
    }
    for part in &page.parts {
        match part {
            Part::Tabs(tabs) => {
                if tabs.len() > MOST_TABS {
                    return Err(format!("there are at most {MOST_TABS} tabs"));
                }
                tabs.iter().try_for_each(|tab| text(&tab.text))?;
            }
            Part::Heading(words) | Part::Text(words) => text(words)?,
            Part::Numbers(all) => all.iter().try_for_each(|one| text(&one.label))?,
            Part::Facts(all) => all
                .iter()
                .try_for_each(|one| text(&one.label).and_then(|()| text(&one.text)))?,
            Part::Buttons(all) => all.iter().try_for_each(button)?,
            Part::Link(link) => text(&link.text)?,
            Part::Table(table) => {
                let columns = table.columns.len();
                if !(1..=MOST_COLUMNS).contains(&columns) || table.rows.len() > MOST_ROWS {
                    return Err(format!(
                        "a table has 1 to {MOST_COLUMNS} columns and at most {MOST_ROWS} rows"
                    ));
                }
                for row in &table.rows {
                    if row.cells.len() != columns {
                        return Err("a row has as many cells as there are columns".to_owned());
                    }
                    for cell in &row.cells {
                        if let Cell::Text(words) | Cell::State { state: words, .. } = cell {
                            text(words)?;
                        }
                    }
                    row.buttons.iter().try_for_each(button)?;
                }
                if table.picks.len() > MOST_PICKS {
                    return Err(format!("at most {MOST_PICKS} things can be done to several rows"));
                }
                table.picks.iter().try_for_each(button)?;
                if let Some(filter) = &table.filter {
                    text(&filter.button)?;
                    fields(&filter.fields)?;
                }
            }
            Part::Form(form) => {
                action(&form.action)?;
                fields(&form.fields)?;
            }
        }
    }
    Ok(())
}
