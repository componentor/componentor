//! Hooks of the plugin's own, that other plugins answer. A shop asks which ways there are to pay, and each way is a plugin.
//!
//! The one that asks says it in its `plugin.json`:
//!
//! ```json
//! "offers": {
//!   "payment_methods": { "name": { "en": "Ways to pay", "nb": "Betalingsmåter" } }
//! }
//! ```
//!
//! And the one that answers in its own, with the name of the other plugin before the colon:
//!
//! ```json
//! "hooks": { "shop:payment_methods": { "function": "methods" } },
//! "functions": { "methods": { "example": { "country": "NO" } } }
//! ```
//!
//! ```no_run
//! use componentor_plugin_sdk::offers;
//! use serde_json::json;
//!
//! # fn pay() -> Result<(), componentor_plugin_sdk::Error> {
//! for one in offers::ask_all("payment_methods", &json!({ "country": "NO" }))? {
//!     match one.said {
//!         Ok(methods) => { /* the answer of the plugin one.plugin */ }
//!         Err(why) => { /* it has failed. The site has written down why */ }
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! - **Others see only what you give them.** They can't read your tables, and they have only their own permissions.
//! - **All of them are asked at once,** within the time that your own function has. The answers come in the order that the site's
//!   owner sees.
//! - **Whoever is asked can't ask others in turn,** and can't write entries. So nothing goes in a ring.
//! - **Check what they answer,** as with everything from outside. When you want to change the form, offer a new hook.

//!
//! It also goes the other way. A plugin can hear something from others, such as that somebody has paid:
//!
//! ```json
//! "hears": {
//!   "payment": { "name": { "en": "What became of a payment", "nb": "Hvordan det gikk med en betaling" }, "function": "paid" }
//! }
//! ```
//!
//! The others say in their `plugin.json` that they tell it that, and whoever approves them sees it: `"tells": ["shop:payment"]`.
//! Then they can [tell] it, and the function gets [`Told`].

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Error, ask};

/// What one plugin says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answered {
    /// The name of the plugin in addresses.
    pub plugin: String,
    /// Its name as people know it, in English.
    pub name: String,
    /// Its answer, or that it has failed. A sentence that it says itself is for people.
    pub said: Result<Value, String>,
}

/// Ask every plugin that answers this hook.
///
/// # Errors
///
/// When `plugin.json` offers no such hook, or another plugin has asked for this.
pub fn ask_all(hook: &str, about: &impl Serialize) -> Result<Vec<Answered>, Error> {
    ask(&json!({ "ask": "others", "hook": hook, "about": about, "only": null }))
}

/// Ask only this plugin, such as the one that somebody has chosen to pay with. `None` when it isn't there or doesn't answer the
/// hook.
///
/// # Errors
///
/// As [`ask_all`].
pub fn ask_one(hook: &str, plugin: &str, about: &impl Serialize) -> Result<Option<Answered>, Error> {
    let all: Vec<Answered> = ask(&json!({ "ask": "others", "hook": hook, "about": about, "only": plugin }))?;
    Ok(all.into_iter().next())
}

/// What the function in `hears` gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Told<About = Value> {
    /// The plugin that tells it. The site says this, so it's always right.
    pub by: String,
    pub about: About,
}

/// Tell another plugin something that it hears. `what` is as in `tells`, such as `shop:payment`. `None` when that plugin isn't
/// there, is turned off or hears no such thing.
///
/// # Errors
///
/// When it isn't in `tells`, another plugin has asked for this, or somebody only looks at something.
pub fn tell(what: &str, about: &impl Serialize) -> Result<Option<Answered>, Error> {
    ask(&json!({ "ask": "tell", "what": what, "about": about }))
}
