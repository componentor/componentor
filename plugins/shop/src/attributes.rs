//! What products differ in, such as size and color. An attribute is of the whole shop, with its choices in every language, or
//! only of one product.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::types::{Saved, Saving};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::product::{Chosen, Fields, ids, is_on, rows, text};
use crate::words::Words;

/// What a product has of one, as it was written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attribute {
    /// The one that the shop has, by the id of its entry.
    pub of: Option<String>,
    pub name: String,
    pub options: Vec<String>,
    /// Whether visitors see it among the facts.
    pub visible: bool,
    /// Whether the variations differ in it.
    pub variation: bool,
}

/// One that the shop has, in one language.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct Kept {
    entry: String,
    attribute: String,
    language: String,
    name: Option<String>,
    terms: Option<String>,
}

/// A choice, with the id of its row. A translation begins with the same rows, so it has the same id in all languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Term(String, String);

impl Kept {
    fn find(entry: &str) -> Result<Option<Self>, Error> {
        table("attributes").filter(col("entry").is(entry)).first()
    }

    fn terms(&self) -> Vec<Term> {
        let terms = self.terms.as_deref();
        terms
            .and_then(|terms| serde_json::from_str(terms).ok())
            .unwrap_or_default()
    }
}

/// What an attribute of the shop is called, by the id of its entry.
pub fn name_in(entry: &str) -> Result<Option<String>, Error> {
    Ok(Kept::find(entry)?.and_then(|kept| kept.name))
}

/// Keep an attribute of the shop.
pub fn keep(saving: Saving) -> Result<Saved, Error> {
    let old = table("attributes").filter(col("attribute").is(saving.group.as_str()));
    let mut changes = Changes::new().delete(old);
    for live in &saving.after {
        let terms = rows(&live.fields, "terms").filter_map(|row| {
            let id = row.get("_id").and_then(Value::as_str).unwrap_or_default();
            Some(Term(id.to_owned(), text(row, "name")?.to_owned()))
        });
        let terms = serde_json::to_string(&terms.collect::<Vec<_>>()).unwrap_or_default();
        changes = changes.insert("attributes", |row| {
            row.set("entry", live.id.as_str())
                .set("attribute", saving.group.as_str())
                .set("language", live.language.as_str())
                .set("name", live.title.chars().take(255).collect::<String>())
                .set("terms", terms)
        });
    }
    Ok(changes.into())
}

/// The attributes that somebody has written for a product, or what is wrong with them.
pub fn of_product(fields: &Fields, words: &Words) -> Result<Result<Vec<Attribute>, String>, Error> {
    let mut all: Vec<Attribute> = Vec::new();
    for row in rows(fields, "attributes") {
        let of = ids(row, "attribute").first().copied();
        let kept = of.map(Kept::find).transpose()?.flatten();
        let name = match &kept {
            Some(kept) => kept.name.clone(),
            // One that isn't live, or that isn't there any more.
            None if of.is_some() && text(row, "name").is_none() => return Ok(Err(words.attribute_not_live.to_owned())),
            None => text(row, "name").map(str::to_owned),
        };
        let Some(name) = name.filter(|name| !name.contains(':')) else {
            return Ok(Err(words.attribute_without_name.to_owned()));
        };
        if all.iter().any(|one| one.name.to_lowercase() == name.to_lowercase()) {
            return Ok(Err(words.twice(&name)));
        }
        let lines = text(row, "options").unwrap_or_default().lines().map(str::trim);
        let mut options: Vec<String> = Vec::new();
        for option in lines.filter(|line| !line.is_empty()) {
            if !options.iter().any(|one| one == option) {
                options.push(option.to_owned());
            }
        }
        if options.is_empty() {
            let terms = kept.as_ref().map(Kept::terms).unwrap_or_default();
            options = terms.into_iter().map(|Term(_, name)| name).collect();
        }
        if options.is_empty() {
            return Ok(Err(words.without_options(&name)));
        }
        all.push(Attribute {
            of: of.filter(|_| kept.is_some()).map(str::to_owned),
            name,
            options,
            visible: !is_on(row, "hidden"),
            variation: is_on(row, "variation"),
        });
    }
    Ok(Ok(all))
}

