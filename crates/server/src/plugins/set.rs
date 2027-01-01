//! The set of plugins that this copy of the site runs. It never changes: another one takes its place.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use componentor_core::access::Caller;
use componentor_core::page::{Elements, Folder};
use componentor_plugin_host::health::Paused;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_host::{CannotStart, Failed, Plugin};
use componentor_plugin_package::elements::Own;
use componentor_plugin_package::{CODE, ContentType, Does, Hook, Manifest, Package, Permission, Text};
use laravel::str::Uuid;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::hooks::{Handler, in_order};
use super::questions::Answers;
use super::store::{self, Content, Entry};
use super::tables::{self, Tables};
use super::{Plugins, Why, change};

/// The plugins that count for one request, from its beginning to its end.
#[derive(Debug, Default)]
pub struct Set {
    pub number: i64,
    /// How many are installed, also those that are off.
    pub installed: usize,
    plugins: BTreeMap<String, Arc<Ready>>,
    /// The elements of those that are off, for the pages that have them.
    off: BTreeMap<String, Arc<Off>>,
    hooks: BTreeMap<Hook, Vec<Handler>>,
    /// The content types of all plugins that are here, also of those that are off.
    types: BTreeMap<String, Type>,
    /// Ours and those of the plugins. None when no plugin has any.
    elements: Option<Elements>,
}

/// A content type that a plugin brings.
#[derive(Debug, Clone)]
pub struct Type {
    /// The name of the plugin's folder, and the one that people read.
    pub plugin: String,
    pub plugin_name: Text,
    version_id: Uuid,
    pub about: Arc<ContentType>,
}

/// A plugin that is off, and has elements.
#[derive(Debug)]
struct Off {
    entry: Entry,
    own: Own,
}

/// One plugin in a set.
#[derive(Debug)]
pub struct Ready {
    pub entry: Entry,
    granted: Arc<BTreeSet<Permission>>,
    own: Own,
    state: State,
    /// Somebody has begun to write down that it's paused.
    is_told: AtomicBool,
    /// This copy of the site is telling it what has happened.
    pub(super) is_told_now: AtomicBool,
}

#[derive(Debug)]
enum State {
    Runs(Running),
    /// It failed too often, so it has no program.
    Paused(Paused),
    /// It should run and doesn't, on this copy of the site.
    Broken {
        why: String,
        since: Instant,
    },
}

/// A program, and what the site must know to answer it.
#[derive(Debug)]
struct Running {
    plugin: Plugin,
    manifest: Arc<Manifest>,
    tables: Arc<Tables>,
}

/// How a function is called.
#[derive(Debug, Clone)]
pub struct How {
    pub purpose: Purpose,
    /// Who set it off, if it was somebody.
    pub person: Option<Uuid>,
    /// Who uses the plugin right now, and through what. Then it can write entries.
    pub caller: Option<Caller>,
    /// Somebody only looks at something.
    pub only_reads: bool,
    /// Anybody on the internet can set it off, and make it fail.
    pub is_strangers: bool,
    /// A plugin that offers a hook asks for it.
    pub is_asked_by_another: bool,
}

impl How {
    #[must_use]
    pub const fn new(purpose: Purpose) -> Self {
        Self {
            purpose,
            person: None,
            caller: None,
            only_reads: false,
            is_strangers: false,
            is_asked_by_another: false,
        }
    }
}

/// Why it's paused, as it's written down.
#[must_use]
pub fn paused_to_text(why: Paused) -> String {
    match why {
        Paused::InARow(times) => format!("{times}"),
        Paused::MoreThanHalf { failed, of } => format!("{failed}/{of}"),
    }
}

#[must_use]
pub fn paused_from_text(text: &str) -> Paused {
    let number = |text: &str| u32::from_str(text).unwrap_or_default();
    match text.split_once('/') {
        Some((failed, of)) => Paused::MoreThanHalf {
            failed: number(failed),
            of: number(of),
        },
        None => Paused::InARow(number(text)),
    }
}

impl Ready {
    /// Its program, if it has one.
    #[must_use]
    pub fn running(&self) -> Option<&Plugin> {
        match &self.state {
            State::Runs(running) => Some(&running.plugin),
            _ => None,
        }
    }

    /// What its `plugin.json` says, if it runs.
    #[must_use]
    pub fn manifest(&self) -> Option<&Manifest> {
        match &self.state {
            State::Runs(running) => Some(&running.manifest),
            _ => None,
        }
    }

