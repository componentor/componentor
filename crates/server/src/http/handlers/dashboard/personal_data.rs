//! What plugins have about a person: an administrator finds it by email address, hands it out as a file, or deletes it (record
//! 0018, Decision 31). It works for people who aren't users, and for plugins that are off or were removed.
//!
//! Who it's about is kept in the session, so that no address with an email in it stands in a log.

use std::collections::BTreeMap;

use componentor_accounts::audit::{self, Action};
use componentor_core::Timestamp;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::address;
use componentor_plugin_package::{ColumnKind, Table};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::ViewData;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::content::When;
use super::visit::{Visit, confirm_first, go};
use crate::people;
use crate::plugins::store;
use crate::plugins::tables;
use crate::plugins::tables::people::{self as theirs, About};
use crate::refusals::Place;

pub const PAGE: &str = "/dashboard/personal-data";
/// Who the page is about.
const WHO: &str = "dashboard.personal_data";
/// So many rows of a table are on the page. The file has all of them.
const SHOWN: usize = 50;

pub fn routes(route: &mut Router) {
    route.get(PAGE, show);
    route.post(PAGE, search);
    route.post("/dashboard/personal-data/copy", copy);
    route.post("/dashboard/personal-data/delete", delete);
}

/// Somebody that plugins can have something about.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Who {
    email: String,
    /// Some plugins write down which user it is. It's known here also when the user is deleted.
    user: Option<Uuid>,
}

impl Who {
    fn names(&self) -> Vec<String> {
        let user = self.user.map(|user| user.to_string());
        user.into_iter().chain([self.email.clone()]).collect()
    }
}

/// What the plugins that have something are called, and whether the page about it can be opened. For when a user is deleted.
pub async fn left_behind(visit: &Visit, email: &str, user: Uuid) -> laravel::Result<Option<String>> {
    let who = Who {
        email: email.to_owned(),
        user: Some(user),
    };
    let found = theirs::find(&who.names()).await?;
    if found.is_empty() {
        return Ok(None);
    }
    let names = names(visit).await?;
    let mut plugins: Vec<_> = found.iter().map(|one| called(&names, &one.plugin)).collect();
    plugins.sort_unstable();
    plugins.dedup();
    let plugins = plugins.join(", ");
    visit.session.put(WHO, who);
    Ok(Some(plugins))
}

/// Whether this person may open the page.
pub fn may_open(visit: &Visit) -> bool {
    let person = visit.person.as_ref();
    person.is_some_and(|person| person.access.has(MANAGE_OPTIONS))
}

