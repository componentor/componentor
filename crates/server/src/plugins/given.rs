//! What plugins give their elements when somebody opens a page (record 0018, Decisions 35, 38 and 39).
//!
//! **A page stays quick.** What an element was given is kept in the database, and used until something it was made from
//! changes: a table or the settings of the plugin, or what is published. Each of these has a number, which goes up with
//! every change. The site sees by itself what a function has asked for. What came from elsewhere is good for some time. After
//! that the next visitor still gets it at once, and it's made again meanwhile.
//!
//! **A page without such elements asks nobody,** and one with them asks the database twice, however many there are.
//!
//! **What isn't right any more is never shown,** also when nobody can make it again because the plugin is off, paused or slow:
//! somebody may have deleted or unpublished what was in it. Then the element shows only what is inside it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};
use std::time::Duration;

use componentor_accounts::session::now;
use componentor_core::content::media;
use componentor_core::page::{Elements, FromPlugins, Wanted};
use componentor_core::ports::Seq;
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Brought;
use componentor_plugin_sdk::elements::{Asked, Element};
use componentor_plugin_sdk::hooks::Entry;
use componentor_store_laravel::LaravelStore;
use futures_util::future::join_all;
use laravel::db::{self, FromRow, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::remembered::Known;
use super::set::{How, Ready, Set};
use super::store;
use crate::http::handlers::visitors::{Asks, MadeFor};

/// So long an answer is good that comes from elsewhere, when the plugin says nothing.
const USUALLY: u32 = 300;
/// A longer answer is made each time.
const LONGEST: usize = 200_000;
/// What nobody has made again for so long is deleted. It's made when somebody opens the page.
const KEPT_FOR: Duration = Duration::from_hours(30 * 24);
/// The number of the settings.
pub const SETTINGS: &str = "settings";

/// The name of the number of a table.
pub fn of_table(table: &str) -> String {
    format!("table {table}")
}

/// Something that answers were made from is another now. In the transaction that changes it.
pub async fn has_changed(slug: &str, what: &str) -> laravel::Result<()> {
    let one = || db::table("package_stamps").filter(col("slug").eq(slug) & col("what").eq(what));
    let goes_up = values! { number: col("number") + 1 };
    if one().update(goes_up.clone()).await? == 0 {
        db::table("package_stamps")
            .insert_or_ignore(values! { slug: slug, what: what, number: 0 })
            .await?;
        one().update(goes_up).await?;
    }
    Ok(())
}

/// What a function has asked for during one call.
#[derive(Debug, Default)]
pub struct Sources(Mutex<What>);

#[derive(Debug, Default, Clone)]
struct What {
    /// The names of their numbers.
    stamps: BTreeSet<String>,
    published: bool,
    elsewhere: bool,
}

impl Sources {
    fn note(&self, note: impl FnOnce(&mut What)) {
        note(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub(super) fn table(&self, name: &str) {
        self.note(|what| {
            what.stamps.insert(of_table(name));
        });
    }

    pub(super) fn settings(&self) {
        self.note(|what| {
            what.stamps.insert(SETTINGS.to_owned());
        });
    }

    pub(super) fn published(&self) {
        self.note(|what| what.published = true);
    }

    pub(super) fn elsewhere(&self) {
        self.note(|what| what.elsewhere = true);
    }

    fn take(&self) -> What {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What a kept answer was made from.
#[derive(Debug, Serialize, Deserialize)]
struct From {
    /// The version of the plugin. Another one can say something else.
    version: String,
    stamps: BTreeMap<String, i64>,
    /// The last change that there was in the site, when it shows what is published.
    change: Option<i64>,
    /// Good until then, in milliseconds.
    until: Option<i64>,
}

#[derive(FromRow)]
struct Row {
    id: String,
    sources: String,
    content: String,
}

/// The page that somebody opens, and what its elements want.
#[derive(Debug)]
pub struct Opened<'a> {
    pub set: &'a Set,
    pub elements: &'a Elements,
    pub wanted: Vec<Wanted>,
    pub language: &'a str,
    pub asks: Asks<'a>,
}

/// What its elements get.
#[derive(Debug, Default)]
pub struct Got {
    pub given: FromPlugins,
    /// Who gets the same.
    pub made_for: MadeFor,
}

/// An element with what is known about how to give it something.
struct One<'a> {
    wanted: Wanted,
    /// What it's shown for: the page, or one of the entries in a list.
    entry: Option<Entry>,
    /// None when the plugin isn't on.
    plugin: Option<&'a Arc<Ready>>,
    brought: Brought,
    function: String,
    id: String,
    /// What the plugin calls whoever has opened the page, when it knows them.
    key: Option<String>,
}

impl One<'_> {
    fn slug(&self) -> &str {
        slug_of(&self.wanted.ty)
    }
}

fn slug_of(ty: &str) -> &str {
    ty.split_once('/').map_or(ty, |(slug, _)| slug)
}

fn milliseconds() -> i64 {
    now().as_millisecond()
}

/// What the site knows now about what answers are made from.
struct Now {
    stamps: HashMap<(String, String), i64>,
    change: Option<i64>,
}

impl Now {
    async fn read(slugs: &BTreeSet<&str>) -> laravel::Result<Self> {
        #[derive(FromRow)]
        struct Stamp {
            slug: String,
            what: String,
            number: i64,
        }
        let all: Vec<Stamp> = db::table("package_stamps")
            .use_write_connection()
            .filter(col("slug").is_in(slugs.iter().copied()))
            .select(["slug", "what", "number"])
            .get()
            .await?;
        let stamps = all.into_iter().map(|one| ((one.slug, one.what), one.number));
        Ok(Self {
            stamps: stamps.collect(),
            change: None,
        })
    }

    async fn know_the_last_change(&mut self) -> laravel::Result<i64> {
        if let Some(change) = self.change {
            return Ok(change);
        }
        let Seq(change) = crate::live::head().await?;
        self.change = Some(change);
        Ok(change)
    }

    fn stamp(&self, slug: &str, what: &str) -> i64 {
        let key = (slug.to_owned(), what.to_owned());
        self.stamps.get(&key).copied().unwrap_or_default()
    }
}

/// How good a kept answer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    Good,
    /// It was good long enough, and is still better than waiting.
    Old,
    /// Something it shows has changed.
    Wrong,
}

/// Get what the elements of a page need.
///
/// # Errors
///
/// Fails when the database does. Whatever a plugin does, there's an answer.
pub async fn give(mut opened: Opened<'_>) -> laravel::Result<Got> {
    let mut got = Got::default();
    let wanted = std::mem::take(&mut opened.wanted);
    if wanted.is_empty() {
        return Ok(got);
    }
    let (mut each, mut kept) = (Vec::new(), Vec::new());
    for wanted in wanted {
        let ready = opened.set.plugin(slug_of(&wanted.ty));
        let plugin = ready.filter(|ready| ready.running().is_some());
        let own = opened.set.own_elements(slug_of(&wanted.ty));
        let Some((brought, function)) = own.and_then(|own| own.gives(&wanted.ty, wanted.version)) else {
            continue;
        };
        let known = plugin
            .zip(opened.asks.headers)
            .filter(|_| brought.each_visitor || brought.remembers);
        let key = known.and_then(|(plugin, headers)| Some(Known::read(plugin, headers)?.key()));
        let made_for = match (brought.each_visitor, brought.remembers) {
            (true, _) => MadeFor::OneUser,
            (_, true) if key.is_some() => MadeFor::OneUser,
            // Whoever is remembered from tomorrow on gets another page here then.
            (_, true) => MadeFor::Visitors,
            _ => MadeFor::Everyone,
        };
        let entry = opened.asks.entry_for(&wanted.about, opened.language);
        // Everything that the function gets, so an answer to anything else is another one.
        let about = json!([wanted.ty, wanted.version, wanted.props, opened.language, entry]);
        let hash = Sha256::digest(about.to_string());
        let one = One {
            id: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
            brought: brought.clone(),
            function: function.to_owned(),
            plugin,
            entry,
            wanted,
            key,
        };
        got.made_for = got.made_for.max(made_for);
        if made_for == MadeFor::OneUser {
            each.push(one);
        } else {
            kept.push(one);
        }
    }
    let own = join_all(each.iter().map(|one| async {
        let answer = ask(one.plugin?, one, &opened, Purpose::Visitor).await;
        Some((&one.wanted, answer?.0))
    }));
    let (own, kept) = tokio::join!(own, give_kept(&kept, &opened));
    let mut pictures = Vec::new();
    for (Wanted { key, ty, version, .. }, given) in own.into_iter().flatten().chain(kept?) {
        pictures.extend(opened.elements.pictures_given(ty, *version, &given));
        got.given.put(key.clone(), given);
    }
    // They aren't kept with the answer: one that somebody replaces or deletes is another one here at once.
    if !pictures.is_empty() {
        got.given.pictures = media::with_ids(&LaravelStore::new(), pictures).await?;
    }
    Ok(got)
}

async fn give_kept<'a>(all: &'a [One<'_>], opened: &Opened<'_>) -> laravel::Result<Vec<(&'a Wanted, Value)>> {
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let slugs: BTreeSet<_> = all.iter().map(One::slug).collect();
    let rows = rows(all.iter().map(|one| one.id.clone()).collect()).await?;
    let mut now = Now::read(&slugs).await?;
    let mut found = Vec::new();
    for one in all {
        let row = rows.get(&one.id);
        let content = row.and_then(|row| read(one, opened.elements, &row.content));
        let is = match (row, &content) {
            (Some(row), Some(_)) => how_good(one, &row.sources, &mut now).await?,
            _ => Is::Wrong,
        };
        found.push((one, is, content));
    }
    if found
        .iter()
        .any(|(one, is, _)| *is == Is::Wrong && one.plugin.is_some())
    {
        now.know_the_last_change().await?;
    }
    let now = &now;
    let made = found.into_iter().map(|(one, is, content)| async move {
        let given = match is {
            Is::Good => content?,
            Is::Old => {
                if let Some(plugin) = one.plugin {
                    make_soon(plugin, one, opened);
                }
                content?
            }
            Is::Wrong => make(one.plugin?, one, opened, now).await?,
        };
        Some((&one.wanted, given))
    });
    Ok(join_all(made).await.into_iter().flatten().collect())
}

async fn rows(ids: Vec<String>) -> laravel::Result<HashMap<String, Row>> {
    let rows: Vec<Row> = db::table("package_given")
        .use_write_connection()
        .filter(col("id").is_in(ids))
        .select(["id", "sources", "content"])
        .get()
        .await?;
    Ok(rows.into_iter().map(|row| (row.id.clone(), row)).collect())
}

fn read(one: &One<'_>, elements: &Elements, content: &str) -> Option<Value> {
    let content = serde_json::from_str(content).ok()?;
    elements.check_given(&one.wanted.ty, one.wanted.version, &content).ok()
}

async fn how_good(one: &One<'_>, sources: &str, now: &mut Now) -> laravel::Result<Is> {
    let Ok(from) = serde_json::from_str::<From>(sources) else {
        return Ok(Is::Wrong);
    };
    let is_same = |(what, number): (&String, &i64)| now.stamp(one.slug(), what) == *number;
    // One that is off says nothing else.
    let is_another = |plugin: &Arc<Ready>| from.version != plugin.entry.version_id.to_string();
    if one.plugin.is_some_and(is_another) || !from.stamps.iter().all(is_same) {
        return Ok(Is::Wrong);
    }
    if let Some(change) = from.change
        && now.know_the_last_change().await? != change
    {
        return Ok(Is::Wrong);
    }
    let is_old = from.until.is_some_and(|until| until < milliseconds());
    Ok(if is_old { Is::Old } else { Is::Good })
}

fn input(one: &One<'_>, opened: &Opened<'_>) -> Asked {
    let query = opened.asks.query.filter(|_| one.brought.each_visitor);
    let query = form_urlencoded::parse(query.unwrap_or_default().as_bytes());
    Asked {
        element: Element {
            ty: one.wanted.ty.clone(),
            props: one.wanted.props.clone(),
        },
        language: opened.language.to_owned(),
        entry: one.entry.clone(),
        query: query.into_owned().collect(),
        key: one.key.clone(),
    }
}

/// Call the function. Gives the answer as the element shows it, as the plugin gave it, and what it was made from.
async fn ask(plugin: &Ready, one: &One<'_>, opened: &Opened<'_>, purpose: Purpose) -> Option<(Value, Value, What)> {
    let how = How {
        // Whoever opens the page has written the query, and whoever builds one can try anything. Neither may pause a plugin.
        is_strangers: one.brought.each_visitor || one.key.is_some() || !opened.asks.is_public,
        ..How::new(purpose)
    };
    ask_for(plugin, one, opened.elements, &input(one, opened), how).await
}

async fn ask_for(
    plugin: &Ready,
    one: &One<'_>,
    elements: &Elements,
    input: &Asked,
    how: How,
) -> Option<(Value, Value, What)> {
    let input = serde_json::to_value(input).ok()?;
    let sources = Arc::new(Mutex::new(What::default()));
    let how = How {
        only_reads: true,
        ..how
    };
    let Wanted { ty, version, .. } = &one.wanted;
    let read = |given: Value| {
        let checked = elements.check_given(ty, *version, &given);
        checked.map(|shown| (shown, given)).map_err(|error| error.to_string())
    };
    let answer = plugin
        .ask(how, &one.function, &input, read, |answers| {
            *sources.lock().unwrap_or_else(PoisonError::into_inner) = answers.sources.take();
        })
        .await;
    match answer {
        Ok((shown, given)) => {
            let what = std::mem::take(&mut *sources.lock().unwrap_or_else(PoisonError::into_inner));
            Some((shown, given, what))
        }
        // Those are said where they happen, and not for each visitor.
        Err(Failed::Paused(_) | Failed::CannotStart(_)) => None,
        Err(why) => {
            tracing::warn!(plugin = plugin.entry.slug, element = ty, %why, "an element got nothing");
            None
        }
    }
}

type Turns = Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>;
/// Of many visitors at once, one lets it be made, and the others wait for that.
static TURNS: LazyLock<Turns> = LazyLock::new(Turns::default);

fn turn(id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(turn) = turns.get(id).and_then(Weak::upgrade) {
        return turn;
    }
    turns.retain(|_, turn| turn.strong_count() > 0);
    let turn = Arc::default();
    turns.insert(id.to_owned(), Arc::downgrade(&turn));
    turn
}

/// Until it's made, and never longer than a visitor waits for a plugin: one that is made without anybody waiting may take
/// more.
async fn wait_for(turn: &tokio::sync::Mutex<()>) {
    let _made = tokio::time::timeout(Purpose::Visitor.limits().all, turn.lock()).await;
}

async fn make(plugin: &Ready, one: &One<'_>, opened: &Opened<'_>, now: &Now) -> Option<Value> {
    if !opened.asks.is_public {
        return Some(ask(plugin, one, opened, Purpose::Visitor).await?.0);
    }
    let turn = turn(&one.id);
    let Ok(_mine) = turn.try_lock() else {
        // Somebody lets it be made now.
        wait_for(&turn).await;
        return made_by_another(one, opened).await.ok()?;
    };
    let (shown, given, what) = ask(plugin, one, opened, Purpose::Visitor).await?;
    keep(plugin, one, now, &given, what).await;
    Some(shown)
}

/// What has been kept meanwhile, unless something has changed again since.
async fn made_by_another(one: &One<'_>, opened: &Opened<'_>) -> laravel::Result<Option<Value>> {
    let mut now = Now::read(&BTreeSet::from([one.slug()])).await?;
    let rows = rows(vec![one.id.clone()]).await?;
    let Some(row) = rows.get(&one.id) else {
        return Ok(None);
    };
    let is = how_good(one, &row.sources, &mut now).await?;
    Ok((is != Is::Wrong)
        .then(|| read(one, opened.elements, &row.content))
        .flatten())
}

/// Make it again without anybody waiting for it.
fn make_soon(plugin: &Arc<Ready>, one: &One<'_>, opened: &Opened<'_>) {
    if !opened.asks.is_public {
        return;
    }
    let (plugin, elements, input) = (Arc::clone(plugin), opened.elements.clone(), input(one, opened));
    let one = One {
        wanted: one.wanted.clone(),
        entry: one.entry.clone(),
        plugin: None,
        brought: one.brought.clone(),
        function: one.function.clone(),
        id: one.id.clone(),
        key: None,
    };
    let work = async move {
        let turn = turn(&one.id);
        let Ok(_mine) = turn.try_lock() else {
            return Ok(());
        };
        let mut now = Now::read(&BTreeSet::from([one.slug()])).await?;
        now.know_the_last_change().await?;
        if let Some((_, given, what)) = ask_for(&plugin, &one, &elements, &input, How::new(Purpose::Saving)).await {
            keep(&plugin, &one, &now, &given, what).await;
        }
        Ok(())
    };
    if let Err(error) = laravel::task::background(work) {
        tracing::warn!(%error, "an element isn't made again");
    }
}

/// Keep an answer. The numbers in `now` are from before it was made, so whatever has changed since makes it wrong.
async fn keep(plugin: &Ready, one: &One<'_>, now: &Now, given: &Value, what: What) {
    let content = given.to_string();
    if content.len() > LONGEST {
        tracing::warn!(element = one.wanted.ty, "an element gets too much to keep");
        return;
    }
    let seconds = i64::from(one.brought.keeps.unwrap_or(USUALLY));
    let is_timed = what.elsewhere || one.brought.keeps.is_some();
    let stamps = what.stamps.into_iter();
    let from = From {
        version: plugin.entry.version_id.to_string(),
        stamps: stamps
            .map(|what| (what.clone(), now.stamp(one.slug(), &what)))
            .collect(),
        change: now.change.filter(|_| what.published),
        until: is_timed.then(|| milliseconds() + seconds * 1_000),
    };
    if let Err(error) = write(one, &from, &content).await {
        // The page is there all the same.
        tracing::warn!(%error, "what an element was given can't be kept");
    }
}

/// Not as an upsert: a MariaDB that is reached as `mysql://` doesn't know how MySQL writes one.
async fn write(one: &One<'_>, from: &From, content: &str) -> laravel::Result<()> {
    let (id, slug) = (one.id.as_str(), one.slug());
    let sources = serde_json::to_string(from)?;
    let sources = sources.as_str();
    let row = values! { sources: sources, content: content, made_at: now() };
    let table = || db::table("package_given");
    if table().filter(col("id").eq(id)).update(row).await? == 0 {
        table()
            .insert_or_ignore(values! { id: id, slug: slug, sources: sources, content: content, made_at: now() })
            .await?;
    }
    // Somebody may have deleted what is in it while it was made. Then it doesn't stay behind either.
    let now = Now::read(&BTreeSet::from([slug])).await?;
    if !from
        .stamps
        .iter()
        .all(|(what, number)| now.stamp(slug, what) == *number)
    {
        table().filter(col("id").eq(id)).delete().await?;
    }
    Ok(())
}

/// Forget what a plugin gave, because somebody is deleted from what it knows. In the transaction that does it.
pub(super) async fn forget(slug: &str) -> laravel::Result<()> {
    db::table("package_given").filter(col("slug").eq(slug)).delete().await?;
    Ok(())
}

/// Forget everything of a plugin that is deleted for good.
pub(super) async fn delete(slug: &str) -> laravel::Result<()> {
    for table in ["package_given", "package_stamps"] {
        db::table(table).filter(col("slug").eq(slug)).delete().await?;
    }
    Ok(())
}

/// Delete what nobody has opened for long. What a plugin that is off has left stays, because nobody could make it again.
pub(super) async fn clean_up() -> laravel::Result<()> {
    let installed = store::installed().await?;
    let on: Vec<_> = installed
        .iter()
        .filter(|one| one.status == store::ON && one.paused_at.is_none())
        .map(|one| one.slug.clone())
        .collect();
    if !on.is_empty() {
        db::table("package_given")
            .filter(col("slug").is_in(on) & col("made_at").lt(now() - KEPT_FOR))
            .delete()
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn no_visitor_waits_for_long_while_it_is_made() {
        let turn = tokio::sync::Mutex::new(());
        let _made_by_another = turn.lock().await;
        let began = tokio::time::Instant::now();
        wait_for(&turn).await;
        assert_eq!(began.elapsed().as_secs(), 2);
    }
}