/// What the attributes of a product are called in another language: each name, and each choice, as they were written, with what
/// people read. What nobody has translated stays as it is.
#[derive(Debug, Default)]
pub struct Translated(Vec<Pair>);

/// An attribute in both languages.
#[derive(Debug)]
struct Pair {
    own: String,
    theirs: String,
    /// The choices, first as they were written.
    options: Vec<(String, String)>,
}

/// The attributes of the shop that some products have, as they were written and in another language. It's read once for all of them.
#[derive(Debug, Default)]
pub struct Dictionary {
    own: Vec<Kept>,
    theirs: Vec<Kept>,
}

impl Dictionary {
    pub fn read(language: &str, attributes: &[Attribute]) -> Result<Self, Error> {
        let mut of: Vec<&str> = attributes.iter().filter_map(|one| one.of.as_deref()).collect();
        of.sort_unstable();
        of.dedup();
        of.truncate(200);
        if of.is_empty() {
            return Ok(Self::default());
        }
        let own: Vec<Kept> = table("attributes").filter(col("entry").is_in(of)).limit(200).get()?;
        let others = own.iter().filter(|own| own.language != language);
        let others: Vec<&str> = others.map(|own| own.attribute.as_str()).collect();
        if others.is_empty() {
            return Ok(Self::default());
        }
        let theirs = table("attributes").filter(col("attribute").is_in(others));
        let theirs = theirs.filter(col("language").is(language)).limit(200).get()?;
        Ok(Self { own, theirs })
    }

    /// For the attributes of one product.
    pub fn of(&self, attributes: &[Attribute]) -> Translated {
        let pair = |one: &Attribute| {
            let own = self.own.iter().find(|own| Some(&own.entry) == one.of.as_ref())?;
            let theirs = self.theirs.iter().find(|theirs| theirs.attribute == own.attribute)?;
            if own.entry == theirs.entry {
                return None;
            }
            let (from, to) = (own.terms(), theirs.terms());
            let options = from.iter().enumerate().filter_map(|(place, Term(id, name))| {
                let same = to.iter().find(|Term(other, _)| !id.is_empty() && other == id);
                // Whoever has written them once more in another language has them in the same order.
                let same = same.or_else(|| to.get(place).filter(|_| to.len() == from.len()));
                same.map(|Term(_, theirs)| (name.clone(), theirs.clone()))
            });
            Some(Pair {
                own: one.name.clone(),
                options: options.collect(),
                theirs: theirs.name.clone().unwrap_or_default(),
            })
        };
        Translated(attributes.iter().filter_map(pair).collect())
    }
}

impl Translated {
    pub fn to(language: &str, attributes: &[Attribute]) -> Result<Self, Error> {
        Ok(Dictionary::read(language, attributes)?.of(attributes))
    }

    pub fn name<'a>(&'a self, name: &'a str) -> &'a str {
        let found = self.0.iter().find(|pair| pair.own == name);
        found.map_or(name, |pair| pair.theirs.trim())
    }

    /// What somebody has chosen, as people read it.
    pub fn chosen(&self, all: Vec<Chosen>) -> Vec<Chosen> {
        let one = |Chosen(name, option): Chosen| {
            let option = option.map(|option| self.option(&name, &option).to_owned());
            Chosen(self.name(&name).to_owned(), option)
        };
        all.into_iter().map(one).collect()
    }

    pub fn option<'a>(&'a self, name: &str, option: &'a str) -> &'a str {
        let found = self.0.iter().find(|pair| pair.own == name);
        let mut options = found.into_iter().flat_map(|pair| &pair.options);
        options
            .find(|(own, _)| own == option)
            .map_or(option, |(_, theirs)| theirs)
    }
}
