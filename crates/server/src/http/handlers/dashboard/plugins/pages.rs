//! Pages of plugins in the dashboard (record 0018, Decision 40). A plugin says what is on the page, and the site draws it, so
//! each looks like the rest of the dashboard and works without scripts.
//!
//! Whoever only looks at a page changes nothing: then the site takes no change from the plugin either.

use std::collections::BTreeMap;
use std::sync::Arc;

use componentor_core::Timestamp;
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::AdminPage;
use componentor_plugin_sdk::pages::{Asked, Button, Cell, Done, Field, Form, Kind, Outcome, Page, Part, Row, Table};
use form_urlencoded::Serializer;
use laravel::prelude::*;
use serde_json::{Value, json};

use super::super::content::When;
use super::super::visit::{Visit, go};
use super::PLUGINS;
use crate::languages::Language;
use crate::people::Person;
use crate::plugins::set::{How, Ready};
use crate::refusals::Place;

/// The drawings that a page can have in the menu.
const ICONS: [&str; 22] = [
    "album",
    "build",
    "camera",
    "code",
    "dashboard",
    "design",
    "edit",
    "inbox",
    "info",
    "key",
    "link",
    "list",
    "log",
    "mail",
    "media",
    "pages",
    "plugins",
    "posts",
    "quote",
    "search",
    "settings",
    "users",
];
const MOST_PARTS: usize = 50;
const MOST_ROWS: usize = 200;
const MOST_COLUMNS: usize = 10;
const MOST_FIELDS: usize = 50;
const LONGEST: usize = 10_000;

/// A page in the menu.
pub struct InMenu {
    pub name: String,
    pub link: String,
    pub icon: &'static str,
}

fn link_of(slug: &str, key: &str) -> String {
    format!("{PLUGINS}/{slug}/pages/{key}")
}

/// The pages of plugins that somebody may open.
pub async fn for_person(person: &Person, language: Language) -> laravel::Result<Vec<InMenu>> {
    let set = crate::plugins::here().await?;
    let mut all = Vec::new();
    for ready in set.plugins() {
        let pages = ready.manifest().map_or(&[][..], |manifest| &manifest.pages);
        for page in pages.iter().filter(|page| person.access.has(&page.needs)) {
            let icon = ICONS.into_iter().find(|icon| page.icon.as_deref() == Some(icon));
            all.push(InMenu {
                name: page.name.in_language(language.tag()).to_owned(),
                link: link_of(&ready.entry.slug, &page.key),
                icon: icon.unwrap_or("plugins"),
            });
        }
    }
    Ok(all)
}

/// Who asks, and for what.
struct Here {
    visit: Visit,
    plugin: Arc<Ready>,
    about: AdminPage,
    query: BTreeMap<String, String>,
    link: String,
}

async fn begin(
    (slug, key): (&str, &str),
    session: Session,
    request: Request,
) -> laravel::Result<Result<Here, Response>> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first().map(Err);
    };
    let plugin = crate::plugins::of(&visit.request).plugin(slug).cloned();
    let page = plugin.as_ref().and_then(|plugin| {
        let mut pages = plugin.manifest()?.pages.iter();
        pages.find(|page| page.key == key).cloned()
    });
    let (Some(plugin), Some(about)) = (plugin, page) else {
        return visit.missing().await.map(Err);
    };
    if !person.access.has(&about.needs) {
        return visit.refused_to(Place::Plugins).await.map(Err);
    }
    let query = form_urlencoded::parse(visit.request.uri().query().unwrap_or_default().as_bytes());
    Ok(Ok(Here {
        query: query.into_owned().collect(),
        link: link_of(slug, key),
        visit,
        plugin,
        about,
    }))
}

macro_rules! begin {
    ($which:expr, $session:expr, $request:expr) => {
        match begin($which, $session, $request).await? {
            Ok(here) => here,
            Err(answer) => return Ok(answer),
        }
    };
}

/// What somebody typed in a form, and what the plugin says about it.
struct Tried {
    action: String,
    row: Option<String>,
    values: BTreeMap<String, String>,
    wrong: BTreeMap<String, String>,
}

impl Here {
    fn how(&self, purpose: Purpose, only_reads: bool) -> How {
        How {
            person: self.visit.person.as_ref().map(|person| person.id),
            only_reads,
            ..How::new(purpose)
        }
    }

    fn at(&self, query: &BTreeMap<String, String>) -> String {
        if query.is_empty() {
            return self.link.clone();
        }
        let query = Serializer::new(String::new()).extend_pairs(query).finish();
        format!("{}?{query}", self.link)
    }

    fn failed(&self, why: &Failed) {
        let (plugin, page) = (&self.plugin.entry.slug, &self.about.key);
        tracing::warn!(plugin, page, %why, "a page of a plugin failed");
    }

    async fn draw(&self, tried: Option<Tried>) -> laravel::Result<Response> {
        let asked = Asked {
            language: self.visit.language.tag().to_owned(),
            query: self.query.clone(),
        };
        let read = |page: Value| {
            let page: Page = serde_json::from_value(page).map_err(|error| error.to_string())?;
            check(&page, &self.about).map(|()| page)
        };
        let how = self.how(Purpose::Saving, true);
        let input = serde_json::to_value(&asked)?;
        let page = self.plugin.ask(how, &self.about.function, &input, read, |_| {}).await;
        let status = match (&page, &tried) {
            (Err(_), _) => StatusCode::SERVICE_UNAVAILABLE,
            (Ok(_), Some(_)) => StatusCode::UNPROCESSABLE_ENTITY,
            (Ok(_), None) => StatusCode::OK,
        };
        if let Err(why) = &page {
            self.failed(why);
        }
        let page = page.ok();
        let parts = page.as_ref().map_or(&[][..], |page| &page.parts).iter();
        let name = self.about.name.in_language(self.visit.language.tag());
        let data = data! {
            name, link => &self.link, here => self.at(&self.query), has_failed => page.is_none(),
            title => page.as_ref().and_then(|page| page.title.as_deref()),
            parts => parts.map(|part| self.part(part, tried.as_ref())).collect::<Vec<_>>(),
        };
        Ok(self.visit.page("plugin-page", data).await?.with_status(status))
    }

