//! The entries of one type. Everything in it works without scripts, and what is shown is in the address.

use std::collections::BTreeSet;

use componentor_core::access::Action;
use componentor_core::access::roles::{MANAGE_OPTIONS, capability};
use componentor_core::content::{PostStatus, language};
use componentor_core::operations::{Find, Sort, Version};
use componentor_core::visitors::Visitors;
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::visit::{Visit, go};
use super::{Desk, Names, Row, build_of, caller, front, list_of, name_of, sent, type_for, value};
use crate::api::ServerHost;
use crate::people;

const A_PAGE: u32 = 20;
/// The most that is done at once. A page of the list has no more.
const AT_ONCE: usize = 100;

/// The filters, as they are in the address.
#[derive(Debug, Clone, Default, Serialize)]
#[laravel::query]
pub struct Asked {
    status: Option<String>,
    language: Option<String>,
    author: Option<String>,
    search: Option<String>,
    sort: Option<String>,
    after: Option<String>,
    before: Option<String>,
}

impl Asked {
    /// Without what was left empty in the form.
    fn cleaned(self) -> Self {
        let given = |value: Option<String>| value.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        Self {
            status: given(self.status),
            language: given(self.language),
            author: given(self.author),
            search: given(self.search),
            sort: given(self.sort),
            after: given(self.after),
            before: given(self.before),
        }
    }

    /// The part of the address after the path. Empty when nothing is asked for.
    fn link(&self) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [
            ("status", &self.status),
            ("language", &self.language),
            ("author", &self.author),
            ("search", &self.search),
            ("sort", &self.sort),
            ("after", &self.after),
            ("before", &self.before),
        ] {
            if let Some(value) = value {
                query.append_pair(name, value);
            }
        }
        let query = query.finish();
        if query.is_empty() { query } else { format!("?{query}") }
    }

    /// The first page of the same list.
    fn first_page(&self) -> Self {
        Self {
            after: None,
            before: None,
            ..self.clone()
        }
    }

    fn is_filtered(&self) -> bool {
        [&self.status, &self.language, &self.author, &self.search]
            .iter()
            .any(|value| value.is_some())
    }

    /// What it means to the core. `None` when an address says something that doesn't exist.
    fn find(&self, ty: &str, me: Id) -> Option<Find> {
        let (status, changed) = match self.status.as_deref() {
            None => (None, false),
            Some("published") => (Some(PostStatus::Publish), false),
            Some("draft") => (Some(PostStatus::Draft), false),
            Some("changed") => (Some(PostStatus::Publish), true),
            Some("trash") => (Some(PostStatus::Trash), false),
            Some(_) => return None,
        };
        Some(Find {
            post_type: ty.to_owned(),
            status,
            changed,
            language: match &self.language {
                Some(tag) => Some(tag.parse().ok()?),
                None => None,
            },
            author: match self.author.as_deref() {
                Some("me") => Some(me),
                Some(id) => Some(id.parse().ok()?),
                None => None,
            },
            search: self.search.clone(),
            in_texts: false,
            lists: None,
            sort: match self.sort.as_deref() {
                None => Sort::Changed,
                Some("created") => Sort::Created,
                Some(_) => return None,
            },
            limit: Some(A_PAGE),
            after: self.after.clone(),
            before: self.before.clone(),
        })
    }
}

#[derive(Debug, Serialize)]
struct Choice {
    value: String,
    name: String,
}

