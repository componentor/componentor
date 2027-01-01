//! Posts, pages and every other type with a screen of its own: the lists, writing, and the history.
//!
//! Everything goes through the core's [operations](Content), as it does for the API. They decide what someone may
//! do, and what is shown here only leaves out what they would refuse.

mod act;
mod details;
mod edit;
pub(super) mod front;
mod history;
mod list;
mod values;
mod view;

use std::sync::Arc;

use componentor_core::access::{Caller, Through, roles};
use componentor_core::content::post_type::{self, Editor};
use componentor_core::content::{PostStatus, PostType, template};
use componentor_core::operations::{Content, Host as _, Icons, Library, Menus, Objection, Types};
use componentor_core::page::{Effort, Elements};
use componentor_core::schema::{Field, MAIN_PICTURE, SEARCH_DESCRIPTION, SEARCH_HIDDEN, SEARCH_PICTURE, SEARCH_TITLE};
use componentor_core::{Error, Id};
use componentor_store_laravel::LaravelStore;
use laravel::http::Method;
use laravel::prelude::*;

use super::templates;
use super::visit::Visit;
use crate::api::ServerHost;
use crate::changes::id;
use crate::limits::{self, Counted, Turn};
use crate::people::Person;
#[cfg(unix)]
use crate::plugins;
use crate::refusals;

pub(super) use details::{Details, Shown, control};
pub use edit::in_the_sites_look;
pub(super) use edit::{Opened, ROW_TEXTS, draw, files, open, review_texts, texts};
pub use history::did;
pub use view::{Names, Row, When, Who, name_of_tool, user_of};

pub fn routes(route: &mut Router) {
    route.get("/dashboard/content/{type}", list::show);
    route.post("/dashboard/content/{type}", list::act);
    route.post("/dashboard/content/{type}/new", edit::create);
    route.get("/dashboard/entries/{id}", edit::show);
    route.get("/dashboard/entries/{id}/preview", edit::preview);
    route.get("/dashboard/entries/{id}/history", history::show);
    route.post("/dashboard/entries/{id}/undo", history::undo);
    route.post("/dashboard/entries/{id}/{action}", act::act);
}

/// What a field is called. The main picture is ours, so it has a name in every language until someone gives it one. Where a
/// page is built, it's only for sharing.
fn label_of(visit: &Visit, ty: &PostType, field: &Field) -> laravel::Result<String> {
    if let Some(name) = search_text(field) {
        visit.text(name)
    } else if field.name == MAIN_PICTURE && field.label == field.name {
        visit.text(match ty.editor {
            Editor::Writes => "picture-main",
            Editor::Builds => "picture-for-sharing",
        })
    } else if ty.name == template::TYPE && field.name == template::STAYS {
        visit.text("template-stays")
    } else if ty.name == template::TYPE && field.name == template::WHERE {
        visit.text("template-where")
    } else {
        Ok(field.label.clone())
    }
}

/// The name of the text for a field that is ours, about search engines (record 0016). One that the site made itself has a label
/// of its own.
fn search_text(field: &Field) -> Option<&'static str> {
    let name = match field.name.as_str() {
        SEARCH_TITLE => "search-title",
        SEARCH_DESCRIPTION => "search-description",
        SEARCH_PICTURE => "search-picture",
        SEARCH_HIDDEN => "search-hidden",
        _ => return None,
    };
    (field.label == field.name).then_some(name)
}

/// The list of a type.
pub fn list_of(ty: &str) -> String {
    if ty == template::TYPE {
        return templates::PAGE.to_owned();
    }
    format!("/dashboard/content/{ty}")
}

/// The address of an entry in the dashboard, for every link to one. What is built goes on to [`build_of`] from there.
pub fn page_of(entry: Id) -> String {
    format!("/dashboard/entries/{entry}")
}

/// Where an entry is built.
pub fn build_of(entry: Id) -> String {
    format!("{}/build", page_of(entry))
}

