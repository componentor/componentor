//! Tells plugins what has happened, from the change stream (Decision 12). So nothing is lost when the server stops, and
//! nobody hears of what was undone before it was written.
//!
//! Each plugin has a place in the stream, in the database. One copy of the site at a time goes on from there:
//!
//! 1. It reads what comes after that place, and calls the plugin with it in order, many at once.
//! 2. What the plugin fails at is put aside, and the rest goes on. It's tried again one by one, further and further apart,
//!    until a day has gone.
//! 3. When all of it is done or put aside, the place moves. If the server stops before that, the same comes again with the
//!    same numbers.
//!
//! A plugin that is paused or can't be started keeps its place. One that is turned off loses it.
//!
//! *Not here yet:* a plugin can't change anything on the site so far. When it can, a chain of plugins that set each other off
//! has to stop at five (Decision 15), and each change must say how long its chain is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use componentor_accounts::session::now;
use componentor_core::content::{Post, PostStatus, template};
use componentor_core::operations::Host as _;
use componentor_core::ports::{ChangeQuery, Seq, Storage as _, StoredChange};
use componentor_core::query::{Filter, Query, Target};
use componentor_core::visitors::Visitors;
use componentor_core::{ActorKind, Id, Kind, Operation, Scalar};
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Hook;
use componentor_plugin_sdk::hooks::{self, Happened};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, Builder, FromRow, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::api::ServerHost;
use crate::plugins::Plugins;
use crate::plugins::change::beside;
use crate::plugins::set::Ready;
use crate::plugins::store::Content;

/// So many changes are read at once.
const AT_ONCE: u32 = 500;
/// So many go in one call.
const IN_A_CALL: usize = 50;
/// Whoever tells a plugin has it for so long, and says every now and then that they're still there.
const HELD_FOR: Duration = Duration::from_secs(60);
const STILL_THERE: Duration = Duration::from_secs(15);
/// The time to the second try and the next ones, in minutes. The last one goes on.
const PAUSES: [u64; 6] = [1, 5, 15, 60, 180, 360];
/// After this, it's given up.
const TRIED_FOR: Duration = Duration::from_hours(24);
/// The start of why it failed.
const LONGEST: usize = 500;

fn places() -> Builder {
    db::table("package_places")
}

fn late() -> Builder {
    db::table("package_late")
}

/// Something that a plugin couldn't do yet.
#[derive(Debug, Clone, FromRow)]
struct Late {
    id: Uuid,
    hook: String,
    number: i64,
    entry_id: Uuid,
    happened_at: Timestamp,
    tries: i32,
    first_at: Timestamp,
}

/// Something that has happened to an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Event {
    hook: Hook,
    number: i64,
    at: i64,
    id: Id,
    /// Where the action that it was part of begins.
    begins: i64,
}

/// How telling a plugin went.
enum Told {
    Yes,
    /// It failed at it.
    Failed(String),
    /// It can't be asked now, and that isn't about what it was told.
    NotNow,
}

/// Whether this plugin hears of anything.
fn listens(names: impl Iterator<Item = impl AsRef<str>>) -> bool {
    let is_action = |name: &str| Hook::find(name).is_some_and(|hook| hook.kind() == hooks::Kind::Action);
    names.into_iter().any(|name| is_action(name.as_ref()))
}

/// Give every plugin of a new set that listens a place in the stream, and take it from the others. In the transaction that
/// makes the set the current one.
pub(in crate::plugins) async fn keep_places(content: &Content) -> laravel::Result<()> {
    let listening = content.plugins.iter().filter(|entry| listens(entry.hooks.keys()));
    let listening: BTreeSet<String> = listening.map(|entry| entry.slug.clone()).collect();
    let have: Vec<String> = places().use_write_connection().pluck("slug").await?;
    for gone in have.iter().filter(|slug| !listening.contains(*slug)) {
        places().filter(col("slug").eq(gone)).delete().await?;
        late().filter(col("slug").eq(gone)).delete().await?;
    }
    for new in listening.iter().filter(|slug| !have.contains(slug)) {
        let query = ChangeQuery {
            newest_first: true,
            limit: 1,
            ..ChangeQuery::default()
        };
        // What was before isn't news.
        let last = LaravelStore::new().changes(&query).await?.pop();
        let place = last.map_or(Seq::START, |change| change.seq).0;
        places().insert(values! { slug: new, place: place }).await?;
    }
    Ok(())
}