/// Whether a plugin has said that it keeps something about people.
pub async fn is_needed() -> laravel::Result<bool> {
    for plugin in store::installed().await? {
        let made = tables::made(&plugin.slug).await?;
        if made
            .iter()
            .any(|made| made.table.columns.values().any(|column| column.person))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn called<'a>(names: &'a BTreeMap<String, String>, slug: &'a str) -> &'a str {
    names.get(slug).map_or(slug, String::as_str)
}

/// The names of the plugins, also of those that are off or removed.
async fn names(visit: &Visit) -> laravel::Result<BTreeMap<String, String>> {
    let mut names = BTreeMap::new();
    for one in store::installed().await? {
        let version = store::version(one.version_id).await?;
        if let Some(manifest) = version.and_then(|version| version.manifest()) {
            names.insert(one.slug, manifest.name.in_language(visit.language.tag()).to_owned());
        }
    }
    Ok(names)
}

async fn begin(session: Session, request: Request) -> laravel::Result<Result<Visit, Response>> {
    let visit = Visit::begin(session, request).await?;
    if visit.person.is_none() {
        return visit.sign_in_first().map(Err);
    }
    if !may_open(&visit) {
        return visit.refused_to(Place::Plugins).await.map(Err);
    }
    if !visit.is_fresh().await? {
        return confirm_first(PAGE).map(Err);
    }
    Ok(Ok(visit))
}

macro_rules! begin {
    ($session:expr, $request:expr) => {
        match begin($session, $request).await? {
            Ok(visit) => visit,
            Err(answer) => return Ok(answer),
        }
    };
}

async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = begin!(session, request);
    let who: Option<Who> = visit.session.get(WHO);
    page(&visit, who, None).await
}

async fn page(visit: &Visit, who: Option<Who>, wrong: Option<(&str, String)>) -> laravel::Result<Response> {
    let Some(who) = who else {
        let (typed, status) = match &wrong {
            Some(_) => (wrong.as_ref().map(|(_, typed)| typed), StatusCode::UNPROCESSABLE_ENTITY),
            None => (None, StatusCode::OK),
        };
        let error = wrong.as_ref().map(|(name, _)| visit.text(name)).transpose()?;
        let data = data! { email => typed, error };
        return Ok(visit.page("personal-data", data).await?.with_status(status));
    };
    let names = names(visit).await?;
    let mut plugins: BTreeMap<String, BTreeMap<String, Vec<About>>> = BTreeMap::new();
    let all = theirs::find(&who.names()).await?;
    let count = all.len();
    for one in all {
        let tables = plugins.entry(one.plugin.clone()).or_default();
        tables.entry(one.table.clone()).or_default().push(one);
    }
    let mut found = Vec::new();
    for (slug, of) in &plugins {
        let made = tables::made(slug).await?;
        let of = of.iter().map(|(table, rows)| {
            let made = made.iter().find(|made| made.name == *table).map(|made| &made.table);
            let shown = rows.iter().take(SHOWN).map(|one| in_words(visit, one, made));
            let name = rows.first().map(|one| name_of(visit, one, made));
            data! { name, rows => shown.collect::<Vec<_>>(), more => rows.len().saturating_sub(SHOWN) }
        });
        found.push(data! { name => called(&names, slug), tables => of.collect::<Vec<_>>() });
    }
    let user = match who.user {
        Some(user) => people::find(user)
            .await?
            .map(|them| data! { id => user, name => them.name }),
        None => None,
    };
    let data = data! { who => who.email, user, count, plugins => found };
    visit.page("personal-data", data).await
}

/// A column of a row, with the name that the plugin gives it.
struct Cell<'a> {
    column: &'a str,
    name: &'a str,
    is_time: bool,
    value: &'a Value,
}

impl Cell<'_> {
    fn time(&self) -> Option<Timestamp> {
        let time = self.value.as_i64().filter(|_| self.is_time);
        time.map(Timestamp::from_unix_millis)
    }

    /// Such as questions and their answers.
    fn pairs(&self) -> Option<Vec<(String, String)>> {
        let pairs: Vec<_> = serde_json::from_str(self.value.as_str()?).ok()?;
        (!pairs.is_empty()).then_some(pairs)
    }
}

/// The columns of a row in the order that the plugin gives them, without the number of the row.
fn cells<'a>(visit: &Visit, about: &'a About, table: Option<&'a Table>) -> Vec<Cell<'a>> {
    let place = |name: &str| table.and_then(|table| table.columns.keys().position(|other| other == name));
    let mut all: Vec<_> = about.row.iter().filter(|(name, _)| *name != "id").collect();
    all.sort_by_key(|(name, _)| place(name).unwrap_or(usize::MAX));
    let cell = |(name, value): (&'a String, &'a Value)| {
        let column = table.and_then(|table| table.columns.get(name));
        let called = column.and_then(|column| column.name.as_ref());
        Cell {
            column: name,
            name: called.map_or(name.as_str(), |called| called.in_language(visit.language.tag())),
            is_time: column.is_some_and(|column| column.kind == ColumnKind::Time),
            value,
        }
    };
    all.into_iter().map(cell).collect()
}

