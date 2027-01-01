//! The checkout: what somebody types there, what is wrong with it, and the button that makes an order.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::addresses::{Answer, Came};
use componentor_plugin_sdk::elements::Asked;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::Changes;
use serde_json::{Map, Value, json};

use crate::basket::Basket;
use crate::cart::{Address, Cart, Said, Typed, address, line};
use crate::carts::{lines, say, totals};
use crate::orders::{self, Agreed, Not};
use crate::pages::{self, Rules};
use crate::paying::Gateway;
use crate::places::{Country, name_of};
use crate::rules::sells_to;
use crate::words::Words;

/// Whether an email can be sent there at all. Only they know whether it's theirs.
pub fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let is_plain = |text: &str| {
        !text
            .chars()
            .any(|sign| sign.is_whitespace() || sign.is_control() || "<>,;\"@".contains(sign))
    };
    let has_point = host.split('.').count() > 1 && host.split('.').all(|part| !part.is_empty());
    !name.is_empty() && name.len() <= 64 && text.len() <= 254 && is_plain(name) && is_plain(host) && has_point
}

/// What must be there of an address, by the names of its parts.
const NEEDED: [&str; 5] = ["first_name", "last_name", "address_1", "postcode", "city"];

/// Look at what somebody has typed. Gives it as the order has it, or what they must do something about.
pub fn check(basket: &Basket, gateways: &[Gateway]) -> Result<Result<Typed, Said>, Error> {
    let words = Words::of(&basket.language);
    let mut typed = basket.cart.typed.clone();
    let mut said = Said::default();
    let mut wrong = |name: String, why: &str| {
        said.wrong.insert(name, why.to_owned());
    };
    if !is_email(&typed.email) {
        let why = words.pick(
            "Write an email address, such as ann@example.com.",
            "Skriv en e-postadresse, for eksempel kari@example.com.",
        );
        wrong("email".to_owned(), why);
    }
    if !basket.needs_shipping {
        typed.shipping = None;
    }
    let open = sells_to(basket.needs_shipping)?;
    let has_other = typed.shipping.is_some();
    let places = [("", Some(&mut typed.billing)), ("to_", typed.shipping.as_mut())];
    for (before, place) in places.into_iter().filter_map(|(before, place)| Some((before, place?))) {
        if place.country.is_empty() {
            place.country = basket.settings.get("country").unwrap_or("NO").to_owned();
        }
        for (name, value) in place.parts() {
            if NEEDED.contains(&name) && value.is_empty() {
                wrong(
                    format!("{before}{name}"),
                    words.pick("This must be filled in.", "Dette må fylles ut."),
                );
            }
        }
        // Where the invoice goes can be anywhere, as long as the things go somewhere that the shop sends to.
        let is_sent_here = basket.needs_shipping && (has_other == (before == "to_"));
        let is_there = if is_sent_here {
            open.contains(&place.country.as_str())
        } else {
            Country::find(&place.country).is_some()
        };
        if !is_there {
            let begin = words.pick("The shop doesn’t send to", "Butikken sender ikke til");
            wrong(
                format!("{before}country"),
                &format!("{begin} {}.", name_of(&place.country, &basket.language)),
            );
        }
    }
    if basket.needs_shipping && basket.way.is_none() {
        wrong(
            "way".to_owned(),
            words.pick(
                "There is no way to send this there.",
                "Det er ingen måte å sende dette dit på.",
            ),
        );
    }
    typed.way = basket.way.as_ref().map(|way| way.id.clone()).unwrap_or_default();
    if let ([one], "") = (gateways, typed.payment.as_str()) {
        typed.payment.clone_from(&one.gateway);
    }
    let is_free = basket.sums.total == 0;
    if gateways.is_empty() {
        wrong(
            "payment".to_owned(),
            words.pick(
                "There is no way to pay right now.",
                "Det er ingen måte å betale på akkurat nå.",
            ),
        );
    } else if !is_free && !gateways.iter().any(|one| one.gateway == typed.payment) {
        wrong(
            "payment".to_owned(),
            words.pick("Choose how you want to pay.", "Velg hvordan du vil betale."),
        );
    }
    if !typed.agrees && Rules::read(&basket.language)?.terms.is_some() {
        wrong(
            "agrees".to_owned(),
            words.pick(
                "You must agree to this before you order.",
                "Du må godta dette før du bestiller.",
            ),
        );
    }
    if said.wrong.is_empty() {
        return Ok(Ok(typed));
    }
    said.text = words
        .pick(
            "Something is missing. Look at what is marked.",
            "Noe mangler. Se på det som er merket.",
        )
        .to_owned();
    Ok(Err(said))
}

/// The names of the fields of an address, as HTML has them.
fn field(before: &str, name: &str) -> String {
    format!("{before}{name}").replace('_', "-")
}

/// Everything that stands in the form.
fn typed(came: &Came) -> Typed {
    let of = |before: &'static str| address(move |name| Some(came.field(&field(before, name)).to_owned()));
    let mut other = of("to_");
    // The country is always chosen, so it says nothing about whether somebody means it.
    let country = std::mem::take(&mut other.country);
    let is_other = other != Address::default();
    other.country = country;
    Typed {
        email: line(came.field("email"), 255),
        billing: of(""),
        shipping: is_other.then_some(other),
        way: line(came.field("way"), 64),
        payment: line(came.field("payment"), 64),
        note: came.field("note").trim().chars().take(2_000).collect(),
        agrees: !came.field("agrees").is_empty(),
    }
}

