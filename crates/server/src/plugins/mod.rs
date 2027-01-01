//! The plugins of a site (record 0018).
//!
//! | Module | What it does |
//! |---|---|
//! | `store` | what the database has about them, which all copies of the site share |
//! | `set` | the plugins that this copy runs now, and how one is started |
//! | `change` | from one set to the next: installing, turning on and off, updating, going back and removing |
//! | `questions` | what a plugin can ask the site, and whether it may |
//! | `hooks` | where the site asks them, and what for |
//! | `given` | what those elements show that isn't on the page, and how long the site keeps it |
//! | `settings` | what an owner has chosen for them, and their secrets |
//! | `letters` | their emails to the owner, and to people whom they know |
//! | `network` | how they reach others through the site |
//! | `tables` | the tables of their own |
//! | `types` | the content types that they bring, and what they keep about the entries |
//! | `entries` | how they read and write the entries of those |
//! | `offers` | the hooks that they have for each other |
//! | `times` | what they do by themselves at a set time |
//! | `webhooks` | what they tell other systems |
//! | `tools` | which of their tools an AI may use |
//! | `ours` | the plugins that come with the program, and how they follow it |
//! | `offered` | reads the plugins that somebody has put in the folder, or sent |
//! | `programs` | how this server starts their programs |
//! | `review` | what somebody has to see before they approve a version |
//! | `commands` | the same as the page, for whoever runs the server |
//!
//! **Every request takes the current set when it begins,** with [`with_plugins`], and keeps it to its end. So it sees
//! everything old or everything new. [`of`] gives it.
//!
//! **A site without plugins does nothing extra:** no program, no query for a page, and one small query every few seconds to
//! see whether another copy has got one.

pub mod change;
mod commands;
pub mod entries;
mod given;
pub mod hooks;
mod letters;
mod network;
pub mod offered;
pub mod offers;
pub mod ours;
mod programs;
mod questions;
pub(crate) mod remembered;
pub mod review;
pub mod set;
pub mod settings;
pub mod store;
pub mod tables;
pub mod times;
pub mod tools;
pub mod types;
pub(crate) mod webhooks;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use componentor_core::page::Elements;
use componentor_migrations::Release;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_host::{Host, Launch, Plugin, Settings};
use laravel::config::{Section, config};
use laravel::container::{Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{Next, Request, Response, middleware};
use laravel::str::{Uuid, uuid7};
use laravel::time::ToSpan as _;
use tokio::sync::{Mutex, watch};
use tokio::time::{Instant, timeout_at};

use crate::api::ServerHost;
use crate::contact::VERSION;
pub use ours::Inside;
pub use programs::Programs;
use set::Set;

/// Whether this server runs plugins (record 0018, Decision 10).
#[derive(Debug, Section)]
pub struct Allowed {
    #[env("COMPONENTOR_PLUGINS", default = true)]
    pub plugins: bool,
    /// Whether plugins that others have made may be used. A choice for whoever runs the server. The sites that we host have
    /// it on, as everywhere else (record 0011, Decision 8).
    #[env("COMPONENTOR_PLUGINS_FROM_OTHERS", default = true)]
    pub from_others: bool,
}

/// Why a plugin can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Why {
    /// The end of the name of its text.
    pub what: &'static str,
    pub detail: String,
}

impl Why {
    /// Every kind there is.
    pub const ALL: [&'static str; 13] = [
        "unsigned",
        "only-ours",
        "package",
        "elements",
        "folder",
        "tables",
        "types",
        "start",
        "example",
        "another-copy",
        "interrupted",
        "gave-way",
        "other",
    ];

    pub(crate) fn new(what: &'static str, detail: impl Into<String>) -> Self {
        Self {
            what,
            detail: detail.into(),
        }
    }
}

/// How long the parts of a change take. Tests have less time.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// For so long, others can say that they're there. Longer than between two looks at the database.
    pub gather: Duration,
    /// For all the examples of one plugin together.
    pub trial: Duration,
    /// Those that aren't ready then have to catch up.
    pub at_most: Duration,
    /// Between two looks while something is under way.
    pub quick: Duration,
    /// A plugin that couldn't be started is tried again so much later.
    pub again: Duration,
    /// The longest that visitors wait for a copy that is behind. A request may take 30 seconds.
    pub hold: Duration,
    /// How long the dashboard waits for a change. After that, the page shows how far it is.
    pub page: Duration,
}

/// How often each copy looks whether another one has changed something.
const LOOKS_EVERY: i64 = 2;

impl Default for Pace {
    fn default() -> Self {
        Self {
            gather: Duration::from_millis(3_000),
            trial: Duration::from_secs(30),
            at_most: Duration::from_secs(30),
            quick: Duration::from_millis(200),
            again: Duration::from_secs(60),
            hold: Duration::from_secs(20),
            page: Duration::from_secs(8),
        }
    }
}

