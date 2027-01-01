//! What a visitor is about to buy, and what they have typed about themselves. It belongs to the key that the site has for them, and it
//! only says what they want: what it costs, and whether there is any, is found out each time that somebody looks ([`crate::basket`]).

use componentor_plugin_sdk::tables::{Changes, Made, Set, col, table};
use componentor_plugin_sdk::{Error, now};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::product::Chosen;
use crate::stock;

/// So many different things.
pub const MOST_LINES: usize = 50;
/// So many of each.
pub const MOST_OF_ONE: i64 = 9_999;
/// Two who change the same cart at once take turns. Nobody has more hands than this.
const TRIES: usize = 8;

/// Where somebody is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Address {
    pub first_name: String,
    pub last_name: String,
    pub company: String,
    pub address_1: String,
    pub address_2: String,
    pub postcode: String,
    pub city: String,
    /// The code of the country.
    pub country: String,
    pub phone: String,
}

impl Address {
    /// Each part by its name, in the order that people write it.
    pub fn parts(&mut self) -> [(&'static str, &mut String); 9] {
        [
            ("first_name", &mut self.first_name),
            ("last_name", &mut self.last_name),
            ("company", &mut self.company),
            ("address_1", &mut self.address_1),
            ("address_2", &mut self.address_2),
            ("postcode", &mut self.postcode),
            ("city", &mut self.city),
            ("country", &mut self.country),
            ("phone", &mut self.phone),
        ]
    }

    pub fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name).trim().to_owned()
    }
}

/// What somebody has typed at the checkout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typed {
    pub email: String,
    pub billing: Address,
    /// Where it's sent, when that is another place.
    pub shipping: Option<Address>,
    /// The way of sending it.
    pub way: String,
    pub payment: String,
    pub note: String,
    pub agrees: bool,
}

/// What the next page says once: what is wrong with which field, and a sentence at the top.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub text: String,
    pub is_fine: bool,
    pub wrong: std::collections::BTreeMap<String, String>,
    /// It's about the checkout, and not about the cart.
    pub at_checkout: bool,
}

impl Said {
    /// What this page says: only what is about it, or a message would follow people from page to page.
    pub fn at(self, checkout: bool) -> Self {
        if self.at_checkout == checkout {
            self
        } else {
            Self::default()
        }
    }

