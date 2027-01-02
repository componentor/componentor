//! Plugins: which ones the site has, what each may do, and everything that an administrator does with them (record 0018).
//! It all works without scripts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use componentor_core::access::roles::{ACTIVATE_PLUGINS, INSTALL_PLUGINS};
use componentor_core::content::post_type;
use componentor_core::ports::Storage as _;
use componentor_core::record::{Kind, Scalar};
use componentor_core::{Filter, Id, Query};
use componentor_plugin_host::health::Paused;
use componentor_plugin_host::{Wall, WallName};
use componentor_plugin_package::{Hook, Manifest, Permission, SignedBy, Table};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::http::UploadedFile;
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::Validate;
use laravel::view::ViewData;
use serde::Serialize;
use tokio::sync::oneshot;

use super::visit::{Visit, confirm_first, go};
use super::{content, personal_data};
use crate::people::Person;
use crate::plugins::change::{KEPT_FOR, No, Wish};
use crate::plugins::hooks::actions::waiting;
use crate::plugins::offered::{Offered, Refused};
use crate::plugins::review::{Adds, adds, alike, are_like};
use crate::plugins::set::{Set, paused_from_text};
use crate::plugins::store::{self, Installed, Key, Version};
use crate::plugins::tables;
use crate::plugins::{Plugins, Why};
use crate::refusals::Place;

mod drawn;
pub mod pages;
pub mod panel;
mod settings;

pub const PLUGINS: &str = "/dashboard/plugins";
/// The file and what a form has around it.
const LARGEST: usize = 17;
/// That a change failed is said for so long, or until the next one.
const SAID_FOR: Duration = Duration::from_hours(24);

pub fn routes(route: &mut Router) {
    route.get(PLUGINS, show);
    route
        .post("/dashboard/plugins/upload", upload)
        .middleware(LimitUploads::megabytes(LARGEST));
    route.post("/dashboard/plugins/look", look);
    route.post("/dashboard/plugins/keys/withdraw", withdraw);
    route.get("/dashboard/plugins/review/{id}", review);
    route.post("/dashboard/plugins/review/{id}", approve);
    route.get("/dashboard/plugins/{slug}/settings", settings::show);
    route.post("/dashboard/plugins/{slug}/settings", settings::save);
    route.post("/dashboard/plugins/{slug}/tools", settings::choose_tools);
    route.post("/dashboard/plugins/{slug}/space", settings::give_space);
    route.post("/dashboard/plugins/{slug}/test-email", settings::send_test);
    route.get("/dashboard/plugins/{slug}/copy", settings::copy);
    route.post("/dashboard/entries/{id}/panel", panel::act);
    route.get("/dashboard/plugins/{slug}/pages/{page}", pages::show);
    route.post("/dashboard/plugins/{slug}/pages/{page}", pages::act);
    route.post("/dashboard/plugins/{slug}/{what}", change);
}

/// Whether this person has anything to do here.
pub fn may_open(person: &Person) -> bool {
    person.access.has(INSTALL_PLUGINS) || person.access.has(ACTIVATE_PLUGINS)
}

/// Something that a plugin may do or adds, in words.
#[derive(Debug, Serialize)]
struct May {
    /// Only the site's own words, because people decide by them what they allow.
    text: String,
    /// What the plugin calls it. The page says whose words these are.
    own: Option<String>,
    is_sensitive: bool,
    /// The version that is here may not do it yet.
    is_new: bool,
}

/// What a plugin may ask, and where it's asked.
#[derive(Debug, Clone, Default)]
struct Reach {
    permissions: BTreeSet<Permission>,
    hooks: BTreeSet<Hook>,
    /// What its settings are called, in the person's language.
    labels: BTreeMap<String, String>,
    /// And its tables.
    tables: BTreeMap<String, String>,
    /// And the content types that it brings.
    types: BTreeMap<String, String>,
}

fn tables_of(manifest: &Manifest, language: &str) -> BTreeMap<String, String> {
    let name = |table: &Table| table.name.as_ref().map(|name| name.in_language(language).to_owned());
    let all = manifest.tables.iter();
    all.filter_map(|(key, table)| Some((key.clone(), name(table)?)))
        .collect()
}

fn types_of(manifest: &Manifest, language: &str) -> BTreeMap<String, String> {
    let all = manifest.types.iter();
    all.map(|(key, ty)| (key.clone(), ty.name.in_language(language).to_owned()))
        .collect()
}