/// The form of the checkout.
pub fn order(came: Came) -> Result<Answer, Error> {
    let settings = Settings::read()?;
    let language = came.language.as_str();
    let words = Words::of(language);
    let here = came.from.as_ref().map(|from| from.address.clone());
    let here = here.unwrap_or_else(|| pages::checkout(&settings, language));
    let Some(key) = came.key.as_deref() else {
        return Ok(Answer::redirect(here));
    };
    let typed = typed(&came);
    Cart::change(key, |cart| {
        cart.typed = typed.clone();
        Ok((Changes::new(), ()))
    })?;
    let to = |address: String| Ok(Answer::redirect(address).remember());
    if !came.field("update").is_empty() {
        return to(here);
    }
    let agreed = Agreed {
        // Without what they have seen, nobody has agreed to anything.
        total: Some(came.field("total").parse().unwrap_or(-1)),
        via: "checkout",
        language,
    };
    let said = match orders::place(key, &agreed)? {
        Ok(order) => return to(order.page()),
        Err(Not::Already(key)) => return to(format!("/p/shop/order?key={key}&language={language}")),
        Err(Not::Cart) => {
            let text = words.pick(
                "Something has changed. Look at the cart before you order.",
                "Noe er endret. Se på handlekurven før du bestiller.",
            );
            say(key, &Said::problem(text))?;
            return to(pages::cart(&settings, language));
        }
        Err(Not::Cost) => Said::problem(words.pick(
            "The total is another one now. Look at it, and order again.",
            "Summen er en annen nå. Se på den, og bestill på nytt.",
        )),
        Err(Not::Said(said)) => said,
    };
    say(
        key,
        &Said {
            at_checkout: true,
            ..said
        },
    )?;
    to(here)
}

/// The element Checkout.
pub fn checkout(asked: Asked) -> Result<Value, Error> {
    let language = asked.language.as_str();
    let cart = Cart::of(asked.key.as_deref())?;
    let said = cart.said.clone().at(true);
    let typed = cart.typed.clone();
    let basket = Basket::of(cart, language)?;
    let gateways = Gateway::open()?;
    let mut all = Map::new();
    let mut put = |name: &str, value: Value| {
        all.insert(name.to_owned(), value);
    };
    put("cart", pages::cart(&basket.settings, language).into());
    put("said", said.text.clone().into());
    put("is_fine", said.is_fine.into());
    let is_open = basket.is_fine() && !gateways.is_empty();
    put("is_open", is_open.into());
    if !is_open {
        return Ok(all.into());
    }
    put("email", typed.email.into());
    put("note", typed.note.into());
    let home = basket.settings.get("country").unwrap_or("NO");
    let open = sells_to(basket.needs_shipping)?;
    let countries = |chosen: &str, only_open: bool| -> Value {
        let chosen = if chosen.is_empty() { home } else { chosen };
        let every = crate::places::COUNTRIES
            .iter()
            .filter(|one| !only_open || open.contains(&one.code));
        let mut every: Vec<_> = every.map(|one| (one.name(language), one.code)).collect();
        every.sort_unstable();
        every
            .into_iter()
            .map(|(name, code)| json!({ "code": code, "name": name, "is_on": code == chosen }))
            .collect()
    };
    let has_other = typed.shipping.is_some();
    let mut other = typed.shipping.unwrap_or_default();
    let mut own = typed.billing;
    put(
        "countries",
        countries(&own.country, basket.needs_shipping && !has_other && open.len() < 2),
    );
    put("to_countries", countries(&other.country, true));
    for (before, place) in [("", &mut own), ("to_", &mut other)] {
        for (name, value) in place.parts().into_iter().filter(|(name, _)| *name != "country") {
            put(&format!("{before}{name}"), std::mem::take(value).into());
        }
    }
    for (name, why) in &said.wrong {
        put(&format!("{name}_wrong"), why.as_str().into());
    }
    put("needs_shipping", basket.needs_shipping.into());
    put("has_other", has_other.into());
    let chosen = basket.way.as_ref().map(|way| way.id.as_str());
    let ways = basket.ways.iter().map(|way| {
        json!({ "id": way.id, "name": way.title, "is_on": chosen == Some(way.id.as_str()), "cost": basket.written(way.cost) })
    });
    put("ways", ways.collect());
    let chosen = if gateways.len() == 1 {
        gateways[0].gateway.as_str()
    } else {
        typed.payment.as_str()
    };
    let payments = gateways.iter().map(
        |one| json!({ "id": one.gateway, "name": one.title, "text": one.description, "is_on": chosen == one.gateway }),
    );
    put(
        "payments",
        if basket.sums.total == 0 {
            json!([])
        } else {
            payments.collect()
        },
    );
    let rules = Rules::read(language)?;
    put("terms", rules.terms.into());
    put("returns", rules.returns.into());
    put("lines", lines(&basket).into());
    put("totals", totals(&basket).into());
    put("total", basket.sums.total.to_string().into());
    Ok(all.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_email_address_looks_like_one() {
        for good in ["ann@example.com", "a.b+c@mail.example.no", "bo@xn--b-5ga.example"] {
            assert!(is_email(good), "{good}");
        }
        for bad in [
            "",
            "ann",
            "@example.com",
            "ann@example",
            "ann@.com",
            "a b@example.com",
            "a@b@example.com",
            "ann@example.com\nbcc:x",
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }
}
