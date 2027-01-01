//! Finding orders, and everything about one as programs read it. The dashboard, the API and the AI tools ask here.

use std::collections::BTreeMap;

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{By, Rows, col, table};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::cart::{Address, line};
use crate::clock::iso;
use crate::orders::{Order, OrderAddress, OrderItem};

/// What somebody looks for.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub status: Option<String>,
    /// The number of an order, an email address, or the beginning of a name.
    pub search: Option<String>,
    /// The code of a customer.
    pub customer: Option<String>,
}

/// So many orders are looked through for a name.
const MOST_OF_A_NAME: u32 = 200;

fn all() -> Rows {
    table("orders").filter(col("type").is("order"))
}

impl Wanted {
    /// The orders that it's about. `None` when there can't be any.
    fn rows(&self) -> Result<Option<Rows>, Error> {
        let mut rows = all();
        if let Some(status) = &self.status {
            rows = rows.filter(col("status").is(status.as_str()));
        }
        if let Some(customer) = &self.customer {
            rows = rows.filter(col("customer").is(customer.as_str()));
        }
        let search = line(self.search.as_deref().unwrap_or_default(), 200);
        if search.is_empty() {
            return Ok(Some(rows));
        }
        if let Ok(number) = search.trim_start_matches('#').parse::<i64>() {
            return Ok(Some(rows.filter(col("number").is(number))));
        }
        let of = |condition| {
            table("order_addresses")
                .filter(condition)
                .sort_down("id")
                .limit(MOST_OF_A_NAME)
        };
        let mut found: Vec<OrderAddress> = Vec::new();
        if search.contains('@') {
            found.extend(of(col("email").is(search.to_lowercase())).get::<OrderAddress>()?);
        } else {
            for column in ["last_name", "first_name", "company"] {
                found.extend(of(col(column).begins_with(search.as_str())).get::<OrderAddress>()?);
            }
        }
        let mut ids: Vec<String> = found.into_iter().map(|one| one.order).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.truncate(200);
        Ok((!ids.is_empty()).then(|| rows.filter(col("order").is_in(ids))))
    }

    /// Those on this page, the newest first, and how many there are in all.
    pub fn find(&self, skip: u32, most: u32) -> Result<(Vec<Order>, u64), Error> {
        let Some(rows) = self.rows()? else {
            return Ok((Vec::new(), 0));
        };
        let number = rows.count()?;
        let found = rows
            .sort_down("date_created")
            .sort_down("number")
            .skip(skip)
            .limit(most)
            .get()?;
        Ok((found, number))
    }
}

/// How many orders there are in each state.
pub fn numbers() -> Result<BTreeMap<String, u64>, Error> {
    let groups = all().groups(By::same("status"), &[])?;
    Ok(groups
        .into_iter()
        .filter_map(|one| Some((one.by.as_str()?.to_owned(), one.count)))
        .collect())
}

/// Everything in this table that belongs to these orders, however much it is.
fn of_orders<T: DeserializeOwned>(name: &str, column: &str, orders: &[Order], sort: &str) -> Result<Vec<T>, Error> {
    const AT_ONCE: u32 = 200;
    let ids: Vec<&str> = orders.iter().map(|order| order.order.as_str()).collect();
    let mut all = Vec::new();
    if ids.is_empty() {
        return Ok(all);
    }
    let rows = table(name).filter(col(column).is_in(ids)).sort(sort).limit(AT_ONCE);
    loop {
        let some: Vec<T> = rows.clone().skip(u32::try_from(all.len())?).get()?;
        let is_last = some.len() < AT_ONCE as usize;
        all.extend(some);
        if is_last {
            return Ok(all);
        }
    }
}

/// The names of those who have ordered, by the order.
pub fn names(orders: &[Order]) -> Result<BTreeMap<String, String>, Error> {
    let all: Vec<OrderAddress> = of_orders("order_addresses", "order", orders, "order")?;
    let billing = all.into_iter().filter(|one| one.kind == "billing");
    Ok(billing
        .map(|one| {
            let name = one.address().name();
            (
                one.order.clone(),
                if name.is_empty() {
                    one.email.clone().unwrap_or_default()
                } else {
                    name
                },
            )
        })
        .collect())
}

