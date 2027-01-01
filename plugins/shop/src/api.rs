//! The products in the site's API, at `/api/v1/plugins/shop/products`. The site has checked who is calling.
//!
//! | | |
//! |---|---|
//! | `products` | a list, and new ones |
//! | `products/<id>` | one product |
//! | `products/<id>/variations`, and one of them after it | what it's sold as |
//! | `products/categories`, `tags`, `brands` | what products are put under |
//! | `products/attributes`, and `<id>/terms` | what the shop's products differ in |
//! | `products/batch` | several at once |
//!
//! Amounts are texts, such as `"249.00"`, because a number with decimals isn't exact.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::api::{Answer, Asked, Page};
use componentor_plugin_sdk::entries::{Wanted, Written, edit, of};
use componentor_plugin_sdk::tables::{Rows, col, table};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::given::{self, Field, Given};
use crate::product::{Fields, rows, text};
use crate::shown::{self, Shop};
use crate::stock::Counter;
use crate::words::Words;
use crate::writing::{self, Done, LIVE};

pub const PRODUCT: &str = "product";
pub const ATTRIBUTE: &str = "product_attribute";
/// So many changes in one request.
const MOST_AT_ONCE: usize = 50;
/// So far a search goes.
const FURTHEST: usize = 2_000;

/// What a part of the address means.
fn type_of(part: &str) -> Option<&'static str> {
    match part {
        "categories" => Some("product_category"),
        "tags" => Some("product_tag"),
        "brands" => Some("product_brand"),
        "attributes" => Some(ATTRIBUTE),
        _ => None,
    }
}

fn describe(ty: &str, written: &Written) -> Result<Value, Error> {
    Ok(match ty {
        PRODUCT => shown::product(written, &Shop::now()?)?,
        ATTRIBUTE => shown::attribute(written),
        _ => shown::term(written),
    })
}

fn read_field(ty: &str, name: &str, value: &Value, words: &Words) -> Option<Result<Vec<Field>, String>> {
    match ty {
        PRODUCT => given::product(name, value, words),
        ATTRIBUTE => given::attribute(name, value, words),
        _ => given::term(name, value, words),
    }
}

fn given(ty: &str, body: &Value, words: &Words) -> Result<Given, String> {
    Given::default().of(body, words, |name, value| read_field(ty, name, value, words))
}

/// For `GET`.
pub fn read(asked: Asked) -> Result<Answer, Error> {
    match asked.at().as_slice() {
        [] => products(&asked),
        ["batch"] => Ok(Answer::nothing_there()),
        [part] if type_of(part).is_some() => list_of(type_of(part).unwrap_or_default(), &asked),
        [part, id] if type_of(part).is_some() => one(type_of(part).unwrap_or_default(), id),
        ["attributes", id, "terms"] => Ok(match of(ATTRIBUTE).get(id) {
            Ok(written) => Answer::fine(shown::attribute(&written)["terms"].clone()),
            Err(_) => Answer::nothing_there(),
        }),
        [id] => one(PRODUCT, id),
        [id, "variations"] => variations(id, None),
        [id, "variations", variation] => variations(id, Some(variation)),
        _ => Ok(Answer::nothing_there()),
    }
}

/// For everything else.
pub fn change(asked: Asked) -> Result<Answer, Error> {
    let words = Words::of(&asked.language);
    let (method, body) = (asked.method.as_str(), &asked.body);
    let is_edit = matches!(method, "PUT" | "PATCH" | "POST");
    match asked.at().as_slice() {
        [] if method == "POST" => create(PRODUCT, body, words),
        ["batch"] if method == "POST" => batch(body, words),
        [part] if method == "POST" && type_of(part).is_some() => create(type_of(part).unwrap_or_default(), body, words),
        [part, id] if type_of(part).is_some() => edit_one(type_of(part).unwrap_or_default(), id, method, body, words),
        [id] if type_of(id).is_none() && *id != "batch" => edit_one(PRODUCT, id, method, body, words),
        [id, "variations"] if method == "POST" => variation(id, None, method, body, words),
        [id, "variations", one] if is_edit || method == "DELETE" => variation(id, Some(one), method, body, words),
        _ => Ok(Answer::nothing_there()),
    }
}

