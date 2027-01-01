//! The first page after signing in: what someone needs to do about their own way in, and what is going on.

use std::collections::BTreeMap;

use componentor_accounts::audit::ENTRIES_FOR;
use componentor_accounts::session::now;
use componentor_accounts::{passkeys, proxies, second_step};
use componentor_core::access::roles::{CREATE_USERS, INSTALL_PLUGINS, MANAGE_OPTIONS};
use componentor_core::content::PostStatus;
use componentor_core::operations::{Content, Find, FoundEntry};
use componentor_core::ports::{ChangeQuery, Storage as _, StoredChange};
use componentor_core::{ActorKind, Timestamp};
use componentor_store_laravel::LaravelStore;
use laravel::prelude::*;
use laravel::view::ViewData;
use serde::Serialize;

use super::content::{Names, Row, When, Who, caller, did, list_of, name_of, types_for};
use super::visit::Visit;
use crate::api::ServerHost;
use crate::contact;
use crate::event_log::{self, Through};
use crate::people::{Person, passkeys_work, passwords};
use crate::start::lasting::Lasting;
use crate::updates::Updates;

/// How many entries each of the lists has.
const A_FEW: u32 = 6;

/// Where the site's content is, if it's gone when the container is.
pub async fn lost() -> laravel::Result<Option<String>> {
    let lasting = laravel::resolve::<Lasting>().await?;
    Ok(lasting.lost.first().map(|folder| folder.display().to_string()))
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let has_password = passwords::has(person.id).await?;
    let has_own = has_password || passkeys::has_any(person.id).await?;
    let codes_left = second_step::codes_left(person.id).await?;

    let types = types_for(person).await?;
    let mut buttons = Vec::new();
    let mut names = Vec::new();
    for ty in &types {
        let base = list_of(&ty.name);
        buttons.push(data! { ty => ty.name, base });
        names.push((ty.name.clone(), name_of(&visit, ty)?));
    }
    let types: Vec<&str> = types.iter().map(|ty| ty.name.as_str()).collect();
    let recent = newest(person, &host, &types, &Find::default()).await?;
    let drafts = Find {
        status: Some(PostStatus::Draft),
        ..Find::default()
    };
    let changed = Find {
        status: Some(PostStatus::Publish),
        changed: true,
        ..Find::default()
    };
    let mut waiting = newest(person, &host, &types, &drafts).await?;
    waiting.extend(newest(person, &host, &types, &changed).await?);
    first(&mut waiting);

    let people = Names::behind(&[recent.as_slice(), &waiting].concat()).await?;
    let rows = |entries: &[FoundEntry]| -> Vec<Row> {
        entries
            .iter()
            .map(|entry| Row::new(&visit, person, &people, entry))
            .collect()
    };
    let by_ai = by_ai(&visit, person, &host).await?;
    // Only from the administrator's own request. A stranger can send such a header too, but not in here.
    let proxy = proxies::untrusted(&visit.request).filter(|_| person.access.has(MANAGE_OPTIONS));
    let newer = if person.access.has(MANAGE_OPTIONS) {
        laravel::resolve::<Updates>().await?.newer().await?
    } else {
        None
    };
    let lost = if person.access.has(MANAGE_OPTIONS) {
        lost().await?
    } else {
        None
    };
    let full = nearly_full(&visit, person).await?;
    let data = data! {
        lost, newer, full, version => contact::VERSION, proxy, by_ai, was_here => person.away_since.is_some(),
        log => event_log::may_read(&person.access).then(|| format!("{}?through={}", super::log::LOG, Through::Ai.as_str())),
        needs_way_in => !has_password && !passwords::can_go(person.id).await?, passkeys_work => passkeys_work(),
        needs_codes => has_own && codes_left <= second_step::FEW,
        codes_left,
        may_invite => person.access.has(CREATE_USERS),
        types => names.into_iter().collect::<BTreeMap<_, _>>(),
        buttons, recent => rows(&recent), waiting => rows(&waiting),
    };
    visit.page("home", data).await
}