    /// Whether an administrator has let it do this.
    #[must_use]
    pub fn may(&self, permission: &Permission) -> bool {
        self.granted.contains(permission)
    }

    /// Why it doesn't run here, although it should.
    #[must_use]
    pub fn trouble(&self) -> Option<&str> {
        match &self.state {
            State::Broken { why, .. } => Some(why),
            _ => None,
        }
    }

    /// Call one of its functions. `person` is who set it off, if it was somebody: then the plugin sees no more than they
    /// may.
    ///
    /// # Errors
    ///
    /// What an error means depends on what was asked (record 0018, Decision 8).
    pub async fn call(
        &self,
        person: Option<Uuid>,
        purpose: Purpose,
        function: &str,
        input: &Value,
    ) -> Result<Value, Failed> {
        self.call_and_read(person, purpose, function, input, Ok).await
    }

    /// The same, where `read` makes of the answer what the site needs. When it can't, the plugin has failed.
    ///
    /// # Errors
    ///
    /// As [`Ready::call`].
    pub async fn call_and_read<T>(
        &self,
        person: Option<Uuid>,
        purpose: Purpose,
        function: &str,
        input: &Value,
        read: impl FnOnce(Value) -> Result<T, String> + Send,
    ) -> Result<T, Failed> {
        let how = How {
            person,
            ..How::new(purpose)
        };
        self.ask(how, function, input, read, |_| {}).await
    }

    /// The same, for every way to call. `after` sees what the plugin has asked for.
    pub(crate) async fn ask<T>(
        &self,
        how: How,
        function: &str,
        input: &Value,
        read: impl FnOnce(Value) -> Result<T, String> + Send,
        after: impl FnOnce(&Answers),
    ) -> Result<T, Failed> {
        let Running {
            plugin,
            manifest,
            tables,
        } = match &self.state {
            State::Runs(running) => running,
            State::Paused(why) => return Err(Failed::Paused(*why)),
            State::Broken { why, .. } => return Err(Failed::CannotStart(CannotStart::System(why.clone()))),
        };
        let answers = Answers {
            person: how.person,
            caller: how.caller,
            only_reads: how.only_reads,
            is_strangers: how.is_strangers,
            is_asked_by_another: how.is_asked_by_another,
            purpose: how.purpose,
            ..Answers::new(Arc::clone(&self.granted), Arc::clone(manifest), Arc::clone(tables))
        };
        let limits = how.purpose.limits();
        let answer = plugin.call_and_read(&answers, limits, function, input, read).await;
        after(&answers);
        if answer.is_err()
            && let Some(why) = plugin.paused()
            && !self.is_told.swap(true, Ordering::Relaxed)
        {
            change::pause_later(self.entry.clone(), why);
        }
        answer
    }
}

impl Ready {
    /// What it may do when the site writes something for it. `None` when it doesn't run.
    pub(super) fn answers(&self) -> Option<Answers> {
        let State::Runs(Running { manifest, tables, .. }) = &self.state else {
            return None;
        };
        let granted = Arc::clone(&self.granted);
        Some(Answers::new(granted, Arc::clone(manifest), Arc::clone(tables)))
    }

    /// Whether it soon can't keep more in its tables.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn is_nearly_full(&self) -> laravel::Result<bool> {
        match &self.state {
            State::Runs(running) => running.tables.is_nearly_full(&self.entry.slug).await,
            _ => Ok(false),
        }
    }
}

impl Set {
    /// A plugin that is on, by its name.
    #[must_use]
    pub fn plugin(&self, slug: &str) -> Option<&Arc<Ready>> {
        self.plugins.get(slug)
    }

    /// A content type, if a plugin brings it.
    #[must_use]
    pub fn content_type(&self, name: &str) -> Option<&Type> {
        self.types.get(name)
    }

    /// Every content type of a plugin, by its name.
    pub fn content_types(&self) -> impl Iterator<Item = (&String, &Type)> {
        self.types.iter()
    }

    /// Who is at this hook, in order.
    #[must_use]
    pub fn at(&self, hook: Hook) -> &[Handler] {
        self.hooks.get(&hook).map_or(&[], Vec::as_slice)
    }

