//! The page Templates: what is around the content of every page, and which of them visitors see (record 0005, decisions 22
//! and 23). Each is made in the builder, as a page is.

mod places;

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::access::{Action, design};
use componentor_core::content::template::{self, Because, On, Part, Rule, WHERE};
use componentor_core::content::{Post, PostStatus};
use componentor_core::operations::{Find, FoundEntry, NewEntry};
use componentor_core::{Id, LanguageTag, Timestamp};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use super::content::{self, Desk, Names, When, Who, caller, no, page_of, sent, state, value};
use super::types::on_site;
use super::visit::{Visit, go};
use crate::api::ServerHost;
use crate::people::Person;
pub use places::Places;

pub const PAGE: &str = "/dashboard/templates";
/// The most of them that are shown.
const MOST: u32 = 100;

pub fn routes(route: &mut Router) {
    route.get(PAGE, show);
    route.post(PAGE, create);
    route.get("/dashboard/templates/{id}/before", before);
}

/// Whether there's a page Templates for this person.
pub fn may_open(person: &Person) -> bool {
    person.access.has(design::CHANGE)
}

/// One template.
#[derive(Debug, Serialize)]
struct Row {
    id: String,
    title: String,
    state: &'static str,
    /// Whether visitors see it somewhere.
    is_seen: bool,
    /// Where it's used, by its rules.
    used: String,
    /// Where another is seen in its place, and why.
    instead: Vec<String>,
    language: String,
    /// The languages that it has no version in: tag and name.
    others: Vec<(String, String)>,
    who: Option<Who>,
    when: When,
    version: String,
    may_unpublish: bool,
    may_trash: bool,
}

