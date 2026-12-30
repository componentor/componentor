//! The Event log: what happened on the site, who did it and through what. Everything in it works without scripts, and
//! what is shown is in the address.

use std::collections::{BTreeMap, HashMap};

use componentor_accounts::audit::{self, Line};
use componentor_core::access::Action;
use componentor_core::content::design::CHANGE as CHANGE_DESIGN;
use componentor_core::content::front_page::CHANGE as CHANGE_FRONT_PAGE;
use componentor_core::content::search::CHANGE as CHANGE_SEARCH;
use componentor_core::content::{PostType, all_with_ids};
use componentor_core::operations::icons::IconCalled;
use componentor_core::operations::library::{FindPictures, PictureCalled};
use componentor_core::operations::menus::MenuCalled;
use componentor_core::operations::{Called, Content, Find, Icons, KEEP, Library, Menus};
use componentor_core::ports::StoredChange;
use componentor_core::{ActorKind, Error, Id, Kind};
use componentor_design::initials;
use componentor_migrations::Release;
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::content::{Names, When, Who, caller, name_of as name_of_type, name_of_tool, page_of, types_for, user_of};
use super::icons::page_of as page_of_icons;
use super::media::page_of as page_of_picture;
use super::menus::{PAGE as MENUS, name_of_place, page_of as page_of_menu};
use super::settings::CONNECTIONS;
use super::visit::Visit;
use super::{templates, types};
use crate::api::ServerHost;
use crate::changes::{id, uuid};
use crate::event_log::{self, Event, Place, PluginChange, Through, What};
use crate::people::{self, Person};
use crate::refusals::Refused;
use crate::{connections, event_log::Cursor};

pub const LOG: &str = "/dashboard/log";

/// The filters, as they are in the address.
#[derive(Debug, Clone, Default, Serialize)]
#[laravel::query]
pub struct Asked {
    search: Option<String>,
    person: Option<String>,
    through: Option<String>,
    what: Option<String>,
    before: Option<String>,
    after: Option<String>,
}

impl Asked {
    /// Without what was left empty in the form.
    fn cleaned(self) -> Self {
        let given = |value: Option<String>| value.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        Self {
            search: given(self.search),
            person: given(self.person),
            through: given(self.through),
            what: given(self.what),
            before: given(self.before),
            after: given(self.after),
        }
    }

    fn is_filtered(&self) -> bool {
        [&self.search, &self.person, &self.through, &self.what]
            .iter()
            .any(|value| value.is_some())
    }

    /// The address of this page of the log, or of the one that is there.
    fn link(&self, there: Option<(&str, Cursor)>) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [
            ("search", &self.search),
            ("person", &self.person),
            ("through", &self.through),
            ("what", &self.what),
        ] {
            if let Some(value) = value {
                query.append_pair(name, value);
            }
        }
        if let Some((name, cursor)) = there {
            query.append_pair(name, &cursor.to_string());
        }
        let query = query.finish();
        if query.is_empty() {
            LOG.into()
        } else {
            format!("{LOG}?{query}")
        }
    }

    /// What it means. `None` when an address says something that doesn't exist.
    fn read(&self) -> Option<event_log::Asked> {
        Some(event_log::Asked {
            person: match &self.person {
                Some(person) => Some(person.parse().ok()?),
                None => None,
            },
            through: match &self.through {
                Some(through) => Some(Through::ALL.into_iter().find(|one| one.as_str() == through)?),
                None => None,
            },
            what: match &self.what {
                Some(what) => Some(What::ALL.into_iter().find(|one| one.as_str() == what)?),
                None => None,
            },
            entries: None,
            at: match (&self.before, &self.after) {
                (Some(before), None) => Place::Before(before.parse().ok()?),
                (None, Some(after)) => Place::After(after.parse().ok()?),
                (None, None) => Place::Newest,
                (Some(_), Some(_)) => return None,
            },
        })
    }
}

/// What an event is about. Without a link when there is nothing to open any more.
#[derive(Debug, Serialize)]
struct Thing {
    name: String,
    link: Option<String>,
}

/// One event, as the page shows it.
#[derive(Debug, Serialize)]
struct Row {
    key: String,
    who: Who,
    /// For whom, when a tool did it.
    acts_for: Option<String>,
    did: String,
    /// A few more words about it.
    more: Option<String>,
    thing: Option<Thing>,
    is_refused: bool,
    when: When,
}