    /// What the plugins have around the entries of their types, also those that are off: what is live then stays as it is. The
    /// elements must be there first.
    fn put_around(&mut self) -> Result<(), String> {
        let is_here = |slug| self.plugins.contains_key(slug) || self.off.contains_key(slug);
        let here = self.types.iter().filter(|(_, ty)| is_here(&ty.plugin));
        let here = here.filter_map(|(name, ty)| Some((name, ty.about.page.as_ref()?)));
        let mut elements = None;
        for (name, page) in here {
            let now = elements.unwrap_or_else(|| self.elements.clone().unwrap_or_else(Elements::built_in));
            let with = now.with_around(name, page);
            elements = Some(with.map_err(|error| format!("the `page` of the content type `{name}`: {error}"))?);
        }
        for (slug, ready) in &self.plugins {
            for (name, address) in ready.manifest().iter().flat_map(|manifest| &manifest.addresses) {
                let Does::Show(page) = &address.does else { continue };
                let now = elements.unwrap_or_else(|| self.elements.clone().unwrap_or_else(Elements::built_in));
                let with = now.with_page(&format!("{slug}/{name}"), &page.root);
                elements = Some(with.map_err(|error| format!("the `page` of the address `{name}`: {error}"))?);
            }
        }
        if elements.is_some() {
            self.elements = elements;
        }
        Ok(())
    }

    pub fn plugins(&self) -> impl Iterator<Item = &Arc<Ready>> {
        self.plugins.values()
    }

    /// What pages can be made of now, if a plugin has something for that.
    #[must_use]
    pub const fn elements(&self) -> Option<&Elements> {
        self.elements.as_ref()
    }

    /// The elements that a plugin brings, also when it's off.
    pub(crate) fn own_elements(&self, slug: &str) -> Option<&Own> {
        let on = self.plugins.get(slug).map(|ready| &ready.own);
        on.or_else(|| Some(&self.off.get(slug)?.own))
    }

    /// Those of plugins, for the core in the browser.
    #[must_use]
    pub fn folders(&self) -> Vec<Folder> {
        let on = self
            .plugins
            .iter()
            .map(|(slug, ready)| (slug, &ready.own, ready.running().is_none()));
        let off = self.off.iter().map(|(slug, off)| (slug, &off.own, true));
        let mut all: Vec<_> = on.chain(off).collect();
        all.sort_by_key(|(slug, ..)| *slug);
        all.into_iter()
            .flat_map(|(_, own, is_off)| own.folders(is_off))
            .collect()
    }

    /// When one of them couldn't be started the last time, if there is one.
    pub(super) fn broken_since(&self) -> Option<Instant> {
        self.plugins()
            .filter_map(|ready| match &ready.state {
                State::Broken { since, .. } => Some(*since),
                _ => None,
            })
            .min()
    }

    /// The programs that this set has and `other` hasn't.
    pub(super) fn left_out_of(&self, other: &Self) -> Vec<Plugin> {
        let goes_on = |ready: &Arc<Ready>| {
            other
                .plugin(&ready.entry.slug)
                .is_some_and(|other| Arc::ptr_eq(ready, other))
        };
        self.plugins()
            .filter(|ready| !goes_on(ready))
            .filter_map(|ready| ready.running().cloned())
            .collect()
    }
}

/// How careful to be with what is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// Everything that is new must work: it's started, and called once with each of its examples.
    Try,
    /// The same, but only what is new is started. For a program that serves nobody.
    OnlyTry,
    /// The site needs it now. What can't be started is left out, and the page says so.
    Start,
}

