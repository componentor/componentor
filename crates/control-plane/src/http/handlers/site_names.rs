//! Reserving a name for a future site, and what an account has (record 0003, Decisions 21 to 28).
//!
//! Someone else's name is like one that doesn't exist: every address with an ID answers "not found" to everyone who
//! doesn't belong to the account.

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::cases;
use super::hosting;
use super::pages::not_found;
use super::second_step::trusted;
use super::visitor::{asker, current, go, page, say, slow_down, warn};
use crate::fair_names;
use crate::organizations::stops;
use crate::people;
use crate::rate_limits::TooMany;
use crate::site_names::rules::{DOMAIN, LONGEST, Name, Problem, SHORTEST};
use crate::site_names::{self, Changed, HOSTING_OPENS, Reserved, SiteName, Standing};

pub const NAMES: &str = "/account/names";
const NEW: &str = "/account/names/new";
const SIGN_IN_PAGE: &str = "/sign-in";

pub(super) const NOT_ALLOWED: &str = "Only an owner or an admin of the account can do that. Nothing has changed.";

pub(super) const UP_TO_STAFF: &str = "Only we can change this name now. Nothing has changed.";

/// How many names a page of the list has.
const ON_A_PAGE: u64 = 100;

pub(super) fn address_of(id: Uuid) -> String {
    format!("{NAMES}/{id}")
}

/// A name as the pages show it.
#[derive(Debug, Serialize)]
pub struct Shown {
    id: Uuid,
    name: String,
    account: String,
    /// It belongs to an organization, and not to them alone.
    is_shared: bool,
    reserved_at: Timestamp,
    /// Set while it's released, and can be taken back.
    free_from: Option<Timestamp>,
    /// Nothing until there's a date for when hosting opens.
    runs_out: Option<Timestamp>,
    may_change: bool,
    /// Staff released it. The case says why.
    released_in: Option<Uuid>,
    /// Staff froze it.
    frozen_in: Option<Uuid>,
    /// Nobody else can have it before an appeal is answered.
    waits: bool,
    /// Nobody else can have it for a year after it's released.
    had_site: bool,
}

impl From<SiteName> for Shown {
    fn from(name: SiteName) -> Self {
        Self {
            free_from: name.free_from(),
            runs_out: site_names::runs_out(name.reserved_at, HOSTING_OPENS),
            may_change: name.may_change(),
            released_in: name.released_in,
            frozen_in: name.frozen_in,
            waits: name.appealed_in.is_some(),
            had_site: name.had_site,
            is_shared: name.is_shared(),
            id: name.id,
            name: name.name,
            account: name.account_name,
            reserved_at: name.reserved_at,
        }
    }
}

pub fn shown(names: Vec<SiteName>) -> Vec<Shown> {
    names.into_iter().map(Shown::from).collect()
}

/// What we say about a name that someone typed. The page and the live check show it the same way.
#[derive(Debug, Default, Serialize)]
struct Answer {
    text: String,
    problem: bool,
    /// Their own, which they can go to.
    theirs: Option<Shown>,
    /// Names that they can have instead.
    ideas: Vec<String>,
}

impl Answer {
    async fn refused(typed: &str, problem: Problem) -> laravel::Result<Self> {
        Self::instead_of(typed, explain(problem)).await
    }

    async fn taken(name: &Name) -> laravel::Result<Self> {
        Self::instead_of(name.as_str(), format!("{name} is taken.")).await
    }

    async fn instead_of(typed: &str, text: String) -> laravel::Result<Self> {
        let ideas = site_names::ideas(typed).await?;
        Ok(Self {
            text,
            problem: true,
            ideas: ideas.iter().map(ToString::to_string).collect(),
            ..Self::default()
        })
    }

    fn theirs(name: SiteName) -> Self {
        let text = if name.released_in.is_some() {
            format!("We released {}, so you can’t have it now.", name.name)
        } else if name.released_at.is_some() {
            format!("You released {}, and can still take it back.", name.name)
        } else {
            format!("You have {} already.", name.name)
        };
        Self {
            text,
            theirs: Some(name.into()),
            ..Self::default()
        }
    }
}