pub async fn show(host: Inject<ServerHost>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    if !event_log::may_read(&person.access) {
        return visit.refused().await;
    }
    let storage = LaravelStore::new();
    let content = Content::new(&storage, &*host);
    let asked: Asked = visit.request.query::<Asked>().await?.cleaned();
    let Some(mut wanted) = asked.read() else {
        return visit.missing().await;
    };
    if let Some(search) = &asked.search {
        wanted.entries = match called(&content, &host, person, search).await {
            Ok(entries) => Some(entries),
            // It's too long to be a title.
            Err(error) if matches!(error.downcast_ref(), Some(Error::Invalid(_))) => return visit.missing().await,
            Err(error) => return Err(error),
        };
    }
    let page = event_log::read(&wanted).await?;
    let known = Known::of(&content, &host, person, &page.events).await?;
    let mut rows = Vec::new();
    for event in &page.events {
        rows.push(known.row(&visit, person, event)?);
    }
    let people: Vec<_> = people::list()
        .await?
        .into_iter()
        .map(|user| data! { value => user.id.to_string(), name => user.name })
        .collect();
    let data = data! {
        rows, people, filtered => asked.is_filtered(), is_first => page.newer.is_none(), start => LOG,
        through => Through::ALL.map(Through::as_str), what => What::ALL.map(What::as_str),
        newer => page.newer.map(|cursor| asked.link(Some(("after", cursor)))),
        older => page.older.map(|cursor| asked.link(Some(("before", cursor)))),
        asked,
    };
    visit.page("log", data).await
}

/// What someone can copy into a report to us.
pub async fn report(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !event_log::may_read(&person.access) {
        return visit.refused().await;
    }
    let (text, count) = event_log::report::make().await?;
    visit.page("log-report", data! { text, count }).await
}

/// The entries with this in their title or address: of each type, the hundred that changed last. And the last hundred
/// pictures with it in their name or description.
async fn called(
    content: &Content<'_, LaravelStore, ServerHost>,
    host: &ServerHost,
    person: &Person,
    search: &str,
) -> laravel::Result<Vec<Id>> {
    use componentor_core::content::{PostStatus, template};
    let mut entries = Vec::new();
    let mut types = types_for(person).await?;
    if templates::may_open(person) {
        types.push(template::post_type());
    }
    for ty in types {
        // What is in the trash is only found when someone asks for it.
        for status in [None, Some(PostStatus::Trash)] {
            let find = Find {
                post_type: ty.name.clone(),
                status,
                search: Some(search.to_owned()),
                limit: Some(100),
                ..Find::default()
            };
            let found = content.list(&caller(person), &find).await?;
            entries.extend(found.entries.into_iter().map(|entry| entry.id));
        }
    }
    let storage = LaravelStore::new();
    let library = Library::new(&storage, host);
    for trash in [false, true] {
        let find = FindPictures {
            search: Some(search.to_owned()),
            trash,
            limit: Some(100),
            ..FindPictures::default()
        };
        let found = library.list(&caller(person), &find).await?;
        entries.extend(found.pictures.into_iter().map(|view| view.picture.id));
    }
    Ok(entries)
}

/// The names of what the events mention.
struct Known {
    people: Names,
    /// Who can use the site now, and so has a page.
    users: HashMap<Uuid, String>,
    entries: BTreeMap<Id, Called>,
    pictures: BTreeMap<Id, PictureCalled>,
    /// Menus, and the places for them.
    menus: BTreeMap<Id, MenuCalled>,
    /// Icon sets and icons.
    icons: BTreeMap<Id, IconCalled>,
    /// The content types that the site has.
    types: HashMap<Id, PostType>,
    connections: HashMap<Uuid, String>,
    /// What the plugins were changed to.
    plugins: HashMap<Uuid, PluginChange>,
}

