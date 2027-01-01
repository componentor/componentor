//! What is in a [cart](crate::cart) now: each thing with its price and whether there is any, the ways of sending it, and what all of it
//! comes to. Everything is read from what the shop has at this moment, so a price that has changed is the new one here.

use std::collections::BTreeSet;

use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{col, table};
use componentor_plugin_sdk::{Error, now};
use serde::Deserialize;

use crate::attributes::{Attribute, Dictionary};
use crate::cart::{Cart, Item, MOST_OF_ONE};
use crate::coupons::Coupon;
use crate::money::Currency;
use crate::product::{Chosen, Product, Variation, name_of};
use crate::rules::{Rates, Way};
use crate::stock::{Status, Stock, usually_low};
use crate::sums::{self, Sums, Thing};
use crate::words::Words;

/// Something in the cart.
#[derive(Debug, Clone)]
pub struct Line {
    pub item: Item,
    /// `None` when it isn't for sale any more. Then it costs nothing, and nobody can order before it's taken out.
    pub product: Option<Product>,
    pub variation: Option<Variation>,
    pub name: String,
    /// What was chosen, each with the name of the attribute, in the language of the visitor.
    pub options: Vec<Chosen>,
    pub price: i64,
    pub is_on_sale: bool,
    /// The row in the table of the stock, when it's counted.
    pub counted: Option<String>,
    /// Whether it can be sold when there are none.
    pub can_wait: bool,
    /// More than this can't be bought.
    pub most: i64,
    pub status: Status,
}

impl Line {
    /// Whether it can be ordered as it is.
    pub const fn is_fine(&self) -> bool {
        self.product.is_some() && self.item.quantity <= self.most
    }

    pub fn sku(&self) -> Option<&str> {
        let own = self.variation.as_ref().and_then(|one| one.sku.as_deref());
        own.or_else(|| self.product.as_ref()?.sku.as_deref())
    }

    /// The picture of what was chosen, or else of the product.
    pub fn picture(&self) -> Option<&str> {
        let own = self.variation.as_ref().and_then(|one| one.picture.as_deref());
        own.or_else(|| self.product.as_ref()?.picture.as_deref())
    }

    pub fn options_text(&self) -> String {
        let all = self.options.iter().filter_map(|Chosen(name, option)| {
            let option = option.as_deref()?;
            Some(format!("{name}: {option}"))
        });
        all.collect::<Vec<_>>().join(", ")
    }