/// What this copy of the site runs now.
#[derive(Debug, Clone, Default)]
struct Here {
    set: Arc<Set>,
    /// Whether it has looked at the database at all.
    is_known: bool,
    /// Since when it isn't as far as the others.
    behind_since: Option<Instant>,
}

/// The plugins of this copy of the site. Tests bring one with a folder and keys of their own.
pub struct Plugins {
    /// Our own, which come inside the program.
    pub inside: Vec<Inside>,
    /// Only in development.
    pub may_be_unsigned: bool,
    /// Whoever runs the server lets no others in than our own.
    pub only_ours: bool,
    /// For the files that this copy makes: packages that are unpacked, and finished code.
    pub folder: PathBuf,
    /// Where a person puts plugins.
    pub offered: PathBuf,
    pub launch: Arc<dyn Launch>,
    pub pace: Pace,
    /// The version of the site.
    pub version: Release,
    copy: Uuid,
    is_off: AtomicBool,
    host: OnceLock<Host>,
    here: watch::Sender<Here>,
    /// Held by whoever changes the set here. It has what is prepared for later.
    working: Mutex<change::Prepared>,
    looks: Mutex<ours::Looks>,
}

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugins")
            .field("folder", &self.folder)
            .field("here", &*self.here.borrow())
            .finish_non_exhaustive()
    }
}

impl Plugins {
    #[must_use]
    pub fn new(folder: PathBuf, offered: PathBuf) -> Self {
        Self {
            inside: Vec::new(),
            may_be_unsigned: false,
            only_ours: false,
            folder,
            offered,
            launch: Arc::new(Programs::default()),
            pace: Pace::default(),
            version: crate::updates::programs::this(),
            copy: uuid7(),
            is_off: AtomicBool::new(false),
            host: OnceLock::new(),
            here: watch::Sender::new(Here::default()),
            working: Mutex::default(),
            looks: Mutex::default(),
        }
    }

    fn of_this_program() -> Self {
        let app = &config().app;
        let absolute = |folder: PathBuf| std::path::absolute(&folder).unwrap_or(folder);
        let plugins = Self {
            may_be_unsigned: app.env.is_local(),
            only_ours: !config().section::<Allowed>().from_others,
            inside: Inside::of_this_program(),
            ..Self::new(
                absolute(app.storage_path("app/plugins")),
                absolute(app.storage_path("plugins")),
            )
        };
        if !config().section::<Allowed>().plugins {
            plugins.turn_off();
        }
        plugins
    }

    /// Whether this server runs plugins of this signer at all, whoever approves them. `Err` has why not, as in [`Why::ALL`].
    pub(crate) fn may_run(&self, signer: &str) -> Result<(), &'static str> {
        if self.only_ours && signer != store::US {
            return Err("only-ours");
        }
        if signer == store::NOBODY && !self.may_be_unsigned {
            return Err("unsigned");
        }
        Ok(())
    }

    /// From now on, this program runs none. It changes nothing about them.
    pub fn turn_off(&self) {
        self.is_off.store(true, Ordering::Relaxed);
        self.use_set(Set::default());
    }

    #[must_use]
    pub fn is_off(&self) -> bool {
        self.is_off.load(Ordering::Relaxed)
    }

    fn host(&self) -> &Host {
        self.host.get_or_init(|| {
            let code = self.folder.join("code");
            Host::new(code, VERSION, Arc::clone(&self.launch), Settings::default())
        })
    }

    fn here(&self) -> Here {
        self.here.borrow().clone()
    }

    /// From now on, every request begins with this set. Those that have begun keep the one they have.
    fn use_set(&self, set: Set) {
        let set = Arc::new(set);
        let before = self.here.send_replace(Here {
            set: Arc::clone(&set),
            is_known: true,
            behind_since: None,
        });
        if set.elements().is_some() || before.set.elements().is_some() {
            let elements = set.elements().cloned().unwrap_or_else(Elements::built_in);
            // For what isn't part of a request, such as telling the plugins what has happened.
            let known = laravel::task::background(async move {
                laravel::resolve::<ServerHost>().await?.replace_elements(elements);
                Ok(())
            });
            if let Err(error) = known {
                tracing::warn!(%error, "couldn't change the elements outside of requests");
            }
        }
        if before.set.left_out_of(&set).is_empty() {
            return;
        }
        // Their programs end when nobody has the old set any more. Whoever holds on to it can call them for so long.
        let before = Arc::downgrade(&before.set);
        tokio::spawn(async move {
            tokio::time::sleep(Purpose::Background.limits().all).await;
            if let Some(before) = before.upgrade() {
                before.left_out_of(&set).iter().for_each(Plugin::end);
            }
        });
    }

    fn fall_behind(&self) {
        self.here.send_if_modified(|here| {
            let is_news = here.behind_since.is_none();
            here.behind_since.get_or_insert_with(Instant::now);
            is_news
        });
    }

    /// The set for a request that begins now. A copy that isn't as far as the others lets it wait, but not for long: the
    /// site always answers (Decisions 10 and 34).
    pub async fn now(self: &Arc<Self>) -> Arc<Set> {
        let here = self.here();
        if here.is_known && here.behind_since.is_none() {
            return here.set;
        }
        if !here.is_known {
            // The first one. The tick may be on it already, and then this waits for that.
            self.fall_behind();
            let plugins = Arc::clone(self);
            let begun = laravel::task::background(async move {
                if let Err(error) = plugins.follow().await {
                    // Such as a database that isn't up to date yet.
                    tracing::warn!(%error, "couldn't see which plugins the site has");
                    plugins.here.send_modify(|here| {
                        here.is_known = true;
                        here.behind_since = None;
                    });
                }
                Ok(())
            });
            if begun.is_err() {
                return here.set;
            }
        }
        let mut changes = self.here.subscribe();
        let since = changes.borrow().behind_since.unwrap_or_else(Instant::now);
        let ready = changes.wait_for(|here| here.is_known && here.behind_since.is_none());
        if let Ok(Ok(here)) = timeout_at(since + self.pace.hold, ready).await {
            return Arc::clone(&here.set);
        }
        self.here().set
    }
}