impl Known {
    async fn of(
        content: &Content<'_, LaravelStore, ServerHost>,
        host: &ServerHost,
        person: &Person,
        events: &[Event],
    ) -> laravel::Result<Self> {
        let (mut people, mut entries) = (Vec::new(), Vec::new());
        let (mut types, mut pictures, mut menus) = (Vec::new(), Vec::new(), Vec::new());
        let mut icons = Vec::new();
        let mut has_connections = false;
        for event in events {
            match event {
                Event::Changed(StoredChange { event, .. }) => {
                    people.extend(user_of(&event.actor));
                    if event.kind == Kind::PostType {
                        types.push(event.entity_id);
                    } else if event.kind == Kind::Option {
                        // The site has one design and one front page, and says one thing to search engines. Those need no name.
                    } else if event.kind == Kind::Media {
                        pictures.push(event.entity_id);
                    } else if is_menu(event.kind) {
                        menus.push(event.entity_id);
                    } else if is_icon(event.kind) {
                        icons.push(event.entity_id);
                    } else {
                        entries.push(event.entity_id);
                    }
                }
                Event::Audited(line) => {
                    people.push(id(line.person_id));
                    if event_log::is_about_a_user(line) {
                        people.extend(line.target_id.map(id));
                    }
                    has_connections |= is_about_a_connection(line);
                }
                Event::Refused(refused) => {
                    people.push(id(refused.person_id));
                    if is_about_a_picture(refused) {
                        pictures.extend(refused.entry_id.map(id));
                    } else if is_about_a_menu(refused) {
                        menus.extend(refused.entry_id.map(id));
                    } else if is_about_an_icon(refused) {
                        icons.extend(refused.entry_id.map(id));
                    } else {
                        entries.extend(refused.entry_id.map(id));
                    }
                }
            }
        }
        let types = all_with_ids(&LaravelStore::new(), Kind::PostType, types).await?;
        let types = types.iter().map(|ty| Ok((ty.id, PostType::from_record(ty)?)));
        let connections = if has_connections {
            let all = connections::list(None).await?;
            all.into_iter().map(|one| (one.id, one.tool)).collect()
        } else {
            HashMap::new()
        };
        let audited = events.iter().filter_map(|event| match event {
            Event::Audited(line) => Some(line),
            _ => None,
        });
        let plugins = event_log::plugin_changes(audited).await?;
        Ok(Self {
            people: Names::of(people).await?,
            users: people::list()
                .await?
                .into_iter()
                .map(|user| (user.id, user.name))
                .collect(),
            entries: content.called(&caller(person), entries).await?,
            pictures: Library::new(&LaravelStore::new(), host)
                .called(&caller(person), pictures)
                .await?,
            menus: match Menus::new(&LaravelStore::new(), host)
                .called(&caller(person), menus)
                .await
            {
                Ok(menus) => menus,
                Err(Error::Refused(_)) => BTreeMap::new(),
                Err(error) => return Err(error.into()),
            },
            icons: match Icons::new(&LaravelStore::new(), host)
                .called(&caller(person), icons)
                .await
            {
                Ok(icons) => icons,
                Err(Error::Refused(_)) => BTreeMap::new(),
                Err(error) => return Err(error.into()),
            },
            types: types.collect::<componentor_core::Result<_>>()?,
            connections,
            plugins: plugins.into_iter().map(|one| (one.id, one)).collect(),
        })
    }