fn address(one: Option<&OrderAddress>) -> Map<String, Value> {
    let mut address = one.map(OrderAddress::address).unwrap_or_default();
    parts(&mut address)
}

pub fn parts(address: &mut Address) -> Map<String, Value> {
    let parts = address.parts().into_iter();
    parts
        .map(|(name, value)| (name.to_owned(), std::mem::take(value).into()))
        .collect()
}

/// These orders as programs read them. It asks as little for a hundred as for one.
pub fn written(orders: &[Order]) -> Result<Vec<Value>, Error> {
    let items: Vec<OrderItem> = of_orders("order_items", "order", orders, "position")?;
    let addresses: Vec<OrderAddress> = of_orders("order_addresses", "order", orders, "order")?;
    let refunds: Vec<Order> = of_orders("orders", "parent", orders, "date_created")?;
    Ok(orders
        .iter()
        .map(|order| {
            let items: Vec<_> = items.iter().filter(|one| one.order == order.order).collect();
            let place = |kind: &str| {
                addresses
                    .iter()
                    .find(|one| one.order == order.order && one.kind == kind)
            };
            one(order, &items, place("billing"), place("shipping"), &refunds)
        })
        .collect())
}

fn one(
    order: &Order,
    items: &[&OrderItem],
    billing: Option<&OrderAddress>,
    shipping: Option<&OrderAddress>,
    refunds: &[Order],
) -> Value {
    let money = order.money();
    let plain = |amount: i64| money.plain(amount);
    let of = |kind: &'static str| items.iter().filter(move |item| item.kind == kind);
    let lines = of("line_item").map(|item| {
        json!({
            "id": item.id, "name": item.name, "product_id": item.product, "variation_id": item.variation, "sku": item.sku,
            "quantity": item.quantity, "options": item.options, "subtotal": plain(item.subtotal),
            "subtotal_tax": plain(item.subtotal_tax), "total": plain(item.total), "total_tax": plain(item.total_tax),
        })
    });
    let ways = of("shipping").map(|item| {
        json!({ "id": item.id, "method_title": item.name, "total": plain(item.total), "total_tax": plain(item.total_tax) })
    });
    let coupons = of("coupon").map(|item| {
        json!({ "id": item.id, "code": item.name, "discount": plain(item.total), "discount_tax": plain(item.total_tax) })
    });
    let taxes = of("tax").map(|item| json!({ "id": item.id, "label": item.name, "tax_total": plain(item.total_tax) }));
    let refunds = refunds
        .iter()
        .filter(|one| one.parent.as_deref() == Some(&order.order))
        .map(refund);
    let mut bill = address(billing);
    bill.insert(
        "email".into(),
        billing.and_then(|one| one.email.clone()).unwrap_or_default().into(),
    );
    json!({
        "id": order.order, "number": order.number.unwrap_or_default().to_string(), "status": order.status,
        "currency": order.currency, "language": order.language, "prices_include_tax": order.prices_include_tax,
        "date_created": iso(order.date_created), "date_paid": order.date_paid.map(iso),
        "date_completed": order.date_completed.map(iso), "discount_total": plain(order.discount_total),
        "shipping_total": plain(order.shipping_total), "total": plain(order.total), "total_tax": plain(order.total_tax),
        "refunded_total": plain(order.refunded), "customer_id": order.customer, "payment_method": order.payment_method,
        "payment_method_title": order.payment_method_title, "transaction_id": order.transaction_id,
        "customer_note": billing.and_then(|one| one.note.clone()).unwrap_or_default(), "created_via": order.created_via,
        "billing": bill, "shipping": shipping.map(|one| address(Some(one))), "line_items": lines.collect::<Vec<_>>(),
        "shipping_lines": ways.collect::<Vec<_>>(), "coupon_lines": coupons.collect::<Vec<_>>(),
        "tax_lines": taxes.collect::<Vec<_>>(), "refunds": refunds.collect::<Vec<_>>(),
    })
}

/// Money that went back, or is on its way.
pub fn refund(refund: &Order) -> Value {
    let money = refund.money();
    json!({
        "id": refund.order, "status": refund.status, "amount": money.plain(refund.total), "tax": money.plain(refund.total_tax),
        "reason": refund.reason, "date_created": iso(refund.date_created), "transaction_id": refund.transaction_id,
    })
}
