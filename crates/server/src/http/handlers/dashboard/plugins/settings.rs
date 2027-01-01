//! The settings of one plugin: the site draws the form from what `plugin.json` says, and keeps the values (record 0018,
//! Decisions 23, 30, 36 and 40). What belongs to one choice is only seen when that is chosen, also without scripts.

use std::collections::BTreeMap;
use std::time::Duration;

use componentor_accounts::audit::{self, Action};
use componentor_core::access::roles::INSTALL_PLUGINS;
use componentor_core::access::users::address;
use componentor_core::operations::published_pages;
use componentor_plugin_package::{Hook, Manifest, Permission, SettingKind};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use futures_util::{Stream, StreamExt as _, stream};
use laravel::db::{col, values};
use laravel::http::Download;
use laravel::prelude::*;
use laravel::view::ViewData;
use serde::Serialize;
use tokio::sync::oneshot;

use super::super::visit::{Visit, confirm_first, go};
use super::PLUGINS;
use crate::connections::addresses::Site;
use crate::emails::{self, New, Outcome};
use crate::plugins::review;
use crate::plugins::settings::{self, Given, Kept, Typed, Wrong};
use crate::plugins::store::{self, Installed, Version};
use crate::plugins::tables::{self, Made};
use crate::plugins::tools::{self, On};
use crate::refusals::Place;

/// How long the page waits for a test email.
const PATIENCE: Duration = Duration::from_secs(20);
const MB: i64 = 1 << 20;
/// An owner can give a plugin so many megabytes.
const MOST_MB: i64 = 100_000;

pub fn page_of(slug: &str) -> String {
    format!("{PLUGINS}/{slug}/settings")
}

/// One setting, as the form shows it.
#[derive(Debug, Serialize)]
struct Field {
    key: String,
    label: String,
    help: Option<String>,
    kind: &'static str,
    required: bool,
    value: String,
    /// For a secret: whether somebody has typed it.
    given: Option<&'static str>,
    /// Where a secret goes.
    goes_to: Vec<String>,
    choices: Vec<Choice>,
    error: Option<String>,
    /// What is wrong has a page in the guide.
    is_inside: bool,
}

#[derive(Debug, Serialize)]
struct Choice {
    value: String,
    label: String,
    /// What is only asked for with this choice.
    fields: Vec<Field>,
}

/// What the form has, as it's kept or as somebody typed it.
struct Shown<'a> {
    visit: &'a Visit,
    manifest: &'a Manifest,
    kept: &'a Kept,
    now: BTreeMap<String, String>,
    typed: Option<&'a Typed>,
    wrong: BTreeMap<String, Wrong>,
    /// The pages that can be chosen, by the id that a setting has.
    pages: Vec<(String, String)>,
}

impl Shown<'_> {
    /// The settings that belong to this choice, or to none.
    fn fields(&self, of: Option<(&str, &str)>) -> laravel::Result<Vec<Field>> {
        let tag = self.visit.language.tag();
        let mut fields = Vec::new();
        for setting in &self.manifest.settings {
            let when = setting.when.as_ref().map(|(key, value)| (key.as_str(), value.as_str()));
            if when != of {
                continue;
            }
            let key = &setting.key;
            let typed = self.typed.and_then(|typed| typed.values.get(key)).map(String::as_str);
            let is_secret = setting.is_secret();
            let choices = match &setting.kind {
                SettingKind::Choice(choices) => choices.as_slice(),
                _ => &[],
            };
            let choices = choices.iter().map(|(value, label)| {
                Ok(Choice {
                    value: value.clone(),
                    label: label.in_language(tag).to_owned(),
                    fields: self.fields(Some((key, value)))?,
                })
            });
            let mut choices = choices.collect::<laravel::Result<Vec<_>>>()?;
            // A secret never goes back to a browser, also not one that was typed a moment ago.
            let value = if is_secret {
                String::new()
            } else {
                let value = typed.or_else(|| self.kept.value(setting));
                value.unwrap_or_default().to_owned()
            };
            if setting.kind == SettingKind::Page {
                let page = |value: &str, label: &str| Choice {
                    value: value.to_owned(),
                    label: label.to_owned(),
                    fields: Vec::new(),
                };
                choices.extend(self.pages.iter().map(|(id, title)| page(id, title)));
                if !value.is_empty() && self.pages.iter().all(|(id, _)| *id != value) {
                    choices.insert(0, page(&value, &self.visit.text("setting-page-off")?));
                }
            }
            fields.push(Field {
                key: key.clone(),
                label: setting.label.in_language(tag).to_owned(),
                help: setting.help.as_ref().map(|help| help.in_language(tag).to_owned()),
                kind: match setting.kind {
                    SettingKind::Text => "text",
                    SettingKind::Secret => "secret",
                    SettingKind::Number => "number",
                    SettingKind::Switch => "switch",
                    SettingKind::Choice(_) => "choice",
                    SettingKind::Page => "page",
                },
                required: setting.required && setting.default.is_none(),
                value,
                given: is_secret.then(|| match self.kept.given(setting, &self.now) {
                    Given::No => "no",
                    Given::Yes => "yes",
                    Given::Before => "before",
                }),
                goes_to: setting.belongs_to.iter().filter_map(|one| self.goes_to(one)).collect(),
                choices,
                is_inside: self.wrong.get(key) == Some(&Wrong::Inside),
                error: self
                    .wrong
                    .get(key)
                    .map(|wrong| self.visit.text(&format!("setting-{}", wrong.as_str())))
                    .transpose()?,
            });
        }
        Ok(fields)
    }

    fn goes_to(&self, place: &Permission) -> Option<String> {
        match place {
            Permission::Network(host) => Some(host.clone()),
            Permission::MailServer(key) => self.now.get(key).cloned(),
            _ => None,
        }
    }
}

