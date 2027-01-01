//! The cart as visitors see it, the button that puts something in it, and what they can do there. All of it is forms, so it works
//! without scripts.

use componentor_plugin_sdk::addresses::{Answer, Came};
use componentor_plugin_sdk::elements::Asked;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::Changes;
use componentor_plugin_sdk::{Error, now};
use serde_json::{Value, json};

use crate::attributes::Translated;
use crate::basket::{Basket, Kind, Line, kinds};
use crate::cart::{Cart, MOST_LINES, MOST_OF_ONE, Said, Wants};
use crate::coupons::{self, Coupon};
use crate::letters::rate;
use crate::money::Currency;
use crate::pages;
use crate::paying::Gateway;
use crate::product::{Product, Variation, name_of};
use crate::stock::{Status, Stock, usually_low};
use crate::words::Words;

/// So many choices are beside each other. More are in a list that opens.
const MOST_AT_ONCE: usize = 8;

/// A way to buy a product, as the form sends it.
fn value_of(kind: &Kind) -> String {
    format!("{}:{}", kind.variation.variation, kind.chosen)
}

/// The form that puts a product in the cart. When nobody can buy it here, it only says what there is to choose between.
pub fn buy(asked: &Asked, product: &Product) -> Result<Value, Error> {
    let is_open = Gateway::is_any_on()?;
    if !(product.kind == "variable" || product.kind == "simple" && is_open) {
        return Ok(json!({}));
    }
    let settings = Settings::read()?;
    let words = Words::of(&asked.language);
    let (stock, low, now) = (Stock::of(&product.product)?, usually_low(&settings), now()?);
    let mut all = json!({ "has_quantity": product.sold_individually != Some(true) });
    if product.kind == "simple" {
        let is_out = stock.state(product, None, low).status == Status::Out;
        all["can_buy"] = (!is_out && product.cost().now(now).is_some()).into();
        return Ok(all);
    }
    let (currency, theirs) = (Currency::of(&settings), Currency(product.currency.clone()));
    let translated = Translated::to(&asked.language, &product.attributes())?;
    let mut is_first = true;
    let ways: Vec<Value> = kinds(product, &product.variations()?)
        .into_iter()
        .map(|kind| {
            let is_out = stock.state(product, Some(&kind.variation), low).status == Status::Out;
            let price = kind.variation.cost().now(now).unwrap_or_default();
            let is_on = !is_out && std::mem::take(&mut is_first);
            json!({
                "value": value_of(&kind), "name": name_of(&translated.chosen(kind.options), words), "is_out": is_out, "is_on": is_on,
                "price": currency.written(currency.from(price, &theirs), &asked.language),
            })
        })
        .collect();
    let can_buy = is_open && !is_first;
    all["can_buy"] = can_buy.into();
    // When nobody can buy, they still see what there is, and that is a list however long it is.
    let place = if can_buy && ways.len() > MOST_AT_ONCE {
        "many"
    } else {
        "kinds"
    };
    all[place] = ways.into();
    Ok(all)
}

/// What somebody wants of a product. `Err` says what is wrong with it.
pub fn wants(
    product: &Product,
    variations: &[Variation],
    is_it: impl Fn(&Kind) -> bool,
    name: &str,
    language: &str,
) -> Result<Result<Wants, String>, Error> {
    let words = Words::of(language);
    let (settings, now) = (Settings::read()?, now()?);
    let sold_out = || format!("{name}: {}", words.sold_out);
    let no = words.pick("This can’t be bought here.", "Dette kan ikke kjøpes her.");
    let stock = Stock::of(&product.product)?;
    let state = |variation: Option<&Variation>| stock.state(product, variation, usually_low(&settings)).status;
    let mut wants = Wants {
        product: product.product.clone(),
        name: crate::cart::line(name, 200),
        chosen: "[]".to_owned(),
        ..Wants::default()
    };
    match product.kind.as_str() {
        "simple" if product.cost().now(now).is_none() => return Ok(Err(no.to_owned())),
        "simple" if state(None) == Status::Out => return Ok(Err(sold_out())),
        "simple" => {}
        "variable" => {
            let Some(kind) = kinds(product, variations).into_iter().find(is_it) else {
                let text = words.pick("Choose which one you want.", "Velg hvilken du vil ha.");
                return Ok(Err(text.to_owned()));
            };
            if state(Some(&kind.variation)) == Status::Out {
                return Ok(Err(sold_out()));
            }
            wants.variation = Some(kind.variation.variation);
            wants.chosen = kind.chosen;
        }
        _ => return Ok(Err(no.to_owned())),
    }
    Ok(Ok(wants))
}