fn explain(problem: Problem) -> String {
    match problem {
        Problem::Empty => "Please write a name.".to_owned(),
        Problem::Characters => {
            "A name can only have the letters a to z, digits and hyphens, because it becomes a web address.".to_owned()
        }
        Problem::Hyphens => "A hyphen can’t be first or last, and there can’t be two in a row.".to_owned(),
        Problem::TooShort => format!("That’s too short. A name has at least {SHORTEST} characters."),
        Problem::TooLong => format!("That’s too long. A name has at most {LONGEST} characters."),
        Problem::NoLetter => "A name needs at least one letter.".to_owned(),
        Problem::Official => {
            "Nobody can have that name. It has a technical meaning or could seem to be ours, or it looks like such a name.".to_owned()
        }
        Problem::ForAPerson => {
            "We don’t give out that name by ourselves, because it has a well-known brand or an offensive word in it. If you think that’s wrong, write to post@siglar.no, and a person will look at it.".to_owned()
        }
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct Wanted {
    name: Option<String>,
    /// The ID of the account that it's for. Without one, it's for the person's own.
    account: Option<Uuid>,
}

/// An account in the question for whom a name is.
#[derive(Debug, Serialize)]
struct For {
    id: Uuid,
    name: String,
    is_personal: bool,
    /// It was warned.
    warned_until: Option<Timestamp>,
    /// Staff stopped it from reserving names.
    is_stopped: bool,
}

/// `account` is the one that is chosen, if it's among theirs. Otherwise it's their own.
async fn choose(
    session: &Session,
    person: Uuid,
    account: Option<Uuid>,
    typed: &str,
    answer: Option<Answer>,
) -> laravel::Result<Response> {
    let mut accounts = Vec::new();
    for account in site_names::choices(person).await? {
        accounts.push(For {
            is_personal: account.is_personal(),
            warned_until: fair_names::no_new_names_until(account.id).await?,
            is_stopped: stops::now_of(account.id).await?.is_some(),
            id: account.id,
            name: account.name,
        });
    }
    let is_only_personal = accounts.len() <= 1;
    // It never says that someone can reserve when they can't.
    let (can, cannot): (Vec<_>, Vec<_>) = accounts
        .into_iter()
        .partition(|account| account.warned_until.is_none() && !account.is_stopped);
    let chosen = can.iter().find(|one| Some(one.id) == account).or(can.first());
    let data = data! {
        typed, chosen => chosen.map(|one| one.id), answer, can, cannot, is_only_personal, domain => DOMAIN,
        can_host => crate::hosting::may_make(person),
    };
    page(session, "new-name", data).await
}

#[derive(Debug)]
#[laravel::query]
pub struct ForWhom {
    /// The account that the page begins with.
    account: Option<Uuid>,
}

pub async fn new(session: Session, Query(wanted): Query<ForWhom>) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    choose(&session, person.id, wanted.account, "", None).await
}

/// What the page says under the field while someone types. Only a part of a page: `names.js` puts it there. A
/// `POST`, so that no name ends up in a log of addresses.
pub async fn check(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Wanted = request.parse()?;
    let typed = form.name.unwrap_or_default();
    let name = Name::parse(&typed);
    // An idea says that a name is free, so every answer counts as a check.
    let standing = match site_names::check(person.id, name.as_ref().ok()).await? {
        Ok(standing) => standing,
        Err(TooMany { wait }) => {
            let answer = laravel::abort(StatusCode::TOO_MANY_REQUESTS.as_u16()).into_response();
            return Ok(answer.with_header("retry-after", wait.as_secs().to_string()));
        }
    };
    let answer = match (name, standing) {
        (Err(problem), _) => Answer::refused(&typed, problem).await?,
        (Ok(name), Some(Standing::Taken)) => Answer::taken(&name).await?,
        (Ok(_), Some(Standing::Theirs(theirs))) => Answer::theirs(*theirs),
        (Ok(name), Some(Standing::Free) | None) => Answer {
            text: format!("{name} is free."),
            ..Answer::default()
        },
    };
    let part = view(
        "site::account.name-answer",
        data! { page => data! { answer, chosen => form.account } },
    );
    Ok(part.render()?.into_response())
}

pub async fn reserve(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Wanted = request.parse()?;
    let typed = form.name.unwrap_or_default();
    let name = match Name::parse(&typed) {
        Ok(name) => name,
        Err(problem) => {
            // It says which ideas are free, like a check.
            if let Err(too_many) = site_names::check(person.id, None).await? {
                return slow_down(&session, too_many).await;
            }
            let answer = Answer::refused(&typed, problem).await?;
            return choose(&session, person.id, form.account, &typed, Some(answer)).await;
        }
    };
    let account = match form.account {
        Some(account) => Some(account),
        None => people::personal_account_id(person.id).await?,
    };
    let Some(account) = account else {
        return go(SIGN_IN_PAGE);
    };
    let again = format!("{NEW}?account={account}");
    let answer = match site_names::reserve(asker(&person, &request), account, &name).await? {
        // The page says that it's reserved.
        Reserved::Done(id) => return go(&address_of(id)),
        Reserved::Taken => Answer::taken(&name).await?,
        Reserved::Theirs(theirs) => Answer::theirs(*theirs),
        Reserved::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(NEW);
        }
        // The page says so, and until when.
        Reserved::Warned(_) | Reserved::Stopped => return go(&again),
        Reserved::TooMany(too_many) => return slow_down(&session, too_many).await,
        Reserved::Nobody => return go(SIGN_IN_PAGE),
    };
    choose(&session, person.id, Some(account), &typed, Some(answer)).await
}

