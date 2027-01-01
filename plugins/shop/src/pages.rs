//! Where the pages of the shop are: its own, or the ones that the owner has made for it.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::settings::{Settings, pages};

/// An address on the site, as the owner has typed it.
fn own<'a>(settings: &'a Settings, key: &str) -> Option<&'a str> {
    let address = settings.get(key)?.trim();
    (address.starts_with('/') && !address.starts_with("//")).then_some(address)
}

pub fn cart(settings: &Settings, language: &str) -> String {
    own(settings, "cart_page").map_or_else(|| format!("/p/shop/cart?language={language}"), str::to_owned)
}

pub fn checkout(settings: &Settings, language: &str) -> String {
    own(settings, "checkout_page").map_or_else(|| format!("/p/shop/checkout?language={language}"), str::to_owned)
}

/// The pages about what people agree to when they order. The owner writes and chooses them, and those that visitors can't open
/// aren't there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// The terms of sale. When there are any, people agree to them before they order.
    pub terms: Option<String>,
    /// About returns and the right to cancel.
    pub returns: Option<String>,
}

impl Rules {
    pub fn read(language: &str) -> Result<Self, Error> {
        let mut pages = pages(language)?;
        Ok(Self {
            terms: pages.remove("terms_page"),
            returns: pages.remove("returns_page"),
        })
    }

    /// Whether the owner has chosen both.
    pub const fn are_there(&self) -> bool {
        self.terms.is_some() && self.returns.is_some()
    }
}