/// Put it in the cart of this visitor, and say so there.
pub fn put(key: &str, wants: &Wants, quantity: i64, language: &str) -> Result<bool, Error> {
    let words = Words::of(language);
    Cart::change(key, |cart| {
        let is_there = cart.items.iter().any(|one| one.product == wants.product);
        if cart.items.len() >= MOST_LINES && !is_there {
            let text = words.pick("The cart is full.", "Handlekurven er full.");
            cart.said = Said::problem(text);
            return Ok((Changes::new(), false));
        }
        let text = words.pick("is in the cart.", "er i handlekurven.");
        cart.said = Said::fine(format!("{} {text}", wants.name));
        Ok((cart.add(Changes::new(), wants, quantity), true))
    })
}

pub fn quantity(text: &str) -> Option<i64> {
    let number: i64 = text.trim().parse().ok()?;
    (0..=MOST_OF_ONE).contains(&number).then_some(number)
}

pub fn say(key: &str, said: &Said) -> Result<(), Error> {
    Cart::change(key, |cart| {
        cart.said = said.clone();
        Ok((Changes::new(), ()))
    })
}

/// The form of the element Buy.
pub fn add_to_cart(came: Came) -> Result<Answer, Error> {
    let settings = Settings::read()?;
    let to_cart = Answer::redirect(pages::cart(&settings, &came.language)).remember();
    let words = Words::of(&came.language);
    let from = came.from.as_ref();
    let entry = from
        .and_then(|from| from.entry.as_ref())
        .filter(|entry| entry.ty == "product");
    let product = match entry {
        Some(entry) if Gateway::is_any_on()? => Product::of_entry(&entry.id)?,
        _ => None,
    };
    let (Some(from), Some(product)) = (from, product) else {
        let title = words.pick("This can’t be bought", "Dette kan ikke kjøpes");
        let text = words.pick("It isn’t for sale here any more.", "Det er ikke til salgs her lenger.");
        return Ok(Answer::page(title, text));
    };
    let Some(key) = came.key.as_deref() else {
        return Ok(to_cart);
    };
    let typed = match came.field("quantity") {
        "" => Some(1),
        text => quantity(text),
    };
    let Some(many) = typed.filter(|many| *many > 0) else {
        say(key, &Said::problem(words.no_number))?;
        return Ok(to_cart);
    };
    let variations = if product.kind == "variable" {
        product.variations()?
    } else {
        Vec::new()
    };
    let chosen = came.field("kind");
    let found = wants(
        &product,
        &variations,
        |kind| value_of(kind) == chosen,
        &from.title,
        &came.language,
    )?;
    match found {
        Ok(wants) => {
            put(key, &wants, many, &came.language)?;
        }
        Err(why) => say(key, &Said::problem(why))?,
    }
    Ok(to_cart)
}

/// What somebody does with what is in the cart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Do {
    Set(String, i64),
    Coupon(String),
    NoCoupon(String),
}

pub fn change(key: &str, what: &Do, language: &str) -> Result<(), Error> {
    let words = Words::of(language);
    Cart::change(key, |cart| {
        let mut changes = Changes::new();
        match what {
            Do::Set(line, quantity) => {
                if cart.items.iter().any(|item| item.id == *line) {
                    changes = cart.set(changes, line, *quantity);
                }
            }
            Do::Coupon(code) => {
                let is_there = cart.coupons.contains(code);
                let why = if Coupon::find(code)?.is_none() {
                    Some(words.pick("There is no such coupon.", "Det finnes ingen slik kupong."))
                } else if cart.coupons.len() >= coupons::MOST && !is_there {
                    Some(words.pick("There are too many coupons.", "Det er for mange kuponger."))
                } else {
                    None
                };
                match why {
                    Some(why) => {
                        cart.said.wrong.insert("coupon".to_owned(), why.to_owned());
                    }
                    None if !is_there => cart.coupons.push(code.clone()),
                    None => {}
                }
            }
            Do::NoCoupon(code) => cart.coupons.retain(|one| one != code),
        }
        Ok((changes, ()))
    })
}

/// The forms in the cart.
pub fn change_cart(came: Came) -> Result<Answer, Error> {
    let settings = Settings::read()?;
    let back = came.from.as_ref().map(|from| from.address.clone());
    let back = back.unwrap_or_else(|| pages::cart(&settings, &came.language));
    let answer = Answer::redirect(back).remember();
    // The site only tries the function, when nobody is there.
    let Some(key) = came.key.as_deref() else {
        return Ok(answer);
    };
    let (remove, update, drop) = (came.field("remove"), came.field("update"), came.field("drop-coupon"));
    let what = if !remove.is_empty() {
        Do::Set(remove.to_owned(), 0)
    } else if !drop.is_empty() {
        Do::NoCoupon(drop.to_owned())
    } else if !update.is_empty() {
        let Some(many) = quantity(came.field("quantity")) else {
            say(key, &Said::problem(Words::of(&came.language).no_number))?;
            return Ok(answer);
        };
        Do::Set(update.to_owned(), many)
    } else {
        let code = coupons::code(came.field("code"));
        if code.is_empty() {
            return Ok(answer);
        }
        Do::Coupon(code)
    };
    change(key, &what, &came.language)?;
    Ok(answer)
}