    fn row(&self, visit: &Visit, person: &Person, event: &Event) -> laravel::Result<Row> {
        let when = When::new(visit, event.at());
        Ok(match event {
            Event::Changed(StoredChange { event, sitting, .. }) => {
                let action = event.action.as_deref().unwrap_or("edit");
                let did = if event.kind == Kind::PostType {
                    visit
                        .text(&name_of("log", action))
                        .or_else(|_| visit.text("log-other"))?
                } else if event.kind == Kind::Option {
                    visit.text(match action {
                        CHANGE_DESIGN => "log-change-design",
                        CHANGE_FRONT_PAGE => "log-change-front-page",
                        CHANGE_SEARCH => "log-change-search-engines",
                        _ => "log-other",
                    })?
                } else if event.kind == Kind::Media {
                    visit
                        .text(&name_of("log-picture", action))
                        .or_else(|_| visit.text("log-picture-change"))?
                } else if is_menu(event.kind) {
                    visit
                        .text(&name_of("log-menu", action))
                        .or_else(|_| visit.text("log-menu-change"))?
                } else if is_icon(event.kind) {
                    visit
                        .text(&name_of("log-icon", action))
                        .or_else(|_| visit.text("log-other"))?
                } else {
                    super::content::did(visit, Some(action))?
                };
                let thing = if event.kind == Kind::PostType {
                    let ty = self.types.get(&event.entity_id);
                    ty.map(|ty| content_type(visit, person, ty)).transpose()?
                } else if event.kind == Kind::Option {
                    None
                } else if event.kind == Kind::Media {
                    Some(self.picture(visit, event.entity_id)?)
                } else if is_menu(event.kind) {
                    Some(self.menu(visit, event.entity_id)?)
                } else if is_icon(event.kind) {
                    Some(self.icon(visit, event.entity_id)?)
                } else {
                    let change = event.operation_id;
                    let link = |entry| match action {
                        // It changed nothing on the page, so the history doesn't have it.
                        KEEP => page_of(entry),
                        _ => format!("{}/history?change={change}#change-{change}", page_of(entry)),
                    };
                    Some(self.entry(visit, event.entity_id, link)?)
                };
                let who = match user_of(&event.actor) {
                    Some(user) if event.actor.kind == ActorKind::User => self.person(visit, person, uuid(user))?,
                    _ => self.people.who(visit, person, &event.actor),
                };
                Row {
                    // A line that is open stays the same one while somebody writes on.
                    key: format!("{sitting}-{}", event.entity_id),
                    who,
                    acts_for: match event.actor.kind {
                        ActorKind::User => None,
                        _ => event.actor.acts_for.map(|user| self.name(visit, user)).transpose()?,
                    },
                    did,
                    more: None,
                    thing,
                    is_refused: false,
                    when,
                }
            }
            Event::Audited(line) => Row {
                key: line.id.to_string(),
                who: self.person(visit, person, line.person_id)?,
                acts_for: None,
                did: visit
                    .text(&name_of("log", &line.action))
                    .or_else(|_| visit.text("log-other"))?,
                more: match self.plugin(line) {
                    Some(plugin) => approved(visit, line, plugin)?,
                    None => line.provider.as_deref().and_then(|with| {
                        // A version is said as it is.
                        let version = with.parse::<Release>().ok().map(|version| version.to_string());
                        version.or_else(|| visit.text(&name_of("log-with", with)).ok())
                    }),
                },
                thing: self.target(visit, line)?,
                is_refused: false,
                when,
            },
            Event::Refused(refused) => self.refused(visit, person, refused, when)?,
        })
    }

    fn refused(&self, visit: &Visit, person: &Person, refused: &Refused, when: When) -> laravel::Result<Row> {
        let who = self.person(visit, person, refused.person_id)?;
        let (who, acts_for) = if refused.is_by_ai() {
            let tool = Who {
                mark: "ai".into(),
                name: name_of_tool(visit, refused.tool.as_deref()),
            };
            (tool, Some(who.name))
        } else {
            (who, None)
        };
        let times = FluentArgs::from_iter([("count", refused.times)]);
        let entry = refused.entry_id.map(id);
        Ok(Row {
            key: refused.id.to_string(),
            who,
            acts_for,
            did: visit
                .text(&name_of("log-refused", &refused.action))
                .or_else(|_| visit.text("log-refused-other"))?,
            more: (refused.times > 1)
                .then(|| visit.text_with("log-times", &times))
                .transpose()?,
            thing: entry
                .map(|entry| {
                    if is_about_a_picture(refused) {
                        self.picture(visit, entry)
                    } else if is_about_a_menu(refused) {
                        self.menu(visit, entry)
                    } else if is_about_an_icon(refused) {
                        self.icon(visit, entry)
                    } else {
                        self.entry(visit, entry, page_of)
                    }
                })
                .transpose()?,
            is_refused: true,
            when,
        })
    }

    fn name(&self, visit: &Visit, person: Id) -> laravel::Result<String> {
        let name = self.people.get(person);
        if name.is_empty() {
            visit.text("log-someone")
        } else {
            Ok(name)
        }
    }

    fn person(&self, visit: &Visit, me: &Person, person: Uuid) -> laravel::Result<Who> {
        if person.is_nil() {
            // Whoever runs it typed a command, and it doesn't know who that is.
            return Ok(Who {
                mark: "–".into(),
                name: visit.text("log-server")?,
            });
        }
        let mark = match initials(&self.people.get(id(person))) {
            _ if person == me.id => "you".into(),
            // The name goes when someone is taken off the site.
            initials if initials.is_empty() => "–".into(),
            initials => initials,
        };
        Ok(Who {
            mark,
            name: self.name(visit, id(person))?,
        })
    }