fn one(ty: &str, id: &str) -> Result<Answer, Error> {
    Ok(match of(ty).get(id) {
        Ok(written) => Answer::fine(describe(ty, &written)?),
        Err(_) => Answer::nothing_there(),
    })
}

fn wrong(why: impl Into<String>) -> Answer {
    Answer::wrong(422, "invalid", why)
}

fn may_not_count(words: &Words) -> Answer {
    Answer::wrong(403, "refused", words.may_not_count)
}

fn done(ty: &str, done: Done, status: u16, words: &Words) -> Result<Answer, Error> {
    Ok(match done {
        Done::All(written) => Answer::new(status, describe(ty, &written)?),
        Done::Draft(written, why) => {
            let mut answer = Answer::wrong(422, "not_published", why);
            answer.body["error"]["id"] = written.id.into();
            answer
        }
        Done::MayNotCount => may_not_count(words),
    })
}

fn create(ty: &str, body: &Value, words: &Words) -> Result<Answer, Error> {
    let given = match given(ty, body, words) {
        Ok(given) => given,
        Err(why) => return Ok(wrong(why)),
    };
    if given.name.as_deref().is_none_or(str::is_empty) {
        return Ok(wrong(words.no_name));
    }
    done(ty, writing::create(ty, given, LIVE)?, 201, words)
}

fn edit_one(ty: &str, id: &str, method: &str, body: &Value, words: &Words) -> Result<Answer, Error> {
    let Ok(written) = of(ty).get(id) else {
        return Ok(Answer::nothing_there());
    };
    if method == "DELETE" {
        return Ok(Answer::fine(describe(ty, &of(ty).trash(id)?)?));
    }
    match given(ty, body, words) {
        Ok(given) => done(ty, writing::change(ty, written, given, false)?, 200, words),
        Err(why) => Ok(wrong(why)),
    }
}