pub async fn show(
    Params(ty): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let Some(ty) = type_for(person, &ty).await? else {
        return visit.missing().await;
    };
    let me = caller(person);
    let asked: Asked = visit.request.query::<Asked>().await?.cleaned();
    let Some(find) = asked.find(&ty.name, me.user) else {
        return visit.missing().await;
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let found = match desk.content().list(&me, &find).await {
        Ok(found) => found,
        // A search that is too long, or a place in the list that never was.
        Err(Error::Invalid(_)) => return visit.missing().await,
        Err(error) => return super::no(&visit, error, "/dashboard").await,
    };
    let names = Names::behind(&found.entries).await?;
    let mut rows: Vec<Row> = Vec::new();
    let visitors = Visitors::new(&desk.storage, desk.elements().clone()).await?;
    // The front page is a setting of the site.
    let may_choose = ty.name == "page" && person.access.has(MANAGE_OPTIONS);
    let offer = match &visitors {
        Some(visitors) if may_choose => visitors.to_offer().await?,
        _ => None,
    };
    let offer = offer.map(|(id, _, title)| data! { id => id.to_string(), title });
    for entry in &found.entries {
        let mut row = Row::new(&visit, person, &names, entry);
        let is_there = ty.name == "page" && row.state != "trash";
        row.is_front = is_there
            && visitors
                .as_ref()
                .is_some_and(|visitors| visitors.is_chosen(&entry.post));
        row.may_be_front = may_choose && is_there && !row.is_front;
        if !row.may_edit
            && entry.post.status == PostStatus::Publish
            && let Some(visitors) = &visitors
        {
            row.address = visitors
                .address(&entry.post)
                .await?
                .map(|address| crate::http::handlers::visitors::encoded(&address));
        }
        rows.push(row);
    }

    let languages: Vec<Choice> = language::list(&desk.storage)
        .await?
        .into_iter()
        .map(|language| Choice {
            value: language.tag.as_str().to_owned(),
            name: language.name,
        })
        .collect();
    // Whoever only works with their own has nobody to choose from.
    let mut authors = Vec::new();
    if person.access.has(&capability("edit_others", &ty.name)) {
        for user in people::list().await? {
            if user.id != person.id && user.role.as_deref().is_some_and(|role| role != "subscriber") {
                authors.push(Choice {
                    value: user.id.to_string(),
                    name: user.name,
                });
            }
        }
    }
    let base = list_of(&ty.name);
    let first = asked.first_page();
    let to = |asked: &Asked| format!("{base}{}", asked.link());
    let tabs: Vec<_> = ["all", "published", "draft", "changed", "trash"]
        .into_iter()
        .map(|name| {
            let status = (name != "all").then(|| name.to_owned());
            data! {
                name, is_here => status == asked.status,
                link => to(&Asked { status, ..first.clone() }),
            }
        })
        .collect();
    let turn = |after: Option<String>, before: Option<String>| {
        (after.is_some() || before.is_some()).then(|| {
            to(&Asked {
                after,
                before,
                ..first.clone()
            })
        })
    };
    let data = data! {
        ty => ty.name, name => name_of(&visit, &ty)?, base, rows, tabs, languages, authors,
        only_one_language => languages.len() < 2,
        filtered => asked.is_filtered(), in_trash => asked.status.as_deref() == Some("trash"),
        back => asked.link(), asked,
        next => turn(found.next, None), previous => turn(None, found.previous), start => to(&first),
        is_first => asked.after.is_none() && asked.before.is_none(), offer, may_choose, front => front::address("/"),
    };
    visit.page("content.list", data).await
}

/// Do something to the entries that were chosen, or to one of them.
pub async fn act(
    Params(ty): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Some(ty) = type_for(person, &ty).await? else {
        return visit.missing().await;
    };
    let sent = sent(&visit.request);
    let asked: Asked = {
        let back = value(&sent, "back")
            .unwrap_or_default()
            .trim_start_matches('?')
            .to_owned();
        let pairs: Vec<(String, String)> = form_urlencoded::parse(back.as_bytes()).into_owned().collect();
        let get = |name: &str| value(&pairs, name).map(str::to_owned);
        Asked {
            status: get("status"),
            language: get("language"),
            author: get("author"),
            search: get("search"),
            sort: get("sort"),
            after: get("after"),
            before: get("before"),
        }
        .cleaned()
    };
    let back = format!("{}{}", list_of(&ty.name), asked.link());

    // One row has its own buttons, which say what to do and to which: `trash:id:version`.
    let (what, chosen): (&str, Vec<&str>) = match value(&sent, "one").and_then(|one| one.split_once(':')) {
        Some((what, entry)) => (what, vec![entry]),
        None => (
            value(&sent, "do").unwrap_or_default(),
            sent.iter()
                .filter(|(name, _)| name == "entry")
                .map(|(_, entry)| entry.as_str())
                .collect(),
        ),
    };
    if let "front-page" | "front-posts" = what {
        let Some(page) = chosen.first().and_then(|id| id.split(':').next()?.parse().ok()) else {
            return visit.missing().await;
        };
        let desk = match Desk::open(&visit, person, host).await? {
            Ok(desk) => desk,
            Err(response) => return Ok(response),
        };
        let wanted = (what == "front-page").then_some(page);
        if wanted.is_some() && value(&sent, "sure").is_none() {
            let front = front::replacing(&desk, person, page).await?;
            if !front.is_empty() {
                let (query, one) = (asked.link(), format!("{what}:{page}"));
                let asked = front::Asked {
                    action: what,
                    to: &list_of(&ty.name),
                    fields: vec![("back", query.as_str()), ("one", one.as_str()), ("sure", "yes")],
                    back: &back,
                };
                return front::ask(&visit, front, asked).await;
            }
        }
        return match front::choose(&desk, person, wanted).await {
            Ok(says) => {
                visit.say(says)?;
                go(&back)
            }
            Err(error) => super::no(&visit, error, &back).await,
        };
    }
    let Some(action) = [
        Action::Publish,
        Action::Unpublish,
        Action::Trash,
        Action::Restore,
        Action::Delete,
    ]
    .into_iter()
    .find(|action| action.as_str() == what) else {
        return visit.missing().await;
    };
    let entries: Option<Vec<(Id, Version)>> = chosen
        .iter()
        .map(|entry| {
            let (id, version) = entry.split_once(':')?;
            Some((id.parse().ok()?, version.parse().ok()?))
        })
        .collect();
    let Some(entries) = entries.filter(|entries| entries.len() <= AT_ONCE) else {
        return visit.missing().await;
    };
    if entries.is_empty() {
        visit.warn("choose-first")?;
        return go(&back);
    }

    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    if action == Action::Delete && value(&sent, "sure").is_none() {
        return ask(&visit, &ty.name, &back, &asked, &entries, &chosen, &desk).await;
    }
    if matches!(action, Action::Unpublish | Action::Trash) && value(&sent, "sure").is_none() {
        let ids: Vec<Id> = entries.iter().map(|(id, _)| *id).collect();
        let front = front::leaving(&desk, &ids).await?;
        if !front.is_empty() {
            let query = asked.link();
            let mut fields = vec![("back", query.as_str()), ("do", action.as_str()), ("sure", "yes")];
            fields.extend(chosen.iter().map(|entry| ("entry", *entry)));
            let asked = front::Asked {
                action: action.as_str(),
                to: &list_of(&ty.name),
                fields,
                back: &back,
            };
            return front::ask(&visit, front, asked).await;
        }
    }
    let content = desk.content();
    let me = caller(person);
    let mut done = 0;
    let mut problems = BTreeSet::new();
    let is_one = entries.len() == 1;
    for (id, version) in entries {
        // A text that is still an example doesn't get to visitors unless somebody has been told. The builder shows them.
        if action == Action::Publish
            && let Ok(entry) = content.get(&me, id).await
            && entry.page.elements().any(|element| element.example().is_some())
        {
            if is_one {
                return go(&format!("{}?publish", build_of(id)));
            }
            let title = FluentArgs::from_iter([("title", entry.title.clone())]);
            problems.insert(visit.text_with("examples-in-list", &title)?);
            continue;
        }
        let result = match action {
            Action::Publish => content.publish(&me, id, version).await.map(drop),
            Action::Unpublish => content.unpublish(&me, id).await.map(drop),
            Action::Trash => content.trash(&me, id).await.map(drop),
            Action::Restore => content.restore(&me, id).await.map(drop),
            _ => content.delete(&me, id).await,
        };
        match result {
            Ok(()) => done += 1,
            // Someone else was first, and it's gone.
            Err(Error::NotFound) if action == Action::Delete => done += 1,
            Err(Error::NotFound) => drop(problems.insert(visit.text("missing-text")?)),
            Err(error) => match super::say_no(&visit, &error).await? {
                Some(text) => drop(problems.insert(text)),
                None => return Err(error.into()),
            },
        }
    }
    let said = visit.text_with(&format!("done-{action}"), &FluentArgs::from_iter([("count", done)]))?;
    if problems.is_empty() {
        visit.say_text(said);
    } else {
        let problems: Vec<_> = problems.into_iter().collect();
        let problems = problems.join(" ");
        visit.warn_with(if done == 0 {
            problems
        } else {
            format!("{said} {problems}")
        });
    }
    go(&back)
}

/// Deleting for good can't be undone, so it asks on a page of its own.
async fn ask(
    visit: &Visit,
    ty: &str,
    back: &str,
    asked: &Asked,
    entries: &[(Id, Version)],
    chosen: &[&str],
    desk: &Desk,
) -> laravel::Result<Response> {
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let mut titles = Vec::new();
    let waiting = front::waiting(desk).await?;
    let mut front = None;
    for (id, _) in entries {
        if let Ok(entry) = desk.content().get(&caller(person), *id).await {
            if waiting == Some(entry.post.translation_group) {
                front = Some(entry.title.clone());
            }
            titles.push(entry.title);
        }
    }
    let Some(ty) = type_for(person, ty).await? else {
        return visit.missing().await;
    };
    let data = data! {
        base => list_of(&ty.name), name => name_of(visit, &ty)?, back, query => asked.link(), titles,
        count => entries.len(), chosen, front,
    };
    visit.page("content.delete", data).await
}
