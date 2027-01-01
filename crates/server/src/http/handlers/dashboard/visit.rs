//! What every page of the dashboard shares: who asks, in which language, and what the next page says.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use componentor_accounts::audit::By;
use componentor_accounts::http::{is_by_itself, said, saying};
use componentor_accounts::people::Asker;
use componentor_accounts::rate_limits::TooMany;
use componentor_accounts::session::{self, NOTICE, Proof};
use componentor_accounts::{passkeys, second_step};
use componentor_core::access::roles::{LIST_USERS, MANAGE_OPTIONS, Role};
use componentor_core::ports::Seq;
use componentor_design::initials;
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::minijinja::value::Value;
use serde::{Deserialize, Serialize};

use super::{content, media, menus, templates, tools, types};
use crate::config::browser_tools::BrowserTools;
use crate::contact;
use crate::languages::Language;
use crate::people::{self, Person, from_there};
use crate::refusals::Place;
use crate::site;
use crate::updates::Updates;
use crate::{changes, event_log, live, refusals};

pub const HOME: &str = "/dashboard";
pub const SIGN_IN: &str = "/dashboard/sign-in";

/// What a page can say because its address asks for it, to someone who has no session (see
/// `componentor_accounts::http::said`).
const FOR_ANYONE: [&str; 6] = [
    "code-wrong",
    "from-there-again",
    "from-there-stranger",
    "link-over",
    "passkey-too-late",
    "sign-in-link-over",
];

/// The language of someone who isn't signed in, once they've chosen one.
const LANGUAGE: &str = "dashboard.language";

/// One line at the top of the next page.
#[derive(Debug, Serialize, Deserialize)]
struct Notice {
    text: String,
    problem: bool,
    /// What isn't as it was meant, though it went well.
    #[serde(default)]
    but: Option<String>,
    #[serde(default)]
    done: Option<Done>,
    /// Where the cursor goes, when there's one thing to do about it.
    #[serde(default)]
    at: Option<String>,
}

/// What was done, for a page that shows it and can take it back.
#[derive(Debug, Serialize, Deserialize)]
pub struct Done {
    /// The key of the new thing on the page, if it made one.
    pub made: Option<String>,
    /// The form that takes it back, and the names and values that it sends.
    pub undo: String,
    pub fields: Vec<(String, String)>,
}

/// A place in the menu, or several under one name.
#[derive(Debug, Serialize)]
struct Item {
    name: String,
    link: String,
    icon: &'static str,
    /// What waits there, in words.
    mark: Option<String>,
    items: Vec<Self>,
}

impl Item {
    fn new(name: String, link: impl Into<String>, icon: &'static str) -> Self {
        Self {
            name,
            link: link.into(),
            icon,
            mark: None,
            items: Vec::new(),
        }
    }

    /// Those that belong together. One alone needs no name above it.
    fn together(name: String, mut items: Vec<Self>) -> Option<Self> {
        if items.len() < 2 {
            return items.pop();
        }
        Some(Self {
            items,
            ..Self::new(name, "", "")
        })
    }
}

/// One request to the dashboard.
#[derive(Debug)]
pub struct Visit {
    pub session: Session,
    pub request: Request,
    /// Who is signed in, if anyone is.
    pub person: Option<Person>,
    pub language: Language,
    /// Where the change log ended before the page was put together, for a page that follows what others do.
    follows: OnceLock<Seq>,
}

impl Visit {
    /// A session ends here if its person is no user any more, or if another browser has signed it out.
    pub async fn begin(session: Session, request: Request) -> laravel::Result<Self> {
        let mut person = match people::signed_in(&session).await? {
            Some(id) => people::find(id).await?,
            None => None,
        };
        if let Some(person) = person.as_mut().filter(|_| !is_by_itself(&request)) {
            people::note_visit(person);
        }
        if person.is_none() && session::person(&session).is_some() {
            session::sign_out(&session)?;
        }
        let chosen = match &person {
            Some(person) => person.language.clone(),
            None => session.get(LANGUAGE),
        };
        let language = Language::of(chosen.as_deref(), request.header("accept-language"));
        Ok(Self {
            session,
            request,
            person,
            language,
            follows: OnceLock::new(),
        })
    }