impl Reach {
    /// To write in the types that it brings itself. That is why somebody wants them, and nobody else has written there.
    fn own_types(&self) -> BTreeMap<&Permission, &str> {
        let own = self.permissions.iter().filter_map(|permission| match permission {
            Permission::WriteEntries(ty) => Some((permission, self.types.get(ty)?.as_str())),
            _ => None,
        });
        own.collect()
    }

    /// What a version wants.
    fn of(manifest: Option<Manifest>, visit: &Visit) -> Self {
        manifest.map_or_else(Self::default, |manifest| Self {
            tables: tables_of(&manifest, visit.language.tag()),
            labels: settings::labels(&manifest, visit.language.tag()),
            types: types_of(&manifest, visit.language.tag()),
            permissions: manifest.permissions,
            hooks: manifest.hooks.into_keys().collect(),
        })
    }

    /// What an administrator has let it do.
    fn granted(version: &Version, visit: &Visit) -> Self {
        Self {
            permissions: version.granted(),
            ..Self::of(version.manifest(), visit)
        }
    }
}

fn hook_in_words(visit: &Visit, hook: Hook) -> laravel::Result<String> {
    visit.text(&format!("hook-{}", hook.name().replace('_', "-")))
}

/// It in words, what is new first and then what is sensitive.
async fn in_words(visit: &Visit, all: &Reach, had: &Reach) -> laravel::Result<Vec<May>> {
    let types = post_type::list(&LaravelStore::new()).await?;
    let (mut may, own_types) = (Vec::new(), all.own_types());
    if !own_types.is_empty() {
        let names: Vec<_> = own_types.values().copied().collect();
        may.push(May {
            text: visit.text("may-write-own-entries")?,
            own: Some(names.join(", ")),
            is_sensitive: false,
            is_new: own_types.keys().any(|one| !had.permissions.contains(*one)),
        });
    }
    for permission in all.permissions.iter().filter(|one| !own_types.contains_key(one)) {
        let (mut args, mut own) = (FluentArgs::new(), None);
        if let Some(of) = permission.of() {
            let ty = types.iter().find(|ty| ty.name == of);
            match (permission, ty) {
                (Permission::ReadPublished(_) | Permission::WriteEntries(_), Some(ty)) => {
                    args.set("type", content::name_of(visit, ty)?)
                }
                (Permission::EmailPeople(_), _) => {
                    own = Some(all.tables.get(of).cloned().unwrap_or_else(|| of.to_owned()));
                }
                (
                    Permission::ReadSecret(_)
                    | Permission::MailServer(_)
                    | Permission::SendEmail(_)
                    | Permission::Webhook(_),
                    _,
                ) => {
                    own = Some(all.labels.get(of).cloned().unwrap_or_else(|| of.to_owned()));
                }
                _ => args.set("type", of.to_owned()),
            }
        }
        may.push(May {
            text: visit.text_with(&format!("may-{}", permission.name()), &args)?,
            own,
            is_sensitive: permission.is_sensitive(),
            is_new: !had.permissions.contains(permission),
        });
    }
    for hook in &all.hooks {
        may.push(May {
            text: hook_in_words(visit, *hook)?,
            own: None,
            // An invitation lets in whoever reads it.
            is_sensitive: *hook == Hook::SendEmail,
            is_new: !had.hooks.contains(hook),
        });
    }
    may.sort_by_key(|may| (!may.is_new, !may.is_sensitive));
    Ok(may)
}

