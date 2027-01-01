//! Coupons: what each takes off, and when it can be used.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{Changes, col, table};
use serde::Deserialize;

use crate::money::Currency;
use crate::sums::{Cut, Off};
use crate::words::Words;

/// So many at once.
pub const MOST: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Coupon {
    pub id: String,
    pub code: String,
    pub description: Option<String>,
    /// `percent`, `fixed_cart` or `fixed_product`.
    pub discount_type: String,
    /// In the smallest unit of the currency, or in thousandths of a percent.
    pub amount: i64,
    pub date_expires: Option<i64>,
    pub minimum_amount: Option<i64>,
    pub maximum_amount: Option<i64>,
    pub usage_limit: Option<i64>,
    pub usage_count: i64,
    pub individual_use: Option<bool>,
    pub exclude_sale_items: Option<bool>,
    pub free_shipping: Option<bool>,
}

/// As it's kept, however somebody types it.
pub fn code(text: &str) -> String {
    crate::cart::line(text, 60).to_lowercase()
}

impl Coupon {
    pub fn find(code: &str) -> Result<Option<Self>, Error> {
        if code.is_empty() {
            return Ok(None);
        }
        table("coupons").filter(col("code").is(code)).first()
    }

    /// Those with these codes, in their order.
    pub fn all(codes: &[String]) -> Result<Vec<Option<Self>>, Error> {
        if codes.is_empty() {
            return Ok(Vec::new());
        }
        let found: Vec<Self> = table("coupons").filter(col("code").is_in(codes.to_vec())).get()?;
        let one = |code: &String| found.iter().find(|one| one.code == *code).cloned();
        Ok(codes.iter().map(one).collect())
    }

    pub const fn cut(&self) -> Cut {
        Cut {
            off: match self.discount_type.as_bytes() {
                b"percent" => Off::Percent(self.amount),
                b"fixed_product" => Off::Each(self.amount),
                _ => Off::Cart(self.amount),
            },
            not_on_sale: matches!(self.exclude_sale_items, Some(true)),
        }
    }

    /// Why it can't be used now for a cart that comes to this much. `others` is how many other coupons there are.
    pub fn problem(
        &self,
        now: i64,
        subtotal: i64,
        others: usize,
        currency: &Currency,
        language: &str,
    ) -> Option<String> {
        let words = Words::of(language);
        let is_over = self.date_expires.is_some_and(|end| end <= now);
        if is_over || self.usage_limit.is_some_and(|most| self.usage_count >= most) {
            return Some(
                words
                    .pick(
                        "This coupon can’t be used any more.",
                        "Denne kupongen kan ikke brukes lenger.",
                    )
                    .to_owned(),
            );
        }
        if let Some(least) = self.minimum_amount.filter(|least| subtotal < *least) {
            let begin = words.pick(
                "This coupon is for orders from ",
                "Denne kupongen gjelder for ordrer fra ",
            );
            return Some(format!("{begin}{}.", currency.written(least, language)));
        }
        if let Some(most) = self.maximum_amount.filter(|most| subtotal > *most) {
            let begin = words.pick(
                "This coupon is for orders up to ",
                "Denne kupongen gjelder for ordrer opp til ",
            );
            return Some(format!("{begin}{}.", currency.written(most, language)));
        }
        if self.individual_use == Some(true) && others > 0 {
            let text = words.pick(
                "This coupon can’t be used together with others.",
                "Denne kupongen kan ikke brukes sammen med andre.",
            );
            return Some(text.to_owned());
        }
        None
    }

    /// Count that it's used, unless somebody else has just used it the last time.
    pub fn used(&self, changes: Changes) -> Changes {
        let mut row = table("coupons").filter(col("code").is(self.code.as_str()));
        if let Some(most) = self.usage_limit {
            row = row.filter(col("usage_count").less_than(most));
        }
        changes.update(row, |row| row.add("usage_count", 1)).must_change(1)
    }
}

/// These weren't used after all.
pub fn given_back(changes: Changes, codes: &[String]) -> Changes {
    codes.iter().fold(changes, |changes, code| {
        let row = table("coupons").filter(col("code").is(code.as_str()));
        changes.update(row.filter(col("usage_count").more_than(0)), |row| {
            row.add("usage_count", -1)
        })
    })
}