    /// The address `path`, with what was asked for in the query of this one.
    pub fn with_query(&self, path: &str) -> String {
        match self.request.uri().query() {
            Some(query) => format!("{path}?{query}"),
            None => path.to_owned(),
        }
    }

    /// Let the page bring itself up to date when others change something. This comes before anything on it is read,
    /// so that nothing falls in between.
    pub async fn follow(&self) -> laravel::Result<()> {
        let head = live::head().await?;
        self.follows.get_or_init(|| head);
        Ok(())
    }

    /// Use this language until someone signs in.
    pub fn choose_language(&self, language: Language) {
        self.session.put(LANGUAGE, language.tag());
    }

    /// Someone, at this browser's address.
    pub fn by(&self, person: Uuid) -> By {
        By {
            person,
            ip: self.request.ip(),
        }
    }

    /// The person who is signed in, for a change in how they get in.
    pub fn asker(&self, person: &Person) -> Asker {
        Asker {
            by: self.by(person.id),
            round: person.round,
        }
    }

    /// Whether the person who is signed in proved who they are within the last 10 minutes (record 0003,
    /// Decision 44).
    pub async fn is_fresh(&self) -> laravel::Result<bool> {
        let Some(person) = &self.person else { return Ok(false) };
        Ok(match session::fresh_proof(&self.session) {
            Some(Proof::Strong) => true,
            Some(Proof::Login) => !second_step::has_strong_proof(person.id).await?,
            None => false,
        })
    }

    /// Sign someone in, with the round of their sessions from before anything was checked. What is said after it is in the
    /// language that they have chosen, as the next page is.
    pub async fn signed_in(&mut self, person: Uuid, round: i64, with: &str) -> laravel::Result<()> {
        session::signed_in(&self.session, person, round, with, Proof::Strong).await?;
        let chosen = people::find(person).await?.and_then(|person| person.language);
        self.language = Language::of(chosen.as_deref(), self.request.header("accept-language"));
        people::note_sign_in(self.by(person), with).await
    }

    // Where to go.

    pub fn sign_in_first(&self) -> laravel::Result<Response> {
        let here = self.request.path();
        // Only a page can be opened again after signing in.
        if here == HOME || *self.request.method() != laravel::http::Method::GET {
            return go(SIGN_IN);
        }
        go(&format!("{SIGN_IN}?next={here}"))
    }

    // What to say.

    pub fn text(&self, name: &str) -> laravel::Result<String> {
        self.text_with(name, &FluentArgs::new())
    }

    pub fn text_with(&self, name: &str, args: &FluentArgs<'_>) -> laravel::Result<String> {
        self.language.text(name, args).map_err(laravel::Error::msg)
    }

    /// Say something at the top of the next page.
    pub fn say(&self, name: &str) -> laravel::Result<()> {
        self.say_with(name, &FluentArgs::new())
    }

    pub fn say_with(&self, name: &str, args: &FluentArgs<'_>) -> laravel::Result<()> {
        self.notice(self.text_with(name, args)?, false);
        Ok(())
    }

    /// Say something at the top of the next page, with a way to take it back.
    pub fn say_done(&self, name: &str, args: &FluentArgs<'_>, done: Done) -> laravel::Result<()> {
        let text = self.text_with(name, args)?;
        let done = Some(done);
        self.session.put(
            NOTICE,
            Notice {
                text,
                problem: false,
                but: None,
                done,
                at: None,
            },
        );
        Ok(())
    }

    /// Say what went wrong at the top of the next page.
    pub fn warn(&self, name: &str) -> laravel::Result<()> {
        self.notice(self.text(name)?, true);
        Ok(())
    }

    /// Go to `path`, which says what went wrong, to someone who may have no session. `name` is one of [`FOR_ANYONE`].
    pub async fn go_warning(&self, path: &str, name: &str) -> laravel::Result<Response> {
        debug_assert!(FOR_ANYONE.contains(&name), "the page wouldn't say {name}");
        if session::is_stored().await {
            self.warn(name)?;
            return go(path);
        }
        go(&saying(path, name))
    }

    /// The same with a text that is ready.
    pub fn say_text(&self, text: String) {
        self.notice(text, false);
    }