/// Who may, and which plugin it's about.
struct Here {
    visit: Visit,
    installed: Installed,
    version: Version,
    manifest: Manifest,
}

/// Only for who may install plugins, with a fresh confirmation: these pages have keys and everything that a plugin knows.
async fn begin(slug: &str, session: Session, request: Request) -> laravel::Result<Result<Here, Response>> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first().map(Err);
    };
    if !person.access.has(INSTALL_PLUGINS) {
        return visit.refused_to(Place::Plugins).await.map(Err);
    }
    let installed = store::installed().await?.into_iter().find(|one| one.slug == slug);
    let version = match &installed {
        Some(one) => store::version(one.version_id).await?,
        None => None,
    };
    let manifest = version.as_ref().and_then(Version::manifest);
    let (Some(installed), Some(version), Some(manifest)) = (installed, version, manifest) else {
        return visit.missing().await.map(Err);
    };
    if !visit.is_fresh().await? {
        return confirm_first(&page_of(slug)).map(Err);
    }
    Ok(Ok(Here {
        visit,
        installed,
        version,
        manifest,
    }))
}

macro_rules! begin {
    ($slug:expr, $session:expr, $request:expr) => {
        match begin($slug, $session, $request).await? {
            Ok(here) => here,
            Err(answer) => return Ok(answer),
        }
    };
}

/// So many megabytes, as people read it.
pub fn in_mb(bytes: i64) -> String {
    let tenths = (bytes.max(0) * 10 + MB - 1) / MB;
    format!("{}.{}", tenths / 10, tenths % 10)
}

