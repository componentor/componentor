//! Choosing the icon or the picture of an item. Like choosing what it leads to, each is a page of its own, and a script
//! shows it in the same window.

use componentor_core::Id;
use componentor_core::content::OwnIcon;
use componentor_core::content::menu::{MenuItem, places};
use componentor_core::icons::{Icon, Ours, ours};
use componentor_core::operations::icons::FoundIcons;
use componentor_core::operations::library::FindPictures;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, no};
use super::super::icons::{FOR_ONE, drawn};
use super::super::media::Shot;
use super::super::visit::{Visit, go};
use super::more::DRAWN;
use super::one::name_of;
use super::pick::{Asked, For};
use super::{PAGE, languages, page_of};
use crate::api::ServerHost;
use crate::media::Copies;

/// How many pictures are shown. Those who look for another one search.
const SHOWN: u32 = 60;

/// Something to choose.
#[derive(Debug, Serialize)]
struct Choice {
    value: String,
    /// What it's called.
    name: String,
    /// The address of a picture, or an icon as SVG.
    drawn: String,
    is_now: bool,
}

/// Those that belong together: one set of icons, or all pictures.
#[derive(Debug, Serialize)]
struct Group {
    /// Empty when there's only one group.
    name: String,
    /// The id of a set of the site's own.
    set: String,
    choices: Vec<Choice>,
    /// Whether there are more than these.
    more: bool,
}

/// The icons.
pub async fn icon(
    params: Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    show(params, host, session, request, "icon").await
}

/// The pictures of the media library.
pub async fn picture(
    params: Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    show(params, host, session, request, "picture").await
}

async fn show(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
    what: &'static str,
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
    let details = match desk.menus().get(&caller(person), id).await {
        Ok(details) if details.view.menu.trashed_at.is_none() => details,
        Ok(_) => return go(&page_of(id)),
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let asked: Asked = visit.request.query().await?;
    let find = asked.find.unwrap_or_default().trim().to_owned();
    let wanted = match asked.to.unwrap_or_default().parse() {
        Ok(For::Item(item)) => item,
        _ => return visit.missing().await,
    };
    let all = places(&details.view.menu.items);
    let Some(item) = all.iter().map(|place| place.item).find(|item| item.id == wanted) else {
        return visit.missing().await;
    };
    let groups = if what == "icon" {
        let own = match desk.icons().find_all(&caller(person), &find, FOR_ONE).await {
            Ok(own) => own,
            Err(error) => return no(&visit, error, &page_of(id)).await,
        };
        found_icons(&visit, item, &find, &own)?
    } else {
        let wanted = FindPictures {
            search: Some(find.clone()).filter(|find| !find.is_empty()),
            limit: Some(SHOWN),
            ..FindPictures::default()
        };
        let found = match desk.library().list(&caller(person), &wanted).await {
            Ok(found) => found,
            Err(error) => return no(&visit, error, &page_of(id)).await,
        };
        let choice = |view: &componentor_core::operations::library::PictureView| Choice {
            value: view.picture.id.to_string(),
            name: view.picture.name.clone(),
            drawn: Shot::small(&view.picture.file, Copies::of(view)).src,
            is_now: item.extras.picture == Some(view.picture.id),
        };
        let choices: Vec<_> = found.pictures.iter().map(choice).collect();
        let all = Group {
            name: String::new(),
            set: String::new(),
            choices,
            more: found.next.is_some(),
        };
        Some(all).filter(|all| !all.choices.is_empty()).into_iter().collect()
    };
    let languages = languages().await?;
    let main = languages.first().map(|(tag, _)| tag);
    let args = FluentArgs::from_iter([("name", name_of(&visit, &details, main, item)?)]);
    let has_one = match what {
        "icon" => item.extras.icon.is_some(),
        _ => item.extras.picture.is_some(),
    };
    let data = data! {
        list => PAGE, page => page_of(id), base => format!("{}/{what}", page_of(id)), name => details.view.menu.name,
        version => details.view.version, to => For::Item(wanted).to_string(), item => wanted.to_string(),
        place => visit.text_with(&format!("menu-choose-{what}-for"), &args)?, what, groups, has_one, find,
        may_upload => person.access.has("upload_files"),
    };
    visit.page("menus.choose", data).await
}

/// Those with every word of `find` at the beginning of one of the words that say what it is. The sets of the site are first:
/// whoever brought icons wants those, and there are many built-in ones.
fn found_icons(visit: &Visit, item: &MenuItem, find: &str, own: &[FoundIcons]) -> laravel::Result<Vec<Group>> {
    let now = item.extras.icon.as_deref();
    let language = visit.language.tag();
    let found = ours().iter().filter(|icon| icon.is_about(find, language));
    let choice = |icon: &'static Ours| Choice {
        value: icon.name.clone(),
        name: icon.label(language).to_owned(),
        drawn: Icon::Ours(icon).html("", "icon"),
        is_now: now == Some(&icon.name),
    };
    let built_in = Group {
        // Where there are only these, there's nothing to tell them from.
        name: match own {
            [] => String::new(),
            _ => visit.text("menu-icons-ours")?,
        },
        set: String::new(),
        choices: found.map(choice).collect(),
        more: false,
    };
    let own = own.iter().map(|found| Group {
        name: found.set.set.name.clone(),
        set: found.set.set.id.to_string(),
        choices: found.icons.iter().map(|icon| own_choice(icon, now)).collect(),
        more: found.count > found.icons.len(),
    });
    Ok(own
        .chain([built_in])
        .filter(|group| !group.choices.is_empty())
        .collect())
}

fn own_choice(icon: &OwnIcon, now: Option<&str>) -> Choice {
    let value = icon.id.to_string();
    Choice {
        name: icon.name.clone(),
        drawn: drawn(icon, DRAWN),
        is_now: now == Some(&value),
        value,
    }
}
