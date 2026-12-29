//! The library and its trash. What is shown is in the address, and everything works without scripts.

use componentor_core::access::Action;
use componentor_core::operations::library::{Counts, FindPictures, FoundPictures};
use componentor_core::{Error, Id};
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, Who, caller, no, user_of};
use super::super::visit::Visit;
use super::view::{One, days_left};
use super::{LIBRARY, TRASH};
use crate::api::ServerHost;
use crate::config::pictures::Pictures;
use crate::people::{self, Person};

/// Enough to fill a large screen, with rows that are full whether there are 3, 4 or 6 in each.
const A_PAGE: u32 = 48;

/// What is asked for, as it is in the address.
#[derive(Debug, Clone, Default, Serialize)]
#[laravel::query]
pub struct Asked {
    /// `no-description`, or nothing for all.
    show: Option<String>,
    search: Option<String>,
    /// Who uploaded it: an id, or `me`.
    by: Option<String>,
    after: Option<String>,
    before: Option<String>,
}

impl Asked {
    /// From the part of an address after the path.
    pub fn read(query: &str) -> Self {
        let mut asked = Self::default();
        for (name, value) in form_urlencoded::parse(query.trim_start_matches('?').as_bytes()) {
            let place = match &*name {
                "show" => &mut asked.show,
                "search" => &mut asked.search,
                "by" => &mut asked.by,
                "after" => &mut asked.after,
                "before" => &mut asked.before,
                _ => continue,
            };
            *place = Some(value.into_owned());
        }
        asked.cleaned()
    }

    /// Without what was left empty in the form.
    fn cleaned(self) -> Self {
        let given = |value: Option<String>| value.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        Self {
            show: given(self.show),
            search: given(self.search),
            by: given(self.by),
            after: given(self.after),
            before: given(self.before),
        }
    }

