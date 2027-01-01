//! Hooks that plugins have for each other, and what they tell each other (record 0019, Decision 29). The site carries the question and the answers. Neither sees
//! anything else of the other, and who is asked can't ask others or write entries, so nothing goes in a ring.

use std::sync::Arc;

use componentor_plugin_host::Failed;
use componentor_plugin_sdk::offers::{Answered, Told};
use futures_util::future::join_all;
use serde_json::Value;

use super::here;
use super::questions::Answers;
use super::set::{How, Ready, Set};

/// So many answer at once, at most.
const MOST: usize = 50;
/// All answers together, in bytes. They must fit in one of the site's.
const LONGEST: usize = 800_000;

/// The plugins that answer a hook of this one, each with its function. The lowest number comes first.
#[must_use]
pub fn who_answers(set: &Set, slug: &str, hook: &str) -> Vec<(Arc<Ready>, String)> {
    let hook = format!("{slug}:{hook}");
    let mut all: Vec<_> = set
        .plugins()
        .filter_map(|ready| {
            let hooked = ready.manifest()?.answers.get(&hook)?;
            Some((hooked.order, Arc::clone(ready), hooked.function.clone()))
        })
        .collect();
    all.sort_by(|a, b| (a.0, &a.1.entry.slug).cmp(&(b.0, &b.1.entry.slug)));
    all.into_iter()
        .map(|(_, ready, function)| (ready, function))
        .take(MOST)
        .collect()
}

pub(super) async fn ask(
    call: &Answers,
    hook: &str,
    about: &Value,
    only: Option<&str>,
) -> laravel::Result<Result<Value, String>> {
    let slug = &call.manifest.slug;
    if !call.manifest.offers.contains_key(hook) {
        return Ok(Err(format!("`offers` has no hook `{}`", hook.escape_debug())));
    }
    if call.is_asked_by_another {
        return Ok(Err(
            "another plugin has asked for this, so it can't ask others".to_owned()
        ));
    }
    if call.is_a_try {
        return Ok(Ok(Value::Array(Vec::new())));
    }
    let set = here().await?;
    let all = who_answers(&set, slug, hook).into_iter();
    let all: Vec<_> = all
        .filter(|(ready, _)| only.is_none_or(|only| ready.entry.slug == only))
        .collect();
    let answered = join_all(
        all.iter()
            .map(|(ready, function)| ask_one(call, ready, function, hook, about)),
    )
    .await;
    // What was asked is about more than the site: another plugin can say something else the next time.
    call.sources.elsewhere();
    let mut room = LONGEST;
    let fits = answered.into_iter().map(|mut one| {
        let takes = one.said.as_ref().map_or(0, |said| said.to_string().len());
        match room.checked_sub(takes) {
            Some(left) => room = left,
            None => one.said = Err("the answers are too long together".to_owned()),
        }
        one
    });
    Ok(Ok(serde_json::to_value(fits.collect::<Vec<_>>())?))
}

/// One of the others is called, for the plugin whose call this is.
async fn ask_one(call: &Answers, ready: &Ready, function: &str, what: &str, about: &Value) -> Answered {
    let how = How {
        person: call.person,
        only_reads: call.only_reads,
        is_strangers: call.is_strangers,
        is_asked_by_another: true,
        ..How::new(call.purpose)
    };
    let said = ready.ask(how, function, about, Ok, |_| {}).await.map_err(|why| {
        let by = &call.manifest.slug;
        tracing::warn!(plugin = ready.entry.slug, by, what, %why, "a plugin gave another no answer");
        match why {
            Failed::Said(why) => why.chars().take(500).collect(),
            _ => "the plugin gave no answer".to_owned(),
        }
    });
    let name = ready
        .manifest()
        .map(|manifest| manifest.name.in_language("en").to_owned());
    Answered {
        plugin: ready.entry.slug.clone(),
        name: name.unwrap_or_default(),
        said,
    }
}

/// Tell another plugin something that it hears, such as that somebody has paid. It's the site that says who tells it, so nobody
/// can say that they're another one. Gives `null` when that plugin isn't there, is off, or hears no such thing.
pub(super) async fn tell(call: &Answers, what: &str, about: Value) -> laravel::Result<Result<Value, String>> {
    if !call.manifest.tells.contains(what) {
        return Ok(Err(format!("`tells` doesn't have `{}`", what.escape_debug())));
    }
    if call.is_asked_by_another {
        return Ok(Err(
            "another plugin has asked for this, so it can't tell others".to_owned()
        ));
    }
    if call.is_a_try {
        return Ok(Ok(Value::Null));
    }
    let set = here().await?;
    let hears = what.split_once(':').and_then(|(plugin, name)| {
        let ready = set.plugin(plugin).filter(|ready| ready.running().is_some())?;
        Some((Arc::clone(ready), ready.manifest()?.hears.get(name)?.function.clone()))
    });
    let Some((ready, function)) = hears else {
        return Ok(Ok(Value::Null));
    };
    let told = serde_json::to_value(Told {
        by: call.manifest.slug.clone(),
        about,
    })?;
    let answered = ask_one(call, &ready, &function, what, &told).await;
    Ok(Ok(serde_json::to_value(answered)?))
}