    fn needs_shipping(&self) -> bool {
        self.product
            .as_ref()
            .is_some_and(|product| product.r#virtual != Some(true))
    }
}

/// The cart with everything about it.
#[derive(Debug, Clone)]
pub struct Basket {
    pub cart: Cart,
    pub settings: Settings,
    pub currency: Currency,
    pub language: String,
    pub now: i64,
    pub lines: Vec<Line>,
    /// Those that count, in the order of `sums.cuts`.
    pub coupons: Vec<Coupon>,
    /// Those that don't, and why.
    pub no_coupons: Vec<(String, String)>,
    pub needs_shipping: bool,
    pub ways: Vec<Way>,
    /// The one that was chosen, or the first.
    pub way: Option<Way>,
    pub sums: Sums,
}

/// What a product can be sold as, whatever somebody has chosen of what the variation leaves open.
#[derive(Debug, Clone, PartialEq)]
pub struct Kind {
    pub variation: Variation,
    /// Every option, also those that the variation leaves open.
    pub options: Vec<Chosen>,
    /// Only those, as JSON.
    pub chosen: String,
}

/// So many choices at most for one product. Nobody looks through more.
const MOST_KINDS: usize = 200;

/// Everything that somebody can choose between. A variation for any color is there once for each color.
pub fn kinds(product: &Product, variations: &[Variation]) -> Vec<Kind> {
    let attributes = product.attributes();
    let mut all = Vec::new();
    for variation in variations {
        if variation.hidden == Some(true) || variation.regular_price.is_none() {
            continue;
        }
        let mut found: Vec<(Vec<Chosen>, Vec<Chosen>)> = vec![Default::default()];
        for Chosen(name, option) in variation.chosen() {
            let open = option.is_none();
            let options = match option {
                Some(option) => vec![option],
                None => {
                    let of = attributes.iter().find(|one| one.name == name);
                    of.map(|one| one.options.clone()).unwrap_or_default()
                }
            };
            let mut more = Vec::new();
            for (every, chosen) in &found {
                for option in options.iter().take(MOST_KINDS) {
                    let one = Chosen(name.clone(), Some(option.clone()));
                    let (mut every, mut chosen) = (every.clone(), chosen.clone());
                    every.push(one.clone());
                    if open {
                        chosen.push(one);
                    }
                    more.push((every, chosen));
                }
            }
            more.truncate(MOST_KINDS);
            found = more;
        }
        for (options, chosen) in found {
            // Another variation can be exactly this one, and then that is meant.
            let has_own = chosen.is_empty()
                || !variations.iter().any(|one| {
                    one.variation != variation.variation && one.chosen().iter().all(|one| options.contains(one))
                });
            if let (true, Ok(chosen)) = (has_own, serde_json::to_string(&chosen)) {
                all.push(Kind {
                    variation: variation.clone(),
                    options,
                    chosen,
                });
            }
        }
    }
    all.truncate(MOST_KINDS);
    // What doesn't fit in its column can't be bought. Nobody writes so much.
    all.retain(|one| one.chosen.chars().count() <= 255);
    all
}

/// What the products in a cart are called in this language, by the id of the product.
fn titles(products: &BTreeSet<&str>, language: &str) -> Result<Vec<(String, String)>, Error> {
    #[derive(Deserialize)]
    struct Page {
        product: String,
        title: Option<String>,
    }
    let ids: Vec<&str> = products.iter().copied().collect();
    let pages = table("product_pages")
        .filter(col("product").is_in(ids))
        .filter(col("language").is(language));
    let pages: Vec<Page> = pages.limit(200).get()?;
    let all = pages.into_iter().filter_map(|page| Some((page.product, page.title?)));
    Ok(all.collect())
}

/// Find out about the things in a cart. It asks as much for fifty as for one.
fn lines(items: &[Item], currency: &Currency, low: i64, now: i64, language: &str) -> Result<Vec<Line>, Error> {
    let ids: BTreeSet<&str> = items.iter().map(|item| item.product.as_str()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let every: Vec<&str> = ids.iter().copied().collect();
    let products: Vec<Product> = table("products").filter(col("product").is_in(every)).limit(200).get()?;
    let wanted: BTreeSet<&str> = items.iter().filter_map(|item| item.variation.as_deref()).collect();
    let wanted: Vec<&str> = wanted.into_iter().collect();
    let variations: Vec<Variation> = if wanted.is_empty() {
        Vec::new()
    } else {
        table("variations")
            .filter(col("variation").is_in(wanted))
            .limit(200)
            .get()?
    };
    let stock = Stock::of_items(
        items
            .iter()
            .flat_map(|item| [item.item.as_str(), item.product.as_str()]),
    )?;
    let attributes: Vec<Attribute> = products.iter().flat_map(Product::attributes).collect();
    let dictionary = Dictionary::read(language, &attributes)?;
    let titles = titles(&ids, language)?;
    let words = Words::of(language);
    let mut all = Vec::new();
    for item in items {
        let mut line = Line {
            item: item.clone(),
            product: None,
            variation: None,
            name: item.name.clone().unwrap_or_default(),
            options: item.chosen(),
            price: 0,
            is_on_sale: false,
            counted: None,
            can_wait: false,
            most: 0,
            status: Status::Out,
        };
        let product = products.iter().find(|one| one.product == item.product);
        let variation = item.variation.as_ref().map(|id| {
            let mut all = variations.iter();
            all.find(|one| one.product == item.product && one.variation == *id)
        });
        // One without variations now, or with them now, isn't what somebody has put there.
        let is_right = |product: &&Product| match variation {
            None => product.kind == "simple",
            Some(variation) => product.kind == "variable" && variation.is_some(),
        };
        let Some(product) = product.filter(is_right) else {
            all.push(line);
            continue;
        };
        let attributes = product.attributes();
        let translated = dictionary.of(&attributes);
        if let Some(title) = titles.iter().find(|(id, _)| *id == item.product) {
            line.name.clone_from(&title.1);
        }
        let variation = variation.flatten();
        let mut cost = product.cost();
        if let Some(variation) = variation {
            let chosen = item.chosen();
            let options: Vec<Chosen> = variation
                .chosen()
                .into_iter()
                .map(|Chosen(name, option)| {
                    let theirs = chosen.iter().find(|one| one.0 == name).and_then(|one| one.1.clone());
                    let of = attributes.iter().find(|one| one.name == name);
                    let is_one = |option: &String| of.is_some_and(|of| of.options.contains(option));
                    Chosen(name, option.or_else(|| theirs.filter(is_one)))
                })
                .collect();
            if options.iter().any(|one| one.1.is_none()) || variation.hidden == Some(true) {
                line.name = format!("{}: {}", line.name, name_of(&item.chosen(), words));
                all.push(line);
                continue;
            }
            line.options = translated.chosen(options);
            cost = variation.cost();
        }
        let Some(price) = cost.now(now) else {
            all.push(line);
            continue;
        };
        let state = stock.state(product, variation, low);
        let own = variation.is_some_and(|one| one.manage_stock == Some(true));
        let is_sold_out = variation.is_some_and(|one| one.sold_out == Some(true));
        line.counted = match state.left {
            Some(_) if own => Some(item.item.clone()),
            Some(_) => Some(item.product.clone()),
            None => None,
        };
        line.can_wait = matches!(product.backorders.as_deref(), Some("yes" | "notify")) && !is_sold_out;
        line.most = match (state.status, state.left) {
            (Status::Out, _) => 0,
            (_, Some(left)) if !line.can_wait => left.clamp(0, MOST_OF_ONE),
            _ => MOST_OF_ONE,
        };
        if product.sold_individually == Some(true) {
            line.most = line.most.min(1);
        }
        line.price = currency.from(price, &Currency(product.currency.clone()));
        line.is_on_sale = cost.is_on_sale(now);
        line.status = state.status;
        line.variation = variation.cloned();
        line.product = Some(product.clone());
        all.push(line);
    }
    // Two lines of the same can share what is left, such as two colors that are counted together.
    let mut taken: Vec<(String, i64)> = Vec::new();
    for line in all.iter_mut().filter(|line| !line.can_wait) {
        let Some(counted) = &line.counted else { continue };
        match taken.iter_mut().find(|(one, _)| one == counted) {
            Some((_, before)) => {
                line.most = line.most.saturating_sub(*before).max(0);
                *before += line.item.quantity;
            }
            None => taken.push((counted.clone(), line.item.quantity)),
        }
    }
    Ok(all)
}

impl Basket {
    pub fn of(cart: Cart, language: &str) -> Result<Self, Error> {
        let (settings, now) = (Settings::read()?, now()?);
        let currency = Currency::of(&settings);
        let lines = lines(&cart.items, &currency, usually_low(&settings), now, language)?;
        let needs_shipping = lines.iter().any(Line::needs_shipping);
        let home = settings.get("country").unwrap_or("NO");
        let place = cart.typed.shipping.as_ref().filter(|_| needs_shipping);
        let country = place.unwrap_or(&cart.typed.billing).country.as_str();
        let country = if country.is_empty() { home } else { country }.to_owned();
        let rates = Rates::of(&settings, &country)?;
        let things: Vec<Thing> = lines
            .iter()
            .map(|line| Thing {
                price: line.price,
                quantity: line.item.quantity,
                rate: line.product.as_ref().map_or(0, |product| rates.of_product(product)),
                is_on_sale: line.is_on_sale,
            })
            .collect();
        let includes = settings.is_on("prices_include_tax");
        let whole = sums::sums(&things, &[], None, includes).subtotal.written(includes);
        let (mut coupons, mut no_coupons) = (Vec::new(), Vec::new());
        for (code, coupon) in cart.coupons.iter().zip(Coupon::all(&cart.coupons)?) {
            let words = Words::of(language);
            let problem = match &coupon {
                Some(coupon) => coupon.problem(now, whole, cart.coupons.len() - 1, &currency, language),
                None => Some(
                    words
                        .pick("There is no such coupon.", "Det finnes ingen slik kupong.")
                        .to_owned(),
                ),
            };
            match (coupon, problem) {
                (Some(coupon), None) => coupons.push(coupon),
                (_, why) => no_coupons.push((code.clone(), why.unwrap_or_default())),
            }
        }
        let cuts: Vec<_> = coupons.iter().map(Coupon::cut).collect();
        let less = sums::sums(&things, &cuts, None, includes);
        let after = less.subtotal.written(includes) - less.discount.written(includes);
        let is_free = coupons.iter().any(|coupon| coupon.free_shipping == Some(true));
        let ways = if needs_shipping {
            Way::of(&country, after, is_free)?
        } else {
            Vec::new()
        };
        let way = ways
            .iter()
            .find(|way| way.id == cart.typed.way)
            .or_else(|| ways.first())
            .cloned();
        let of = lines.iter().filter(|line| line.needs_shipping());
        let rate =
            rates.of_shipping(of.filter_map(|line| Some((line.product.as_ref()?, line.price * line.item.quantity))));
        let sums = sums::sums(&things, &cuts, way.as_ref().map(|way| (way.cost, rate)), includes);
        Ok(Self {
            cart,
            currency,
            language: language.to_owned(),
            now,
            lines,
            coupons,
            no_coupons,
            needs_shipping,
            ways,
            way,
            sums,
            settings,
        })
    }

    pub fn written(&self, amount: i64) -> String {
        self.currency.written(amount, &self.language)
    }

    /// Whether everything in it can be ordered.
    pub fn is_fine(&self) -> bool {
        !self.lines.is_empty() && self.lines.iter().all(Line::is_fine) && self.no_coupons.is_empty()
    }
}
