//! Where the site asks its plugins (record 0018, Decisions 11 to 17). What each hook gets and answers is in
//! [`componentor_plugin_sdk::hooks`], and `docs/api/hooks.md` is made from that.
//!
//! | Module | What it does |
//! |---|---|
//! | `filters` | lets plugins change what visitors get |
//! | `checks` | asks them before something is written |
//! | `actions` | tells them what has happened, from the change stream |
//!
//! No plugin is asked while the database is held.

pub mod actions;
mod checks;
mod filters;

use std::collections::BTreeMap;
use std::sync::Arc;

use componentor_plugin_package::Hook;

pub(crate) use checks::objections;
pub(super) use checks::short;
pub use filters::Filters;

use super::set::Ready;
use crate::http::handlers::visitors::entry_for_plugins as entry;

/// One plugin at a hook.
#[derive(Debug, Clone)]
pub struct Handler {
    pub plugin: Arc<Ready>,
    pub function: String,
    pub order: i32,
}

/// Who is at each hook, in order: by number, and then by name (Decision 16).
pub(super) fn in_order<'a>(plugins: impl Iterator<Item = &'a Arc<Ready>>) -> BTreeMap<Hook, Vec<Handler>> {
    let mut all: BTreeMap<_, Vec<Handler>> = BTreeMap::new();
    for plugin in plugins {
        for (name, hooked) in &plugin.entry.hooks {
            // One that a newer version knew is nowhere in this one.
            let Some(hook) = Hook::find(name) else { continue };
            all.entry(hook).or_default().push(Handler {
                plugin: Arc::clone(plugin),
                function: hooked.function.clone(),
                order: hooked.order,
            });
        }
    }
    for handlers in all.values_mut() {
        handlers.sort_by(|a, b| (a.order, &a.plugin.entry.slug).cmp(&(b.order, &b.plugin.entry.slug)));
    }
    all
}
