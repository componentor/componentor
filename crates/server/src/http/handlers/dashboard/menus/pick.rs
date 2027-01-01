//! Choosing what an item leads to: something new for a place in the menu, or something else for an item that's there.
//!
//! It's a page of its own, so it works without scripts. A script shows the same page in a window over the menu.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use componentor_core::content::PostStatus;
use componentor_core::content::menu::{Goes, MenuItem, Where, entries, places, tidy_address};
use componentor_core::operations::Choice;
use componentor_core::operations::menus::MenuDetails;
use componentor_core::page::is_link;
use componentor_core::{Id, LanguageTag};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, caller, name_of as name_of_type, no, state, types_for};
use super::super::visit::Visit;
use super::one::{has_front, home_in, name_of};
use super::{PAGE, languages, page_of};
use crate::api::ServerHost;
use crate::people::Person;

/// How many of each type are shown. Those who look for another one search.
const SHOWN: usize = 20;

/// What the choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// Something new, there.
    New(Where),
    /// An item that leads somewhere else from now on.
    Item(Id),
}

impl fmt::Display for For {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::New(Where::First) => f.write_str("first"),
            Self::New(Where::Last) => f.write_str("last"),
            Self::New(Where::Below(item)) => write!(f, "below:{item}"),
            Self::New(Where::Under(item)) => write!(f, "under:{item}"),
            Self::Item(item) => write!(f, "item:{item}"),
        }
    }
}

impl FromStr for For {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        Ok(match text.split_once(':') {
            None if text == "first" => Self::New(Where::First),
            None if text == "last" => Self::New(Where::Last),
            Some((what, item)) => {
                let item = item.parse().map_err(|_| ())?;
                match what {
                    "below" => Self::New(Where::Below(item)),
                    "under" => Self::New(Where::Under(item)),
                    "item" => Self::Item(item),
                    _ => return Err(()),
                }
            }
            None => return Err(()),
        })
    }
}

/// The page where someone chooses, with what they look for. `what` is `pick`, `icon` or `picture`.
pub fn page_for(menu: Id, what: &str, to: For, find: &str) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("to", &to.to_string())
        .append_pair("find", find)
        .finish();
    format!("{}/{what}?{query}", page_of(menu))
}

/// Where an item leads, as a form says it: `front`, `address`, `heading`, or `entry:` and an id.
pub fn leads(to: &Goes) -> String {
    match to {
        Goes::Front => "front".into(),
        Goes::Address(_) => "address".into(),
        Goes::Heading => "heading".into(),
        Goes::Entry(entry) => format!("entry:{entry}"),
    }
}