/// What a plugin adds to the site, in words, and what of it the version before `had` not.
fn brings(visit: &Visit, manifest: &Manifest, had: &Manifest) -> laravel::Result<Vec<May>> {
    let line = |(one, is_new)| {
        let (mut args, mut own) = (FluentArgs::new(), None);
        let text = match one {
            Adds::Elements(count) => {
                args.set("count", count);
                "plugin-brings-elements"
            }
            Adds::Types(names) => {
                args.set("count", names.len());
                let names: Vec<_> = names
                    .iter()
                    .map(|name| name.in_language(visit.language.tag()))
                    .collect();
                own = Some(names.join(", "));
                "plugin-brings-types"
            }
            Adds::Page(name) => {
                own = Some(name.in_language(visit.language.tag()).to_owned());
                "plugin-brings-page"
            }
            Adds::Forms => "plugin-brings-forms",
            Adds::Call { path, headers } => {
                let text = if headers.is_empty() {
                    "plugin-brings-call"
                } else {
                    "plugin-brings-call-with"
                };
                args.set("address", path);
                args.set("headers", headers);
                text
            }
            Adds::Tool { description, changes } => {
                own = Some(description.to_owned());
                if changes {
                    "plugin-brings-tool-that-changes"
                } else {
                    "plugin-brings-tool"
                }
            }
            Adds::Resource { path, changes, is_open } => {
                args.set("address", path);
                match (is_open, changes) {
                    (true, true) => "plugin-brings-open-that-changes",
                    (true, false) => "plugin-brings-open",
                    (false, true) => "plugin-brings-resource-that-changes",
                    (false, false) => "plugin-brings-resource",
                }
            }
            Adds::Times(count) => {
                args.set("count", count);
                "plugin-brings-times"
            }
            Adds::Offers(name) => {
                own = Some(name.in_language(visit.language.tag()).to_owned());
                "plugin-brings-offer"
            }
            Adds::Answers { plugin, hook } => {
                own = Some(hook.to_owned());
                args.set("plugin", plugin.to_owned());
                "plugin-brings-answer"
            }
            Adds::Tells { plugin, what } => {
                own = Some(what.to_owned());
                args.set("plugin", plugin.to_owned());
                "plugin-brings-telling"
            }
            Adds::Hears(name) => {
                own = Some(name.in_language(visit.language.tag()).to_owned());
                "plugin-brings-hearing"
            }
            Adds::People => "plugin-brings-people",
        };
        Ok(May {
            text: visit.text_with(text, &args)?,
            own,
            is_sensitive: false,
            is_new,
        })
    };
    adds(manifest, had).into_iter().map(line).collect()
}

/// So many entries are named that have something from a plugin.
const NAMED: usize = 10;

/// The titles of entries that have an element of a plugin, as everybody sees them or in a draft. At most one more than
/// [`NAMED`].
async fn used_on(slug: &str) -> laravel::Result<BTreeMap<Id, String>> {
    let storage = LaravelStore::new();
    let has = format!("\"type\":\"{slug}/");
    let mut all = BTreeMap::new();
    for kind in [Kind::Post, Kind::Draft] {
        // The database says which may have one. A text can have the same letters.
        let may = Filter::MayContain {
            column: "fields".into(),
            text: format!("\"{slug}/"),
        };
        let found = storage.query(&Query::new(kind).filter(may).limit(100)).await?;
        for record in found.records {
            let fields = record
                .fields()
                .map(serde_json::to_string)
                .transpose()?
                .unwrap_or_default();
            if let (true, Some(Scalar::Text(title))) = (fields.contains(&has), record.get("title")) {
                all.insert(record.id, title.clone());
            }
        }
    }
    Ok(all)
}

/// Who made a plugin, as the page says it.
fn made_by(version: &Version) -> ViewData {
    let key = version.key();
    data! {
        kind => match version.signer.as_str() {
            store::US => "us",
            store::NOBODY => "nobody",
            _ => "other",
        },
        name => key.as_ref().map(store::name_of),
        fingerprint => key.map(|key| in_groups(&key.fingerprint())),
    }
}

/// So that people can compare it.
fn in_groups(fingerprint: &str) -> String {
    let groups = fingerprint.as_bytes().chunks(4).map(String::from_utf8_lossy);
    groups.collect::<Vec<_>>().join(" ")
}

/// What a version says about itself.
fn about(visit: &Visit, version: &Version) -> ViewData {
    let manifest = version.manifest();
    let tag = visit.language.tag();
    data! {
        slug => version.slug.clone(), version => version.version.clone(),
        name => manifest.as_ref().map_or(version.slug.as_str(), |manifest| manifest.name.in_language(tag)),
        description => manifest.as_ref().map(|manifest| manifest.description.in_language(tag)),
        author => manifest.as_ref().map(|manifest| manifest.author.as_str()),
        signed => made_by(version),
    }
}

/// Which of the things that keep plugins in are up.
fn walls(walls: &[Wall]) -> Vec<ViewData> {
    walls
        .iter()
        .map(|wall| {
            let name = match wall.name {
                WallName::Seccomp => "seccomp",
                WallName::Landlock => "landlock",
                WallName::NoNewCode => "no-new-code",
                WallName::Sandbox => "sandbox",
                WallName::Limits => "limits",
            };
            data! { name, is_up => wall.is_up, said => wall.said.clone() }
        })
        .collect()
}