impl Plugins {
    /// Start what `content` has and `now` hasn't.
    pub(super) async fn prepare(
        &self,
        (number, content): (i64, &Content),
        now: &Set,
        is_new: impl Fn(&Entry) -> bool,
        care: Care,
    ) -> laravel::Result<Result<Set, Why>> {
        let mut plugins = BTreeMap::new();
        for entry in &content.plugins {
            let same = now.plugin(&entry.slug).filter(|ready| ready.entry == *entry);
            let still_runs = |ready: &&Arc<Ready>| ready.trouble().is_none();
            if let Some(ready) = same.filter(still_runs) {
                plugins.insert(entry.slug.clone(), Arc::clone(ready));
                continue;
            }
            if care == Care::OnlyTry && !is_new(entry) {
                continue;
            }
            let mut own = Own::default();
            let state = if let Some(why) = &entry.paused {
                own = self.only_elements(entry).await?;
                State::Paused(paused_from_text(why))
            } else {
                match self.start(entry, care != Care::Start && is_new(entry)).await? {
                    Ok((running, elements)) => {
                        own = elements;
                        State::Runs(running)
                    }
                    Err(why) if care != Care::Start && is_new(entry) => return Ok(Err(why)),
                    Err(why) => {
                        tracing::error!(plugin = entry.slug, why = why.what, "{}", why.detail);
                        State::Broken {
                            why: why.detail,
                            since: Instant::now(),
                        }
                    }
                }
            };
            let ready = Ready {
                granted: Arc::new(entry.granted.clone()),
                entry: entry.clone(),
                own,
                state,
                is_told: AtomicBool::new(false),
                is_told_now: AtomicBool::new(false),
            };
            plugins.insert(entry.slug.clone(), Arc::new(ready));
        }
        let mut off = BTreeMap::new();
        for entry in &content.off {
            let same = now.off.get(&entry.slug).filter(|off| off.entry == *entry);
            let one = match same {
                Some(off) => Arc::clone(off),
                None => Arc::new(Off {
                    entry: entry.clone(),
                    own: self.only_elements(entry).await?,
                }),
            };
            off.insert(entry.slug.clone(), one);
        }
        let mut set = Set {
            number,
            installed: content.installed,
            hooks: in_order(plugins.values()),
            plugins,
            off,
            types: Self::types_of(content, now).await?,
            elements: None,
        };
        let folders = set.folders();
        if !folders.is_empty() {
            match Elements::built_in().with(&folders) {
                Ok(elements) => set.elements = Some(elements),
                Err(error) if care != Care::Start => return Ok(Err(Why::new("elements", error.to_string()))),
                // Each of them was tried when it came, so this can't be. The site goes on without them.
                Err(error) => tracing::error!(%error, "the elements of the plugins don't go together"),
            }
        }
        if let Err(error) = set.put_around()
            && care != Care::Start
        {
            return Ok(Err(Why::new("elements", error)));
        }
        Ok(Ok(set))
    }

    /// The content types that these plugins bring. Entries of them can be there whether the plugin is on or not.
    async fn types_of(content: &Content, now: &Set) -> laravel::Result<BTreeMap<String, Type>> {
        let mut types = BTreeMap::new();
        for entry in content.plugins.iter().chain(&content.off).chain(&content.away) {
            let same = |name| now.types.get(name).filter(|ty| ty.version_id == entry.version_id);
            let mut manifest = None;
            for name in &entry.types {
                if let Some(same) = same(name) {
                    types.insert(name.clone(), same.clone());
                    continue;
                }
                if manifest.is_none() {
                    manifest = store::version(entry.version_id)
                        .await?
                        .and_then(|version| version.manifest());
                }
                let Some(about) = manifest.as_ref().and_then(|manifest| manifest.types.get(name)) else {
                    continue;
                };
                let ty = Type {
                    plugin: entry.slug.clone(),
                    plugin_name: manifest
                        .as_ref()
                        .map(|manifest| manifest.name.clone())
                        .unwrap_or_else(|| about.name.clone()),
                    version_id: entry.version_id,
                    about: Arc::new(about.clone()),
                };
                types.insert(name.clone(), ty);
            }
        }
        Ok(types)
    }

    /// The elements of a plugin that doesn't run. Without them, its pages are as if it wasn't there.
    async fn only_elements(&self, entry: &Entry) -> laravel::Result<Own> {
        if self.may_run(&entry.signer).is_err() {
            return Ok(Own::default());
        }
        let package = store::package(entry, self.version).await?;
        let own = package.and_then(|package| Own::read(&package));
        Ok(own.unwrap_or_else(|why| {
            tracing::warn!(plugin = entry.slug, why, "the elements of a plugin can't be read");
            Own::default()
        }))
    }

    /// Call each of its functions with its own example, and with those that are ours.
    async fn try_examples(
        plugin: &Plugin,
        manifest: &Manifest,
        own: &Own,
        answers: &(impl Fn() -> Answers + Sync),
    ) -> laravel::Result<Result<(), Why>> {
        for (function, about) in &manifest.functions {
            let limits = Purpose::Saving.limits();
            let answer = plugin.call_for(&answers(), limits, function, &about.example).await;
            if let Err(why) = answer {
                return Ok(Err(Why::new("example", format!("{function}: {why}"))));
            }
        }
        let elements = Elements::none().with(&own.folders(false).collect::<Vec<_>>());
        let elements = elements.unwrap_or_else(|_| Elements::none());
        for example in own.examples(&manifest.slug) {
            let input = serde_json::to_value(example.input())?;
            let check = |given| {
                let checked = elements.check_given(&example.ty, example.version, &given);
                checked.map(drop).map_err(|error| error.to_string())
            };
            let answers = Answers {
                only_reads: true,
                ..answers()
            };
            let answer = plugin.call_and_read(&answers, Purpose::Saving.limits(), &example.function, &input, check);
            if let Err(why) = answer.await {
                return Ok(Err(Why::new("example", format!("{}: {why}", example.ty))));
            }
        }
        for (hook, hooked) in &manifest.hooks {
            let limits = Purpose::Saving.limits();
            let example = hook.example();
            let read = |answer| hook.read_answer(answer).map_err(|why| why.to_string());
            let answers = answers();
            let answer = plugin.call_and_read(&answers, limits, &hooked.function, &example, read);
            if let Err(why) = answer.await {
                let name = hook.name();
                return Ok(Err(Why::new("example", format!("{name}, {}: {why}", hooked.function))));
            }
        }
        Ok(Ok(()))
    }

