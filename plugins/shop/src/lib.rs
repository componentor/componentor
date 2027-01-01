//! The shop plugin (record 0019). `../plugin.json` goes with it, and its elements are in `../elements`.
//!
//! A product is an entry like all others, so it has drafts, history, languages and a page of its own. When it goes live, the shop
//! keeps what it needs in tables of its own ([`product`]), and everything that visitors see comes from there. How many there are
//! is only in a table ([`stock`]).
//!
//! What somebody wants to buy is in a [`cart`], and [`basket`] finds out what it costs now. An order is made out of it in one step
//! ([`orders`]), and nothing else can take the last thing meanwhile. The money goes through plugins of their own ([`paying`]).

mod admin;
mod api;
mod attributes;
mod basket;
mod cart;
mod carts;
mod checkout;
mod clock;
mod coupons;
mod deciding;
mod desk;
mod elements;
mod given;
mod home;
mod letters;
mod money;
mod orders;
mod pages;
mod panel;
mod paying;
mod places;
mod product;
mod receipt;
mod register;
mod rules;
mod shown;
mod stock;
mod sums;
mod tools;
mod window;
mod words;
mod writing;

use componentor_plugin_sdk::offers::Told;
use componentor_plugin_sdk::times::Due;
use componentor_plugin_sdk::{Error, plugin};
use serde_json::{Value, json};

/// A way to pay says what became of a payment.
fn paid(told: Told) -> Result<Value, Error> {
    let news: paying::News = serde_json::from_value(told.about)?;
    Ok(json!({ "counts": orders::heard(&told.by, &news)? }))
}

/// Every few minutes.
fn tidy(_: Due) -> Result<Value, Error> {
    orders::tidy()?;
    Ok(Value::Null)
}

plugin! {
    "keep_product" => product::keep,
    "keep_attribute" => attributes::keep,
    "stock" => panel::show,
    "save_stock" => panel::save,
    "make_variations" => panel::make,
    "price_variations" => panel::price,
    "home" => home::show,
    "price" => elements::price,
    "in_stock" => elements::in_stock,
    "choices" => elements::choices,
    "facts" => elements::facts,
    "buy" => elements::buy,
    "read_products" => api::read,
    "change_products" => api::change,
    "find_products" => tools::find,
    "get_product" => tools::get,
    "save_product" => tools::save,
    "set_stock" => tools::set_stock,
    "add_to_cart" => carts::add_to_cart,
    "change_cart" => carts::change_cart,
    "cart" => carts::cart,
    "small_cart" => carts::small_cart,
    "order" => checkout::order,
    "checkout" => checkout::checkout,
    "pay" => receipt::pay,
    "show_order" => receipt::show_order,
    "paid" => paid,
    "tidy" => tidy,
    "orders" => desk::orders::show,
    "turn_order" => desk::orders::turn,
    "turn_orders" => desk::orders::turn_many,
    "pay_back" => desk::orders::pay_back,
    "add_note" => desk::orders::note,
    "customers" => desk::customers::show,
    "coupons" => desk::rules::coupons,
    "save_coupon" => desk::rules::save_coupon,
    "delete_coupon" => desk::rules::delete_coupon,
    "shipping" => desk::rules::shipping,
    "save_zone" => desk::rules::save_zone,
    "delete_zone" => desk::rules::delete_zone,
    "save_method" => desk::rules::save_method,
    "delete_method" => desk::rules::delete_method,
    "taxes" => desk::rules::taxes,
    "usual_taxes" => desk::rules::usual_taxes,
    "save_tax" => desk::rules::save_tax,
    "delete_tax" => desk::rules::delete_tax,
    "payments" => desk::rules::payments,
    "save_payment" => desk::rules::save_payment,
    "turn_payment" => desk::rules::turn_payment,
    "read_cart" => window::read,
    "write_cart" => window::write,
    "read_orders" => admin::read_orders,
    "change_orders" => admin::change_orders,
    "read_people" => admin::read_people,
    "read_rules" => admin::read_rules,
    "change_rules" => admin::change_rules,
    "find_orders" => tools::find_orders,
    "get_order" => tools::get_order,
    "update_order" => tools::update_order,
}

#[cfg(test)]
mod tests;
