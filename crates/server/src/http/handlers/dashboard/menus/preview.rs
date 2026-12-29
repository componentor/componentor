//! The draft of a menu in the look of the site. Where not everyone sees the same, one chooses whose menu to look at.

use std::collections::BTreeSet;

use componentor_core::content::menu::{LOCATIONS, MenuItem, SeenBy, Viewer, places};
use componentor_core::operations::menus::MenuDetails;
use componentor_core::page::Elements;
use componentor_core::{Error, Id, LanguageTag};
use laravel::prelude::*;

use super::super::content::{Desk, caller, no};
use super::super::visit::Visit;
use super::more::Known;
use super::{languages, page_of};
use crate::api::ServerHost;
use crate::http::handlers::visitors::{Draft, PreviewedAround, PreviewedMenu, preview_around};

#[laravel::query]
#[derive(Debug)]
struct Asked {
    language: Option<String>,
    #[serde(rename = "as")]
    like: Option<String>,
}

/// The front page with the draft of the menu, in the language that is asked for.
pub async fn show(
    Params(id): Params<String>,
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
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let details = match desk.menus().preview(&caller(person), id).await {
        Ok(details) => details,
        Err(error) => return no(&visit, error, &page_of(id)).await,
    };
    in_the_sites_look(
        &visit,
        &details,
        ("menu-preview-note", "menu-preview-back"),
        desk.elements().clone(),
    )
    .await
}

/// The draft of a menu in the place that it has, or else in the header. `texts` are the names of the line above the page,
/// and of the link to the page where the menu is edited.
pub async fn in_the_sites_look(
    visit: &Visit,
    details: &MenuDetails,
    texts: (&str, &str),
    elements: Elements,
) -> laravel::Result<Response> {
    let asked: Asked = visit.request.query().await?;
    let known: Vec<LanguageTag> = languages().await?.into_iter().map(|(tag, _)| tag).collect();
    let tag = asked.language.and_then(|tag| tag.parse().ok());
    let tag = tag.filter(|tag| known.contains(tag)).or_else(|| known.first().cloned());
    let tag = tag.ok_or(Error::NotFound)?;
    let known: BTreeSet<&str> = LOCATIONS.iter().map(|location| location.name).collect();
    let mut shown = details.view.shown_in.iter().map(|place| place.location.as_str());
    let location = shown.find(|place| known.contains(place)).unwrap_or("header");
    let items = &details.view.menu.items;
    let names = Known::read(visit).await?;
    let mut choices = choices(items);
    // A role that was deleted is nobody's.
    choices.retain(|(like, _)| like.strip_prefix(ROLE).is_none_or(|role| names.name(role).is_some()));
    choices.sort_by_key(|(like, _)| like.strip_prefix(ROLE).and_then(|role| names.place(role)));
    let now = choices
        .iter()
        .position(|(like, _)| Some(like) == asked.like.as_ref())
        .unwrap_or(0);
    let mut viewers = Vec::new();
    for (index, (like, _)) in choices.iter().enumerate() {
        let name = match like.strip_prefix(ROLE) {
            Some(role) => names.name(role).unwrap_or(role).to_owned(),
            None if like == VISITOR => visit.text("menu-who-signed-out")?,
            None => visit.text("menu-who-signed-in")?,
        };
        viewers.push((name, address(&visit.request, like), index == now));
    }
    let viewer = choices.get(now).map_or(&Viewer::Visitor, |(_, viewer)| viewer);
    let previewed = PreviewedAround {
        draft: Draft::Menu(PreviewedMenu {
            id: details.view.menu.id,
            items,
            location,
        }),
        tag: &tag,
        viewer,
        viewers: &viewers,
        seen_by: &visit.text("menu-preview-as")?,
        note: &visit.text(texts.0)?,
        back: (&visit.text(texts.1)?, &page_of(details.view.menu.id)),
        language: visit.language.tag(),
    };
    Ok(preview_around(previewed, elements).await?.for_preview())
}

/// How the address names a role. The others are somebody who isn't signed in, and `user`.
const ROLE: &str = "role:";
const VISITOR: &str = "visitor";

/// Everyone who sees something else than the others, as the address of the preview says it. None when all see the same.
fn choices(items: &[MenuItem]) -> Vec<(String, Viewer)> {
    let all = places(items);
    let seen_by = || all.iter().map(|place| &place.item.extras.seen_by);
    if seen_by().all(|seen_by| *seen_by == SeenBy::Everyone) {
        return Vec::new();
    }
    let roles: BTreeSet<&String> = seen_by().flat_map(SeenBy::roles).collect();
    let roles = roles.into_iter();
    [
        (VISITOR.to_owned(), Viewer::Visitor),
        ("user".to_owned(), Viewer::User(BTreeSet::new())),
    ]
    .into_iter()
    .chain(roles.map(|role| (format!("{ROLE}{role}"), Viewer::User([role.clone()].into()))))
    .collect()
}

/// The address of the page that this is, for somebody else.
fn address(request: &Request, like: &str) -> String {
    let query = request.uri().query().unwrap_or_default();
    let others = form_urlencoded::parse(query.as_bytes()).filter(|(name, _)| name != "as");
    let mut query = form_urlencoded::Serializer::new(String::new());
    query.extend_pairs(others).append_pair("as", like);
    format!("?{}", query.finish())
}

#[cfg(test)]
mod tests {
    use componentor_core::content::menu::{Extras, Goes};

    use super::*;

    #[test]
    fn one_looks_as_those_who_see_something_else() {
        let item = |seen_by| MenuItem {
            id: Id::from_bytes([1; 16]),
            to: Goes::Front,
            names: [].into(),
            extras: Extras {
                seen_by,
                ..Extras::default()
            },
            items: Vec::new(),
        };
        let roles = SeenBy::Roles(["author".to_owned(), "editor".to_owned()].into());
        let names = |items: &[MenuItem]| choices(items).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert!(names(&[item(SeenBy::Everyone)]).is_empty());
        assert_eq!(names(&[item(SeenBy::SignedOut)]), ["visitor", "user"]);
        let mut around = item(SeenBy::Everyone);
        around.items = vec![item(roles)];
        assert_eq!(names(&[around]), ["visitor", "user", "role:author", "role:editor"]);
    }
}
