//! What a field can point at, for the API and the AI tools.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::access::Caller;
use componentor_core::operations::{Content, Pointed, Wanted};
use componentor_core::ports::Storage;
use componentor_core::schema::Target;
use componentor_core::{Error, Id, Result};
use serde_json::{Value as Json, json};

use super::host::ServerHost;

/// The most ids that can be asked about at once.
pub(crate) const MOST_POINTED: usize = 100;

/// What was sent, before anything is made of it.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    pub to: String,
    pub only: Vec<String>,
    pub language: Option<String>,
    pub search: Option<String>,
    pub limit: Option<String>,
    pub ids: Option<Vec<String>>,
}

impl Sent {
    pub(super) fn of(query: &BTreeMap<String, String>) -> Self {
        let get = |name: &str| query.get(name).cloned();
        let list = |text: String| -> Vec<String> {
            let parts = text.split(',').map(str::trim).filter(|part| !part.is_empty());
            parts.map(str::to_owned).collect()
        };
        Self {
            to: get("to").unwrap_or_default(),
            only: get("only").map(list).unwrap_or_default(),
            language: get("language"),
            search: get("search"),
            limit: get("limit"),
            ids: get("ids").map(list),
        }
    }
}

pub(crate) async fn find<S: Storage>(
    content: &Content<'_, S, ServerHost>,
    caller: &Caller,
    sent: &Sent,
) -> Result<Json> {
    let invalid = |says: String| Error::Invalid(says);
    let to = Target::called(&sent.to).ok_or_else(|| invalid("`to` must be `posts`, `terms` or `users`".into()))?;
    let (found, more) = if let Some(ids) = &sent.ids {
        if ids.len() > MOST_POINTED {
            return Err(invalid(format!("ask about {MOST_POINTED} ids at most")));
        }
        let ids = ids.iter().map(|id| id.parse()).collect::<Result<BTreeSet<Id>>>()?;
        (content.pointed_at(caller, to, ids).await?, false)
    } else {
        let limit = sent.limit.as_ref().map(|limit| limit.parse()).transpose();
        let wanted = Wanted {
            to,
            only: sent.only.clone(),
            language: sent.language.as_ref().map(|tag| tag.parse()).transpose()?,
            search: sent.search.clone(),
            limit: limit.map_err(|_| invalid("`limit` must be a number".into()))?,
        };
        content.pointable(caller, &wanted).await?
    };
    Ok(json!({ "found": found.iter().map(Pointed::to_json).collect::<Json>(), "more": more }))
}