/// A row with its columns, as the page writes them.
fn in_words(visit: &Visit, about: &About, table: Option<&Table>) -> Vec<ViewData> {
    let one = |cell: Cell<'_>| {
        let when = cell.time().map(|time| When::new(visit, time));
        let text = match cell.value {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        data! { name => cell.name, text, when, pairs => cell.pairs() }
    };
    cells(visit, about, table).into_iter().map(one).collect()
}

/// Such as `2026-12-29T10:30:00Z`.
fn in_utc(millis: i64) -> Value {
    let time = laravel::time::Timestamp::from_millisecond(millis);
    time.map_or(Value::Null, |time| time.to_string().into())
}

/// The same for the file. The person who gets it reads the names, and a program the `column`s.
fn in_the_file(visit: &Visit, about: &About, table: Option<&Table>) -> Value {
    let one = |cell: Cell<'_>| {
        let value = match (cell.time(), cell.pairs()) {
            (Some(time), _) => in_utc(time.unix_millis()),
            (_, Some(pairs)) => pairs
                .iter()
                .map(|(name, value)| json!({ "name": name, "value": value }))
                .collect(),
            _ => cell.value.clone(),
        };
        json!({ "name": cell.name, "column": cell.column, "value": value })
    };
    cells(visit, about, table).into_iter().map(one).collect()
}

/// What the plugin calls a table.
fn name_of<'a>(visit: &Visit, about: &'a About, table: Option<&'a Table>) -> &'a str {
    let name = table.and_then(|table| table.name.as_ref());
    name.map_or(about.table.as_str(), |name| name.in_language(visit.language.tag()))
}

#[derive(Debug)]
#[laravel::input]
struct Search {
    email: Option<String>,
}

async fn search(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = begin!(session, request);
    let form: Search = visit.request.parse()?;
    let typed = form.email.unwrap_or_default();
    if typed.is_empty() {
        visit.session.forget(WHO);
        return go(PAGE);
    }
    let Some(email) = address(&typed) else {
        return page(&visit, None, Some(("email-error", typed))).await;
    };
    let user = people::with_email(&email).await?;
    visit.session.put(WHO, Who { email, user });
    go(PAGE)
}

async fn record(visit: &Visit, action: Action) -> laravel::Result<()> {
    let Some(person) = &visit.person else { return Ok(()) };
    audit::record(visit.by(person.id), action, None, None).await
}

/// Everything about them as one file.
async fn copy(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = begin!(session, request);
    let Some(who) = visit.session.get::<Who>(WHO) else {
        return go(PAGE);
    };
    let all = theirs::find(&who.names()).await?;
    let names = names(&visit).await?;
    let (mut found, mut made) = (Vec::new(), BTreeMap::new());
    for one in &all {
        if !made.contains_key(&one.plugin) {
            made.insert(one.plugin.clone(), tables::made(&one.plugin).await?);
        }
        let table = made[&one.plugin].iter().find(|made| made.name == one.table);
        let table = table.map(|made| &made.table);
        found.push(json!({
            "plugin": one.plugin, "plugin_name": called(&names, &one.plugin),
            "table": one.table, "table_name": name_of(&visit, one, table),
            "id": one.row.get("id"), "values": in_the_file(&visit, one, table),
        }));
    }
    let file =
        json!({ "email": who.email, "made_at": in_utc(laravel::now().timestamp().as_millisecond()), "found": found });
    record(&visit, Action::PersonalDataCopied).await?;
    let headers = [
        ("content-type", "application/json"),
        ("content-disposition", "attachment; filename=\"personal-data.json\""),
        ("cache-control", "no-store"),
    ];
    Ok(serde_json::to_vec_pretty(&file)?.with_headers(headers).into_response())
}

async fn delete(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = begin!(session, request);
    let Some(who) = visit.session.get::<Who>(WHO) else {
        return go(PAGE);
    };
    let count = theirs::delete(&who.names()).await?;
    if count > 0 {
        record(&visit, Action::PersonalDataDeleted).await?;
    }
    visit.say_with("personal-data-deleted", &FluentArgs::from_iter([("count", count)]))?;
    go(PAGE)
}