    /// The same, with what isn't as it was meant though it went well, if there's any.
    pub fn say_but(&self, text: String, but: Option<String>) {
        let notice = Notice {
            text,
            problem: false,
            but,
            done: None,
            at: None,
        };
        self.session.put(NOTICE, notice);
    }

    pub fn warn_with(&self, text: String) {
        self.notice(text, true);
    }

    /// The same, and put the cursor in the field where something can be done about it.
    pub fn warn_at(&self, text: String, field: &str) {
        let notice = Notice {
            text,
            problem: true,
            but: None,
            done: None,
            at: Some(field.to_owned()),
        };
        self.session.put(NOTICE, notice);
    }

    fn notice(&self, text: String, problem: bool) {
        let notice = Notice {
            text,
            problem,
            but: None,
            done: None,
            at: None,
        };
        self.session.put(NOTICE, notice);
    }

    /// The name of a role: ours for those that every site has, and the site's own for the others.
    pub fn role(&self, role: &Role) -> String {
        self.text(&format!("role-{}", role.name))
            .unwrap_or_else(|_| role.label.clone())
    }

    /// Render one of the pages in `resources/views/dashboard`.
    pub async fn page(&self, name: &str, data: impl Serialize) -> laravel::Result<Response> {
        if self.person.is_none()
            && let Some(asked) = said(&self.request, &FOR_ANYONE)
        {
            // Nothing is stored: it's taken out again below.
            self.warn(asked)?;
        }
        #[derive(Serialize)]
        struct Me {
            id: String,
            name: String,
            initials: String,
            /// Where their account and their sites are, when somebody runs this site for them.
            account: Option<String>,
        }
        let me = self.person.as_ref().map(|person| Me {
            id: changes::id(person.id).to_string(),
            name: person.name.clone(),
            initials: initials(&person.name),
            account: from_there::there().map(|there| there.account()),
        });
        let places = self.menu().await?;
        let theme = self.person.as_ref().and_then(|person| person.theme.clone());
        let notice: Option<Notice> = if is_by_itself(&self.request) {
            // An open page asks for what is new, and has said what it had to say.
            None
        } else {
            self.session.pull(NOTICE)
        };
        let live = self.person.as_ref().and(self.follows.get()).map(|Seq(at)| *at);
        let language = self.language;
        let page = view(
            format!("server::dashboard.{name}"),
            data! {
                language => language.tag(),
                theme => theme.as_deref().unwrap_or("system"),
                site => site::title().await?,
                passkey_texts => self.passkey_texts()?,
                tools => self.person.as_ref().and_then(|_| tools::on_page(name)),
                me, places, notice, live, version => contact::VERSION, page => data,
            },
        )
        .with_value("t", language.for_templates())
        .with_value(
            "date",
            Value::from_function(move |time: String| language.date(&time).unwrap_or(time)),
        );
        let page = page.render()?.into_response();
        let token = config().section::<BrowserTools>().token().map(str::to_owned);
        Ok(
            match token.filter(|_| self.person.is_some() && tools::on_page(name).is_some()) {
                Some(token) => page.with_header("origin-trial", token),
                None => page,
            },
        )
    }