    fn entry(&self, visit: &Visit, entry: Id, link: impl Fn(Id) -> String) -> laravel::Result<Thing> {
        Ok(match self.entries.get(&entry) {
            Some(called) => Thing {
                name: if called.title.is_empty() {
                    visit.text("no-title")?
                } else {
                    called.title.clone()
                },
                link: called.is_there.then(|| link(entry)),
            },
            None => Thing {
                name: visit.text("log-entry-hidden")?,
                link: None,
            },
        })
    }

    fn picture(&self, visit: &Visit, picture: Id) -> laravel::Result<Thing> {
        Ok(match self.pictures.get(&picture) {
            Some(called) => Thing {
                name: called.name.clone(),
                link: called.is_there.then(|| page_of_picture(picture)),
            },
            None => Thing {
                name: visit.text("log-entry-hidden")?,
                link: None,
            },
        })
    }

    fn menu(&self, visit: &Visit, menu: Id) -> laravel::Result<Thing> {
        Ok(match self.menus.get(&menu) {
            Some(called) if called.is_location => Thing {
                name: name_of_place(visit, &called.name)?,
                link: Some(MENUS.into()),
            },
            Some(called) => Thing {
                name: called.name.clone(),
                link: called.menu.map(page_of_menu),
            },
            None => Thing {
                name: visit.text("log-entry-hidden")?,
                link: None,
            },
        })
    }

    fn plugin(&self, line: &Line) -> Option<&PluginChange> {
        line.target_id
            .filter(|_| event_log::is_about_a_plugin(line))
            .and_then(|target| self.plugins.get(&target))
    }

    fn icon(&self, visit: &Visit, icon: Id) -> laravel::Result<Thing> {
        Ok(match self.icons.get(&icon) {
            Some(called) => Thing {
                name: called.name.clone(),
                link: called.set.map(page_of_icons),
            },
            None => Thing {
                name: visit.text("log-entry-hidden")?,
                link: None,
            },
        })
    }

    /// Whom or what a line in the audit log is about, when that has a name.
    fn target(&self, visit: &Visit, line: &Line) -> laravel::Result<Option<Thing>> {
        let Some(target) = line.target_id else { return Ok(None) };
        Ok(if event_log::is_about_a_user(line) {
            Some(match self.users.get(&target) {
                Some(name) => Thing {
                    name: name.clone(),
                    link: Some(format!("/dashboard/users/{target}")),
                },
                None => Thing {
                    name: self.name(visit, id(target))?,
                    link: None,
                },
            })
        } else if is_about_a_connection(line) {
            self.connections.get(&target).map(|tool| Thing {
                name: tool.clone(),
                link: Some(format!("{CONNECTIONS}/{target}")),
            })
        } else {
            self.plugin(line)
                .filter(|plugin| !plugin.slug.is_empty())
                .map(|plugin| Thing {
                    name: format!("{} {}", plugin.slug, plugin.version).trim().to_owned(),
                    link: Some(PLUGINS.into()),
                })
        })
    }
}

fn content_type(visit: &Visit, person: &Person, ty: &PostType) -> laravel::Result<Thing> {
    Ok(Thing {
        name: name_of_type(visit, ty)?,
        link: types::may_open(person).then(|| types::page_of(&ty.name)),
    })
}

/// The page is there on systems that can run plugins. The lines about them only come from there.
const PLUGINS: &str = "/dashboard/plugins";

/// What somebody let a plugin do when they installed it, or whose key they approved.
fn approved(visit: &Visit, line: &Line, plugin: &PluginChange) -> laravel::Result<Option<String>> {
    let is = |action: audit::Action| line.action == action.as_str();
    if is(audit::Action::PluginKeyApproved) {
        let name = plugin.key_name.clone().unwrap_or_default();
        return visit
            .text_with("log-plugin-key", &FluentArgs::from_iter([("name", name)]))
            .map(Some);
    }
    if is(audit::Action::PluginKeyWithdrawn) {
        let name = plugin.key_name.clone().unwrap_or_default();
        let off = plugin.turned_off.as_deref().unwrap_or_default();
        let off = off.split_whitespace().collect::<Vec<_>>().join(", ");
        let text = if off.is_empty() {
            "log-plugin-key"
        } else {
            "log-plugin-key-off"
        };
        return visit
            .text_with(text, &FluentArgs::from_iter([("name", name), ("plugins", off)]))
            .map(Some);
    }
    if !is(audit::Action::PluginInstalled) && !is(audit::Action::PluginUpdated) {
        return Ok(None);
    }
    let granted = plugin.granted.as_deref().unwrap_or_default();
    if granted.is_empty() {
        return visit.text("log-plugin-nothing").map(Some);
    }
    // As they are written in `plugin.json`: a content type can be gone since.
    let granted = granted.split_whitespace().collect::<Vec<_>>().join(", ");
    visit
        .text_with("log-plugin-may", &FluentArgs::from_iter([("what", granted)]))
        .map(Some)
}