    pub fn problem(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn fine(text: impl Into<String>) -> Self {
        Self {
            is_fine: true,
            ..Self::problem(text)
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Kept {
    typed: Option<String>,
    coupons: Option<String>,
    said: Option<String>,
    last_order: Option<String>,
    version: i64,
}

/// One line, as it was put there.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Item {
    pub id: String,
    /// What is sold, as in the table of the stock.
    pub item: String,
    /// The choices that the variation leaves open, as JSON.
    pub chosen: String,
    pub product: String,
    pub variation: Option<String>,
    pub name: Option<String>,
    pub quantity: i64,
}

impl Item {
    pub fn chosen(&self) -> Vec<Chosen> {
        serde_json::from_str(&self.chosen).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Cart {
    /// Of the visitor.
    pub key: String,
    /// It's one higher after each change.
    pub version: i64,
    is_there: bool,
    pub items: Vec<Item>,
    pub typed: Typed,
    pub coupons: Vec<String>,
    pub said: Said,
    /// The key of the last order that was made from it.
    pub last_order: Option<String>,
}

fn read<T: Default + serde::de::DeserializeOwned>(text: Option<&str>) -> T {
    text.and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

impl Cart {
    /// The one of this visitor, which is empty when they have none.
    pub fn of(key: Option<&str>) -> Result<Self, Error> {
        let Some(key) = key else {
            return Ok(Self::default());
        };
        let kept: Option<Kept> = table("carts").filter(col("key").is(key)).first()?;
        let Some(kept) = kept else {
            return Ok(Self {
                key: key.to_owned(),
                ..Self::default()
            });
        };
        let items = table("cart_items").filter(col("cart").is(key)).limit(200).get()?;
        Ok(Self {
            key: key.to_owned(),
            version: kept.version,
            is_there: true,
            items,
            typed: read(kept.typed.as_deref()),
            coupons: read(kept.coupons.as_deref()),
            said: read(kept.said.as_deref()),
            last_order: kept.last_order,
        })
    }

    /// How many things are in it.
    pub fn count(&self) -> i64 {
        self.items.iter().map(|item| item.quantity).sum()
    }

    /// The row of the cart as it's then, but only when nobody has changed the cart since it was read.
    pub fn write(&self, at: i64, more: impl Fn(Set) -> Set) -> Result<Changes, Error> {
        let (typed, coupons, said) = (
            serde_json::to_string(&self.typed)?,
            serde_json::to_string(&self.coupons)?,
            serde_json::to_string(&self.said)?,
        );
        let email = Some(self.typed.email.as_str()).filter(|email| !email.is_empty());
        let set = |row: Set| {
            let row = row.set("typed", typed.as_str()).set("coupons", coupons.as_str());
            let row = row.set("said", said.as_str()).set("email", email);
            more(row.set("version", self.version + 1).set("at", at))
        };
        Ok(if self.is_there {
            let row = table("carts").filter(col("key").is(self.key.as_str()));
            Changes::new()
                .update(row.filter(col("version").is(self.version)), set)
                .must_change(1)
        } else {
            Changes::new().insert("carts", |row| set(row.set("key", self.key.as_str())))
        })
    }

    /// The rows of one line of it.
    fn line(&self, id: &str) -> componentor_plugin_sdk::tables::Rows {
        table("cart_items")
            .filter(col("cart").is(self.key.as_str()))
            .filter(col("id").is_id(id))
    }

    /// Write so many of a line, or take it out.
    pub fn set(&self, changes: Changes, id: &str, quantity: i64) -> Changes {
        match quantity.clamp(0, MOST_OF_ONE) {
            0 => changes.delete(self.line(id)),
            some => changes.update(self.line(id), |row| row.set("quantity", some)),
        }
    }

    /// Put something in. When it's there already, there's more of it.
    pub fn add(&self, changes: Changes, wants: &Wants, quantity: i64) -> Changes {
        let item = wants.item();
        let same = |one: &&Item| one.item == item && one.chosen == wants.chosen;
        if let Some(there) = self.items.iter().find(same) {
            return self.set(changes, &there.id, there.quantity.saturating_add(quantity));
        }
        changes.insert("cart_items", |row| {
            row.set("cart", self.key.as_str())
                .set("item", item.as_str())
                .set("chosen", wants.chosen.as_str())
                .set("product", wants.product.as_str())
                .set("variation", wants.variation.as_deref())
                .set("name", wants.name.as_str())
                .set("quantity", quantity.clamp(1, MOST_OF_ONE))
        })
    }

    /// Read the cart, and do something with it. When somebody else has changed it meanwhile, both are done, one after the other.
    pub fn change<T>(key: &str, how: impl Fn(&mut Self) -> Result<(Changes, T), Error>) -> Result<T, Error> {
        let at = now()?;
        for _ in 0..TRIES {
            let mut cart = Self::of(Some(key))?;
            // What was said about the last thing isn't about this one.
            cart.said = Said::default();
            let (more, answer) = how(&mut cart)?;
            let mut changes = cart.write(at, |row| row)?;
            changes.0.extend(more.0);
            if matches!(changes.make()?, Made::All(_)) {
                return Ok(answer);
            }
        }
        Err(Error::new("the cart changed all the time"))
    }
}

/// Something that somebody wants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wants {
    pub product: String,
    pub variation: Option<String>,
    /// What the variation leaves open, as JSON.
    pub chosen: String,
    pub name: String,
}

impl Wants {
    fn item(&self) -> String {
        match &self.variation {
            Some(variation) => stock::item(&self.product, variation),
            None => self.product.clone(),
        }
    }
}

/// What a form or a program has sent of an address, by the names of its parts.
pub fn address(part: impl Fn(&str) -> Option<String>) -> Address {
    let mut address = Address::default();
    for (name, value) in address.parts() {
        let text = part(name).unwrap_or_default();
        *value = line(&text, 100);
    }
    address
}

/// One line of what somebody has typed, not longer than this.
pub fn line(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .map(|sign| if sign.is_control() { ' ' } else { sign })
        .collect();
    text.trim().chars().take(most).collect()
}

/// An address in a part of what a program has sent.
pub fn address_in(value: &Value) -> Address {
    address(|name| value.get(name)?.as_str().map(str::to_owned))
}
