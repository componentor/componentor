//! All menus, and what each place of the site shows.

use componentor_core::access::Action;
use componentor_core::content::menu::{Shows, Usual};
use componentor_core::operations::menus::{Chosen, LocationView, MenuView, NewMenu};
use componentor_core::{Id, LanguageTag};
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, When, caller, no, sent, value};
use super::super::visit::{Visit, go};
use super::{PAGE, is_seen, languages, name_of_place, page_of};
use crate::api::ServerHost;

#[derive(Debug, Serialize)]
struct Row {
    id: String,
    name: String,
    state: &'static str,
    places: Vec<String>,
    when: When,
}

/// One choice: a place, in one language or in every one.
#[derive(Debug, Serialize)]
struct Choice {
    location: &'static str,
    /// Empty for every language without a choice of its own.
    language: String,
    label: String,
    options: Vec<(String, String, bool)>,
    /// The menu that was chosen, when visitors don't see it: its page and its name.
    waits: Option<(String, String)>,
}

#[derive(Debug, Serialize)]
struct Place {
    name: String,
    choices: Vec<Choice>,
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let (menus, me) = (desk.menus(), caller(person));
    let all = match menus.list(&me, false).await {
        Ok(all) => all,
        Err(error) => return no(&visit, error, "/dashboard").await,
    };
    let trash = menus.list(&me, true).await?;
    let languages = languages().await?;
    let mut places = Vec::new();
    for view in menus.locations(&me).await? {
        places.push(place_of(&visit, &view, &all, &languages)?);
    }
    let allowed = person_may(&all, &trash, &desk, &me).await?;
    let rows = |menus: &[MenuView]| {
        let row = |view: &MenuView| {
            let mut places = Vec::new();
            for shown in &view.shown_in {
                let name = name_of_place(&visit, &shown.location)?;
                let language = shown.language.as_ref().map(|tag| called(&languages, tag));
                places.push(language.map_or(name.clone(), |language| format!("{name} ({language})")));
            }
            Ok(Row {
                id: view.menu.id.to_string(),
                name: view.menu.name.clone(),
                state: view.state(),
                places,
                when: When::new(&visit, view.changed_at),
            })
        };
        menus.iter().map(row).collect::<laravel::Result<Vec<_>>>()
    };
    let data = data! {
        base => PAGE, menus => rows(&all)?, trash => rows(&trash)?, places,
        may_place => allowed.contains(&Action::PublishMenu),
        may_delete => allowed.contains(&Action::DeleteMenu),
    };
    visit.page("menus.list", data).await
}

/// What this person may do with menus at all. It's the same for every menu.
async fn person_may(
    all: &[MenuView],
    trash: &[MenuView],
    desk: &Desk,
    me: &componentor_core::access::Caller,
) -> laravel::Result<Vec<Action>> {
    if let Some(view) = all.iter().chain(trash).next() {
        return Ok(view.allowed.clone());
    }
    let access = componentor_core::access::Access::load(desk.storage(), me).await?;
    Ok(access.allowed_with_menus())
}

fn called(languages: &[(LanguageTag, String)], tag: &LanguageTag) -> String {
    let found = languages.iter().find(|(known, _)| known == tag);
    found.map_or_else(|| tag.to_string(), |(_, name)| name.clone())
}

fn place_of(
    visit: &Visit,
    view: &LocationView,
    menus: &[MenuView],
    languages: &[(LanguageTag, String)],
) -> laravel::Result<Place> {
    let name = name_of_place(visit, view.location.name)?;
    let has_pages = matches!(view.location.usual, Usual::Pages(_));
    let pages = visit.text(if has_pages {
        "menu-shows-pages"
    } else {
        "menu-shows-nothing"
    })?;
    let nothing = visit.text("menu-shows-nothing")?;
    let choice = |language: Option<&(LanguageTag, String)>, chosen: Chosen| -> laravel::Result<Choice> {
        let mut shows = chosen.shows;
        // Where nothing is the usual, it's one choice and not two.
        if language.is_none() && !has_pages && shows == Shows::Nothing {
            shows = Shows::Usual;
        }
        let usual = match language {
            None => pages.clone(),
            Some(_) => visit.text("menu-shows-same")?,
        };
        let mut options = vec![(Shows::Usual.to_string(), usual, shows == Shows::Usual)];
        for view in menus {
            let one = Shows::Menu(view.menu.id);
            options.push((one.to_string(), view.menu.name.clone(), shows == one));
        }
        if language.is_some() || has_pages {
            options.push((Shows::Nothing.to_string(), nothing.clone(), shows == Shows::Nothing));
        }
        let waits = match shows {
            Shows::Menu(menu) if !chosen.counts => menus
                .iter()
                .find(|view| view.menu.id == menu)
                .map(|view| (page_of(menu), view.menu.name.clone())),
            _ => None,
        };
        Ok(Choice {
            location: view.location.name,
            language: language.map(|(tag, _)| tag.to_string()).unwrap_or_default(),
            label: match language {
                Some((_, name)) => name.clone(),
                None if languages.len() > 1 => visit.text("menu-every-language")?,
                None => name.clone(),
            },
            options,
            waits,
        })
    };
    let mut choices = vec![choice(None, view.everywhere)?];
    if languages.len() > 1 {
        for language in languages {
            let own = view.languages.get(&language.0).copied().unwrap_or(Chosen {
                shows: Shows::Usual,
                counts: true,
            });
            choices.push(choice(Some(language), own)?);
        }
    }
    Ok(Place { name, choices })
}

/// Make a menu, and go to it.
pub async fn create(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let name = value(&sent, "name").unwrap_or_default().trim();
    let new = NewMenu {
        name: match name {
            "" => visit.text("menu-new-name")?,
            name => name.to_owned(),
        },
        from_pages: value(&sent, "from_pages").is_some(),
        ..NewMenu::default()
    };
    match desk.menus().create(&caller(person), &new).await {
        Ok(made) => go(&page_of(made.view.menu.id)),
        Err(error) => no(&visit, error, PAGE).await,
    }
}

/// Choose what a place shows.
pub async fn place(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let sent = sent(&visit.request);
    let language = match value(&sent, "language").unwrap_or_default() {
        "" => None,
        tag => match tag.parse::<LanguageTag>() {
            Ok(tag) => Some(tag),
            Err(_) => return visit.missing().await,
        },
    };
    let Ok(shows) = value(&sent, "shows").unwrap_or_default().parse::<Shows>() else {
        return visit.missing().await;
    };
    let location = value(&sent, "location").unwrap_or_default();
    // Beside the choice of a menu on its own page is a way back to it.
    let back = value(&sent, "back").and_then(|id| id.parse::<Id>().ok());
    let back = back.map_or_else(|| PAGE.to_owned(), page_of);
    match desk
        .menus()
        .place(&caller(person), location, language.as_ref(), shows)
        .await
    {
        Ok(places) => {
            let place = places.iter().find(|place| place.location.name == location);
            let chosen = place.map(|place| match &language {
                Some(tag) => place.languages.get(tag).copied().unwrap_or(place.everywhere),
                None => place.everywhere,
            });
            let waits = matches!(shows, Shows::Menu(_)) && chosen.is_some_and(|chosen| !chosen.counts);
            visit.say(if waits {
                "menu-placed-waits"
            } else if is_seen(&desk).await? {
                "menu-placed"
            } else {
                "menu-placed-later"
            })?;
            go(&back)
        }
        Err(error) => no(&visit, error, &back).await,
    }
}