/// The same the other way round. `address` is what stands in the field for one.
pub fn goes(leads: &str, address: &str) -> Option<Goes> {
    match leads.split_once(':') {
        Some(("entry", entry)) => entry.parse().ok().map(Goes::Entry),
        None if leads == "front" => Some(Goes::Front),
        None if leads == "heading" => Some(Goes::Heading),
        None if leads == "address" => Some(Goes::Address(tidy_address(address))),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
#[laravel::query]
pub struct Asked {
    pub to: Option<String>,
    pub find: Option<String>,
}

/// The entries of a type.
#[derive(Debug, Serialize)]
struct Group {
    /// The type, such as Pages, and what one of them is called.
    name: String,
    kind: String,
    entries: Vec<Entry>,
    /// Whether there are more than these.
    more: bool,
}

#[derive(Debug, Serialize)]
struct Entry {
    id: String,
    title: String,
    state: &'static str,
    is_in: bool,
    is_now: bool,
}

/// An address that someone typed as what they look for.
#[derive(Debug, Serialize)]
struct Typed {
    /// As it will be written in the menu.
    address: String,
    /// What it could be called.
    name: String,
    may_be: bool,
}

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
    let details = match desk.menus().get(&caller(person), id).await {
        Ok(details) if details.view.menu.trashed_at.is_none() => details,
        Ok(_) => return super::super::visit::go(&page_of(id)),
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let asked: Asked = visit.request.query().await?;
    let find = asked.find.unwrap_or_default().trim().to_owned();
    let all = places(&details.view.menu.items);
    let item = |id: Id| all.iter().find(|place| place.item.id == id).map(|place| place.item);
    let to = match asked.to.unwrap_or_default().parse() {
        Ok(For::Item(id)) if item(id).is_none() => return visit.missing().await,
        // What it was beside is gone. The end is always there.
        Ok(For::New(Where::Below(beside) | Where::Under(beside))) if item(beside).is_none() => For::New(Where::Last),
        Ok(to) => to,
        Err(()) => For::New(Where::Last),
    };
    let now = match to {
        For::Item(id) => item(id),
        For::New(_) => None,
    };
    let languages = languages().await?;
    let main = languages.first().map(|(tag, _)| tag);
    let front = visit.text("menu-item-front")?;
    let is_wanted = |name: &str| name.to_lowercase().contains(&find.to_lowercase());
    let data = data! {
        list => PAGE, page => page_of(id), base => format!("{}/pick", page_of(id)), name => details.view.menu.name,
        version => details.view.version, to => to.to_string(), item => now.map(|item| item.id.to_string()),
        place => place(&visit, &details, main, to, item)?,
        front => (find.is_empty() || is_wanted(&front)).then(|| (has_front(&details.view.menu), now.is_some_and(|now| now.to == Goes::Front))),
        home => main.and_then(home_in),
        heading => heading(&visit, now, &find)?,
        groups => found(&visit, person, &desk, &details, now, &find).await?, typed => typed(&find),
        language => main.map(ToString::to_string), find,
    };
    visit.page("menus.pick", data).await
}

/// An item that leads nowhere, for what is under it.
#[derive(Debug, Serialize)]
struct Heading {
    /// What someone typed can be its name.
    name: String,
    is_now: bool,
}

/// It's offered with everything else, and to whoever types something that could be the name of one.
fn heading(visit: &Visit, now: Option<&MenuItem>, find: &str) -> laravel::Result<Option<Heading>> {
    let is_name = !find.is_empty() && typed(find).is_none();
    let is_wanted = find.is_empty() || (is_name && now.is_none());
    let is_asked_for = visit
        .text("menu-item-heading")?
        .to_lowercase()
        .contains(&find.to_lowercase());
    Ok((is_wanted || is_asked_for).then(|| Heading {
        name: if is_name && !is_asked_for {
            find.to_owned()
        } else {
            String::new()
        },
        is_now: now.is_some_and(|now| now.to == Goes::Heading),
    }))
}

/// Where it will be, in words.
fn place<'a>(
    visit: &Visit,
    details: &MenuDetails,
    main: Option<&LanguageTag>,
    to: For,
    item: impl Fn(Id) -> Option<&'a MenuItem>,
) -> laravel::Result<String> {
    let (text, beside) = match to {
        For::New(Where::First) => ("menu-pick-first", None),
        For::New(Where::Last) => ("menu-pick-last", None),
        For::New(Where::Below(beside)) => ("menu-pick-below", item(beside)),
        For::New(Where::Under(beside)) => ("menu-pick-under", item(beside)),
        For::Item(id) => ("menu-pick-item", item(id)),
    };
    let mut args = FluentArgs::new();
    if let Some(beside) = beside {
        args.set("name", name_of(visit, details, main, beside)?);
    }
    visit.text_with(text, &args)
}

/// Whether this is meant as an address, and which. Words to look for are none.
fn typed(find: &str) -> Option<Typed> {
    let address = tidy_address(find);
    let has_scheme = || {
        let scheme = address.split_once(':').map(|(scheme, _)| scheme);
        scheme.is_some_and(|scheme| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric()))
    };
    if find.contains(char::is_whitespace) || !(address.starts_with(['/', '#']) || has_scheme()) {
        return None;
    }
    Some(Typed {
        name: called(&address),
        may_be: is_link(&address),
        address,
    })
}

