//! Reads a request, calls the operation, and gives its result as JSON.

use std::collections::BTreeMap;

use componentor_core::access::{Caller, Through};
use componentor_core::operations::{
    Content, Designs, EntryEdit, EntryView, Find, FrontPages, HistoryItem, Host as _, NewEntry, Place, Save,
    SearchEngines, Sort, Version,
};
use componentor_core::ports::Storage;
use componentor_core::{Error, Id, Result};
use laravel::prelude::*;
use serde_json::{Map, Value as Json, json};

use super::endpoints::{Endpoint, Operation};
use super::host::ServerHost;
use super::{fonts, icons, menus, pictures, pointing, types};
use crate::address;
use crate::changes;
use crate::mcp::in_the_browser_of;
use crate::people;

/// What a request says, before anything is made of it.
pub(super) struct Asked {
    /// The type or the id in the address.
    pub(super) subject: String,
    /// The name of a file in the address.
    pub(super) name: String,
    /// What is after the `?`.
    pub(super) query: BTreeMap<String, String>,
    /// The JSON that was sent. Empty when nothing was.
    pub(super) body: Json,
}

impl Asked {
    /// Read a request to `endpoint`. Everything unknown is refused, so that a typing error isn't ignored.
    pub(super) fn read(endpoint: &Endpoint, request: &Request) -> Result<Self> {
        let subject = request.route("type").or_else(|| request.route("id"));
        let mut query = BTreeMap::new();
        for (name, value) in form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes()) {
            if !endpoint.query.iter().any(|known| known.name == name) {
                let known: Vec<_> = endpoint.query.iter().map(|known| known.name).collect();
                return Err(Error::Invalid(if known.is_empty() {
                    "nothing can be after the `?` here".into()
                } else {
                    format!(
                        "{name:?} isn't known here. After the `?` can be `{}`",
                        known.join("`, `")
                    )
                }));
            }
            if query.insert(name.to_string(), value.into_owned()).is_some() {
                return Err(Error::Invalid(format!("`{name}` is there twice")));
            }
        }
        // The bytes as they were sent: the framework trims texts, and a space at the end can be meant.
        let body = request.content().map(|body| &body[..]).unwrap_or_default();
        let body = if body.iter().all(u8::is_ascii_whitespace) {
            json!({})
        } else {
            serde_json::from_slice(body).map_err(|error| Error::Invalid(format!("this isn't JSON: {error}")))?
        };
        if endpoint.takes.is_none() && body != json!({}) {
            return Err(Error::Invalid("nothing is sent along here".into()));
        }
        Ok(Self {
            subject: subject.unwrap_or_default().to_owned(),
            name: request.route("name").unwrap_or_default().to_owned(),
            query,
            body,
        })
    }

    /// The entry. An address that has no id in it leads nowhere.
    pub(super) fn id(&self) -> Result<Id> {
        self.subject.parse().map_err(|_| Error::NotFound)
    }

    /// The members of the body, which must be exactly these.
    /// All of it, when any of its members may be left out.
    pub(super) fn object(&self) -> Result<Map<String, Json>> {
        let says = || Error::Invalid("send an object".into());
        self.body.as_object().cloned().ok_or_else(says)
    }

    pub(super) fn members<const N: usize>(&self, names: [&str; N]) -> Result<[&Json; N]> {
        let says = || Error::Invalid(format!("send an object with `{}`", names.join("` and `")));
        let body: &Map<String, Json> = self.body.as_object().ok_or_else(says)?;
        if body.len() != N {
            return Err(says());
        }
        let mut found = [&Json::Null; N];
        for (place, name) in found.iter_mut().zip(names) {
            *place = body.get(name).ok_or_else(says)?;
        }
        Ok(found)
    }

    fn version(json: &Json) -> Result<Version> {
        let text = json.as_str();
        text.ok_or_else(|| Error::Invalid("`version` must be text".into()))?
            .parse()
    }

    /// The version the caller saw.
    fn seen(&self) -> Result<Version> {
        let [version] = self.members(["version"])?;
        Self::version(version)
    }

    /// The same for what has a number as its version.
    pub(super) fn seen_number(&self) -> Result<u64> {
        let [version] = self.members(["version"])?;
        let version = version.as_u64();
        version.ok_or_else(|| Error::Invalid("`version` must be a number".into()))
    }

    pub(super) fn change(&self) -> Result<Id> {
        let [change] = self.members(["change"])?;
        let id = change.as_str().and_then(|text| text.parse().ok());
        id.ok_or_else(|| Error::Invalid("`change` must be the id of a change from the history".into()))
    }

    /// Marked places as the caller saw them. `None` is everywhere.
    fn places(&self) -> Result<(Version, Option<Vec<Place>>)> {
        let [version, places] = self.members(["version", "places"])?;
        let says =
            || Error::Invalid("`places` must be a list of the `place` of marks, or `null` for all of them".into());
        let place = |place: &Json| place.as_str().ok_or_else(says)?.parse();
        let places = match places {
            Json::Null => None,
            Json::Array(places) => Some(places.iter().map(place).collect::<Result<_>>()?),
            _ => return Err(says()),
        };
        Ok((Self::version(version)?, places))
    }

    fn find(&self) -> Result<Find> {
        let get = |name: &str| self.query.get(name).cloned();
        Ok(Find {
            post_type: self.subject.clone(),
            status: get("status").map(|status| status.parse()).transpose()?,
            language: get("language").map(|tag| tag.parse()).transpose()?,
            author: get("author")
                .map(|id| id.parse())
                .transpose()
                .map_err(|_| Error::Invalid("`author` must be the id of a user".into()))?,
            changed: match get("changed").as_deref() {
                None => false,
                Some("true") => true,
                Some(_) => return Err(Error::Invalid("`changed` must be `true`, or left out".into())),
            },
            search: get("search"),
            in_texts: false,
            lists: None,
            sort: match get("sort").as_deref() {
                None | Some("changed") => Sort::Changed,
                Some("created") => Sort::Created,
                Some(_) => return Err(Error::Invalid("`sort` must be `changed` or `created`".into())),
            },
            limit: get("limit")
                .map(|limit| limit.parse())
                .transpose()
                .map_err(|_| Error::Invalid("`limit` must be a number".into()))?,
            after: get("after"),
            before: get("before"),
        })
    }

    fn compared(&self, name: &str) -> Result<Version> {
        let version = self.query.get(name);
        version
            .ok_or_else(|| Error::Invalid(format!("`{name}` must be after the `?`")))?
            .parse()
    }
}