/// The person who is signed in, as the core knows them.
pub fn caller(person: &Person) -> Caller {
    Caller {
        user: id(person.id),
        through: Through::Dashboard,
    }
}

/// The types that someone can write in, each with a screen of its own.
pub async fn types_for(person: &Person) -> laravel::Result<Vec<PostType>> {
    let mut types = post_type::list(&LaravelStore::new()).await?;
    types.retain(|ty| !ty.hidden && person.access.has(&roles::capability("edit", &ty.name)));
    Ok(types)
}

/// What a type is called: ours for the ones that every site has, and the site's own for the others.
pub fn name_of(visit: &Visit, ty: &PostType) -> laravel::Result<String> {
    Ok(match ty.name.as_str() {
        "post" => visit.text("menu-posts")?,
        "page" => visit.text("menu-pages")?,
        template::TYPE => visit.text("menu-templates")?,
        _ => {
            #[cfg(unix)]
            let brought = plugins::types::name_in(&plugins::of(&visit.request), &ty.name, visit.language.tag());
            #[cfg(not(unix))]
            let brought = None;
            brought.unwrap_or_else(|| ty.label.clone())
        }
    })
}

/// The type with this name, if this person can write in it.
async fn type_for(person: &Person, name: &str) -> laravel::Result<Option<PostType>> {
    Ok(types_for(person).await?.into_iter().find(|ty| ty.name == name))
}

/// Where an entry stands, as `status()` in the templates knows it.
pub fn state(status: PostStatus, changed: bool) -> &'static str {
    match status {
        PostStatus::Publish if changed => "changed",
        PostStatus::Publish => "published",
        PostStatus::Draft => "draft",
        PostStatus::Pending => "pending",
        PostStatus::Future => "scheduled",
        PostStatus::Private => "private",
        PostStatus::Trash => "trash",
    }
}

/// What is wrong, for people. `None` for what isn't about them, such as a database that fails.
fn explain(visit: &Visit, error: &Error) -> laravel::Result<Option<String>> {
    use fluent_bundle::FluentArgs;
    Ok(Some(match error {
        Error::Refused(_) | Error::NotAllowed(_) => visit.text("refused-text")?,
        Error::Overtaken(_) | Error::ReadAgain(_) | Error::Conflict { .. } => visit.text("changed-since")?,
        Error::SlugTaken { free, .. } => {
            visit.text_with("address-taken", &FluentArgs::from_iter([("free", free.as_str())]))?
        }
        Error::Duplicate { .. } => visit.text("address-taken-now")?,
        Error::Fields(problems) => {
            let mut lines = Vec::new();
            for problem in problems {
                // Only this one can happen to someone who fills in the form as it is.
                let name = if problem.message == "is required" {
                    "field-missing"
                } else {
                    "field-wrong"
                };
                let args = FluentArgs::from_iter([("field", problem.label.as_str())]);
                lines.push(visit.text_with(name, &args)?);
            }
            lines.join(" ")
        }
        Error::Stopped(objections) => {
            let mut lines = Vec::new();
            for Objection { from, why, about } in objections {
                let args = [
                    ("plugin", from.as_str()),
                    ("why", why.as_deref().unwrap_or_default()),
                    ("title", about.as_deref().unwrap_or_default()),
                ];
                #[cfg(unix)]
                let is_off = plugins::of(&visit.request).plugin(from).is_none();
                #[cfg(not(unix))]
                let is_off = true;
                let name = match (why, about) {
                    (None, _) if is_off => "plugin-is-needed",
                    (None, _) => "plugin-silent",
                    (Some(_), None) => "plugin-says-no",
                    (Some(_), Some(_)) => "plugin-says-no-other",
                };
                lines.push(visit.text_with(name, &FluentArgs::from_iter(args))?);
            }
            lines.join(" ")
        }
        Error::NeedsTitle => visit.text("needs-title")?,
        Error::AboveUnpublished => visit.text("above-unpublished")?,
        Error::InTrash => visit.text("in-trash-first")?,
        Error::DiskFull => visit.text("disk-full-text")?,
        Error::Invalid(_) => visit.text("not-possible")?,
        Error::TooMuch { wait } => {
            let minutes = wait.div_ceil(60);
            visit.text_with("too-much", &FluentArgs::from_iter([("minutes", minutes)]))?
        }
        _ => return Ok(None),
    }))
}