/// How many things each plugin couldn't do yet.
///
/// # Errors
///
/// Fails when the database does.
pub async fn waiting() -> laravel::Result<HashMap<String, usize>> {
    let mut waiting = HashMap::new();
    let all: Vec<String> = late().pluck("slug").await?;
    for slug in all {
        *waiting.entry(slug).or_default() += 1;
    }
    Ok(waiting)
}

impl Plugins {
    /// Tell the plugins what is new, each by itself, so that a slow one holds up nobody else. Without plugins that listen,
    /// it asks the database nothing.
    pub fn tell_all(self: &Arc<Self>) {
        for plugin in self.here().set.plugins() {
            if !listens(plugin.entry.hooks.keys())
                || plugin.running().is_none_or(|program| program.paused().is_some())
                || plugin.is_told_now.swap(true, Ordering::Relaxed)
            {
                continue;
            }
            let (plugins, ready) = (Arc::clone(self), Arc::clone(plugin));
            let work = async move {
                let told = plugins.tell(&ready).await;
                ready.is_told_now.store(false, Ordering::Relaxed);
                told
            };
            if laravel::task::background(work).is_err() {
                plugin.is_told_now.store(false, Ordering::Relaxed);
            }
        }
    }

    /// Tell one plugin everything that is new, and try again what is due.
    ///
    /// # Errors
    ///
    /// Fails when the database does. The next one goes on from there.
    pub async fn tell(&self, plugin: &Ready) -> laravel::Result<()> {
        let slug = &plugin.entry.slug;
        let Some(place) = place_of(slug).await? else {
            return Ok(());
        };
        let is_due = || late().filter(col("slug").eq(slug) & col("next_at").le(now()));
        let has_news = !LaravelStore::new().changes_after(Seq(place), 1).await?.is_empty();
        if !has_news && !is_due().exists().await? {
            return Ok(());
        }
        let mine = || places().filter(col("slug").eq(slug) & col("held_by").eq(self.copy));
        let free = col("held_until").is_null() | col("held_until").lt(now());
        let hold = values! { held_by: self.copy, held_until: now() + HELD_FOR };
        let taken = places().filter(col("slug").eq(slug) & free).update(hold).await?;
        if taken == 0 {
            return Ok(());
        }
        let still_there = || async {
            match mine().update(values! { held_until: now() + HELD_FOR }).await {
                Ok(1..) => None,
                // It's somebody else's, or the plugin was turned off.
                Ok(0) => Some(Ok(())),
                Err(error) => Some(Err(error)),
            }
        };
        let work = async {
            self.tell_news(plugin).await?;
            self.try_again(plugin).await
        };
        let told = beside(STILL_THERE, work, still_there).await;
        mine()
            .update(values! { held_by: None::<Uuid>, held_until: None::<Timestamp> })
            .await?;
        told
    }

    async fn tell_news(&self, plugin: &Ready) -> laravel::Result<()> {
        let slug = &plugin.entry.slug;
        loop {
            // Anew each time: the plugin may have been turned off and on meanwhile.
            let Some(place) = place_of(slug).await? else {
                return Ok(());
            };
            let mut batch = LaravelStore::new().changes_after(Seq(place), AT_ONCE).await?;
            let is_all = batch.len() < AT_ONCE as usize;
            if !is_all {
                leave_half(&mut batch);
            }
            let Some(last) = batch.last().map(|change| change.seq.0) else {
                return Ok(());
            };
            let events = events(&batch, plugin).await?;
            let mut failed = Vec::new();
            let mut reached = last;
            for some in events
                .chunk_by(|a, b| a.hook == b.hook)
                .flat_map(|some| some.chunks(IN_A_CALL))
            {
                match call(plugin, some).await? {
                    Told::Yes => {}
                    Told::Failed(why) => failed.extend(some.iter().map(|event| (*event, why.clone()))),
                    Told::NotNow => {
                        // The place is before this one.
                        reached = some.first().map_or(last, |event| event.begins - 1);
                        break;
                    }
                }
            }
            db::transaction(async |_| {
                let moved = places()
                    .filter(col("slug").eq(slug) & col("held_by").eq(self.copy) & col("place").eq(place))
                    .update(values! { place: reached })
                    .await?;
                // Nobody waits for what is somebody else's now.
                if moved == 1 {
                    for (event, why) in &failed {
                        put_aside(slug, event, why).await?;
                    }
                }
                Ok(())
            })
            .await?;
            if is_all || reached < last {
                return Ok(());
            }
        }
    }