/// Why a line can't be ordered as it is.
pub fn problem_of(line: &Line, words: &Words) -> Option<String> {
    if line.is_fine() {
        return None;
    }
    Some(if line.product.is_none() {
        words
            .pick(
                "This isn’t for sale any more. Take it out.",
                "Dette er ikke til salgs lenger. Ta det ut.",
            )
            .to_owned()
    } else if line.most == 0 {
        words.pick("Sold out. Take it out.", "Utsolgt. Ta det ut.").to_owned()
    } else {
        format!("{}.", words.left(line.most))
    })
}

/// The lines, as the cart and the checkout show them.
pub fn lines(basket: &Basket) -> Vec<Value> {
    let words = Words::of(&basket.language);
    let all = basket.lines.iter().zip(&basket.sums.lines).map(|(line, sum)| {
        json!({
            "id": line.item.id, "name": line.name, "options": line.options_text(), "quantity": line.item.quantity.to_string(),
            "is_one": line.item.quantity == 1 && line.product.as_ref().is_some_and(|one| one.sold_individually == Some(true)),
            "price": basket.written(line.price), "total": basket.written(sum.before.written(basket.sums.includes_tax)),
            "problem": problem_of(line, words), "picture": line.picture(),
        })
    });
    all.collect()
}

/// The sums below them, each with its name.
pub fn totals(basket: &Basket) -> Vec<Value> {
    let words = Words::of(&basket.language);
    let sums = &basket.sums;
    let includes = sums.includes_tax;
    let one =
        |name: String, amount: String, is_total: bool| json!({ "name": name, "amount": amount, "is_total": is_total });
    let mut all = vec![one(
        words.pick("Subtotal", "Delsum").to_owned(),
        basket.written(sums.subtotal.written(includes)),
        false,
    )];
    for (coupon, off) in basket.coupons.iter().zip(&sums.cuts) {
        let name = format!("{} {}", words.pick("Coupon", "Kupong"), coupon.code);
        all.push(one(name, format!("−{}", basket.written(off.written(includes))), false));
    }
    if let Some(way) = &basket.way {
        all.push(one(
            way.title.clone(),
            basket.written(sums.shipping.written(includes)),
            false,
        ));
    }
    let taxes = sums.taxes.iter().map(|tax| {
        let begin = if includes {
            words.pick("Of which VAT", "Herav mva.")
        } else {
            words.pick("VAT", "Mva.")
        };
        one(
            format!("{begin} {}", rate(tax.rate, &basket.language)),
            basket.written(tax.tax),
            false,
        )
    });
    let total = one(
        words.pick("Total", "Totalt").to_owned(),
        basket.written(sums.total),
        true,
    );
    if includes {
        all.push(total);
        all.extend(taxes);
    } else {
        all.extend(taxes);
        all.push(total);
    }
    all
}

/// The coupons that somebody has written, with why one doesn't count.
pub fn coupons_of(basket: &Basket) -> Vec<Value> {
    let fine = basket.coupons.iter().map(|one| json!({ "code": one.code }));
    let not = basket
        .no_coupons
        .iter()
        .map(|(code, why)| json!({ "code": code, "problem": why }));
    fine.chain(not).collect()
}

/// The element Cart.
pub fn cart(asked: Asked) -> Result<Value, Error> {
    let cart = Cart::of(asked.key.as_deref())?;
    let said = cart.said.clone().at(false);
    let basket = Basket::of(cart, &asked.language)?;
    let can_order = basket.is_fine() && Gateway::is_any_on()?;
    Ok(json!({
        "said": said.text, "is_fine": said.is_fine, "lines": lines(&basket), "totals": totals(&basket),
        "has_lines": !basket.lines.is_empty(), "coupons": coupons_of(&basket), "coupon_wrong": said.wrong.get("coupon"),
        "checkout": can_order.then(|| pages::checkout(&basket.settings, &asked.language)),
    }))
}

/// The element Small cart: the way to the cart, with how much is in it.
pub fn small_cart(asked: Asked) -> Result<Value, Error> {
    let settings = Settings::read()?;
    let count = match asked.key.as_deref() {
        Some(key) => Cart::of(Some(key))?.count(),
        None => 0,
    };
    let count = (count > 0).then(|| count.to_string());
    Ok(json!({ "address": pages::cart(&settings, &asked.language), "count": count }))
}