async fn page(here: &Here, kept: &Kept, tried: Option<(&Typed, BTreeMap<String, Wrong>)>) -> laravel::Result<Response> {
    let Here {
        visit,
        installed,
        manifest,
        ..
    } = here;
    let slug = &installed.slug;
    let failed = tried.is_some();
    let (typed, wrong) = tried.unzip();
    let pages = if manifest.settings.iter().any(|one| one.kind == SettingKind::Page) {
        published_pages(&LaravelStore::new()).await?
    } else {
        Vec::new()
    };
    let nameless = visit.text("no-title")?;
    let pages = pages.into_iter().map(|one| {
        let title = Some(one.title).filter(|title| !title.is_empty());
        (
            one.translation_group.to_string(),
            title.unwrap_or_else(|| nameless.clone()),
        )
    });
    let shown = Shown {
        pages: pages.collect(),
        visit,
        manifest,
        kept,
        now: kept.now(manifest),
        typed,
        wrong: wrong.unwrap_or_default(),
    };
    let made = tables::made(slug).await?;
    let space = if made.is_empty() {
        None
    } else {
        let (used, limit) = (tables::measure(&made).await?, tables::limit(slug).await?);
        Some(data! { used => in_mb(used), limit => limit / MB, most => MOST_MB })
    };
    let sends = manifest.hooks.contains_key(&Hook::SendEmail);
    let unsent = if sends { emails::unsent().await? } else { Vec::new() };
    let unsent: Vec<ViewData> = unsent
        .into_iter()
        .map(|one| {
            let kind = visit.text(&format!("email-kind-{}", one.kind)).unwrap_or(one.kind);
            data! {
                kind, state => one.state, tries => one.tries, first_at => one.first_at, next_at => one.next_at, why => one.why,
                needs_a_person => one.needs_a_person,
            }
        })
        .collect();
    let on = if manifest.tools.is_empty() {
        On::new()
    } else {
        tools::all_on().await?
    };
    let tools: Vec<ViewData> = manifest
        .tools
        .iter()
        .map(|(name, tool)| {
            data! {
                name, description => tool.description, changes => tool.changes, is_on => tools::is_on(&on, slug, name, tool),
            }
        })
        .collect();
    let data = data! {
        tools, slug, calls => calls(manifest), name => manifest.name.in_language(visit.language.tag()), fields => shown.fields(None)?, space, sends, unsent,
        is_ready => kept.missing(manifest).is_none(), is_on => installed.status == store::ON, version => here.version.version,
        you => visit.person.as_ref().map(|person| person.email.clone()),
    };
    let page = visit.page("plugin-settings", data).await?;
    Ok(if failed {
        page.with_status(StatusCode::UNPROCESSABLE_ENTITY)
    } else {
        page
    })
}

pub async fn show(Params(slug): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    // Now, so that nobody types all of it and must confirm who they are after that.
    let here = begin!(&slug, session, request);
    let kept = settings::read(&slug).await?;
    page(&here, &kept, None).await
}

/// What the form had. Each setting is there under its own name, after a word that says what it's for.
fn typed(request: &Request) -> Typed {
    let body = request.content().map(|body| &body[..]).unwrap_or_default();
    let mut typed = Typed::default();
    for (name, value) in form_urlencoded::parse(body) {
        if let Some(key) = name.strip_prefix("set-") {
            // A switch that is on comes after the same one that is off.
            typed.values.insert(key.to_owned(), value.into_owned());
        } else if let Some(key) = name.strip_prefix("forget-") {
            typed.forget.insert(key.to_owned());
        }
    }
    typed
}

async fn record(here: &Here, action: Action) -> laravel::Result<()> {
    match &here.visit.person {
        Some(person) => audit::record(here.visit.by(person.id), action, Some(here.installed.id), None).await,
        None => Ok(()),
    }
}

pub async fn save(Params(slug): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    let here = begin!(&slug, session, request);
    let typed = typed(&here.visit.request);
    if let Err(wrong) = settings::save(&slug, &here.manifest, &typed).await? {
        let kept = settings::read(&slug).await?;
        return page(&here, &kept, Some((&typed, wrong))).await;
    }
    record(&here, Action::PluginSettings).await?;
    here.visit.say("settings-saved")?;
    go(&page_of(&slug))
}

/// Choose which of its tools an AI may use.
pub async fn choose_tools(
    Params(slug): Params<String>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let here = begin!(&slug, session, request);
    let body = here.visit.request.content().map(|body| &body[..]).unwrap_or_default();
    let chosen = form_urlencoded::parse(body).filter(|(name, _)| name == "tool");
    let chosen = chosen.map(|(_, tool)| tool.into_owned()).collect();
    tools::turn_on(&here.manifest, &chosen).await?;
    record(&here, Action::PluginSettings).await?;
    here.visit.say("settings-saved")?;
    go(&page_of(&slug))
}

#[derive(Debug)]
#[laravel::input]
pub struct Limit {
    megabytes: Option<i64>,
}

/// Let a plugin keep more, or less. What is there already stays.
pub async fn give_space(Params(slug): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    let here = begin!(&slug, session, request);
    let form: Limit = here.visit.request.parse()?;
    let Some(limit) = form.megabytes.filter(|limit| (1..=MOST_MB).contains(limit)) else {
        here.visit.warn("plugin-space-wrong")?;
        return go(&page_of(&slug));
    };
    store::all_installed()
        .filter(col("slug").eq(&slug))
        .update(values! { space_limit: limit * MB })
        .await?;
    record(&here, Action::PluginSettings).await?;
    here.visit.say("settings-saved")?;
    go(&page_of(&slug))
}