    /// A part with its links and times as the page writes them.
    fn part(&self, part: &Part, tried: Option<&Tried>) -> Value {
        match part {
            Part::Table(table) => json!({ "table": self.table(table) }),
            Part::Link(link) => json!({ "link": { "text": link.text, "href": self.at(&link.query) } }),
            Part::Form(form) => json!({ "form": filled_in(form, tried) }),
            other => json!(other),
        }
    }

    fn table(&self, table: &Table) -> Value {
        let cell = |cell: &Cell| match cell {
            Cell::Text(text) => json!({ "text": text }),
            Cell::Time { time } => {
                json!({ "when": When::new(&self.visit, Timestamp::from_unix_millis(*time)) })
            }
        };
        let row = |row: &Row| {
            let opens = row.opens.as_ref();
            let opens = opens.map(|opens| self.at(&BTreeMap::from([("row".to_owned(), opens.clone())])));
            json!({ "cells": row.cells.iter().map(cell).collect::<Vec<_>>(), "opens": opens, "buttons": row.buttons })
        };
        let older = table.older.as_ref().map(|older| {
            let mut query = self.query.clone();
            query.insert("after".to_owned(), older.after.clone());
            json!({ "text": older.text, "href": self.at(&query) })
        });
        let has_buttons = table.rows.iter().any(|row| !row.buttons.is_empty());
        json!({
            "name": table.name, "columns": table.columns, "rows": table.rows.iter().map(row).collect::<Vec<_>>(),
            "empty": table.empty, "older": older, "has_buttons": has_buttons,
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
        one
    };
    json!({
        "action": form.action, "button": form.button, "row": form.row,
        "fields": form.fields.iter().map(field).collect::<Vec<_>>(),
    })
}

/// Whether the site can draw this.
fn check(page: &Page, about: &AdminPage) -> Result<(), String> {
    let text = |text: &str| match text.len() <= LONGEST {
        true => Ok(()),
        false => Err("a text on the page is too long".to_owned()),
    };
    let action = |name: &str| match about.actions.contains_key(name) {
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
    text(page.title.as_deref().unwrap_or_default())?;
    if page.parts.len() > MOST_PARTS {
        return Err(format!("a page has at most {MOST_PARTS} parts"));
    }
    for part in &page.parts {
        match part {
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
                        if let Cell::Text(words) = cell {
                            text(words)?;
                        }
                    }
                    row.buttons.iter().try_for_each(button)?;
                }
            }
            Part::Form(form) => {
                action(&form.action)?;
                if form.fields.len() > MOST_FIELDS {
                    return Err(format!("a form has at most {MOST_FIELDS} fields"));
                }
                for field in &form.fields {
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
            }
        }
    }
    Ok(())
}

pub async fn show(
    Params((slug, key)): Params<(String, String)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    begin!((&slug, &key), session, request).draw(None).await
}

/// Somebody has pressed a button or sent a form.
pub async fn act(
    Params((slug, key)): Params<(String, String)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let here = begin!((&slug, &key), session, request);
    let body = here.visit.request.content().map(|body| &body[..]).unwrap_or_default();
    let (mut action, mut row, mut values) = (String::new(), None, BTreeMap::new());
    for (name, value) in form_urlencoded::parse(body) {
        match &*name {
            "action" => action = value.into_owned(),
            "row" => row = Some(value.into_owned()),
            // A switch that is on comes after the same one that is off.
            _ => drop(
                name.strip_prefix("do-")
                    .map(|key| values.insert(key.to_owned(), value.into_owned())),
            ),
        }
    }
    let Some(function) = here.about.actions.get(&action) else {
        return here.visit.missing().await;
    };
    let done = Done {
        language: here.visit.language.tag().to_owned(),
        row: row.clone(),
        values: values.clone(),
    };
    let read = |outcome: Value| {
        let outcome: Outcome = serde_json::from_value(outcome).map_err(|error| error.to_string())?;
        if outcome.says.as_ref().is_some_and(|says| says.chars().count() > 500) {
            return Err("it says too much at once".to_owned());
        }
        Ok(outcome)
    };
    let how = here.how(Purpose::Saving, false);
    let input = serde_json::to_value(&done)?;
    let outcome = match here.plugin.ask(how, function, &input, read, |_| {}).await {
        Ok(outcome) => outcome,
        Err(why) => {
            here.failed(&why);
            here.visit.warn("plugin-page-not-done")?;
            return go(&here.at(&here.query));
        }
    };
    let (says, is_problem) = (outcome.says, outcome.is_problem);
    if let Some(says) = says {
        match is_problem {
            true => here.visit.warn_with(says),
            false => here.visit.say_text(says),
        }
    }
    if !outcome.wrong.is_empty() {
        let wrong = outcome.wrong;
        return here
            .draw(Some(Tried {
                action,
                row,
                values,
                wrong,
            }))
            .await;
    }
    go(&here.at(outcome.goes_to.as_ref().unwrap_or(&here.query)))
}
