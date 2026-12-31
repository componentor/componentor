//! The menu of the account pages, and the words that its frame needs.

use componentor_design::initials;
use laravel::config::config;
use serde::Serialize;

use super::organizations::ORGANIZATIONS;
use super::overview::OVERVIEW;
use super::security::SECURITY;
use super::site_names::NAMES;
use super::staff::STAFF;
use super::staff_sites::SITES;
use super::your_data::DETAILS;
use crate::config::hosting::Hosting;
use crate::people::Person;

const INSTALLATIONS: &str = "/staff/installations";

/// A place in the menu, or a group of them.
#[derive(Debug, Serialize)]
pub struct Place {
    name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<Self>,
}

impl Place {
    const fn new(name: &'static str, link: &'static str, icon: &'static str) -> Self {
        Self {
            name,
            link: Some(link),
            icon: Some(icon),
            items: Vec::new(),
        }
    }
}

pub fn places(is_staff: bool) -> Vec<Place> {
    let mut places = vec![
        Place::new("Overview", OVERVIEW, "dashboard"),
        Place::new("Site names", NAMES, "site"),
        Place::new("Organizations", ORGANIZATIONS, "users"),
        Place::new("Sign-in and security", SECURITY, "key"),
        Place::new("Your details", DETAILS, "person"),
    ];
    if is_staff {
        let mut items = vec![
            Place::new("Cases and people", STAFF, "cases"),
            Place::new("Installations", INSTALLATIONS, "installations"),
        ];
        if config().section::<Hosting>().is_open() {
            items.insert(1, Place::new("Sites", SITES, "site"));
        }
        places.push(Place {
            name: "Staff",
            link: None,
            icon: None,
            items,
        });
    }
    places
}

/// The name and the link of the place in the menu that a page belongs to, for a question that comes before that page.
pub fn place_of(path: Option<&str>) -> (&'static str, &'static str) {
    let path = path.unwrap_or(OVERVIEW);
    let parts: Vec<_> = path.trim_matches('/').split(['/', '?']).collect();
    match parts[..] {
        ["staff", "installations", ..] => ("Installations", INSTALLATIONS),
        ["staff", "sites", ..] => ("Sites", SITES),
        ["staff", ..] => ("Cases and people", STAFF),
        ["account", "names" | "cases" | "sites", ..] => ("Site names", NAMES),
        ["account", "organizations", ..] | ["invitation", ..] => ("Organizations", ORGANIZATIONS),
        ["account", "details" | "data" | "delete" | "notices", ..] => ("Your details", DETAILS),
        ["account", "security" | "passkeys" | "two-factor" | "recovery-codes", ..] | ["sign-in", ..] => {
            ("Sign-in and security", SECURITY)
        }
        _ => ("Overview", OVERVIEW),
    }
}

/// Who is signed in, as the menu shows it.
#[derive(Debug, Serialize)]
pub struct Me {
    name: String,
    initials: String,
}

impl From<&Person> for Me {
    fn from(person: &Person) -> Self {
        Self {
            name: person.name.clone(),
            initials: initials(&person.name),
        }
    }
}

/// The words of the shared frame (`crates/design/resources/views/frame.html`). These pages are in English only.
pub fn word(name: &str) -> Option<&'static str> {
    Some(match name {
        "main-menu" => "Menu",
        "front-page" => "Componentor, home",
        "your-account" => "Your account",
        "sign-out" => "Sign out",
        "open-menu" => "Open the menu",
        "close" => "Close",
        "breadcrumbs" => "Where you are",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_belongs_to_the_place_of_the_page_after_it() {
        for (path, place) in [
            (None, "/account"),
            (Some("/account"), "/account"),
            (Some("/account/names/new?account=1"), "/account/names"),
            (Some("/account/cases/1"), "/account/names"),
            (Some("/account/organizations/1/delete"), "/account/organizations"),
            (Some("/account/passkeys/new"), "/account/security"),
            (Some("/account/two-factor/app"), "/account/security"),
            (Some("/account/delete"), "/account/details"),
            (Some("/staff/people/1"), "/staff"),
            (Some("/staff/installations"), "/staff/installations"),
        ] {
            assert_eq!(place_of(path).1, place, "{path:?}");
        }
    }

    #[test]
    fn every_word_of_the_frame_is_there() {
        let frame = include_str!("../../../../design/resources/views/frame.html");
        let words = frame.split("t(\"").skip(1).filter_map(|rest| rest.split('"').next());
        // The other two are for marks at changes, which no page here has.
        let missing: Vec<_> = words.filter(|name| word(name).is_none()).collect();
        assert_eq!(missing, ["you", "ai"]);
    }
}
