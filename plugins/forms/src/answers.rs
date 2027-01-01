//! The page **Answers** in the dashboard: all of them, and one with everything in it.

use std::collections::BTreeMap;

use componentor_plugin_sdk::pages::{
    Asked, Button, Cell, Done, Fact, Link, Number, Older, Outcome, Page, Part, Row, Table,
};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::{Error, now};
use serde::Deserialize;

use crate::Said;
use crate::words::Words;

const AT_ONCE: u32 = 50;
const A_DAY: i64 = 24 * 60 * 60 * 1_000;

/// A row of the table.
#[derive(Deserialize)]
struct Kept {
    id: String,
    form: String,
    page: Option<String>,
    who: Option<String>,
    said: String,
    at: i64,
}

impl Kept {
    fn who(&self, words: &Words) -> String {
        let who = self.who.clone().filter(|who| !who.is_empty());
        who.unwrap_or_else(|| words.nobody.to_owned())
    }
}

pub fn show(asked: Asked) -> Result<Page, Error> {
    let words = Words::of(&asked.language);
    if let Some(id) = asked.query.get("row") {
        let one = table("answers").filter(col("id").is(id.as_str())).first::<Kept>()?;
        return one.map_or_else(|| Ok(back(Page::new(), words.gone, words)), |one| open(&one, words));
    }
    list(&asked.query, words)
}

fn list(query: &BTreeMap<String, String>, words: &Words) -> Result<Page, Error> {
    let from: u32 = query
        .get("after")
        .and_then(|after| after.parse().ok())
        .unwrap_or_default();
    // One more than are shown says whether there are older ones.
    let rows = table("answers")
        .sort_down("at")
        .sort_down("id")
        .skip(from)
        .limit(AT_ONCE + 1);
    let mut rows: Vec<Kept> = rows.get()?;
    let has_older = rows.len() > AT_ONCE as usize;
    rows.truncate(AT_ONCE as usize);
    let mut page = Page::new();
    if !rows.is_empty() && from == 0 {
        let count = |rows: u64| i64::try_from(rows).unwrap_or(i64::MAX);
        let new = table("answers").filter(col("at").more_than(now()? - A_DAY)).count()?;
        page = page.with(Part::Numbers(vec![
            Number::new(words.today, count(new)),
            Number::new(words.all, count(table("answers").count()?)),
        ]));
    }
    let row = |one: &Kept| Row {
        cells: vec![
            one.who(words).into(),
            one.form.clone().into(),
            Cell::Time { time: one.at },
        ],
        opens: Some(one.id.clone()),
        buttons: Vec::new(),
    };
    Ok(page.with(Part::Table(Table {
        name: words.all.to_owned(),
        columns: [words.from, words.form, words.when].map(str::to_owned).to_vec(),
        rows: rows.iter().map(row).collect(),
        empty: words.none.to_owned(),
        older: has_older.then(|| Older {
            text: words.older.to_owned(),
            after: (from + AT_ONCE).to_string(),
        }),
        ..Table::default()
    })))
}

fn open(one: &Kept, words: &Words) -> Result<Page, Error> {
    let said: Vec<Said> = serde_json::from_str(&one.said)?;
    let fact = |label: &str, text: String| Fact {
        label: label.to_owned(),
        text,
    };
    let mut facts: Vec<_> = said.into_iter().map(|(label, text)| fact(&label, text)).collect();
    facts.push(fact(words.form, one.form.clone()));
    facts.push(fact(words.page, one.page.clone().unwrap_or_default()));
    let page = Page {
        title: Some(one.who(words)),
        ..Page::default()
    };
    let delete = Button {
        text: words.delete.to_owned(),
        action: "delete".to_owned(),
        row: Some(one.id.clone()),
        confirm: Some(words.for_good.to_owned()),
    };
    let page = page.with(Part::Facts(facts)).with(Part::Buttons(vec![delete]));
    Ok(page.with(Part::Link(to_all(words))))
}

fn to_all(words: &Words) -> Link {
    Link {
        text: words.back.to_owned(),
        ..Link::default()
    }
}

fn back(page: Page, says: &str, words: &Words) -> Page {
    page.with(Part::Text(says.to_owned())).with(Part::Link(to_all(words)))
}

pub fn delete(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let Some(id) = done.row else {
        return Ok(Outcome::problem(words.gone));
    };
    let made = Changes::new()
        .delete(table("answers").filter(col("id").is(id)))
        .must_change(1)
        .make()?;
    let outcome = if made.is_all() {
        Outcome::said(words.deleted)
    } else {
        Outcome::problem(words.gone)
    };
    Ok(Outcome {
        goes_to: Some(BTreeMap::new()),
        ..outcome
    })
}