/// What an address could be called until someone says something better: `example.com`, or `Contact` for `/contact`.
fn called(address: &str) -> String {
    let rest = address.split_once(':').map_or(address, |(_, rest)| rest);
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    if !address.starts_with(['/', '#']) {
        return rest.trim_end_matches('/').to_owned();
    }
    let path = rest.split(['?']).next().unwrap_or_default();
    let last = path
        .rsplit(['/', '#'])
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let words = last.replace(['-', '_'], " ");
    let mut letters = words.chars();
    letters
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The entries that someone may see, one for all its languages.
async fn found(
    visit: &Visit,
    person: &Person,
    desk: &Desk,
    menu: &MenuDetails,
    now: Option<&MenuItem>,
    search: &str,
) -> laravel::Result<Vec<Group>> {
    let there: BTreeSet<_> = entries(&menu.view.menu.items).collect();
    let main = componentor_core::content::language::main(desk.storage()).await?;
    let types = types_for(person).await?;
    let names: Vec<&str> = types.iter().map(|ty| ty.name.as_str()).collect();
    let content = desk.content();
    // Twice as many, because several can be the same in other languages.
    let mut choices = content
        .choices(&caller(person), &names, None, search, SHOWN * 2)
        .await?;
    let mut found = Vec::new();
    for ty in types {
        let Some(list) = choices.remove(&ty.name) else {
            continue;
        };
        // Every version of an entry stands for all of them, so only one is shown: that in the main language, if it's here.
        let mut all = list.entries;
        all.sort_by_key(|entry| entry.post.language != main);
        let mut groups = BTreeSet::new();
        all.retain(|entry| groups.insert(entry.post.translation_group));
        let more = list.more || all.len() > SHOWN;
        all.sort_by_key(|entry| (entry.post.status != PostStatus::Publish, entry.title.to_lowercase()));
        all.truncate(SHOWN);
        if all.is_empty() {
            continue;
        }
        let entry = |entry: Choice| Entry {
            id: entry.post.id.to_string(),
            is_in: there.contains(&entry.post.translation_group),
            is_now: now.is_some_and(|now| now.to == Goes::Entry(entry.post.translation_group)),
            state: state(entry.post.status, entry.unpublished_changes),
            title: entry.title,
        };
        found.push(Group {
            name: name_of_type(visit, &ty)?,
            kind: visit
                .text(&format!("menu-item-{}", ty.name))
                .or_else(|_| visit.text("menu-item-entry"))?,
            entries: all.into_iter().map(entry).collect(),
            more,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_told_from_words() {
        for (find, address, name) in [
            ("example.com", "https://example.com", "example.com"),
            ("https://www.example.com/", "https://www.example.com/", "example.com"),
            ("me@example.com", "mailto:me@example.com", "me@example.com"),
            ("tel:+4712345678", "tel:+4712345678", "+4712345678"),
            ("/about/our-history", "/about/our-history", "Our history"),
            ("/shop?color=red", "/shop?color=red", "Shop"),
            ("/om#åpent", "/om#åpent", "Åpent"),
            ("#top", "#top", "Top"),
            ("/", "/", ""),
        ] {
            let typed = typed(find).unwrap();
            assert_eq!((typed.address.as_str(), typed.name.as_str()), (address, name), "{find}");
            assert!(typed.may_be, "{find}");
        }
        for words in ["", "bread", "Bread: rolls", "our history", "Dr. Bread", "bread."] {
            assert!(typed(words).is_none(), "{words}");
        }
        for bad in ["javascript:alert(1)", "//example.com", "data:text/html,x"] {
            assert!(!typed(bad).unwrap().may_be, "{bad}");
        }
    }

    #[test]
    fn what_a_choice_is_for_is_text_and_back() {
        let id: Id = "018f0000-0000-7000-8000-00000000000a".parse().unwrap();
        for to in [
            For::New(Where::First),
            For::New(Where::Last),
            For::New(Where::Below(id)),
            For::New(Where::Under(id)),
            For::Item(id),
        ] {
            assert_eq!(to.to_string().parse(), Ok(to));
        }
        for bad in ["", "below", "below:x", "x:018f0000-0000-7000-8000-00000000000a"] {
            assert!(bad.parse::<For>().is_err());
        }
    }
}