/// The set of plugins that this request has.
#[must_use]
pub fn of(request: &Request) -> Arc<Set> {
    request.extension::<Arc<Set>>().cloned().unwrap_or_default()
}

tokio::task_local! {
    /// The set of the request that this is part of, for what doesn't have the request.
    static HERE: Arc<Set>;
}

/// What pages can be made of in the request that this is part of, if a plugin has something for that.
pub(crate) fn elements_here() -> Option<Elements> {
    HERE.try_with(|set| set.elements().cloned()).ok().flatten()
}

/// The set of the request that this is part of, or the current one outside of a request.
pub(crate) async fn here() -> laravel::Result<Arc<Set>> {
    match HERE.try_with(Arc::clone) {
        Ok(set) => Ok(set),
        Err(_) => Ok(Arc::<Plugins>::from(laravel::resolve::<Plugins>().await?).now().await),
    }
}

/// Gives each request the current set, which it keeps to its end (Decision 32).
#[middleware]
pub async fn with_plugins(plugins: Inject<Plugins>, mut request: Request, next: Next) -> Response {
    let set = Arc::<Plugins>::from(plugins).now().await;
    request.extensions_mut().insert(Arc::clone(&set));
    HERE.scope(set, next.run(request)).await
}

/// See what other copies of the site have changed.
///
/// # Errors
///
/// Fails when the database does. The next one goes on from there.
pub async fn follow(plugins: Inject<Plugins>) -> laravel::Result<()> {
    plugins.follow().await
}

/// Wait until this program takes the site's visitors. False when it's stopped before that. A version that is only tried
/// beside the one before changes nothing about the plugins of that one.
async fn takes_visitors() -> bool {
    #[cfg(unix)]
    {
        use crate::updates::link;

        if link::is_handed_over() {
            return tokio::select! {
                () = link::opened() => true,
                () = link::stopping() => false,
            };
        }
    }
    true
}

async fn follow_program(plugins: Inject<Plugins>) -> laravel::Result<()> {
    plugins.follow_program().await
}

/// How often plugins are told what has happened.
const TELLS_EVERY: i64 = 2;

/// Tell the plugins what has happened. Nobody waits for them.
async fn tell(plugins: Inject<Plugins>) -> laravel::Result<()> {
    Arc::<Plugins>::from(plugins).tell_all();
    Ok(())
}

/// How often it's looked whether a plugin has something to do by itself.
const DOES_EVERY: i64 = 30;

/// Do what is due. Nobody waits for it.
async fn do_due(plugins: Inject<Plugins>) -> laravel::Result<()> {
    Arc::<Plugins>::from(plugins).do_due().await
}

async fn clean_up(plugins: Inject<Plugins>) -> laravel::Result<()> {
    change::clean_up(plugins.into()).await?;
    given::clean_up().await?;
    crate::emails::clean_up().await
}

#[derive(Debug)]
pub struct PluginsServiceProvider;

impl ServiceProvider for PluginsServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| Ok(Plugins::of_this_program()));
        commands::add(app);
        let ticks = app.ticks();
        ticks
            .every(LOOKS_EVERY.seconds(), follow)
            .name("plugins:follow")
            .immediately()
            .when(|host| host.is_server());
        // It looks at the database once, unless something was in the way.
        ticks
            .every(1.minute(), follow_program)
            .name("plugins:follow-program")
            .immediately()
            .when(|host| host.is_server());
        ticks
            .every(TELLS_EVERY.seconds(), tell)
            .name("plugins:tell")
            .when(|host| host.is_server());
        ticks
            .every(DOES_EVERY.seconds(), do_due)
            .name("plugins:do-due")
            .when(|host| host.is_server());
        ticks
            .every(1.hour(), clean_up)
            .name("plugins:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
    }
}
