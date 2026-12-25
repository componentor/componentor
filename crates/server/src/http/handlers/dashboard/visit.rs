//! What every page of the dashboard shares: who asks, in which language, and what the next page says.

use std::sync::OnceLock;

use componentor_accounts::audit::By;
use componentor_accounts::http::{is_by_itself, said, saying};
use componentor_accounts::people::Asker;
use componentor_accounts::rate_limits::TooMany;
use componentor_accounts::session::{self, NOTICE, Proof};
use componentor_accounts::{passkeys, second_step};
use componentor_core::access::roles::{LIST_USERS, MANAGE_OPTIONS, Role};
use componentor_core::ports::Seq;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::minijinja::value::Value;
use serde::{Deserialize, Serialize};

use super::{content, media};
use crate::languages::Language;
use crate::people::{self, Person};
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
}

/// A place in the menu.
#[derive(Debug, Serialize)]
struct Item {
    name: String,
    link: String,
    icon: &'static str,
    /// What waits there, in words.
    mark: Option<String>,
}

impl Item {
    fn new(name: String, link: impl Into<String>, icon: &'static str) -> Self {
        Self {
            name,
            link: link.into(),
            icon,
            mark: None,
        }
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
            people::note_visit(person).await?;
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

    /// Sign someone in, with the round of their sessions from before anything was checked.
    pub async fn signed_in(&self, person: Uuid, round: i64, with: &str) -> laravel::Result<()> {
        session::signed_in(&self.session, person, round, with, Proof::Strong).await?;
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

    pub fn warn_with(&self, text: String) {
        self.notice(text, true);
    }

    fn notice(&self, text: String, problem: bool) {
        self.session.put(NOTICE, Notice { text, problem });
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
        }
        let me = self.person.as_ref().map(|person| Me {
            id: changes::id(person.id).to_string(),
            name: person.name.clone(),
            initials: initials(&person.name),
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
                me, places, notice, live, page => data,
            },
        )
        .with_value("t", language.for_templates())
        .with_value(
            "date",
            Value::from_function(move |time: String| language.date(&time).unwrap_or(time)),
        );
        Ok(page.render()?.into_response())
    }

    /// Only what works (record 0006, Decision 2), and what this person may open.
    async fn menu(&self) -> laravel::Result<Vec<Item>> {
        let Some(person) = &self.person else {
            return Ok(Vec::new());
        };
        let mut menu = vec![Item::new(self.text("menu-dashboard")?, HOME, "dashboard")];
        for ty in content::types_for(person).await? {
            let icon = if ty.name == "page" { "pages" } else { "posts" };
            menu.push(Item::new(
                content::name_of(self, &ty)?,
                content::list_of(&ty.name),
                icon,
            ));
        }
        if media::may_open(person) {
            menu.push(Item::new(self.text("menu-media")?, media::LIBRARY, "media"));
        }
        if person.access.has(LIST_USERS) {
            menu.push(Item::new(self.text("menu-users")?, "/dashboard/users", "users"));
        }
        if event_log::may_read(&person.access) {
            menu.push(Item::new(self.text("menu-log")?, super::log::LOG, "log"));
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

/// The first letters of the first and the last name.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().and_then(|word| word.chars().next());
    let last = words.next_back().and_then(|word| word.chars().next());
    first.into_iter().chain(last).flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn a_name_has_one_or_two_initials() {
        for (name, expected) in [
            ("Ann", "A"),
            ("ann berg", "AB"),
            ("Åse Marie Østby", "ÅØ"),
            ("李 小龙", "李小"),
            ("", ""),
        ] {
            assert_eq!(initials(name), expected, "{name}");
        }
    }
}