    /// The part of the address after the path. Empty when nothing is asked for.
    pub fn link(&self) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [
            ("show", &self.show),
            ("search", &self.search),
            ("by", &self.by),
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

    /// What it means to the core. `None` when an address says something that doesn't exist.
    fn find(&self, me: Id) -> Option<FindPictures> {
        Some(FindPictures {
            search: self.search.clone(),
            without_description: match self.show.as_deref() {
                None => false,
                Some("no-description") => true,
                Some(_) => return None,
            },
            uploader: match self.by.as_deref() {
                None => None,
                Some("me") => Some(me),
                Some(id) => Some(id.parse().ok()?),
            },
            trash: false,
            limit: Some(A_PAGE),
            after: self.after.clone(),
            before: self.before.clone(),
        })
    }

    /// The addresses of the pages after and before this one.
    fn turns(&self, base: &str, found: &FoundPictures) -> (Option<String>, Option<String>) {
        let turn = |after: Option<&String>, before: Option<&String>| {
            (after.is_some() || before.is_some()).then(|| {
                let place = Self {
                    after: after.cloned(),
                    before: before.cloned(),
                    ..self.clone()
                };
                format!("{base}{}", place.link())
            })
        };
        (turn(found.next.as_ref(), None), turn(None, found.previous.as_ref()))
    }
}

#[derive(Debug, Serialize)]
struct Tab {
    /// The name of its text.
    name: &'static str,
    link: String,
    count: u64,
    is_here: bool,
}

fn tabs(asked: &Asked, counts: Counts, in_trash: bool) -> [Tab; 3] {
    let to = |show: Option<&str>| {
        let show = show.map(str::to_owned);
        let place = Asked {
            show,
            ..asked.first_page()
        };
        format!("{LIBRARY}{}", place.link())
    };
    let is_missing = asked.show.is_some();
    [
        Tab {
            name: "filter-all",
            link: to(None),
            count: counts.all,
            is_here: !in_trash && !is_missing,
        },
        Tab {
            name: "no-description",
            link: to(Some("no-description")),
            count: counts.without_description,
            is_here: is_missing,
        },
        Tab {
            name: "filter-trash",
            link: TRASH.into(),
            count: counts.trash,
            is_here: in_trash,
        },
    ]
}

/// How much all pictures take, and how much they may.
#[derive(Debug, Serialize)]
struct Space {
    text: String,
    used: u64,
    most: Option<u64>,
}

impl Space {
    fn new(visit: &Visit, used: u64, most: Option<u64>) -> laravel::Result<Self> {
        let size = |bytes| visit.language.size(bytes);
        let text = match most {
            Some(most) => visit.text_with(
                "space-of",
                &FluentArgs::from_iter([("used", size(used)), ("all", size(most))]),
            )?,
            None => visit.text_with("space-taken", &FluentArgs::from_iter([("used", size(used))]))?,
        };
        Ok(Self { text, used, most })
    }
}

#[derive(Debug, Serialize)]
struct Uploader {
    value: String,
    name: String,
}

/// Those who can have uploaded something, but for whoever asks.
async fn uploaders(me: &Person) -> laravel::Result<Vec<Uploader>> {
    let users = people::list().await?.into_iter();
    let users = users.filter(|user| user.id != me.id && user.role.as_deref().is_some_and(|role| role != "subscriber"));
    Ok(users
        .map(|user| Uploader {
            value: user.id.to_string(),
            name: user.name,
        })
        .collect())
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let me = caller(person);
    let asked = visit.request.query::<Asked>().await?.cleaned();
    let Some(find) = asked.find(me.user) else {
        return visit.missing().await;
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let library = desk.library();
    let found = match library.list(&me, &find).await {
        Ok(found) => found,
        // A search that is too long, or a place in the list that never was.
        Err(Error::Invalid(_)) => return visit.missing().await,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let counts = library.counts(&me).await?;
    let names = Names::of(found.pictures.iter().filter_map(|view| view.picture.uploader)).await?;
    let tiles = found.pictures.iter().map(|view| One::new(&visit, person, &names, view));
    let tiles: Vec<One> = tiles.collect::<laravel::Result<_>>()?;
    let (next, previous) = asked.turns(LIBRARY, &found);
    let (largest, room) = {
        let config = config();
        let settings = config.section::<Pictures>();
        (settings.megabytes, settings.room())
    };
    let data = data! {
        base => LIBRARY,
        tabs => tabs(&asked, counts, false),
        may_upload => person.access.has("upload_files"),
        largest,
        together => largest * super::upload::TOGETHER,
        is_empty => counts.all == 0,
        is_first => asked.after.is_none() && asked.before.is_none(),
        people => uploaders(person).await?,
        space => Space::new(&visit, library.space_used(&me).await?, room)?,
        back => asked.link(), asked, tiles, next, previous,
    };
    visit.page("media.library", data).await
}

/// A picture in the trash.
#[derive(Debug, Serialize)]
struct Row {
    one: One,
    /// Who put it there.
    who: Option<Who>,
    /// And when.
    when: When,
    days: i64,
    /// How many pages miss it.
    pages: usize,
}

pub async fn trash(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let me = caller(person);
    let asked = visit.request.query::<Asked>().await?.cleaned();
    let find = FindPictures {
        trash: true,
        limit: Some(A_PAGE),
        after: asked.after.clone(),
        before: asked.before.clone(),
        ..FindPictures::default()
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let library = desk.library();
    let found = match library.list(&me, &find).await {
        Ok(found) => found,
        Err(Error::Invalid(_)) => return visit.missing().await,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let ids: Vec<Id> = found.pictures.iter().map(|view| view.picture.id).collect();
    let mut thrown = library.thrown_away(&me, &ids).await?;
    let actors = thrown.values().filter_map(|one| one.by.as_ref().and_then(user_of));
    let names = Names::of(actors.chain(found.pictures.iter().filter_map(|view| view.picture.uploader))).await?;
    let mut rows = Vec::new();
    let mut may_empty = false;
    for view in &found.pictures {
        let known = thrown.remove(&view.picture.id).unwrap_or_default();
        may_empty |= view.allowed.contains(&Action::DeletePicture);
        rows.push(Row {
            one: One::new(&visit, person, &names, view)?,
            who: known.by.map(|by| names.who(&visit, person, &by)),
            when: When::new(&visit, view.picture.trashed_at.unwrap_or(view.changed_at)),
            days: view.gone_at().map_or(0, |until| days_left(desk.host(), until)),
            pages: known.used_in,
        });
    }
    let counts = library.counts(&me).await?;
    let (next, previous) = Asked::default().turns(TRASH, &found);
    let data = data! {
        base => LIBRARY, tabs => tabs(&Asked::default(), counts, true),
        count => counts.trash, rows, may_empty, next, previous,
    };
    visit.page("media.trash", data).await
}