    /// What it failed at before, one by one: what is wrong may be about only one of them.
    async fn try_again(&self, plugin: &Ready) -> laravel::Result<()> {
        let slug = &plugin.entry.slug;
        let due: Vec<Late> = late()
            .use_write_connection()
            .filter(col("slug").eq(slug) & col("next_at").le(now()))
            .order_by("number")
            .limit(u64::from(AT_ONCE))
            .select(["id", "hook", "number", "entry_id", "happened_at", "tries", "first_at"])
            .get()
            .await?;
        for one in due {
            let row = || late().filter(col("id").eq(one.id));
            // The version that is used now may not listen for it any more.
            let hook = Hook::find(&one.hook).filter(|hook| plugin.entry.hooks.contains_key(hook.name()));
            let Some(hook) = hook else {
                row().delete().await?;
                continue;
            };
            let event = Event {
                hook,
                number: one.number,
                at: one.happened_at.as_millisecond(),
                id: crate::changes::id(one.entry_id),
                begins: one.number,
            };
            match call(plugin, &[event]).await? {
                Told::Yes => drop(row().delete().await?),
                Told::NotNow => return Ok(()),
                Told::Failed(why) if now() >= one.first_at + TRIED_FOR => {
                    tracing::error!(
                        plugin = slug,
                        hook = one.hook,
                        number = one.number,
                        why,
                        "a plugin couldn't do \
                        this for a day, and it's given up"
                    );
                    row().delete().await?;
                }
                Told::Failed(why) => {
                    let next = now() + pause_after(one.tries);
                    row()
                        .update(values! { tries: one.tries + 1, next_at: next, why: why })
                        .await?;
                }
            }
        }
        Ok(())
    }
}

/// Where a plugin is in the stream.
async fn place_of(slug: &str) -> laravel::Result<Option<i64>> {
    places()
        .use_write_connection()
        .filter(col("slug").eq(slug))
        .value("place")
        .await
}

fn pause_after(tries: i32) -> Duration {
    let last = PAUSES.len() - 1;
    let tried = usize::try_from(tries - 1).unwrap_or_default();
    Duration::from_mins(PAUSES[tried.min(last)])
}

async fn put_aside(slug: &str, event: &Event, why: &str) -> laravel::Result<()> {
    // When the server stopped in between, it's there already.
    let row = values! {
        id: uuid7(), slug: slug, hook: event.hook.name(), number: event.number, entry_id: crate::changes::uuid(event.id),
        happened_at: Timestamp::from_millisecond(event.at)?, tries: 1, first_at: now(), next_at: now() + pause_after(1),
        why: why,
    };
    late().insert_or_ignore(row).await?;
    Ok(())
}

/// Leave the last action for the next time: the rest of it may not be here yet. Unless it's all there is.
fn leave_half(batch: &mut Vec<StoredChange>) {
    let last = batch.last().map(|change| change.event.operation_id);
    let whole = batch.iter().rposition(|change| Some(change.event.operation_id) != last);
    if let Some(whole) = whole {
        batch.truncate(whole + 1);
    }
}

/// What of these changes the plugin wants to hear, in order. An action changes several rows of an entry, and it's one thing
/// that happened. Its number is that of the first of them.
async fn events(batch: &[StoredChange], plugin: &Ready) -> laravel::Result<Vec<Event>> {
    let hooked = |hook: Hook| plugin.entry.hooks.contains_key(hook.name());
    let mut events = Vec::new();
    let mut saved = BTreeSet::new();
    let mut begins = BTreeMap::new();
    for change in batch {
        let event = &change.event;
        let begins = *begins.entry(event.operation_id).or_insert(change.seq.0);
        if !matches!(event.kind, Kind::Post | Kind::Draft) {
            continue;
        }
        // It doesn't hear itself (Decision 15).
        if event.actor.kind == ActorKind::Plugin && event.actor.id.as_ref() == Some(&plugin.entry.slug) {
            continue;
        }
        let mut add = |hook| {
            if hooked(hook) {
                events.push(Event {
                    hook,
                    number: change.seq.0,
                    at: event.created_at.unix_millis(),
                    id: event.entity_id,
                    begins,
                });
            }
        };
        let is_first = saved.insert((event.operation_id, event.entity_id));
        if event.kind == Kind::Post && event.operation == Operation::Delete {
            add(Hook::DeletedPost);
            continue;
        }
        // Deleting an entry deletes its working copy with it.
        let is_deleted = event.action.as_deref() == Some(DELETE);
        if is_first && !is_deleted {
            add(Hook::SavePost);
        }
        if event.kind == Kind::Post
            && [Hook::PublishPost, Hook::UnpublishPost, Hook::TrashedPost]
                .into_iter()
                .any(hooked)
            && let Some(hook) = became(change).await?
        {
            add(hook);
        }
    }
    Ok(events)
}

