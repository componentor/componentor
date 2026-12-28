//! New versions: what is new, one button, how far it has come, and going back (record 0012).

use componentor_core::Error;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_migrations::Release;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use super::visit::{Visit, confirm_first, go};
use crate::languages::Language;
use crate::refusals::Place;
use crate::updates::programs::Last;
use crate::updates::site::{Switch, choose};
use crate::updates::{IMAGE, Now, Status, Unable, Updates};

pub const UPDATES: &str = "/dashboard/updates";

pub fn routes(route: &mut Router) {
    route.get(UPDATES, show);
    route.post(UPDATES, start);
    route.post("/dashboard/updates/look", look);
    route.post("/dashboard/updates/choices", change);
}

/// What came of the last change of version.
#[derive(Debug, Serialize)]
struct Outcome {
    /// The name of the text that says it.
    text: &'static str,
    from: String,
    to: String,
    worked: bool,
    /// The end of the name of the text that says why, and what a program said about it.
    why: Option<(&'static str, String)>,
    at: Option<Timestamp>,
}

fn result(last: &Last) -> Outcome {
    let text = match (last.worked, last.is_back(), last.by_hand) {
        (true, false, true) => "update-worked",
        (true, false, false) => "update-worked-by-itself",
        (true, true, _) => "went-back",
        (false, false, _) => "update-failed",
        (false, true, _) => "going-back-failed",
    };
    Outcome {
        text,
        from: last.from.to_string(),
        to: last.to.to_string(),
        worked: last.worked,
        why: last.why.as_ref().map(|why| (why.what.as_str(), why.detail.clone())),
        at: Timestamp::from_second(last.at).ok(),
    }
}

/// What we have written, in Norwegian for those who read that, if there is one.
fn in_language<'a>(text: &'a str, text_nb: Option<&'a str>, language: Language) -> &'a str {
    match text_nb {
        Some(text) if language == Language::of(Some("nb"), None) => text,
        _ => text,
    }
}

async fn show(updates: Inject<Updates>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused().await;
    }
    let status = updates.status().await?;
    let (copy_first, copy_first_back) = status.needs_copy;
    let newest = status.newest.as_ref().map(|newest| {
        let notes = in_language(&newest.notes, newest.notes_nb.as_deref(), visit.language);
        data! {
            version => newest.version.to_string(), minor => newest.version.minor(), date => newest.date.clone(),
            notes, is_security => status.fixes_security,
            // It needs no click.
            by_itself => status.unable.is_none() && status.asks && status.patches && status.patch == Some(newest.version),
        }
    });
    let now = status.now.map(|(version, now)| {
        let part = if let Now::Fetching(part) = now {
            Some(part)
        } else {
            None
        };
        data! { version => version.to_string(), is_back => version < status.this, step => now.as_str(), part }
    });
    let data = data! {
        version => status.this.to_string(), newest, now, image => IMAGE,
        before => status.before.map(|before| before.to_string()),
        last => status.last.as_ref().map(result),
        unable => status.unable.map(Unable::as_str),
        is_offered => status.is_offered, asks => status.asks, patches => status.patches,
        heard_at => status.heard_at, made => status.made, copy_first, copy_first_back,
        gap => status.gap.0.as_str(), gap_back => status.gap.1.as_str(),
        // While something is under way, only that counts.
        gap_now => status.now.map(|(version, _)| if version < status.this { status.gap.1 } else { status.gap.0 }.as_str()),
        has_old_starter => status.has_old_starter, back => status.back_leaves.as_str(), stuck => status.stuck,
        behind => status.behind.map(|behind| behind.to_string()),
        withdrawn => status.withdrawn.as_ref().map(|withdrawn| {
            in_language(&withdrawn.why, withdrawn.why_nb.as_deref(), visit.language)
        }),
    };
    visit.page("updates", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Wanted {
    version: String,
    copy_exists: Option<String>,
}

/// Up or down, to a version that the page offered.
async fn start(updates: Inject<Updates>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused_to(Place::Settings).await;
    }
    if !visit.is_fresh().await? {
        return confirm_first(UPDATES);
    }
    let form: Wanted = visit.request.parse()?;
    let status = updates.status().await?;
    let copy_exists = form.copy_exists.is_some();
    let Some((version, needs_copy)) = offered(&status, &form.version) else {
        // The page was open for a while, or it has begun already.
        visit.warn("update-not-now")?;
        return go(UPDATES);
    };
    if needs_copy && !copy_exists {
        visit.warn("update-copy-first")?;
        return go(UPDATES);
    }
    match updates.want(Some(visit.by(person.id)), version, copy_exists).await {
        Ok(_) => go(UPDATES),
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotAllowed(_))) => {
            visit.refused_to(Place::Settings).await
        }
        Err(error) => Err(error),
    }
}

/// The version, if the page has a button for it now, and whether a person must say that there's a copy.
fn offered(status: &Status, version: &str) -> Option<(Release, bool)> {
    if status.unable.is_some() || status.now.is_some() {
        return None;
    }
    let version: Release = version.parse().ok()?;
    if status.newest.as_ref().is_some_and(|newest| newest.version == version) {
        return Some((version, status.needs_copy.0));
    }
    (status.before == Some(version)).then_some((version, status.needs_copy.1))
}

/// Ask for new versions now.
async fn look(updates: Inject<Updates>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused_to(Place::Settings).await;
    }
    if !updates.is_offered || updates.trust.is_empty() {
        return go(UPDATES);
    }
    match updates.ask().await? {
        Ok(()) if updates.status().await?.newest.is_none() => visit.say_with(
            "update-none",
            &FluentArgs::from_iter([("version", updates.status().await?.this.to_string())]),
        )?,
        Ok(()) => {}
        Err(error) => {
            tracing::info!("Couldn't hear about new versions: {error}");
            visit.warn("update-not-heard")?;
        }
    }
    go(UPDATES)
}

#[derive(Debug)]
#[laravel::input]
pub struct Choices {
    asks: Option<String>,
    patches: Option<String>,
}

async fn change(updates: Inject<Updates>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let form: Choices = visit.request.parse()?;
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused_to(Place::Settings).await;
    }
    // Whoever turns this off leaves the site without what fixes it.
    let status = updates.status().await?;
    let turns_off = (status.asks && form.asks.is_none()) || (status.patches && form.patches.is_none());
    if turns_off && !visit.is_fresh().await? {
        return confirm_first(UPDATES);
    }
    let by = visit.by(person.id);
    let changed = async {
        choose(by, Switch::Asks, form.asks.is_some()).await?;
        choose(by, Switch::Patches, form.patches.is_some()).await
    };
    match changed.await {
        Ok(()) => {
            visit.say("saved")?;
            go(UPDATES)
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotAllowed(_))) => {
            visit.refused_to(Place::Settings).await
        }
        Err(error) => Err(error),
    }
}