/// The plugins that soon can't keep more, for those who can do something about it.
#[cfg(unix)]
async fn nearly_full(visit: &Visit, person: &Person) -> laravel::Result<Vec<ViewData>> {
    let mut all = Vec::new();
    if !person.access.has(INSTALL_PLUGINS) {
        return Ok(all);
    }
    for plugin in crate::plugins::of(&visit.request).plugins() {
        if plugin.is_nearly_full().await?
            && let Some(manifest) = plugin.manifest()
        {
            let name = manifest.name.in_language(visit.language.tag()).to_owned();
            all.push(data! { name, slug => manifest.slug.clone() });
        }
    }
    Ok(all)
}

/// It has no plugins here.
#[cfg(not(unix))]
async fn nearly_full(_: &Visit, _: &Person) -> laravel::Result<Vec<ViewData>> {
    Ok(Vec::new())
}

/// What one AI tool did to one entry since someone was last here.
#[derive(Debug, Serialize)]
struct ByAi {
    entry: String,
    title: String,
    /// Whether there is a page to open. It isn't there when it was deleted since.
    is_there: bool,
    who: Who,
    /// The last thing it did.
    did: String,
    /// How many changes it made.
    times: usize,
    when: When,
}

/// How many changes are read at once, and how often. Someone who may see few entries may have to look far.
const CHANGES: u32 = 200;
const LOOKS: usize = 5;

/// What AI tools did since this person was last here, to the entries that they may see the history of. The first time
/// it's everything, as far back as the Event log goes.
async fn by_ai(visit: &Visit, person: &Person, host: &ServerHost) -> laravel::Result<Vec<ByAi>> {
    let storage = LaravelStore::new();
    let content = Content::new(&storage, host);
    let log_begins = Timestamp::from_unix_millis((now() - ENTRIES_FOR).as_millisecond());
    let since = person
        .away_since
        .map_or(log_begins, |since| Timestamp::from_unix_millis(since.as_millisecond()));
    let mut found: Vec<ByAi> = Vec::new();
    // The change that was counted last for each. One change can write several rows.
    let mut last = BTreeMap::new();
    let mut before = None;
    for _ in 0..LOOKS {
        let query = ChangeQuery {
            actor_kind: Some(ActorKind::McpClient),
            named: true,
            since: Some(since),
            before,
            newest_first: true,
            limit: CHANGES,
            ..ChangeQuery::default()
        };
        let changes = storage.changes(&query).await?;
        let called = content
            .called(&caller(person), changes.iter().map(|change| change.event.entity_id))
            .await?;
        for StoredChange { event, .. } in &changes {
            let Some(entry) = called.get(&event.entity_id) else {
                continue;
            };
            let id = event.entity_id.to_string();
            let who = Names::default().who(visit, person, &event.actor);
            let is_new = last.insert((id.clone(), who.name.clone()), event.operation_id) != Some(event.operation_id);
            if let Some(one) = found.iter_mut().find(|one| one.entry == id && one.who == who) {
                one.times += usize::from(is_new);
            } else if found.len() < A_FEW as usize {
                found.push(ByAi {
                    entry: id,
                    title: entry.title.clone(),
                    is_there: entry.is_there,
                    who,
                    did: did(visit, event.action.as_deref())?,
                    times: 1,
                    when: When::new(visit, event.created_at),
                });
            }
        }
        before = changes.last().map(|change| change.seq);
        if found.len() >= A_FEW as usize || changes.len() < CHANGES as usize {
            break;
        }
    }
    Ok(found)
}

/// The entries of these types that changed last, among those that someone may see the history of.
async fn newest(person: &Person, host: &ServerHost, types: &[&str], find: &Find) -> laravel::Result<Vec<FoundEntry>> {
    let storage = LaravelStore::new();
    let find = Find {
        limit: Some(A_FEW),
        ..find.clone()
    };
    Ok(Content::new(&storage, host)
        .newest(&caller(person), types, &find)
        .await?)
}

fn first(entries: &mut Vec<FoundEntry>) {
    entries.sort_by_key(|entry| std::cmp::Reverse((entry.changed_at, entry.id)));
    entries.truncate(A_FEW as usize);
}
