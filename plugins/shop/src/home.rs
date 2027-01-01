//! The page about the shop in the dashboard: how much there is, and what is about to run out.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::pages::{Asked, Cell, Is, Number, Page, Part, Row, Table};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{col, table};
use serde::Deserialize;

use crate::attributes::Translated;
use crate::desk::rules::steps;
use crate::product::{Product, name_of};
use crate::stock::{Status, Stock, usually_low};
use crate::words::Words;

/// So many things are looked at, those that there are fewest of first.
const LOOKS: u32 = 100;
/// So many are in the table.
const SHOWN: usize = 20;

/// Something that there are few or none of.
struct Low {
    name: String,
    left: i64,
}

fn low(asked: &Asked, words: &Words) -> Result<(Vec<Low>, i64, i64), Error> {
    #[derive(Deserialize)]
    struct Item {
        item: String,
        product: String,
        quantity: i64,
    }
    let usually = usually_low(&Settings::read()?);
    let fewest: Vec<Item> = table("stock").sort("quantity").limit(LOOKS).get()?;
    let (mut all, mut few, mut none) = (Vec::new(), 0, 0);
    let mut known: Vec<(Product, Stock)> = Vec::new();
    for one in fewest {
        if !known.iter().any(|(product, _)| product.product == one.product) {
            // Its product isn't live, or isn't there any more.
            let Some(product) = Product::find(&one.product)? else {
                continue;
            };
            let stock = Stock::of(&one.product)?;
            known.push((product, stock));
        }
        let Some((product, stock)) = known.iter().find(|(product, _)| product.product == one.product) else {
            continue;
        };
        let title = title_in(product, &asked.language)?;
        let (state, name) = match one.item.split_once(':') {
            None => (stock.state(product, None, usually), title),
            Some((_, id)) => {
                let variations = product.variations()?;
                let Some(own) = variations
                    .iter()
                    .find(|own| own.variation == id && own.hidden != Some(true))
                else {
                    continue;
                };
                let translated = Translated::to(&asked.language, &product.attributes())?;
                let options = name_of(&translated.chosen(own.chosen()), words);
                (stock.state(product, Some(own), usually), format!("{title}: {options}"))
            }
        };
        // It isn't counted any more.
        if state.left != Some(one.quantity) {
            continue;
        }
        match state.status {
            Status::Out => none += 1,
            _ if one.quantity <= 0 => none += 1,
            _ if state.is_low => few += 1,
            _ => continue,
        }
        all.push(Low {
            name,
            left: one.quantity,
        });
    }
    all.truncate(SHOWN);
    Ok((all, few, none))
}

/// What a product is called in this language, when it has a page in it.
fn title_in(product: &Product, language: &str) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Of {
        title: Option<String>,
    }
    let own = table("product_pages")
        .filter(col("product").is(product.product.as_str()))
        .filter(col("language").is(language));
    let own = own.first::<Of>()?.and_then(|own| own.title);
    Ok(own.or_else(|| product.title.clone()).unwrap_or_default())
}

pub fn show(asked: Asked) -> Result<Page, Error> {
    let words = Words::of(&asked.language);
    let products = i64::try_from(table("products").count()?)?;
    let (low, few, none) = low(&asked, words)?;
    let waits = table("orders").filter(col("status").is_in(vec!["processing", "on-hold"]));
    let mut page = Page::new().with(Part::Numbers(vec![
        Number::new(
            words.pick("Orders to look at", "Ordrer å se på"),
            i64::try_from(waits.count()?)?,
        ),
        Number::new(words.products, products),
        Number::new(words.few, few),
        Number::new(words.none_left, none),
    ]));
    let steps = steps(products, &asked.language)?;
    if steps.iter().any(|step| !step.is_done) {
        let rows = steps.into_iter().map(|step| Row {
            cells: vec![
                Cell::Text(step.what.to_owned()),
                Cell::Text(step.at.to_owned()),
                Cell::State {
                    state: if step.is_done {
                        words.pick("Done", "Gjort")
                    } else {
                        words.pick("Not yet", "Ikke ennå")
                    }
                    .to_owned(),
                    is: if step.is_done { Is::Done } else { Is::Waiting },
                },
            ],
            ..Row::default()
        });
        page = page
            .with(Part::Heading(words.begin.to_owned()))
            .with(Part::Table(Table {
                name: words.begin.to_owned(),
                columns: vec![
                    words.pick("What to do", "Dette gjør du").to_owned(),
                    words.pick("Where", "Hvor").to_owned(),
                    words.pick("State", "Tilstand").to_owned(),
                ],
                rows: rows.collect(),
                ..Table::default()
            }))
            .with(Part::Text(words.begin_2.to_owned()));
    }
    if products == 0 {
        return Ok(page);
    }
    let rows = low.into_iter().map(|one| Row {
        cells: vec![
            Cell::Text(one.name),
            // More can be sold than there is, and then the number says how many are owed.
            Cell::Text(match one.left {
                0 => words.sold_out.to_owned(),
                left if left > 0 => words.left(left),
                owed => owed.to_string(),
            }),
        ],
        ..Row::default()
    });
    Ok(page
        .with(Part::Heading(words.look_after.to_owned()))
        .with(Part::Table(Table {
            name: words.look_after.to_owned(),
            columns: vec![words.product.to_owned(), words.left_column.to_owned()],
            rows: rows.collect(),
            empty: words.enough.to_owned(),
            ..Table::default()
        })))
}