    /// Check a plugin again from the beginning, and start it. With `tries`, it must also answer its own examples.
    async fn start(&self, entry: &Entry, tries: bool) -> laravel::Result<Result<(Running, Own), Why>> {
        if let Err(why) = self.may_run(&entry.signer) {
            let signer = format!("it is signed by {}", entry.signer);
            return Ok(Err(Why::new(why, signer)));
        }
        let package = match store::package(entry, self.version).await? {
            Ok(package) => package,
            Err(why) => return Ok(Err(Why::new("package", why))),
        };
        let own = match Own::read(&package) {
            Ok(own) => own,
            Err(why) => return Ok(Err(Why::new("elements", why))),
        };
        // Before it's started: it may ask for them right away (Decision 29).
        let tables = match tables::make(&entry.slug, &package.manifest.tables).await? {
            Ok(names) => Arc::new(Tables::new(names)),
            Err(why) => return Ok(Err(Why::new("tables", why))),
        };
        let folder = self.folder.join("packages").join(&entry.slug).join(&entry.digest);
        let (package, written) = {
            let folder = folder.clone();
            tokio::task::spawn_blocking(move || {
                let written = write(&package, &folder);
                (package, written)
            })
            .await?
        };
        if let Err(error) = written {
            return Ok(Err(Why::new("folder", format!("{}: {error}", folder.display()))));
        }
        let sum = Sha256::digest(package.file(CODE).unwrap_or_default()).into();
        let manifest = Arc::new(package.manifest);
        let granted = Arc::new(entry.granted.clone());
        let answers = || Answers {
            is_a_try: true,
            ..Answers::new(Arc::clone(&granted), Arc::clone(&manifest), Arc::clone(&tables))
        };
        let file = folder.join(CODE);
        let started = self
            .host()
            .start_exactly(&entry.slug, &file, sum, Arc::new(answers()))
            .await;
        let plugin = match started {
            Ok(plugin) => plugin,
            Err(why) => return Ok(Err(Why::new("start", why.to_string()))),
        };
        if tries {
            let tried = Self::try_examples(&plugin, &manifest, &own, &answers);
            // One time for all of them, because nobody else can change anything meanwhile.
            let trial = self.pace.trial;
            let tried = tokio::time::timeout(trial, tried).await.unwrap_or_else(|_| {
                let seconds = trial.as_secs();
                let why = format!("its examples take more than {seconds} seconds together");
                Ok(Err(Why::new("example", why)))
            });
            if let Err(why) = tried? {
                return Ok(Err(why));
            }
        }
        let running = Running {
            plugin,
            manifest,
            tables,
        };
        Ok(Ok((running, own)))
    }
}

/// Put the files in their place, unless they're there already as they should be.
fn write(package: &Package, folder: &Path) -> std::io::Result<()> {
    if std::fs::read(folder.join(CODE)).is_ok_and(|code| Some(code.as_slice()) == package.file(CODE)) {
        return Ok(());
    }
    let parent = folder.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    // Beside it first, so that nobody ever sees half of it.
    let beside = parent.join(format!(".{}", laravel::str::uuid7().simple()));
    let written = std::fs::create_dir(&beside)
        .and_then(|()| package.write_to(&beside))
        .and_then(|()| {
            let _ = std::fs::remove_dir_all(folder);
            std::fs::rename(&beside, folder)
        });
    if written.is_err() {
        let _ = std::fs::remove_dir_all(&beside);
        // Another program of this site was faster, and has written the same.
        if std::fs::read(folder.join(CODE)).is_ok_and(|code| Some(code.as_slice()) == package.file(CODE)) {
            return Ok(());
        }
    }
    written
}