/// What there is of one part of a page.
#[derive(Debug, Serialize)]
struct Group {
    part: &'static str,
    rows: Vec<Row>,
    is_own_seen: bool,
    /// What another one can be made for: a type and its name.
    can_be_for: Vec<(String, String)>,
    /// Whether another one can be beside those that there are.
    has_room: bool,
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !may_open(person) {
        return visit.refused().await;
    }
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let entries = match all(&desk, person, None).await {
        Ok(entries) => entries,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let trash = all(&desk, person, Some(PostStatus::Trash)).await?;
    let live = live(&entries);
    let places = Places::of(&visit, &desk, entries.iter().map(|entry| &entry.post.fields)).await?;
    let seen: BTreeSet<Id> = places.seen(&live).into_values().collect();
    let titles = titles(&visit, &entries)?;
    let names = Names::behind(&entries).await?;
    let row = |entry: &FoundEntry| -> laravel::Result<Row> {
        let group = entry.post.translation_group;
        let has = |tag: &LanguageTag| {
            let mut versions = entries.iter().filter(|other| other.post.translation_group == group);
            versions.any(|other| other.post.language == *tag)
        };
        let others = places.languages.iter().filter(|(tag, _)| !has(tag));
        let may = |action| entry.allowed.contains(&action);
        let own = places.languages.iter().find(|(tag, _)| *tag == entry.post.language);
        let part = Part::of(&entry.post.fields).unwrap_or(Part::Header);
        let instead = places.instead_of(&live, entry.id).into_iter().map(|(other, why, on)| {
            let name = titles.get(&other).cloned().unwrap_or_default();
            let args = FluentArgs::from_iter([("places", places.names(&on)), ("name", name)]);
            visit.text_with(&format!("template-instead-{}", name_of(why)), &args)
        });
        Ok(Row {
            id: entry.id.to_string(),
            title: entry.title.clone(),
            state: state(entry.post.status, entry.unpublished_changes),
            is_seen: seen.contains(&entry.id),
            used: places.say(&visit, part, &entry.post.fields)?,
            instead: instead.collect::<laravel::Result<_>>()?,
            language: own.map_or_else(|| entry.post.language.to_string(), |(_, name)| name.clone()),
            others: others.map(|(tag, name)| (tag.to_string(), name.clone())).collect(),
            who: entry.changed_by.as_ref().map(|by| names.who(&visit, person, by)),
            when: When::new(&visit, entry.changed_at),
            version: entry.version.to_string(),
            may_unpublish: may(Action::Unpublish) && entry.post.status.is_live(),
            may_trash: may(Action::Trash),
        })
    };
    let types = content::types_for(person).await?;
    let types = types
        .iter()
        .map(|ty| Ok((ty.name.clone(), content::name_of(&visit, ty)?)));
    let types: Vec<_> = types.collect::<laravel::Result<_>>()?;
    let groups = Part::ALL
        .into_iter()
        .map(|part| {
            let here = entries
                .iter()
                .filter(|entry| Part::of(&entry.post.fields) == Some(part));
            let mut rows: Vec<_> = here.map(row).collect::<laravel::Result<_>>()?;
            // What visitors see comes first.
            rows.sort_by_key(|row| !row.is_seen);
            Ok(Group {
                part: part.as_str(),
                is_own_seen: rows.iter().any(|row| row.is_seen),
                can_be_for: if part == Part::Single {
                    lacking_first(&types, &entries)
                } else {
                    Vec::new()
                },
                has_room: rows.is_empty() || !matches!(part, Part::List | Part::NotFound),
                rows,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let table = if live.is_empty() {
        Vec::new()
    } else {
        places.table(&visit, &live)?
    };
    let data = data! {
        base => PAGE, groups, trash => trash.iter().map(row).collect::<laravel::Result<Vec<_>>>()?,
        only_one_language => places.languages.len() < 2,
        table, titles => titles.iter().map(|(id, title)| (id.to_string(), title)).collect::<BTreeMap<_, _>>(),
    };
    visit.page("templates", data).await
}

/// What happens to the site when this one is published, for whoever is about to do that.
async fn before(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = visit.person.as_ref().filter(|person| may_open(person)) else {
        return Ok(StatusCode::FORBIDDEN.into_response());
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match content::open(&visit, person, &desk, &id).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let entry = opened.entry;
    let Some(part) = Part::of(&entry.fields) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let entries = all(&desk, person, None).await?;
    let now = live(&entries);
    // The site as it is after that.
    let mut then = now.clone();
    then.retain(|post| post.id != entry.id);
    let at = Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond());
    then.push(Post {
        fields: entry.fields.clone(),
        published_at: entry
            .post
            .published_at
            .filter(|_| entry.post.status.is_live())
            .or(Some(at)),
        status: PostStatus::Publish,
        ..entry.post.clone()
    });
    let places = Places::of(&visit, &desk, then.iter().map(|post| &post.fields)).await?;
    let titles = titles(&visit, &entries)?;
    let mut says = Vec::new();
    let mut say = |name: &str, places: String, other: Id| -> laravel::Result<()> {
        let args = FluentArgs::from_iter([
            ("places", places),
            ("name", titles.get(&other).cloned().unwrap_or_default()),
        ]);
        says.push(json!({
            "title": visit.text_with(&format!("template-{name}-title"), &args)?,
            "text": visit.text_with(&format!("template-{name}-text"), &args)?,
        }));
        Ok(())
    };
    let (seen_now, seen_then) = (places.seen(&now), places.seen(&then));
    let groups: BTreeMap<Id, Id> = then
        .iter()
        .chain(&now)
        .map(|post| (post.id, post.translation_group))
        .collect();
    let mut taken: BTreeMap<Id, Vec<_>> = BTreeMap::new();
    for ((of, spot, tag), id) in &seen_then {
        let before = seen_now.get(&(*of, spot.clone(), tag.clone()));
        if let Some(before) = before.filter(|before| *id == entry.id && groups.get(before) != groups.get(id)) {
            taken.entry(*before).or_default().push((spot.clone(), tag.clone()));
        }
    }
    for (other, on) in taken {
        let is_elsewhere = seen_then.values().any(|id| *id == other);
        let name = if is_elsewhere { "replaces-some" } else { "replaces" };
        say(name, places.names(&on), other)?;
    }
    for (other, why, on) in places.instead_of(&then, entry.id) {
        say(&format!("still-{}", name_of(why)), places.names(&on), other)?;
    }
    if part == Part::Single && !entry.page.elements().any(|element| element.ty() == "core/content") {
        says.push(json!({
            "title": visit.text("template-no-content-title")?,
            "text": visit.text("template-no-content-text")?,
        }));
    }
    Ok(Json(json!({ "says": says })).into_response())
}

/// The types, and first those that no template around an entry is for.
fn lacking_first(types: &[(String, String)], entries: &[FoundEntry]) -> Vec<(String, String)> {
    let singles = entries.iter().map(|entry| &entry.post.fields);
    let singles = singles.filter(|fields| Part::of(fields) == Some(Part::Single));
    let rules: Vec<_> = singles.flat_map(Rule::all).filter(|rule| rule.is_there).collect();
    let mut types = types.to_vec();
    types.sort_by_key(|(name, _)| rules.iter().any(|rule| rule.on == On::Type(name.clone())));
    types
}

/// The part of the names of texts that say why one counts.
const fn name_of(why: Because) -> &'static str {
    match why {
        Because::Exact => "exact",
        Because::Language => "language",
        Because::Later => "later",
    }
}

/// Those that visitors can see.
fn live(entries: &[FoundEntry]) -> Vec<Post> {
    let live = entries.iter().filter(|entry| entry.post.status == PostStatus::Publish);
    live.map(|entry| entry.post.clone()).collect()
}

/// What each of them is called.
fn titles(visit: &Visit, entries: &[FoundEntry]) -> laravel::Result<BTreeMap<Id, String>> {
    let nothing = visit.text("no-title")?;
    let title = |entry: &FoundEntry| match entry.title.trim() {
        "" => nothing.clone(),
        title => title.to_owned(),
    };
    Ok(entries.iter().map(|entry| (entry.id, title(entry))).collect())
}

async fn all(desk: &Desk, person: &Person, status: Option<PostStatus>) -> componentor_core::Result<Vec<FoundEntry>> {
    let find = Find {
        post_type: template::TYPE.to_owned(),
        status,
        limit: Some(MOST),
        ..Find::default()
    };
    Ok(desk.content().list(&caller(person), &find).await?.entries)
}

/// Make one, or a version of one in another language, and go to it.
pub async fn create(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !may_open(person) {
        return visit.refused().await;
    }
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let Some(part) = value(&sent, "part").and_then(Part::find) else {
        return visit.missing().await;
    };
    let language = value(&sent, "language").and_then(|tag| tag.parse::<LanguageTag>().ok());
    let of = value(&sent, "of").and_then(|id| id.parse::<Id>().ok());
    let entries = match all(&desk, person, None).await {
        Ok(entries) => entries,
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let original = entries.iter().find(|entry| Some(entry.id) == of);
    let types = content::types_for(person).await?;
    let ty = value(&sent, "for").filter(|_| part == Part::Single && original.is_none());
    let ty = ty.and_then(|name| types.iter().find(|ty| ty.name == name));
    let rules: Vec<Rule> = ty
        .map(|ty| Rule {
            is_there: true,
            on: On::Type(ty.name.clone()),
        })
        .into_iter()
        .collect();
    if original.is_none() {
        // One that nobody has done anything to yet is as good as a new one.
        let me = caller(person).user;
        let mut untouched = entries.iter().filter(|entry| {
            entry.version.to_string() == "1"
                && entry.post.author_id == Some(me)
                && Part::of(&entry.post.fields) == Some(part)
                && Rule::all(&entry.post.fields) == rules
        });
        if let Some(entry) = untouched.next() {
            return go(&page_of(entry.id));
        }
    }
    let mut fields: serde_json::Map<_, _> = [(template::PART.to_owned(), part.as_str().into())]
        .into_iter()
        .collect();
    if !rules.is_empty() {
        fields.insert(WHERE.to_owned(), rules.iter().map(Rule::to_json).collect());
    }
    if let Some(ty) = ty.filter(|ty| !["post", "page"].contains(&ty.name.as_str())) {
        // It begins with the fields that the type has, which nothing else would show.
        let new = NewEntry {
            language,
            ..on_site::new_design(&desk, ty, content::name_of(&visit, ty)?).await?
        };
        return match desk.content().create(&caller(person), &new).await {
            Ok(entry) => go(&page_of(entry.id)),
            Err(error) => no(&visit, error, PAGE).await,
        };
    }
    let new = NewEntry {
        post_type: template::TYPE.to_owned(),
        language,
        translation_of: original.map(|entry| entry.id),
        title: match original {
            Some(entry) => entry.title.clone(),
            None => match ty {
                Some(ty) => content::name_of(&visit, ty)?,
                None => visit.text(&format!("template-{}", part.as_str()))?,
            },
        },
        fields,
        ..NewEntry::default()
    };
    match desk.content().create(&caller(person), &new).await {
        Ok(entry) => go(&page_of(entry.id)),
        Err(error) => no(&visit, error, PAGE).await,
    }
}
