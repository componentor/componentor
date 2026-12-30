//! Tools of plugins for the AI that people have connected (record 0018, Decision 42). Each is off until an administrator turns
//! it on. The MCP server offers and calls them (`mcp/plugins.rs`).

use std::collections::{BTreeMap, BTreeSet};

use componentor_plugin_package::{Manifest, Tool};
use laravel::db::{col, values};

use super::store;

/// The tools that are on, by plugin and name, each with whether it changed something when it was turned on.
pub type On = BTreeMap<String, BTreeMap<String, bool>>;

/// # Errors
///
/// Fails when the database does.
pub async fn all_on() -> laravel::Result<On> {
    let all: Vec<(String, Option<String>)> = store::all_installed()
        .use_write_connection()
        .filter(col("ai_tools").is_not_null())
        .select(["slug", "ai_tools"])
        .get()
        .await?;
    let read = |text: Option<String>| serde_json::from_str(&text?).ok();
    Ok(all
        .into_iter()
        .filter_map(|(slug, on)| Some((slug, read(on)?)))
        .collect())
}

/// Whether an AI may use a tool. One that changes something since an update must be turned on again.
#[must_use]
pub fn is_on(on: &On, slug: &str, name: &str, tool: &Tool) -> bool {
    let changed = on.get(slug).and_then(|on| on.get(name));
    changed.is_some_and(|changed| *changed || !tool.changes)
}

/// Turn on these, and no others.
///
/// # Errors
///
/// Fails when the database does.
pub async fn turn_on(manifest: &Manifest, chosen: &BTreeSet<String>) -> laravel::Result<()> {
    let on: BTreeMap<_, _> = manifest
        .tools
        .iter()
        .filter(|(name, _)| chosen.contains(*name))
        .map(|(name, tool)| (name, tool.changes))
        .collect();
    let on = if on.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&on)?)
    };
    store::all_installed()
        .filter(col("slug").eq(&manifest.slug))
        .update(values! { ai_tools: on })
        .await?;
    Ok(())
}

/// Somebody else makes the plugin now.
pub(super) async fn turn_all_off(slug: &str) -> laravel::Result<()> {
    store::all_installed()
        .filter(col("slug").eq(slug))
        .update(values! { ai_tools: None::<String> })
        .await?;
    Ok(())
}
