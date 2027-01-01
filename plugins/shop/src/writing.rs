//! Writes what programs and AI tools send. All of it goes through the site, which checks it and keeps it in the history.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::entries::{New, Written, edit, of};
use serde_json::json;

use crate::given::Given;
use crate::product::{is_on, kind, rows, text};
use crate::stock::{self, Counter};
use crate::words::Words;

pub const LIVE: &str = "publish";
const DRAFT: &str = "draft";
const TRASH: &str = "trash";

/// How far it came.
pub enum Done {
    All(Written),
    /// It's written, but it isn't live, and this is why.
    Draft(Written, String),
    /// Nothing is changed: whoever asks may not say how many there are.
    MayNotCount,
}

/// A new entry. It goes live when that is what the status says.
pub fn create(ty: &str, given: Given, status: &str) -> Result<Done, Error> {
    let new = New {
        title: given.name.clone().unwrap_or_default(),
        slug: given.slug.clone(),
        parent: given.parent.clone(),
        language: given.language.clone(),
        fields: Given {
            fields: given.fields,
            ..Given::default()
        }
        .into_map(),
    };
    let made = of(ty).create(new)?;
    if let Some(quantity) = given.quantity {
        let Some(counter) = Counter::of(&made)? else {
            return Ok(Done::MayNotCount);
        };
        counter.write_all(quantity)?;
    }
    finish(ty, made, given.status.as_deref().unwrap_or(status), false)
}

/// Change what is mentioned, and nothing else. What was live, with nothing waiting in its draft, is live again with the change.
/// When something else waits there, it isn't for a program to decide that it goes live, unless it says so. For an AI it's never
/// decided here (`is_ai`): it stays a draft that a person looks at.
pub fn change(ty: &str, written: Written, given: Given, is_ai: bool) -> Result<Done, Error> {
    if given.status.as_deref() == Some(TRASH) {
        return of(ty).trash(&written.id).map(Done::All);
    }
    // Before anything is written, so that it's all or nothing.
    let count = match given.quantity {
        Some(quantity) => match Counter::of(&written)? {
            Some(counter) => Some((counter, quantity)),
            None => return Ok(Done::MayNotCount),
        },
        None => None,
    };
    let was_live = !is_ai && written.status == LIVE && !written.has_changes;
    let mut edits: Vec<_> = given.name.iter().map(|name| edit::title(name)).collect();
    edits.extend(given.slug.iter().map(|slug| json!({ "do": "set_slug", "slug": slug })));
    edits.extend(
        given
            .parent
            .iter()
            .map(|parent| json!({ "do": "set_parent", "parent": parent })),
    );
    edits.extend(given.fields.into_iter().map(|(name, value)| edit::field(name, value)));
    let is_edited = !edits.is_empty();
    let written = if is_edited {
        of(ty).edit(&written, edits)?
    } else {
        written
    };
    if let Some((counter, quantity)) = count {
        counter.write_all(quantity)?;
    }
    match given.status.as_deref() {
        Some(status) => finish(ty, written, status, true),
        None if was_live && is_edited => finish(ty, written, LIVE, true),
        None => Ok(Done::All(written)),
    }
}

fn finish(ty: &str, written: Written, status: &str, was_there: bool) -> Result<Done, Error> {
    match status {
        LIVE if written.status == LIVE && !written.has_changes => Ok(Done::All(written)),
        LIVE => match of(ty).publish(&written) {
            Ok(written) => Ok(Done::All(written)),
            Err(why) => Ok(Done::Draft(written, why.to_string())),
        },
        DRAFT if was_there && written.status == LIVE => of(ty).unpublish(&written.id).map(Done::All),
        DRAFT => Ok(Done::All(written)),
        other => Err(Error::new(format!(
            "`status` is `{LIVE}`, `{DRAFT}` or `{TRASH}`, not `{}`",
            other.escape_debug()
        ))),
    }
}

/// Write how many there are of one variation.
pub fn stock_of(
    counter: &Counter,
    written: &Written,
    variation: &str,
    quantity: i64,
    words: &Words,
) -> Result<(), Error> {
    let is_it = |row: &&crate::product::Fields| text(row, "_id") == Some(variation);
    if kind(&written.fields) != "variable" || rows(&written.fields, "variations").find(is_it).is_none() {
        return Err(Error::new(words.no_variation));
    }
    counter.write(&[(stock::item(&written.group, variation), quantity)])
}

/// Whether the number that somebody sends is for this one, and not for the product as a whole.
pub fn counts_alone(row: &crate::product::Fields) -> bool {
    is_on(row, "manage_stock")
}