/// The same, and write a refusal down.
pub async fn say_no(visit: &Visit, error: &Error) -> laravel::Result<Option<String>> {
    if let Error::Refused(refusal) = error {
        refusals::note(refusal).await;
    }
    explain(visit, error)
}

/// Answer an error as a page, or go to `back` and say it there.
pub async fn no(visit: &Visit, error: Error, back: &str) -> laravel::Result<Response> {
    if error == Error::NotFound {
        return visit.missing().await;
    }
    if let Error::Refused(refusal) = &error {
        refusals::note(refusal).await;
    }
    if matches!(error, Error::Refused(_) | Error::NotAllowed(_)) {
        return visit.refused().await;
    }
    match explain(visit, &error)? {
        Some(text) => {
            if error == Error::NeedsTitle {
                visit.warn_at(text, "title");
            } else {
                visit.warn_with(text);
            }
            super::visit::go(back)
        }
        None => Err(error.into()),
    }
}

/// The operations, for one request.
pub struct Desk {
    storage: Counted,
    host: Inject<ServerHost>,
    /// The same from the start of the request to its end.
    elements: Elements,
    /// The work that comparing may take for all of the request.
    effort: Arc<Effort>,
    _turns: Vec<Turn>,
}

impl Desk {
    /// When it's this person's turn. If they have asked for too much, a page that says so.
    pub async fn open(
        visit: &Visit,
        person: &Person,
        host: Inject<ServerHost>,
    ) -> laravel::Result<std::result::Result<Self, Response>> {
        let caller = caller(person);
        let turns = if matches!(*visit.request.method(), Method::GET | Method::HEAD) {
            limits::enter_to_read(&caller).await?
        } else {
            limits::enter(&caller).await?
        };
        Ok(match turns {
            Ok(turns) => Ok(Self {
                storage: Counted::new(),
                elements: host.elements(),
                host,
                effort: Arc::default(),
                _turns: turns,
            }),
            Err(too_many) => Err(visit.slow_down(too_many).await?),
        })
    }

    pub fn host(&self) -> &ServerHost {
        &self.host
    }

    pub fn content(&self) -> Content<'_, Counted, ServerHost> {
        Content::within(
            &self.storage,
            &*self.host,
            self.elements.clone(),
            Arc::clone(&self.effort),
        )
    }

    pub const fn elements(&self) -> &Elements {
        &self.elements
    }

    pub fn menus(&self) -> Menus<'_, Counted, ServerHost> {
        Menus::new(&self.storage, &self.host)
    }

    pub fn types(&self) -> Types<'_, Counted, ServerHost> {
        Types::new(&self.storage, &self.host)
    }

    pub fn icons(&self) -> Icons<'_, Counted, ServerHost> {
        Icons::new(&self.storage, &self.host)
    }

    pub const fn storage(&self) -> &Counted {
        &self.storage
    }

    pub fn library(&self) -> Library<'_, Counted, ServerHost> {
        Library::new(&self.storage, &self.host)
    }
}

/// What a form sent, in its order. A name can be there several times. Browsers end the lines of a text with `\r\n`, and here
/// they end as they are kept.
pub fn sent(request: &Request) -> Vec<(String, String)> {
    let body = request.content().map(|body| &body[..]).unwrap_or_default();
    form_urlencoded::parse(body)
        .map(|(name, value)| (name.into_owned(), same_lines(&value)))
        .collect()
}

/// A text whose lines all end with `\n`.
pub fn same_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn value<'a>(sent: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut found = sent.iter().filter(|(known, _)| known == name);
    found.next().map(|(_, value)| value.as_str())
}