/// Why the site paused a plugin.
fn paused(visit: &Visit, why: &str) -> laravel::Result<String> {
    match paused_from_text(why) {
        Paused::InARow(times) => visit.text_with("plugin-paused-row", &FluentArgs::from_iter([("times", times)])),
        Paused::MoreThanHalf { failed, of } => visit.text_with(
            "plugin-paused-half",
            &FluentArgs::from_iter([("failed", failed), ("of", of)]),
        ),
    }
}

/// Who is asked where, in order. Two versions of a name can't be on at once, so names are enough.
fn in_order(visit: &Visit, set: &Set, names: &HashMap<String, String>) -> laravel::Result<Vec<ViewData>> {
    let mut all = Vec::new();
    for hook in Hook::ALL {
        let handlers = set.at(hook);
        if handlers.is_empty() {
            continue;
        }
        let who = handlers.iter().map(|handler| {
            let slug = &handler.plugin.entry.slug;
            data! { name => names.get(slug).unwrap_or(slug), order => handler.order }
        });
        let who: Vec<_> = who.collect();
        all.push(data! { what => hook_in_words(visit, hook)?, name => hook.name(), who });
    }
    Ok(all)
}

/// The keys that somebody has said they trust, and what is signed with each.
fn trusted(keys: &[Key], installed: &[Installed], names: &HashMap<String, String>) -> Vec<ViewData> {
    let one = |key: &Key| {
        let theirs = installed
            .iter()
            .filter(|one| one.signer == key.fingerprint && one.status == store::ON);
        let theirs: Vec<_> = theirs
            .map(|one| names.get(&one.slug).unwrap_or(&one.slug).as_str())
            .collect();
        data! {
            name => key.name.clone(), id => key.fingerprint.clone(), fingerprint => in_groups(&key.fingerprint),
            since => key.approved_at, plugins => theirs.join(", "),
        }
    };
    keys.iter().map(one).collect()
}

