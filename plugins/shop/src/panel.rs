//! What the shop has beside a product that somebody writes: how many there are, and what makes its variations.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::entries::{self, Written, edit};
use componentor_plugin_sdk::pages::{
    About, Asked, Beside, Button, Done, Field, Form, Kind, Number, Outcome, Page, Part,
};
use componentor_plugin_sdk::settings::Settings;
use serde_json::{Value, json};

use crate::attributes::{self, Attribute};
use crate::money::Currency;
use crate::product::{Fields, is_on, kind, rows, text};
use crate::stock::{Counter, Stock, item};
use crate::words::Words;

/// As many as a product can have.
pub const MOST_VARIATIONS: usize = 100;

fn read(entry: Option<&About>) -> Result<Option<Written>, Error> {
    entry.map(|entry| entries::of("product").get(&entry.id)).transpose()
}

/// Something that is counted.
struct Counted {
    /// Its field in the form. It's the same however others move the variations meanwhile.
    key: String,
    /// Its name in the table.
    item: String,
    /// What people call it.
    label: String,
}

fn counted(written: &Written, words: &Words) -> Vec<Counted> {
    let fields = &written.fields;
    let kind = kind(fields);
    let mut all = Vec::new();
    if matches!(kind, "simple" | "variable") && is_on(fields, "manage_stock") {
        let label = if kind == "simple" { words.how_many } else { words.shared };
        all.push(Counted {
            key: "all".to_owned(),
            item: written.group.clone(),
            label: label.to_owned(),
        });
    }
    if kind == "variable" {
        let own = rows(fields, "variations").filter(|row| is_on(row, "manage_stock"));
        all.extend(own.filter_map(|row| {
            let id = row.get("_id")?.as_str()?;
            Some(Counted {
                key: format!("of_{id}"),
                item: item(&written.group, id),
                label: name_of(row, words),
            })
        }));
    }
    all
}

/// `Size: Large` and `Color: Red` as `Large, Red`.
fn name_of(row: &Fields, words: &Words) -> String {
    let lines = text(row, "options").unwrap_or_default().lines();
    let all: Vec<_> = lines.filter_map(|line| Some(line.split_once(':')?.1.trim())).collect();
    if all.is_empty() {
        words.unnamed.to_owned()
    } else {
        all.join(", ")
    }
}

pub fn show(Beside { what: asked, entry }: Beside<Asked>) -> Result<Page, Error> {
    let words = Words::of(&asked.language);
    let Some(written) = read(entry.as_ref())? else {
        return Ok(Page::new().with(Part::Text(words.nothing_counted.to_owned())));
    };
    let mut page = Page::new();
    let counted = counted(&written, words);
    if counted.is_empty() {
        page = page.with(Part::Text(words.nothing_counted.to_owned()));
    } else {
        let stock = Stock::of(&written.group)?;
        if Counter::of(&written)?.is_none() {
            let numbers = counted
                .iter()
                .map(|one| Number::new(&one.label, stock.quantity(&one.item)));
            page = page
                .with(Part::Numbers(numbers.collect()))
                .with(Part::Text(words.may_not_count.to_owned()));
            return Ok(page);
        }
        let fields = counted.into_iter().map(|one| Field {
            key: one.key,
            label: one.label,
            kind: Kind::Number,
            value: Some(stock.quantity(&one.item).to_string()),
            ..Field::default()
        });
        let fields: Vec<_> = fields.collect();
        // As many as a form can have.
        for some in fields.chunks(50) {
            page = page.with(Part::Form(Form {
                action: "save".to_owned(),
                button: words.save_stock.to_owned(),
                row: None,
                fields: some.to_vec(),
            }));
        }
    }
    if kind(&written.fields) != "variable" {
        return Ok(page);
    }
    let has = rows(&written.fields, "variations").count();
    page = page
        .with(Part::Heading(words.variations.to_owned()))
        .with(Part::Numbers(vec![Number::new(
            words.variations_now,
            i64::try_from(has)?,
        )]))
        .with(Part::Buttons(vec![Button {
            text: words.make_all.to_owned(),
            action: "make".to_owned(),
            ..Button::default()
        }]));
    if has > 0 {
        page = page.with(Part::Form(Form {
            action: "price".to_owned(),
            button: words.price_all.to_owned(),
            row: None,
            fields: vec![Field {
                key: "price".to_owned(),
                label: words.price_for_all.to_owned(),
                required: true,
                ..Field::default()
            }],
        }));
    }
    Ok(page)
}