#[derive(Debug)]
#[laravel::input]
pub struct Test {
    email: Option<String>,
}

/// Send an email to see whether it works, and say what came of it.
pub async fn send_test(Params(slug): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    let here = begin!(&slug, session, request);
    let visit = &here.visit;
    let page = page_of(&slug);
    if !here.manifest.hooks.contains_key(&Hook::SendEmail) || !emails::are_sent().await? {
        visit.warn("email-test-not-ready")?;
        return go(&page);
    }
    let form: Test = visit.request.parse()?;
    let Some(to) = address(form.email.as_deref().unwrap_or_default()) else {
        visit.warn("email-error")?;
        return go(&page);
    };
    let args = FluentArgs::from_iter([("site", crate::site::title().await?)]);
    let new = New {
        kind: "test",
        to,
        name: None,
        subject: visit.text_with("email-test-subject", &args)?,
        text: visit.text_with("email-test-text", &args)?,
    };
    let id = emails::queue(new).await?;
    let (tell, heard) = oneshot::channel();
    // It goes on when the browser doesn't wait.
    laravel::task::background(async move {
        let _ = tell.send(emails::send(id).await?);
        Ok(())
    })?;
    let why = |why: String| FluentArgs::from_iter([("why", why)]);
    match tokio::time::timeout(PATIENCE, heard).await {
        Ok(Ok(Outcome::Sent)) => visit.say("email-test-sent")?,
        Ok(Ok(Outcome::NotYet(no))) => visit.warn_with(visit.text_with("email-test-not-yet", &why(no))?),
        Ok(Ok(Outcome::GivenUp(no))) => visit.warn_with(visit.text_with("email-test-no", &why(no))?),
        Ok(Ok(Outcome::NotHere) | Err(_)) | Err(_) => visit.say("email-test-under-way")?,
    }
    go(&page)
}

/// Everything that a plugin has kept, as lines of JSON: first what it is and its settings, and then each row. Without its
/// secrets.
pub async fn copy(Params(slug): Params<String>, session: Session, request: Request) -> laravel::Result<Response> {
    let here = begin!(&slug, session, request);
    let kept = settings::read(&slug).await?;
    record(&here, Action::PluginCopied).await?;
    let first = serde_json::json!({
        "plugin": slug, "version": here.version.version, "settings": kept.now(&here.manifest),
    });
    let rows = lines(tables::made(&slug).await?);
    let all = stream::once(async move { Ok(format!("{first}\n")) }).chain(rows);
    Ok(Download::try_stream(format!("{slug}.jsonl"), all).into_response())
}

fn lines(made: Vec<Made>) -> impl Stream<Item = laravel::Result<String>> + Send {
    stream::iter(made).flat_map(|made| {
        let rows = tables::everything(&made);
        rows.map(move |row| Ok(format!("{}\n", serde_json::json!({ "table": made.name, "row": row? }))))
    })
}

/// What the page of all plugins says about this: whether something is still missing before it works.
pub async fn needs_something(manifest: &Manifest) -> laravel::Result<bool> {
    if manifest.settings.is_empty() {
        return Ok(false);
    }
    Ok(settings::read(&manifest.slug).await?.missing(manifest).is_some())
}

/// The names of the settings, for the permissions that are about one.
pub fn labels(manifest: &Manifest, tag: &str) -> BTreeMap<String, String> {
    let all = manifest.settings.iter();
    all.map(|one| (one.key.clone(), one.label.in_language(tag).to_owned()))
        .collect()
}

/// The whole addresses that other servers can send to, for whoever sets those up.
fn calls(manifest: &Manifest) -> Vec<String> {
    let site = Site::current();
    let whole = |path: String| site.as_ref().map_or_else(|| path.clone(), |site| site.address(&path));
    review::calls(manifest)
        .map(|(name, _)| whole(review::path_of(manifest, name)))
        .collect()
}

/// Whether there is a page of settings for this.
pub fn has_page(manifest: &Manifest) -> bool {
    let sends = manifest.hooks.contains_key(&Hook::SendEmail);
    let calls = review::calls(manifest).next().is_some();
    sends || calls || !manifest.settings.is_empty() || !manifest.tables.is_empty() || !manifest.tools.is_empty()
}
