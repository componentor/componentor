//! What administrators do with the shop in the dashboard. The site draws it, and has checked who it is.

pub mod customers;
pub mod orders;
pub mod rules;

use std::collections::BTreeMap;

use componentor_plugin_sdk::pages::{Asked, Done, Field, Filter, Kind, Link, Older, Outcome, Part, Table};

use crate::deciding::Wrong;
use crate::words::Words;

/// So many rows on a page.
const ROWS: u32 = 30;

type Query = BTreeMap<String, String>;

fn query(all: &[(&str, &str)]) -> Query {
    all.iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn link(text: &str, to: &[(&str, &str)]) -> Part {
    Part::Link(Link {
        text: text.to_owned(),
        query: query(to),
    })
}

fn asked<'a>(asked: &'a Asked, name: &str) -> Option<&'a str> {
    asked
        .query
        .get(name)
        .map(String::as_str)
        .filter(|text| !text.is_empty())
}

/// How many pages come before this one.
fn page(of: &Asked) -> u32 {
    asked(of, "after")
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
        .min(100_000)
}

/// A table with one page of `all`, and the way to the next.
fn paged(table: Table, page: u32, all: u64, words: &Words) -> Table {
    let next = page + 1;
    Table {
        older: (u64::from(next) * u64::from(ROWS) < all).then(|| Older {
            text: words.pick("Older", "Eldre").to_owned(),
            after: next.to_string(),
        }),
        ..table
    }
}

/// The field to look for something with, beside what else stands in the address.
fn search(of: &Asked, label: &str, words: &Words, keeps: &[&str]) -> Filter {
    Filter {
        fields: vec![Field {
            value: asked(of, "search").map(str::to_owned),
            ..field("search", label, Kind::Text)
        }],
        button: words.pick("Search", "Søk").to_owned(),
        query: keeps
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), asked(of, name)?.to_owned())))
            .collect(),
    }
}

fn field(key: &str, label: &str, kind: Kind) -> Field {
    Field {
        key: key.to_owned(),
        label: label.to_owned(),
        kind,
        ..Field::default()
    }
}

fn switch(key: &str, label: &str, is_on: bool) -> Field {
    Field {
        value: Some(if is_on { "yes" } else { "no" }.to_owned()),
        ..field(key, label, Kind::Switch)
    }
}

/// What somebody typed, or what is wrong with it.
fn outcome<T>(done: Result<T, Wrong>, says: &str, goes_to: impl FnOnce(T) -> Option<Query>) -> Outcome {
    match done {
        Ok(done) => Outcome {
            goes_to: goes_to(done),
            ..Outcome::said(says)
        },
        Err(wrong) => Outcome {
            wrong,
            is_problem: true,
            ..Outcome::default()
        },
    }
}

fn typed(done: &Done) -> impl Fn(&str) -> Option<String> + '_ {
    |name| done.values.get(name).cloned()
}

fn deleted(is_gone: bool, words: &Words) -> Outcome {
    let mut outcome = if is_gone {
        Outcome::said(words.pick("It’s deleted.", "Det er slettet."))
    } else {
        gone(words)
    };
    outcome.goes_to = Some(Query::new());
    outcome
}

fn gone(words: &Words) -> Outcome {
    Outcome::problem(words.pick("It isn’t there any more.", "Det finnes ikke lenger."))
}