/// Write how many there are.
pub fn save(Beside { what: done, entry }: Beside<Done>) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let Some(written) = read(entry.as_ref())? else {
        return Ok(Outcome::problem(words.gone));
    };
    let Some(counter) = Counter::of(&written)? else {
        return Ok(Outcome::problem(words.may_not_count));
    };
    let mut outcome = Outcome::said(words.stock_saved);
    let mut all = Vec::new();
    for Counted { key, item, .. } in counted(&written, words) {
        let Some(typed) = done.values.get(&key) else { continue };
        let number = |text: &str| text.trim().parse::<i64>().ok();
        let quantity = number(typed).filter(|quantity| (-1_000_000..=1_000_000_000).contains(quantity));
        let Some(quantity) = quantity else {
            outcome.wrong.insert(key, words.no_number.to_owned());
            continue;
        };
        // What somebody has bought since the page was opened stays bought: only the difference is added.
        let seen = done.seen.get(&key).and_then(|seen| number(seen)).unwrap_or(0);
        if quantity != seen {
            all.push((item, quantity - seen));
        }
    }
    if outcome.wrong.is_empty() {
        counter.add(&all)?;
    }
    Ok(outcome)
}

/// Every way to choose one option of each attribute.
fn every(attributes: &[Attribute]) -> Vec<Vec<(&str, &str)>> {
    let mut all = vec![Vec::new()];
    for one in attributes.iter().filter(|one| one.variation) {
        let longer = all.iter().flat_map(|begun| {
            one.options.iter().map(|option| {
                let mut longer = begun.clone();
                longer.push((one.name.as_str(), option.as_str()));
                longer
            })
        });
        // One more than there can be is enough to know that it's too many.
        all = longer.take(MOST_VARIATIONS + 1).collect();
    }
    all
}

/// Add the variations that aren't there yet, one for each way to choose. They are in the draft, like everything that is written.
pub fn make(Beside { what: done, entry }: Beside<Done>) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let Some(written) = read(entry.as_ref())? else {
        return Ok(Outcome::problem(words.gone));
    };
    let attributes = match attributes::of_product(&written.fields, words)? {
        Ok(attributes) if attributes.iter().any(|one| one.variation) => attributes,
        Ok(_) => return Ok(Outcome::problem(words.nothing_varies)),
        Err(why) => return Ok(Outcome::problem(why)),
    };
    let lines = |text: &str| {
        let mut lines: Vec<_> = text.lines().map(|line| line.trim().to_lowercase()).collect();
        lines.retain(|line| !line.is_empty());
        lines.sort_unstable();
        lines
    };
    let had: Vec<_> = rows(&written.fields, "variations")
        .map(|row| lines(text(row, "options").unwrap_or_default()))
        .collect();
    let new = every(&attributes).into_iter().map(|way| {
        let way = way.iter().map(|(name, option)| format!("{name}: {option}"));
        way.collect::<Vec<_>>().join("\n")
    });
    let new: Vec<String> = new.filter(|way| !had.contains(&lines(way))).collect();
    if had.len() + new.len() > MOST_VARIATIONS {
        return Ok(Outcome::problem(words.too_many));
    }
    if new.is_empty() {
        return Ok(Outcome::said(words.all_there));
    }
    let edits = new
        .iter()
        .map(|options| json!({ "do": "add_row", "row": { "options": options }, "at": { "end_of": "variations" } }));
    Ok(edited(&written, edits.collect(), words.made(new.len())))
}

/// Give all variations the same price.
pub fn price(Beside { what: done, entry }: Beside<Done>) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let typed = done.values.get("price").map(|price| price.trim()).unwrap_or_default();
    if Currency::of(&Settings::read()?).read(typed).is_none() {
        let mut outcome = Outcome::default();
        outcome.wrong.insert("price".to_owned(), words.no_price(typed));
        return Ok(outcome);
    }
    let Some(written) = read(entry.as_ref())? else {
        return Ok(Outcome::problem(words.gone));
    };
    let ids = rows(&written.fields, "variations").filter_map(|row| row.get("_id")?.as_str());
    let edits = ids.map(|id| edit::field(&format!("variations.#{id}.regular_price"), typed));
    Ok(edited(&written, edits.collect(), words.priced.to_owned()))
}

fn edited(written: &Written, edits: Vec<Value>, says: String) -> Outcome {
    match entries::of("product").edit(written, edits) {
        Ok(_) => Outcome::said(says),
        // A sentence for whoever pressed the button, such as that they may not change it.
        Err(why) => Outcome::problem(why.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_choose_is_there_once() {
        let one = |name: &str, options: &[&str], variation| Attribute {
            name: name.to_owned(),
            options: options.iter().map(|&option| option.to_owned()).collect(),
            variation,
            ..Attribute::default()
        };
        let all = [
            one("Size", &["S", "L"], true),
            one("Wool", &["Yes"], false),
            one("Color", &["Red", "Blue"], true),
        ];
        let ways = every(&all);
        assert_eq!(ways.len(), 4);
        assert_eq!(ways[1], [("Size", "S"), ("Color", "Blue")]);
        let many: Vec<String> = (0..60).map(|number| number.to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(
            every(&[one("A", &many, true), one("B", &many, true)]).len(),
            MOST_VARIATIONS + 1
        );
    }
}