async fn show(plugins: Inject<Plugins>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !may_open(person) {
        return visit.refused().await;
    }
    let plugins: Arc<Plugins> = plugins.into();
    // Before everything else: a change that ends while this reads is then still said to be under way, and the page looks again.
    // The other way round, it would say neither, and stay like that.
    let now = store::now_and_next().await?.1;
    let set = Arc::clone(&plugins).now().await;
    let installed = store::installed().await?;
    let offered = Arc::clone(&plugins).offered().await?;
    let inside = plugins.all_inside().await?;
    let keys = store::keys().await?;
    let mut late = if installed.is_empty() {
        HashMap::new()
    } else {
        waiting().await?
    };
    let mut names = HashMap::new();
    let (mut here, mut removed) = (Vec::new(), Vec::new());
    for one in &installed {
        let Some(version) = store::version(one.version_id).await? else {
            continue;
        };
        if let Some(at) = one.removed_at.filter(|_| one.status == store::REMOVED) {
            removed.push(data! { about => about(&visit, &version), deleted_at => at + KEPT_FOR });
            continue;
        }
        let ready = set.plugin(&one.slug);
        let reach = Reach::granted(&version, &visit);
        let manifest = version.manifest();
        let name = manifest.as_ref().map_or_else(
            || one.slug.clone(),
            |it| it.name.in_language(visit.language.tag()).to_owned(),
        );
        let needs = match &manifest {
            Some(manifest) if one.status == store::ON => settings::needs_something(manifest).await?,
            _ => false,
        };
        let keeps = match &manifest {
            Some(manifest) if !manifest.tables.is_empty() => {
                let used = tables::measure(&tables::made(&one.slug).await?).await?;
                let limit = tables::limit(&one.slug).await?;
                Some((
                    settings::in_mb(used),
                    tables::is_nearly_full(used, limit),
                    settings::in_mb(limit),
                ))
            }
            _ => None,
        };
        let (keeps, is_full, limit) = keeps.map_or((None, false, None), |(used, is_full, limit)| {
            (Some(used), is_full, Some(limit))
        });
        let used = match &manifest {
            Some(manifest) if !manifest.elements.is_empty() => used_on(&one.slug).await?,
            _ => BTreeMap::new(),
        };
        let used_more = used.len().saturating_sub(NAMED);
        let used = used.into_iter().take(NAMED);
        let used: Vec<_> = used
            .map(|(id, title)| data! { title, link => content::page_of(id) })
            .collect();
        let has_settings = manifest.as_ref().is_some_and(settings::has_page);
        names.insert(one.slug.clone(), name);
        let holds = |hook| one.status == store::ON && reach.hooks.contains(&hook);
        let key_is_gone = |signer: &str| {
            let is_others = !matches!(signer, store::US | store::NOBODY);
            is_others && !keys.iter().any(|key| key.fingerprint == signer)
        };
        let before = match one.before_id {
            Some(id) => store::version(id).await?,
            None => None,
        };
        let before = before.filter(|before| !key_is_gone(&before.signer));
        here.push(data! {
            about => about(&visit, &version), is_on => one.status == store::ON,
            paused => one.paused_why.as_deref().map(|why| paused(&visit, why)).transpose()?, paused_at => one.paused_at,
            trouble => ready.and_then(|ready| ready.trouble()), version_id => one.version_id.to_string(),
            may => in_words(&visit, &reach, &reach).await?, before => before.map(|before| before.version), late => late.remove(&one.slug),
            holds_publish => holds(Hook::PrePublishPost), holds_trash => holds(Hook::PreTrashPost),
            lost_key => key_is_gone(&one.signer).then(|| version.key().map(|key| store::name_of(&key))).flatten(),
            update => newer(&offered, &version), follows => other_inside(&inside, &version), has_settings, needs, keeps, is_full, limit, used, used_more,
            brings => manifest.as_ref().map(|manifest| brings(&visit, manifest, manifest)).transpose()?,
        });
    }
    let new = offered.iter().filter(|one| {
        let is_here = |known: &&Installed| known.slug == one.slug && known.status != store::REMOVED;
        !installed.iter().any(|known| is_here(&known))
    });
    let new: Vec<_> = new.map(|one| in_folder(&visit, one)).collect();
    let ours = inside.iter().filter(|manifest| {
        let is_here = |known: &Installed| known.slug == manifest.slug && known.signer == store::US;
        !installed.iter().any(is_here)
    });
    let tag = visit.language.tag();
    let ours = ours.map(|manifest| {
        data! {
            slug => manifest.slug.clone(), name => manifest.name.in_language(tag),
            description => manifest.description.in_language(tag), version => manifest.version.to_string(),
        }
    });
    let ours: Vec<_> = ours.collect();
    let walls = set.plugins().find_map(|ready| Some(walls(&ready.running()?.walls())));
    let last = store::last_change().await?;
    let failed = last.filter(|last| last.state == store::FAILED && last.made_at + SAID_FOR > Timestamp::now());
    let data = data! {
        order => in_order(&visit, &set, &names)?, keys => trusted(&keys, &installed, &names),
        here, removed, new, ours, walls, has_people => personal_data::may_open(&visit) && personal_data::is_needed().await?, is_off => plugins.is_off(), is_development => plugins.may_be_unsigned, only_ours => plugins.only_ours,
        folder => plugins.offered.display().to_string(),
        may_install => person.access.has(INSTALL_PLUGINS), may_turn => person.access.has(ACTIVATE_PLUGINS),
        now => now.map(|now| data! { slug => now.slug, version => now.version }),
        failed => failed.map(|last| data! {
            slug => last.slug, version => last.version, why => known_why(last.why.as_deref()), detail => last.detail,
        }),
    };
    visit.page("plugins", data).await
}

/// The end of the name of a text that is there. A newer version may have written another one.
fn known_why(why: Option<&str>) -> &'static str {
    let known = Why::ALL.into_iter().find(|known| Some(*known) == why);
    known.unwrap_or("other")
}

/// The version in the folder, if it isn't the one that is used.
fn newer(offered: &[Offered], version: &Version) -> Option<String> {
    let one = offered.iter().find(|one| one.slug == version.slug)?;
    let package = one.package.as_ref().ok()?;
    let same_signer = match &package.signed_by {
        SignedBy::Us => version.signer == store::US,
        SignedBy::Other(key) => version.signer == key.fingerprint(),
        SignedBy::Nobody => version.signer == store::NOBODY,
    };
    let is_same = package.digest() == version.digest && same_signer;
    (!is_same).then(|| package.manifest.version.to_string())
}