/// Several at once, each by itself: one that is wrong doesn't stop the others.
fn batch(body: &Value, words: &Words) -> Result<Answer, Error> {
    let part = |name: &str| body.get(name).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let [create_, update, delete] = ["create", "update", "delete"].map(part);
    if create_.len() + update.len() + delete.len() > MOST_AT_ONCE {
        return Ok(wrong(words.too_much_at_once));
    }
    let said = |answer: Result<Answer, Error>, id: Option<&str>| {
        let mut body = answer.map_or_else(|why| wrong(why.to_string()).body, |answer| answer.body);
        if let (Some(id), true) = (id, body.get("error").is_some()) {
            body["id"] = id.into();
        }
        body
    };
    let id_of = |one: &Value| {
        one.as_str()
            .or_else(|| one.get("id")?.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let created: Vec<Value> = create_
        .iter()
        .map(|one| said(create(PRODUCT, one, words), None))
        .collect();
    let edited = |one: &Value, method: &str| {
        let id = id_of(one);
        said(edit_one(PRODUCT, &id, method, one, words), Some(&id))
    };
    let updated: Vec<Value> = update.iter().map(|one| edited(one, "PUT")).collect();
    let deleted: Vec<Value> = delete.iter().map(|one| edited(one, "DELETE")).collect();
    Ok(Answer::fine(
        json!({ "create": created, "update": updated, "delete": deleted }),
    ))
}

fn variations(id: &str, only: Option<&str>) -> Result<Answer, Error> {
    let Ok(written) = of(PRODUCT).get(id) else {
        return Ok(Answer::nothing_there());
    };
    let all = shown::variations(&written, &Shop::now()?)?;
    let Some(only) = only else {
        return Ok(Answer::fine(all.into()));
    };
    let one = all.into_iter().find(|one| one["id"] == only);
    Ok(one.map_or_else(Answer::nothing_there, Answer::fine))
}

/// Add, change or take away one of the things that a product is sold as.
fn variation(id: &str, only: Option<&str>, method: &str, body: &Value, words: &Words) -> Result<Answer, Error> {
    let Ok(written) = of(PRODUCT).get(id) else {
        return Ok(Answer::nothing_there());
    };
    let has = |written: &Written| -> Vec<String> {
        let ids = rows(&written.fields, "variations").filter_map(|row: &Fields| text(row, "_id"));
        ids.map(str::to_owned).collect()
    };
    let had = has(&written);
    if only.is_some_and(|only| !had.iter().any(|id| id == only)) {
        return Ok(Answer::nothing_there());
    }
    let was_live = written.status == LIVE && !written.has_changes;
    let mut count = None;
    let edits = if method == "DELETE" {
        vec![json!({ "do": "remove_row", "row": format!("variations.#{}", only.unwrap_or_default()) })]
    } else {
        let given = Given::default().of(body, words, |name, value| given::variation(name, value, words));
        let mut given = match given {
            Ok(given) => given,
            Err(why) => return Ok(wrong(why)),
        };
        // Before anything is written, so that it's all or nothing.
        if let Some(quantity) = given.quantity {
            let Some(counter) = Counter::of(&written)? else {
                return Ok(may_not_count(words));
            };
            count = Some((counter, quantity));
        }
        if let Some(status) = &given.status {
            given.fields.push(("hidden", (status != LIVE).into()));
        }
        match only {
            Some(only) => {
                let name = |field: &str| format!("variations.#{only}.{field}");
                given
                    .fields
                    .into_iter()
                    .map(|(field, value)| edit::field(&name(field), value))
                    .collect()
            }
            None => vec![json!({ "do": "add_row", "row": given.into_map(), "at": { "end_of": "variations" } })],
        }
    };
    let written = if edits.is_empty() {
        written
    } else {
        of(PRODUCT).edit(&written, edits)?
    };
    let added = only
        .is_none()
        .then(|| has(&written).into_iter().find(|id| !had.contains(id)))
        .flatten();
    let which = only.map(str::to_owned).or(added).unwrap_or_default();
    if let Some((counter, quantity)) = count {
        writing::stock_of(&counter, &written, &which, quantity, words)?;
    }
    let written = if was_live && written.has_changes {
        match of(PRODUCT).publish(&written) {
            Ok(written) => written,
            Err(why) => return done(PRODUCT, Done::Draft(written, why.to_string()), 200, words),
        }
    } else {
        written
    };
    if method == "DELETE" {
        return Ok(Answer::fine(json!({ "id": which })));
    }
    let all = shown::variations(&written, &Shop::now()?)?;
    let one = all.into_iter().find(|one| one["id"] == which.as_str());
    Ok(one.map_or_else(Answer::nothing_there, |one| {
        Answer::new(if only.is_none() { 201 } else { 200 }, one)
    }))
}

/// Categories, tags, brands or attributes, by their name.
fn list_of(ty: &str, asked: &Asked) -> Result<Answer, Error> {
    let (some, all) = found(ty, asked, asked.page(), |_| true)?;
    let some: Result<Vec<_>, Error> = some.iter().map(|written| describe(ty, written)).collect();
    Ok(Answer::list(some?.into(), all, asked.page()))
}

fn asks<'a>(asked: &'a Asked, name: &str) -> Option<&'a str> {
    asked
        .query
        .get(name)
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

/// Entries that the site finds, on one page, and how many there are in all.
fn found(ty: &str, asked: &Asked, page: Page, fits: impl Fn(&Written) -> bool) -> Result<(Vec<Written>, u64), Error> {
    let status = asks(asked, "status").filter(|status| *status != "any");
    let mut wanted = Wanted {
        search: asks(asked, "search").map(str::to_owned),
        status: status.map(str::to_owned),
        language: asks(asked, "language").map(str::to_owned),
        limit: Some(100),
        after: None,
    };
    let (mut some, mut all, mut looked) = (Vec::new(), 0, 0);
    let (skips, size) = (u64::from(page.skips()), page.size as usize);
    loop {
        let found = of(ty).find(wanted.clone())?;
        looked += found.entries.len();
        for written in found.entries.into_iter().filter(&fits) {
            if all >= skips && some.len() < size {
                some.push(written);
            }
            all += 1;
        }
        wanted.after = found.next;
        if wanted.after.is_none() || looked >= FURTHEST {
            return Ok((some, all));
        }
    }
}

#[derive(Deserialize)]
struct Of {
    product: String,
}

/// The products. Those that visitors see come from the shop's own tables, and a search or another status asks the site.
fn products(asked: &Asked) -> Result<Answer, Error> {
    let (page, shop) = (asked.page(), Shop::now()?);
    let show =
        |all: &[Written]| -> Result<Vec<Value>, Error> { all.iter().map(|one| shown::product(one, &shop)).collect() };
    let kind = asks(asked, "type");
    let is_live = asks(asked, "status").is_none_or(|status| status == LIVE);
    if !is_live || asks(asked, "search").is_some() {
        let (some, all) = found(PRODUCT, asked, page, |one| {
            kind.is_none_or(|kind| crate::product::kind(&one.fields) == kind)
        })?;
        return Ok(Answer::list(show(&some)?.into(), all, page));
    }
    let mut wanted = table("products");
    if let Some(kind) = kind {
        wanted = wanted.filter(col("type").is(kind));
    }
    if let Some(sku) = asks(asked, "sku") {
        let of_variation: Option<Of> = table("variations").filter(col("sku").is(sku)).first()?;
        wanted = match of_variation {
            Some(one) => wanted.filter(col("product").is(one.product)),
            None => wanted.filter(col("sku").is(sku)),
        };
    }
    for name in ["category", "tag", "brand"] {
        if let Some(term) = asks(asked, name) {
            wanted = wanted.filter(col("product").is_in(under(term)?));
        }
    }
    let (some, all) = (sorted(asked, wanted.clone()), wanted.count()?);
    let some: Vec<Of> = some.skip(page.skips()).limit(page.size).get()?;
    let mut written = Vec::new();
    for one in some {
        if let Some(entry) = entry_of(&one.product, asks(asked, "language"))? {
            written.push(of(PRODUCT).get(&entry)?);
        }
    }
    Ok(Answer::list(show(&written)?.into(), all, page))
}

fn sorted(asked: &Asked, wanted: Rows) -> Rows {
    let column = match asks(asked, "orderby") {
        Some("title") => "title",
        Some("price") => "lowest_price",
        _ => "published_at",
    };
    let goes_up = match asks(asked, "order") {
        Some(order) => order == "asc",
        None => column == "title",
    };
    if goes_up {
        wanted.sort(column)
    } else {
        wanted.sort_down(column)
    }
}

/// The products under a category, a tag or a brand: the first 200 of them, by the id of an entry or the one that its languages
/// have in common.
fn under(term: &str) -> Result<Vec<String>, Error> {
    let all: Vec<Of> = table("product_terms").filter(col("term").is(term)).limit(200).get()?;
    Ok(all.into_iter().map(|one| one.product).collect())
}

/// The entry of a product in a language, or in the first one that it has.
pub fn entry_of(product: &str, language: Option<&str>) -> Result<Option<String>, Error> {
    #[derive(Deserialize)]
    struct In {
        entry: String,
        language: String,
    }
    let mut all: Vec<In> = table("product_pages")
        .filter(col("product").is(product))
        .limit(200)
        .get()?;
    let place = all
        .iter()
        .position(|one| Some(one.language.as_str()) == language)
        .unwrap_or(0);
    Ok((place < all.len()).then(|| all.swap_remove(place).entry))
}