const DELETE: &str = componentor_core::access::Action::Delete.as_str();

/// What a change of an entry did to what visitors see. The history knows how it was before and after.
async fn became(change: &StoredChange) -> laravel::Result<Option<Hook>> {
    let event = &change.event;
    let status = async |number: u64| -> laravel::Result<Option<PostStatus>> {
        let revision = LaravelStore::new()
            .revision(Kind::Post, event.entity_id, number)
            .await?;
        let status = revision.and_then(|revision| revision.snapshot["values"]["status"].as_str()?.parse().ok());
        Ok(status)
    };
    let after = status(event.revision).await?;
    let is_live = |status: Option<PostStatus>| status.is_some_and(|status| status.is_live());
    if is_live(after) {
        return Ok(Some(Hook::PublishPost));
    }
    if event.revision < 2 || !event.fields.iter().any(|field| field == "status") {
        return Ok(None);
    }
    if after == Some(PostStatus::Trash) {
        return Ok(Some(Hook::TrashedPost));
    }
    Ok(is_live(status(event.revision - 1).await?).then_some(Hook::UnpublishPost))
}

/// Tell the plugin about these, which are all for the same hook.
async fn call(plugin: &Ready, events: &[Event]) -> laravel::Result<Told> {
    let Some(first) = events.first() else {
        return Ok(Told::Yes);
    };
    let Some(hooked) = plugin.entry.hooks.get(first.hook.name()) else {
        return Ok(Told::Yes);
    };
    let happened = as_they_are(events).await?;
    if happened.is_empty() {
        return Ok(Told::Yes);
    }
    let input = serde_json::to_value(happened)?;
    let answer = plugin.call(None, Purpose::Background, &hooked.function, &input).await;
    Ok(match answer {
        Ok(_) => Told::Yes,
        Err(Failed::Paused(_) | Failed::CannotStart(_) | Failed::Busy) => Told::NotNow,
        Err(why) => {
            tracing::warn!(plugin = plugin.entry.slug, hook = first.hook.name(), %why, "an action failed, and is tried \
                again later");
            Told::Failed(why.to_string().chars().take(LONGEST).collect())
        }
    })
}

/// The events with their entries, as those are by now. What isn't for everybody is only said to be there. Templates are the look
/// of the site and not something on it, so no plugin hears of them.
async fn as_they_are(events: &[Event]) -> laravel::Result<Vec<Happened>> {
    let storage = LaravelStore::new();
    let ids: BTreeSet<_> = events.iter().map(|event| event.id).collect();
    let query = Query::new(Kind::Post)
        .filter(Filter::In {
            target: Target::Column("id".into()),
            values: ids.into_iter().map(Scalar::Id).collect(),
        })
        .limit(u32::try_from(IN_A_CALL)?);
    let mut posts = BTreeMap::new();
    for record in &storage.query(&query).await?.records {
        let post = Post::from_record(record)?;
        posts.insert(post.id, post);
    }
    let host = laravel::resolve::<ServerHost>().await?;
    let visitors = Visitors::new(&storage, host.elements()).await?;
    let mut found = BTreeMap::new();
    for (id, post) in posts {
        let is_public = post.status == PostStatus::Publish;
        let address = match visitors.as_ref().filter(|_| is_public) {
            Some(visitors) => visitors.address(&post).await?,
            None => None,
        };
        let title = address.is_some().then(|| post.title.clone());
        found.insert(id, (super::entry(&post, address), title));
    }
    Ok(events
        .iter()
        .filter(|event| {
            !found
                .get(&event.id)
                .is_some_and(|(entry, _)| entry.ty == template::TYPE)
        })
        .map(|event| {
            let (entry, title) = found.get(&event.id).cloned().unzip();
            Happened {
                number: event.number,
                at: event.at,
                id: event.id.to_string(),
                entry,
                title: title.flatten(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_tried_again_further_and_further_apart() {
        let minutes: Vec<_> = (0..9).map(|tries| pause_after(tries).as_secs() / 60).collect();
        assert_eq!(minutes, [1, 1, 5, 15, 60, 180, 360, 360, 360]);
    }
}