/// The name of a text about an action, such as `log-signed-in`.
fn name_of(kind: &str, action: &str) -> String {
    format!("{kind}-{}", action.replace('_', "-"))
}

fn is_about_a_picture(refused: &Refused) -> bool {
    Action::PICTURES.iter().any(|action| action.as_str() == refused.action)
}

fn is_about_a_menu(refused: &Refused) -> bool {
    Action::MENUS.iter().any(|action| action.as_str() == refused.action)
}

fn is_about_an_icon(refused: &Refused) -> bool {
    Action::ICONS.iter().any(|action| action.as_str() == refused.action)
}

const fn is_menu(kind: Kind) -> bool {
    matches!(kind, Kind::Menu | Kind::MenuLocation)
}

const fn is_icon(kind: Kind) -> bool {
    matches!(kind, Kind::IconSet | Kind::Icon)
}

fn is_about_a_connection(line: &Line) -> bool {
    line.action.starts_with("connection_")
}

#[cfg(test)]
mod tests {
    use componentor_core::access;

    use super::*;
    use crate::languages::Language;
    use crate::refusals;

    /// Everything that can be in the log says what it is, in every language.
    #[test]
    fn every_event_has_a_text() {
        let audited = What::ALL.iter().flat_map(|what| what.actions());
        let mut names: Vec<String> = audited.map(|action| name_of("log", action.as_str())).collect();
        let actions = access::Action::ALL.map(access::Action::as_str);
        names.extend(actions.map(|action| name_of("log-refused", action)));
        names.extend(Action::PICTURES.map(|action| name_of("log-refused", action.as_str())));
        names.extend(Action::MENUS.map(|action| name_of("log-refused", action.as_str())));
        names.extend(Action::ICONS.map(|action| name_of("log-refused", action.as_str())));
        names.extend(Action::DESIGN.map(|action| name_of("log-refused", action.as_str())));
        names.extend(Action::FRONT_PAGE.map(|action| name_of("log-refused", action.as_str())));
        names.extend(Action::SEARCH_ENGINES.map(|action| name_of("log-refused", action.as_str())));
        names.extend([CHANGE_DESIGN, CHANGE_FRONT_PAGE, CHANGE_SEARCH].map(|action| name_of("log", action)));
        for action in Action::TYPES {
            names.push(name_of("log", action.as_str()));
            names.push(name_of("log-refused", action.as_str()));
        }
        names.extend(refusals::Place::ALL.map(|place| name_of("log-refused", place.as_str())));
        names.extend(What::ALL.map(|what| name_of("log-what", what.as_str())));
        names.extend(Through::ALL.map(|through| name_of("log-through", through.as_str())));
        for did in [
            "create",
            "edit",
            "publish",
            "unpublish",
            "discard",
            "trash",
            "restore",
            "delete",
            "undo",
            KEEP,
        ] {
            names.push(name_of("history", did));
        }
        for did in [
            "upload",
            "change",
            "replace",
            "bring_back",
            "trash",
            "restore",
            "delete",
        ] {
            names.push(name_of("log-picture", did));
        }
        for did in [
            "create", "change", "publish", "discard", "trash", "restore", "delete", "place",
        ] {
            names.push(name_of("log-menu", did));
        }
        for did in ["create", "add", "rename", "delete"] {
            names.push(name_of("log-icon", did));
        }
        for with in [
            "passkey",
            "password",
            "app",
            "recovery_code",
            "invitation",
            "setup",
            "server_link",
            "componentor",
        ] {
            names.push(name_of("log-with", with));
        }
        for tag in ["en", "nb"] {
            let language = Language::from_tag(tag).unwrap();
            for name in &names {
                assert!(language.text(name, &FluentArgs::new()).is_ok(), "{name} in {tag}");
            }
        }
    }
}