#[derive(Debug)]
#[laravel::query]
pub struct After {
    /// The ID of the last name on the page before.
    after: Option<Uuid>,
}

/// Every name, in alphabetical order.
pub async fn list(session: Session, Query(from): Query<After>) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let after = match from.after {
        Some(id) => site_names::find(person.id, id).await?.map(|name| name.name),
        None => None,
    }
    .unwrap_or_default();
    // One more, to know whether there's another page.
    let mut names = site_names::after(person.id, &after, ON_A_PAGE + 1).await?;
    let is_more = names.len() as u64 > ON_A_PAGE;
    names.truncate(usize::try_from(ON_A_PAGE)?);
    let next = names.last().filter(|_| is_more).map(|name| name.id);
    let data = data! {
        names => shown(names), next, is_first => after.is_empty(), count => site_names::count(person.id).await?,
        decisions => cases::decisions_for(person.id).await?,
    };
    page(&session, "names", data).await
}

/// One name: that it's reserved and what happens next, or until when it can be taken back.
pub async fn show(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let Some(name) = site_names::find(person.id, id).await? else {
        return not_found().await;
    };
    let hosting = hosting::shown(person.id, &name).await?;
    page(
        &session,
        "name",
        data! { name => Shown::from(name), domain => DOMAIN, hosting },
    )
    .await
}

/// What releasing it means, and a button. Someone with a stolen login could give a name away, so it takes a fresh
/// check (Decision 44).
pub async fn about_releasing(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, &format!("{}/release", address_of(id))).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Some(name) = site_names::find(person.id, id).await? else {
        return not_found().await;
    };
    if name.released_at.is_some() || !name.may_change() || crate::hosting::uses(id).await? {
        // That page says so.
        return go(&address_of(id));
    }
    page(&session, "release-name", data! { name => Shown::from(name) }).await
}

pub async fn release(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, &format!("{}/release", address_of(id))).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let changed = site_names::release(asker(&person, &request), id).await?;
    after_change(&session, id, changed, "The name is released.").await
}

/// Being signed in is enough. It gives nothing away, and an owner whose login was stolen may have nothing more than
/// the thief has.
pub async fn take_back(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let changed = site_names::take_back(asker(&person, &request), id).await?;
    after_change(
        &session,
        id,
        changed,
        "The name is yours again, as if you had never released it.",
    )
    .await
}

async fn after_change(session: &Session, id: Uuid, changed: Changed, done: &str) -> laravel::Result<Response> {
    match changed {
        Changed::Done => say(session, done),
        // That page says how it is.
        Changed::Already => {}
        Changed::NotAllowed => warn(session, NOT_ALLOWED),
        Changed::UpToStaff => warn(session, UP_TO_STAFF),
        Changed::HasSite => warn(session, "There’s a site with this name. Delete the site first."),
        Changed::NotTheirs => return not_found().await,
        Changed::TooMany(too_many) => return slow_down(session, too_many).await,
        Changed::Nobody => return go(SIGN_IN_PAGE),
    }
    go(&address_of(id))
}
