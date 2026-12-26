//! What is done to pictures: forms, which all work without scripts. The scripts use the API for the ones that a page
//! doesn't have to go away for.

use std::collections::BTreeSet;

use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;

use super::super::content::{Desk, caller, no, say_no, sent, value};
use super::super::visit::{Visit, go};
use super::list::Asked;
use super::typed::Texts;
use super::view::Used;
use super::{LIBRARY, TRASH, page_of};
use crate::api::ServerHost;
use crate::media;
use crate::people::Person;

/// The most that is done at once. A page of the library has fewer.
const AT_ONCE: usize = 100;

/// Move the chosen pictures to the trash. If any of them is in use, the first answer is a page that asks.
pub async fn trash_several(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let sent = sent(&visit.request);
    let asked = Asked::read(value(&sent, "back").unwrap_or_default());
    let back = format!("{LIBRARY}{}", asked.link());
    let chosen = sent.iter().filter(|(name, _)| name == "picture");
    let chosen: Option<Vec<Id>> = chosen.map(|(_, id)| id.parse().ok()).collect();
    let Some(chosen) = chosen.filter(|chosen| chosen.len() <= AT_ONCE && value(&sent, "do") == Some("trash")) else {
        return visit.missing().await;
    };
    if chosen.is_empty() {
        visit.warn("choose-first")?;
        return go(&back);
    }
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let (library, me) = (desk.library(), caller(person));
    if value(&sent, "sure").is_none() {
        let uses = match library.used_in(&me, &chosen).await {
            Ok(uses) => uses,
            Err(error) => return no(&visit, error, &back).await,
        };
        let used = Used::new(&visit, person, &desk, &uses).await?;
        if used.count > 0 {
            let chosen: Vec<_> = chosen.iter().map(ToString::to_string).collect();
            let data = data! { base => LIBRARY, back, query => asked.link(), used, chosen };
            return visit.page("media.ask", data).await;
        }
    }
    let mut done = 0;
    let mut problems = BTreeSet::new();
    for id in chosen {
        match library.trash(&me, id).await {
            Ok(_) => done += 1,
            Err(Error::NotFound) => drop(problems.insert(visit.text("missing-text")?)),
            Err(error) => match say_no(&visit, &error).await? {
                Some(text) => drop(problems.insert(text)),
                None => return Err(error.into()),
            },
        }
    }
    let mut said = Vec::new();
    if done > 0 {
        said.push(visit.text_with("done-trash", &FluentArgs::from_iter([("count", done)]))?);
    }
    let went_well = problems.is_empty();
    said.extend(problems);
    if went_well {
        visit.say_text(said.join(" "));
    } else {
        visit.warn_with(said.join(" "));
    }
    go(&back)
}

pub async fn empty_trash(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let mut deleted = 0;
    let end = loop {
        match desk.library().empty_trash(&caller(person)).await {
            Ok(emptied) => {
                deleted += emptied.deleted;
                if !emptied.more {
                    break Ok(());
                }
            }
            Err(error) => break Err(error),
        }
    };
    // Also when it stopped halfway.
    media::delete_files();
    if let Err(error) = end {
        return no(&visit, error, TRASH).await;
    }
    visit.say_with("done-delete", &FluentArgs::from_iter([("count", deleted)]))?;
    go(TRASH)
}

/// Do something to one picture, and say how it went.
pub async fn act(
    Params((id, action)): Params<(String, String)>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    let sent = sent(&visit.request);
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let (library, me) = (desk.library(), caller(person));
    let here = page_of(id);
    let from_trash = value(&sent, "back") == Some("trash");
    let (done, said, next) = match action.as_str() {
        "change" => {
            let Some(version) = value(&sent, "version").and_then(|version| version.parse().ok()) else {
                return visit.missing().await;
            };
            return change(&visit, person, &desk, id, version, Texts::sent(&sent)).await;
        }
        "bring-back" => {
            let Some(earlier) = value(&sent, "earlier").and_then(|earlier| earlier.parse().ok()) else {
                return visit.missing().await;
            };
            let done = library.bring_back(&me, id, earlier).await;
            (done.map(drop), "brought-back", here.clone())
        }
        "undo" => {
            let Some(change) = value(&sent, "change").and_then(|change| change.parse().ok()) else {
                return visit.missing().await;
            };
            let done = library.undo(&me, id, change).await;
            (done.map(drop), "undone", here.clone())
        }
        "trash" => (library.trash(&me, id).await.map(drop), "one-trash", LIBRARY.into()),
        "restore" => {
            let next = if from_trash { TRASH.into() } else { here.clone() };
            (library.restore(&me, id).await.map(drop), "picture-restored", next)
        }
        "delete" => {
            let done = library.delete(&me, id).await;
            if done.is_ok() {
                media::delete_files();
            }
            (done, "picture-deleted", TRASH.into())
        }
        _ => return visit.missing().await,
    };
    if let Err(error) = done {
        return no(&visit, error, if from_trash { TRASH } else { &here }).await;
    }
    visit.say(said)?;
    go(&next)
}

/// Save what the form about a picture says. When someone else has written something in the meantime, only what this person
/// changed is saved. If both have changed the same field, the form is shown again with what was typed, and theirs beside it.
async fn change(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    id: Id,
    mut seen: u64,
    mut mine: Texts,
) -> laravel::Result<Response> {
    let (library, me) = (desk.library(), caller(person));
    loop {
        let was = match library.as_seen(&me, id, seen).await {
            Ok(was) => Texts::of(&was),
            Err(error) => return no(visit, error, &page_of(id)).await,
        };
        let has_changed = match library.change(&me, id, seen, &mine.edit(&was)).await {
            Ok(_) => {
                visit.say("saved")?;
                return go(&page_of(id));
            }
            Err(Error::ReadAgain(_)) => true,
            // It's in the trash, or a text is too long. What was typed is still there.
            Err(Error::Invalid(_)) => false,
            Err(error) => return no(visit, error, &page_of(id)).await,
        };
        let now = match library.get(&me, id).await {
            Ok(now) => now.view,
            Err(error) => return no(visit, error, &page_of(id)).await,
        };
        let typed = mine.compare(was, Texts::of(&now.picture), now.version);
        if has_changed && !typed.is_asked() {
            (mine, seen) = (typed.mine, typed.version);
            continue;
        }
        visit.warn(if typed.is_asked() {
            "meanwhile-plain"
        } else {
            "meanwhile-not-saved"
        })?;
        return super::picture::page(visit, person, desk, id, Some(typed)).await;
    }
}