/// The version of ours that the program has inside it, if it isn't the one that is used.
fn other_inside(inside: &[Manifest], version: &Version) -> Option<String> {
    let one = inside.iter().find(|one| one.slug == version.slug)?;
    let number = one.version.to_string();
    (version.signer == store::US && version.version != number).then_some(number)
}

/// A plugin that lies in the folder and isn't installed.
fn in_folder(visit: &Visit, one: &Offered) -> ViewData {
    let tag = visit.language.tag();
    match &one.package {
        Ok(package) => data! {
            slug => one.slug.clone(), name => package.manifest.name.in_language(tag),
            description => package.manifest.description.in_language(tag),
            version => package.manifest.version.to_string(),
        },
        Err(refused) => data! {
            slug => one.slug.clone(), name => one.slug.clone(), refused => refused.as_str(), detail => refused.detail(),
        },
    }
}

/// Go and see what a plugin that has come wants, or say why it can't be used.
fn seen(visit: &Visit, taken: Result<Uuid, Refused>) -> laravel::Result<Response> {
    match taken {
        Ok(version) => go(&format!("{PLUGINS}/review/{version}")),
        Err(refused) => {
            let args = FluentArgs::from_iter([("detail", refused.detail().to_owned())]);
            visit.warn_with(visit.text_with(&format!("plugin-refused-{}", refused.as_str()), &args)?);
            go(PLUGINS)
        }
    }
}

// Files come only with a form that is validated. What is in it is checked later, by what reads packages.
#[derive(Debug, serde::Deserialize, Validate)]
#[validate(anyone)]
pub struct Sent {
    plugin: Option<UploadedFile>,
}

async fn upload(plugins: Inject<Plugins>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(INSTALL_PLUGINS) {
        return visit.refused_to(Place::Plugins).await;
    }
    let form = visit.request.validate::<Sent>().await?;
    let Some(sent) = form.plugin else {
        visit.warn("plugin-no-file")?;
        return go(PLUGINS);
    };
    let file = std::fs::File::open(sent.path())?;
    let taken = Arc::<Plugins>::from(plugins).take_file(file).await?;
    seen(&visit, taken)
}

#[derive(Debug)]
#[laravel::input]
pub struct Chosen {
    slug: String,
    /// The one that comes with the program, and not one in the folder.
    ours: Option<String>,
}

async fn look(plugins: Inject<Plugins>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(INSTALL_PLUGINS) {
        return visit.refused_to(Place::Plugins).await;
    }
    let form: Chosen = visit.request.parse()?;
    let plugins = Arc::<Plugins>::from(plugins);
    if form.ours.is_some() {
        return match plugins.take_inside(&form.slug).await? {
            Some(version) => seen(&visit, Ok(version)),
            None => visit.missing().await,
        };
    }
    seen(&visit, plugins.take_from_folder(form.slug).await?)
}

