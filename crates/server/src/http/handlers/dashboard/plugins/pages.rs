//! Pages of plugins in the dashboard (record 0018, Decision 40). A plugin says what is on the page, and the site draws it, so
//! each looks like the rest of the dashboard and works without scripts.
//!
//! Whoever only looks at a page changes nothing: then the site takes no change from the plugin either.

use std::collections::BTreeMap;
use std::sync::Arc;

use componentor_plugin_package::AdminPage;
use laravel::prelude::*;

use super::super::visit::{Visit, go};
use super::PLUGINS;
use super::drawn::{Acted, Place, Tried};
use crate::languages::Language;
use crate::people::Person;
use crate::plugins::set::{Ready, Set};
use crate::refusals;

/// The drawings that a page can have in the menu.
const ICONS: [&str; 29] = [
    "album",
    "build",
    "camera",
    "card",
    "code",
    "coupon",
    "dashboard",
    "design",
    "edit",
    "home",
    "inbox",
    "info",
    "key",
    "link",
    "list",
    "log",
    "mail",
    "media",
    "package",
    "pages",
    "percent",
    "plugins",
    "posts",
    "quote",
    "search",
    "settings",
    "tag",
    "truck",
    "users",
];

/// A page of a plugin in the menu.
pub struct InMenu {
    pub name: String,
    pub link: String,
    pub icon: &'static str,
}

/// What a plugin has in the menu.
pub struct Plugin {
    pub slug: String,
    pub name: String,
    pub pages: Vec<InMenu>,
}

/// The drawing with this name, if it's one that plugins can have.
pub fn icon_of(name: Option<&str>) -> Option<&'static str> {
    ICONS.into_iter().find(|icon| name == Some(icon))
}

fn link_of(slug: &str, key: &str) -> String {
    format!("{PLUGINS}/{slug}/pages/{key}")
}

/// The plugins with pages that somebody may open.
pub fn for_person(set: &Set, person: &Person, language: Language) -> Vec<Plugin> {
    let mut all = Vec::new();
    for ready in set.plugins() {
        let Some(manifest) = ready.manifest() else { continue };
        let pages = manifest.pages.iter().filter(|page| person.access.has(&page.needs));
        let pages = pages.map(|page| InMenu {
            name: page.name.in_language(language.tag()).to_owned(),
            link: link_of(&ready.entry.slug, &page.key),
            icon: icon_of(page.icon.as_deref()).unwrap_or("plugins"),
        });
        let pages: Vec<_> = pages.collect();
        if !pages.is_empty() {
            all.push(Plugin {
                slug: ready.entry.slug.clone(),
                name: manifest.name.in_language(language.tag()).to_owned(),
                pages,
            });
        }
    }
    all
}

/// Who asks, and for what.
struct Here {
    visit: Visit,
    plugin: Arc<Ready>,
    about: AdminPage,
    query: BTreeMap<String, String>,
    link: String,
}

async fn begin(
    (slug, key): (&str, &str),
    session: Session,
    request: Request,
) -> laravel::Result<Result<Here, Response>> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first().map(Err);
    };
    let plugin = crate::plugins::of(&visit.request).plugin(slug).cloned();
    let page = plugin.as_ref().and_then(|plugin| {
        let mut pages = plugin.manifest()?.pages.iter();
        pages.find(|page| page.key == key).cloned()
    });
    let (Some(plugin), Some(about)) = (plugin, page) else {
        return visit.missing().await.map(Err);
    };
    if !person.access.has(&about.needs) {
        return visit.refused_to(refusals::Place::Plugins).await.map(Err);
    }
    let query = form_urlencoded::parse(visit.request.uri().query().unwrap_or_default().as_bytes());
    Ok(Ok(Here {
        query: query.into_owned().collect(),
        link: link_of(slug, key),
        visit,
        plugin,
        about,
    }))
}

macro_rules! begin {
    ($which:expr, $session:expr, $request:expr) => {
        match begin($which, $session, $request).await? {
            Ok(here) => here,
            Err(answer) => return Ok(answer),
        }
    };
}

impl Here {
    async fn draw(&self, tried: Option<Tried>) -> laravel::Result<Response> {
        let place = self.place();
        let page = place.ask().await?;
        let status = match (&page, &tried) {
            (None, _) => StatusCode::SERVICE_UNAVAILABLE,
            (Some(_), Some(_)) => StatusCode::UNPROCESSABLE_ENTITY,
            (Some(_), None) => StatusCode::OK,
        };
        let name = self.about.name.in_language(self.visit.language.tag());
        let data = data! {
            name, link => &self.link, here => place.at(&self.query), has_failed => page.is_none(),
            title => page.as_ref().and_then(|page| page.title.as_deref()),
            parts => page.as_ref().map_or_else(Vec::new, |page| place.parts(page, tried.as_ref())),
        };
        Ok(self.visit.page("plugin-page", data).await?.with_status(status))
    }

    fn place(&self) -> Place<'_> {
        Place {
            visit: &self.visit,
            plugin: &self.plugin,
            function: &self.about.function,
            actions: &self.about.actions,
            link: &self.link,
            query: &self.query,
            entry: None,
        }
    }
}

pub async fn show(
    Params((slug, key)): Params<(String, String)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    begin!((&slug, &key), session, request).draw(None).await
}

/// Somebody has pressed a button or sent a form.
pub async fn act(
    Params((slug, key)): Params<(String, String)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let here = begin!((&slug, &key), session, request);
    match here.place().act().await? {
        Acted::Missing => here.visit.missing().await,
        Acted::Done(to) => go(&to),
        Acted::Wrong(tried) => here.draw(Some(tried)).await,
    }
}