/// The answer to a save, with the names of those whose changes were written over. The window says it right away, and the news
/// about them can come later, or not at all.
async fn with_names(mut answer: Json) -> Result<Json> {
    for clash in answer["overwritten"].as_array_mut().into_iter().flatten() {
        if let Some(user) = clash["by"]["user"].as_str().and_then(|user| user.parse::<Id>().ok()) {
            let name = people::name_of(changes::uuid(user)).await;
            clash["by"]["name"] = name
                .map_err(|error| Error::Port {
                    port: "storage",
                    message: error.to_string(),
                })?
                .into();
        }
    }
    Ok(answer)
}

/// Do what was asked for. `None` when there is nothing to say about it.
pub(super) async fn perform<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    operation: Operation,
    asked: &Asked,
) -> Result<Option<Json>> {
    let content = Content::new(storage, host);
    let entry = |entry: EntryView| entry.to_json();
    Ok(Some(match operation {
        Operation::List => content.list(caller, &asked.find()?).await?.to_json(),
        Operation::Create => {
            let new = NewEntry::from_json(&asked.subject, &asked.body)?;
            entry(content.create(caller, &new).await?)
        }
        Operation::Get => entry(content.get(caller, asked.id()?).await?),
        Operation::Outline => content.get(caller, asked.id()?).await?.to_outline_json(),
        Operation::Edit => {
            let id = asked.id()?;
            let Some(save) = asked.body.get("save") else {
                let [version, edits] = asked.members(["version", "edits"])?;
                let (version, edits) = (Asked::version(version)?, EntryEdit::list_from_json(edits)?);
                return Ok(Some(content.edit(caller, id, version, &edits).await?.to_json()));
            };
            let [version, edits, _] = asked.members(["version", "edits", "save"])?;
            // An AI in the browser made it, in the window of this person. Then it's done by the rules for AI tools, and the
            // history says so.
            let mut save = save.clone();
            let by_ai = save.as_object_mut().and_then(|save| save.remove("by_ai"));
            let ai = (by_ai == Some(true.into()) && matches!(caller.through, Through::Dashboard))
                .then(|| in_the_browser_of(caller.user));
            let save = Save::from_json(&save, &host.elements())?;
            let (version, edits) = (Asked::version(version)?, EntryEdit::list_from_json(edits)?);
            let answer = content.save(ai.as_ref().unwrap_or(caller), id, version, &edits, &save);
            let answer = answer.await?;
            if matches!(caller.through, Through::Dashboard) {
                with_names(answer).await?
            } else {
                answer
            }
        }
        Operation::Preview => content.preview(caller, asked.id()?).await?.to_json(),
        Operation::Discard => entry(content.discard(caller, asked.id()?, asked.seen()?).await?),
        Operation::Publish => entry(content.publish(caller, asked.id()?, asked.seen()?).await?),
        Operation::Unpublish => entry(content.unpublish(caller, asked.id()?).await?),
        Operation::Trash => entry(content.trash(caller, asked.id()?).await?),
        Operation::Restore => entry(content.restore(caller, asked.id()?).await?),
        Operation::Delete => {
            content.delete(caller, asked.id()?).await?;
            return Ok(None);
        }
        Operation::History => {
            let changes = content.history(caller, asked.id()?).await?;
            json!({ "changes": changes.iter().map(HistoryItem::to_json).collect::<Json>() })
        }
        Operation::Compare => {
            let (from, to) = (asked.compared("from")?, asked.compared("to")?);
            let mut compared = content.compare(caller, asked.id()?, from, to).await?;
            address::show_links(compared["blocks"].as_array_mut().into_iter().flatten());
            compared
        }
        Operation::Undo => entry(content.undo(caller, asked.id()?, asked.change()?).await?),
        Operation::UndoSession => content.undo_session(caller, asked.change()?).await?.to_json(),
        Operation::Marks => address::in_marks(content.marks(caller, asked.id()?).await?.to_json()),
        Operation::KeepMarks => {
            let (seen, places) = asked.places()?;
            let marks = content.keep(caller, asked.id()?, seen, places.as_deref()).await?;
            address::in_marks(marks.to_json())
        }
        Operation::Design => Designs::new(storage, host).get(caller).await?.to_json(),
        Operation::ChangeDesign => {
            let [version, change] = asked.members(["version", "change"])?;
            let seen = version.as_u64();
            let seen = seen.ok_or_else(|| Error::Invalid("`version` must be a number".into()))?;
            Designs::new(storage, host)
                .change(caller, seen, change)
                .await?
                .to_json()
        }
        Operation::FrontPage => FrontPages::new(storage, host).get(caller).await?.to_json(),
        Operation::ChangeFrontPage => {
            let (seen, page) = front_page_change(asked.members(["version", "page"])?)?;
            let pages = FrontPages::new(storage, host);
            pages.change(caller, seen, page).await?.to_json()
        }
        Operation::SearchEngines => SearchEngines::new(storage, host).get(caller).await?.to_json(),
        Operation::ChangeSearchEngines => {
            let (seen, changes) = search_changes(asked.object()?)?;
            SearchEngines::new(storage, host)
                .change(caller, seen, &changes)
                .await?
                .to_json()
        }
        Operation::Elements => {
            // Whoever may use the design makes pages.
            let site = Designs::new(storage, host).get(caller).await?;
            let language = asked.query.get("language").map_or("en", String::as_str);
            let mut catalog = host.elements().catalog(language, language);
            site.design.screens().tell_in(&mut catalog);
            catalog
        }
        Operation::Types(wanted) => return types::perform(storage, host, caller, wanted, asked).await,
        Operation::Pointable => pointing::find(&content, caller, &pointing::Sent::of(&asked.query)).await?,
        Operation::Icons(wanted) => return icons::perform(storage, host, caller, wanted, asked).await,
        Operation::Fonts(wanted) => return fonts::perform(storage, host, caller, wanted, asked).await.map(Some),
        Operation::Menus(wanted) => return menus::perform(storage, host, caller, wanted, asked).await,
        Operation::Pictures(wanted) => return pictures::perform(storage, host, caller, wanted, asked).await,
        Operation::UndoMarks => {
            let (seen, places) = asked.places()?;
            let undone = content.undo_marks(caller, asked.id()?, seen, places.as_deref()).await?;
            undone.to_json()
        }
    }))
}

/// A choice for the front page: the version that somebody saw, and the id of a page or `null` for the newest posts.
pub fn front_page_change([version, page]: [&Json; 2]) -> Result<(u64, Option<Id>)> {
    let invalid = |says: &str| Error::Invalid(says.into());
    let seen = version.as_u64().ok_or_else(|| invalid("`version` must be a number"))?;
    let page = match page {
        Json::Null => None,
        Json::String(id) => Some(id.parse()?),
        _ => {
            return Err(invalid(
                "`page` must be the id of a page, or `null` for the newest posts",
            ));
        }
    };
    Ok((seen, page))
}

/// A change of what the site says to search engines: the version that somebody saw, and the rest.
pub fn search_changes(mut all: Map<String, Json>) -> Result<(u64, Json)> {
    let version = all.remove("version").and_then(|version| version.as_u64());
    let seen = version.ok_or_else(|| Error::Invalid("`version` must be a number".into()))?;
    Ok((seen, Json::Object(all)))
}