/// What a version wants to do, before it may do any of it.
async fn review(
    Params(id): Params<Uuid>,
    plugins: Inject<Plugins>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(INSTALL_PLUGINS) {
        return visit.refused().await;
    }
    let Some(version) = store::version(id).await? else {
        return visit.missing().await;
    };
    let installed = store::installed().await?;
    let old = installed.iter().find(|one| one.slug == version.slug);
    let used = match old.filter(|old| old.status != store::REMOVED) {
        Some(old) => store::version(old.version_id).await?,
        None => None,
    };
    let wants = Reach::of(version.manifest(), &visit);
    // Without a version here, all of them are new, and that needs no word.
    let had = used
        .as_ref()
        .map_or_else(|| wants.clone(), |used| Reach::granted(used, &visit));
    let manifest = version.manifest();
    let used_manifest = used.as_ref().and_then(Version::manifest);
    let is_older = match (&manifest, &used_manifest) {
        (Some(new), Some(used)) => new.version < used.version,
        _ => false,
    };
    let brings = manifest
        .as_ref()
        .map(|manifest| brings(&visit, manifest, used_manifest.as_ref().unwrap_or(manifest)));
    let like = match &manifest {
        Some(manifest) => alike(manifest, &installed).await?,
        None => None,
    };
    let is_others = old.is_some_and(|old| old.signer != version.signer);
    // One of ours that isn't installed can also be meant. Of one that is, `like` or `is_others` tells.
    let mut like_ours = None;
    if let Some(manifest) = manifest.as_ref().filter(|_| version.signer != store::US && !is_others) {
        let inside = plugins.all_inside().await?;
        let known = like.as_ref().map(|like| like.slug.as_str());
        let found = inside
            .iter()
            .find(|ours| are_like(manifest, ours) && known != Some(ours.slug.as_str()));
        like_ours = found.map(|ours| ours.name.in_language(visit.language.tag()).to_owned());
    }
    let like = like.map(|like| {
        let name = like.name.in_language(visit.language.tag()).to_owned();
        data! { name, slug => like.slug, version => like.version.to_string() }
    });
    let data = data! {
        id => id.to_string(), about => about(&visit, &version), used => used.map(|used| used.version),
        may => in_words(&visit, &wants, &had).await?,
        brings => brings.transpose()?, is_older, like, like_ours,
        needs_trust => plugins.takes_our_name(&version, old) || plugins.needs_trust(&version, old).await?, is_others, is_off => plugins.is_off(),
    };
    visit.page("plugin-review", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Approved {
    trusts_key: Option<String>,
}

async fn approve(
    Params(id): Params<Uuid>,
    plugins: Inject<Plugins>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let here = format!("{PLUGINS}/review/{id}");
    let form: Approved = visit.request.parse()?;
    let wish = Wish::Install {
        version: id,
        trusts_key: form.trusts_key.is_some(),
    };
    do_it(visit, plugins.into(), wish, &here).await
}

async fn change(
    Params((slug, what)): Params<(String, String)>,
    plugins: Inject<Plugins>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let wish = match what.as_str() {
        "on" => Wish::On(slug),
        "off" => Wish::Off(slug),
        "back" => Wish::Back(slug),
        "remove" => Wish::Remove(slug),
        _ => return visit.missing().await,
    };
    do_it(visit, plugins.into(), wish, PLUGINS).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Withdrawn {
    key: String,
}

/// Stop trusting a key, and turn off what is signed with it.
async fn withdraw(plugins: Inject<Plugins>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let form: Withdrawn = visit.request.parse()?;
    do_it(visit, plugins.into(), Wish::Withdraw(form.key), PLUGINS).await
}

/// Do what somebody asked for, and go to the page that says what came of it. `here` is where to come back to when they
/// must say who they are first.
async fn do_it(visit: Visit, plugins: Arc<Plugins>, wish: Wish, here: &str) -> laravel::Result<Response> {
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let needed = if wish.installs() {
        INSTALL_PLUGINS
    } else {
        ACTIVATE_PLUGINS
    };
    if !person.access.has(needed) {
        return visit.refused_to(Place::Plugins).await;
    }
    if wish.installs() && !visit.is_fresh().await? {
        return confirm_first(here);
    }
    let by = visit.by(person.id);
    let (tell, heard) = oneshot::channel();
    let patience = plugins.pace.page;
    // It goes on when the browser doesn't wait.
    laravel::task::background(async move {
        // Nobody may listen any more. Then the page shows it.
        let _ = tell.send(plugins.change(wish, Some(by)).await);
        Ok(())
    })?;
    let done = match tokio::time::timeout(patience, heard).await {
        Ok(Ok(done)) => done?,
        Ok(Err(_)) | Err(_) => return go(PLUGINS),
    };
    match done {
        Ok(done) => {
            let version = store::installed().await?.into_iter().find(|one| one.slug == done.name);
            let version = match version {
                Some(one) => store::version(one.version_id).await?,
                None => None,
            };
            let tag = visit.language.tag();
            let manifest = version.and_then(|version| version.manifest());
            let name = manifest.map_or(done.name, |manifest| manifest.name.in_language(tag).to_owned());
            let args = FluentArgs::from_iter([("name", name), ("version", done.version)]);
            visit.say_with(&done.action.as_str().replace('_', "-"), &args)?;
        }
        Err(No::NotAllowed) => return visit.refused_to(Place::Plugins).await,
        Err(No::KeyFirst) => {
            visit.warn("plugin-trust-first")?;
            return go(here);
        }
        Err(No::WithoutPlugins) => visit.warn("plugin-without")?,
        Err(No::Busy) => visit.warn("plugin-busy")?,
        Err(No::NotNow) => visit.warn("plugin-not-now")?,
        // The page has it, with what exactly went wrong.
        Err(No::Failed(_)) => {}
    }
    go(PLUGINS)
}