    /// Only what works (record 0006, Decision 2), and what this person may open.
    async fn menu(&self) -> laravel::Result<Vec<Item>> {
        let Some(person) = &self.person else {
            return Ok(Vec::new());
        };
        let mut menu = vec![Item::new(self.text("menu-dashboard")?, HOME, "dashboard")];
        #[cfg(unix)]
        let set = crate::plugins::of(&self.request);
        // What a plugin brings is written in its own part of the menu, by the name of its folder.
        let mut brought: BTreeMap<String, (String, Vec<Item>)> = BTreeMap::new();
        for ty in content::types_for(person).await? {
            let icon = if ty.name == "page" { "pages" } else { "posts" };
            let mut item = Item::new(content::name_of(self, &ty)?, content::list_of(&ty.name), icon);
            #[cfg(unix)]
            if let Some(of) = set.content_type(&ty.name) {
                item.icon = super::plugins::pages::icon_of(of.about.icon.as_deref()).unwrap_or(icon);
                let name = of.plugin_name.in_language(self.language.tag()).to_owned();
                let plugin = brought.entry(of.plugin.clone()).or_insert((name, Vec::new()));
                plugin.1.push(item);
                continue;
            }
            menu.push(item);
        }
        #[cfg(unix)]
        for plugin in super::plugins::pages::for_person(&set, person, self.language) {
            let pages = plugin.pages.into_iter();
            let pages = pages.map(|page| Item::new(page.name, page.link, page.icon));
            let (_, items) = brought.entry(plugin.slug).or_insert((plugin.name, Vec::new()));
            items.splice(0..0, pages);
        }
        if media::may_open(person) {
            menu.push(Item::new(self.text("menu-media")?, media::LIBRARY, "media"));
        }
        if menus::may_open(person) {
            menu.push(Item::new(self.text("menu-menus")?, menus::PAGE, "menus"));
        }
        if types::may_open(person) {
            menu.push(Item::new(self.text("menu-types")?, types::PAGE, "types"));
        }
        if templates::may_open(person) {
            menu.push(Item::new(self.text("menu-templates")?, templates::PAGE, "templates"));
        }
        let brought = brought.into_values();
        let mut brought: Vec<_> = brought
            .filter_map(|(name, items)| Item::together(name, items))
            .collect();
        // One place alone would look like a part of the group above it.
        brought.sort_by_key(|item| !item.items.is_empty());
        menu.extend(brought);
        if person.access.has(LIST_USERS) {
            menu.push(Item::new(self.text("menu-users")?, "/dashboard/users", "users"));
        }
        if event_log::may_read(&person.access) {
            menu.push(Item::new(self.text("menu-log")?, super::log::LOG, "log"));
        }
        #[cfg(unix)]
        if super::plugins::may_open(person) {
            menu.push(Item::new(
                self.text("menu-plugins")?,
                super::plugins::PLUGINS,
                "plugins",
            ));
        }
        if person.access.has(MANAGE_OPTIONS) {
            let updates = laravel::resolve::<Updates>().await?;
            let mut item = Item::new(self.text("menu-updates")?, super::updates::UPDATES, "updates");
            if let Some(mark) = updates.mark().await? {
                item.mark = Some(self.text(mark)?);
            }
            menu.push(item);
        }
        menu.push(Item::new(
            self.text("menu-settings")?,
            "/dashboard/settings",
            "settings",
        ));
        Ok(menu)
    }

    /// What the passkey script says, as it wants it.
    fn passkey_texts(&self) -> laravel::Result<String> {
        let mut texts = serde_json::Map::new();
        for (key, name) in [
            ("NotAllowedError", "passkey-not-chosen"),
            ("InvalidStateError", "passkey-already-there"),
            ("SecurityError", "passkey-wrong-address"),
            ("unsupported", "passkey-unsupported"),
            ("other", "passkey-other"),
        ] {
            texts.insert(key.into(), self.text(name)?.into());
        }
        Ok(serde_json::Value::Object(texts).to_string())
    }

    /// The core said no to a change in `what`, which is written down.
    pub async fn refused_to(&self, what: Place) -> laravel::Result<Response> {
        if let Some(person) = &self.person {
            refusals::note_change(person.id, what).await;
        }
        self.refused().await
    }

    /// The core said no. The menu and the pages offer nothing that it refuses, so this is rare.
    pub async fn refused(&self) -> laravel::Result<Response> {
        Ok(self.page("refused", data! {}).await?.with_status(StatusCode::FORBIDDEN))
    }

    pub async fn missing(&self) -> laravel::Result<Response> {
        Ok(self.page("missing", data! {}).await?.with_status(StatusCode::NOT_FOUND))
    }

    pub async fn slow_down(&self, TooMany { wait }: TooMany) -> laravel::Result<Response> {
        let minutes = wait.as_secs().div_ceil(60);
        Ok(self
            .page("slow-down", data! { minutes })
            .await?
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", wait.as_secs().to_string()))
    }
}

pub fn go(path: &str) -> laravel::Result<Response> {
    Ok(Redirect::to(path).status(StatusCode::SEE_OTHER).into_response())
}

/// Ask for a fresh check, and come back to `next` after it.
pub fn confirm_first(next: &str) -> laravel::Result<Response> {
    go(&format!("/dashboard/confirm?next={next}"))
}

/// Whether someone has a passkey, for pages that offer it.
pub async fn has_passkey(person: Uuid) -> laravel::Result<bool> {
    passkeys::has_any(person).await
}
