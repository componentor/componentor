//! The pages of a site that we run (record 0011), and what programs call: the one that makes sites, and the sites
//! themselves when somebody signs in to them from here.

use std::time::Duration;

use componentor_hosting_wire::{HEADER, Proof, Report, Wish, Wishes};
use laravel::config::config;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::pages::not_found;
use super::second_step::trusted;
use super::site_names::{NOT_ALLOWED, UP_TO_STAFF, address_of};
use super::visitor::{asker, by, confirm_first, current, go, is_fresh, page, slow_down, warn};
use crate::config::hosting::Hosting;
use crate::hosting::sign_ins::{self, Exchange, Exchanged, is_challenge};
use crate::hosting::wishes::Waiting;
use crate::hosting::{
    self, Change, Changed, HostedSite, LANGUAGES, LONGEST_TITLE, Phase, Room, USUALLY_WITHIN, wishes,
};
use crate::rate_limits::{self, TooMany, WRONG_SITE_CODE};
use crate::session::{self, now};
use crate::sign_in::one_line;
use crate::site_names::{self, SiteName};

pub const WISHES: &str = componentor_hosting_wire::ADDRESS;
/// Where a site asks who came with a code.
pub const SIGN_INS: &str = "/hosting/sign-ins";
pub const LONGEST_EXCHANGE: usize = 1000;

const SIGN_IN_PAGE: &str = "/sign-in";

/// Where a site begins and ends a sign-in from here. The server has the same words in its routes.
const BEGINS: &str = "/dashboard/sign-in/componentor";
const ENDS: &str = "/dashboard/sign-in/componentor/back";

/// What the page of a name says about its site.
#[derive(Debug, Serialize)]
pub struct Shown {
    /// There's none, and they may make one.
    may_make: bool,
    /// Why there's no form for that: `taken`, `kept` or `full`.
    no_room: Option<&'static str>,
    /// The sites that they have already, when they can't have more.
    others: Vec<Other>,
    title: String,
    longest_title: usize,
    site: Option<ShownSite>,
}

impl Shown {
    /// Whether the page has the form that makes a site.
    pub const fn can_make(&self) -> bool {
        self.may_make && self.no_room.is_none()
    }
}

#[derive(Debug, Serialize)]
struct Other {
    /// The ID of its name.
    id: Uuid,
    name: String,
}

#[derive(Debug, Serialize)]
pub struct ShownSite {
    phase: &'static str,
    /// The case in which we took or froze its name.
    why_held_back: Option<Uuid>,
    address: String,
    /// It ends in a moment that hasn't come yet, and can be brought back until then.
    until: Option<Timestamp>,
    /// Whether they're the one who can sign in from here.
    is_maker: bool,
    begins: String,
    may_change: bool,
    /// Whether the page should look for something new.
    is_on_its_way: bool,
    is_slow: bool,
    mark: String,
}

/// Nothing where there is no hosting, or nothing to say to this person.
pub async fn shown(person: Uuid, name: &SiteName) -> laravel::Result<Option<Shown>> {
    if !config().section::<Hosting>().is_open() {
        return Ok(None);
    }
    let site = hosting::of_name(name.id).await?;
    let may_make = site.is_none() && hosting::may_make(person) && name.may_change() && name.released_at.is_none();
    if site.is_none() && !may_make {
        return Ok(None);
    }
    let room = if may_make {
        hosting::room(person, name.account_id).await?
    } else {
        Room::Free
    };
    let (no_room, others) = match room {
        Room::Free => (None, Vec::new()),
        Room::Taken(sites) => (Some("taken"), sites),
        Room::KeptTooMany => (Some("kept"), Vec::new()),
        Room::Full => (Some("full"), Vec::new()),
    };
    let others = others.into_iter().map(|site| Other {
        id: site.site_name_id,
        name: site.name,
    });
    Ok(Some(Shown {
        may_make,
        no_room,
        others: others.collect(),
        title: title_from(&name.name),
        longest_title: LONGEST_TITLE,
        site: site.map(|site| show(&site, person, name)),
    }))
}

/// The site that a row in the overview shows.
#[derive(Debug, Serialize)]
pub struct Row {
    /// The ID of its name.
    id: Uuid,
    name: String,
    /// The organization that has it, unless it's theirs alone.
    account: Option<String>,
    site: ShownSite,
}

/// How many sites the overview shows. The page of the names leads to the rest.
const IN_THE_OVERVIEW: u64 = 20;

/// The sites of the accounts that someone belongs to, for the overview.
pub async fn rows(person: Uuid) -> laravel::Result<Vec<Row>> {
    if !config().section::<Hosting>().is_open() {
        return Ok(Vec::new());
    }
    let sites = hosting::of_person(person, IN_THE_OVERVIEW).await?;
    let rows = sites.into_iter().map(|(name, site)| Row {
        site: show(&site, person, &name),
        account: name.is_shared().then(|| name.account_name.clone()),
        id: name.id,
        name: name.name,
    });
    Ok(rows.collect())
}

/// What the pages call how a site is.
pub(super) fn phase_of(site: &HostedSite, is_held_back: bool) -> &'static str {
    match site.phase() {
        _ if is_held_back && site.wish() == Wish::Runs => "held-back",
        Phase::Starting => "starting",
        Phase::Runs => "runs",
        Phase::Stopping => "stopping",
        Phase::Stopped => "stopped",
        Phase::Deleting => "deleting",
        Phase::Deleted(_) => "deleted",
        Phase::Failed => "failed",
        Phase::Full => "full",
    }
}

fn show(site: &HostedSite, person: Uuid, name: &SiteName) -> ShownSite {
    let phase = site.phase();
    // Staff have stopped it, whatever its owner wished.
    let is_held_back = name.frozen_in.is_some() || name.released_in.is_some();
    let address = site.address();
    ShownSite {
        phase: phase_of(site, is_held_back),
        why_held_back: name.frozen_in.or(name.released_in),
        until: match phase {
            Phase::Deleted(until) => Some(until).filter(|until| *until > now()),
            _ => None,
        },
        is_maker: site.made_by == Some(person),
        begins: format!("{address}{BEGINS}"),
        address,
        may_change: name.role_allows(),
        is_on_its_way: phase.is_on_its_way() && !is_held_back,
        is_slow: phase.is_on_its_way() && now() > site.changed_at + USUALLY_WITHIN,
        mark: site.mark(),
    }
}

/// `my-bakery` becomes "My bakery", which its owner can change.
fn title_from(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

#[derive(Debug)]
#[laravel::input]
pub struct Wanted {
    title: Option<String>,
    language: Option<String>,
}

pub async fn make(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Wanted = request.parse()?;
    let title = one_line(&form.title.unwrap_or_default());
    let problem = match title.chars().count() {
        0 => Some("Please write a title for the site. You can change it later.".to_owned()),
        length if length > LONGEST_TITLE => Some(format!(
            "That title is too long. It can have {LONGEST_TITLE} characters."
        )),
        _ => None,
    };
    if let Some(problem) = problem {
        warn(&session, problem);
        return go(&address_of(id));
    }
    let language = form.language.filter(|language| LANGUAGES.contains(&language.as_str()));
    let language = language.as_deref().unwrap_or(LANGUAGES[0]);
    let made = hosting::make(asker(&person, &request), id, &title, language).await?;
    after_change(&session, id, made).await
}

pub async fn start(params: Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    change(params, session, request, Change::Start).await
}

pub async fn stop(params: Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    change(params, session, request, Change::Stop).await
}

pub async fn bring_back(params: Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    change(params, session, request, Change::BringBack).await
}

async fn change(
    Params(id): Params<Uuid>,
    session: Session,
    request: Request,
    change: Change,
) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let changed = hosting::change(asker(&person, &request), id, change).await?;
    after_change(&session, id, changed).await
}

/// What deleting means, and a button. It takes a fresh check, because everything on the site goes.
pub async fn about_deleting(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, &format!("{}/site/delete", address_of(id))).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Some(name) = site_names::find(person.id, id).await? else {
        return not_found().await;
    };
    if !name.role_allows() || !hosting::uses(id).await? {
        // That page says how it is.
        return go(&address_of(id));
    }
    page(&session, "delete-site", data! { id, name => name.name }).await
}

pub async fn delete(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, &format!("{}/site/delete", address_of(id))).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let changed = hosting::change(asker(&person, &request), id, Change::Delete).await?;
    after_change(&session, id, changed).await
}

const KEPT_TOO_MANY: &str = "We keep the sites that you have deleted for 30 days, and there’s no room for more of them. Bring one of them back, or write to post@siglar.no, and we’ll help you.";

/// How long to wait, rounded up.
fn hours(wait: Duration) -> String {
    match wait.as_secs().div_ceil(60 * 60) {
        0 | 1 => "an hour".to_owned(),
        hours => format!("{hours} hours"),
    }
}

/// The page of the name says how it is, so a change that worked needs no words.
async fn after_change(session: &Session, id: Uuid, changed: Changed) -> laravel::Result<Response> {
    match changed {
        Changed::Done | Changed::Already => {}
        Changed::NotAllowed => warn(session, NOT_ALLOWED),
        Changed::UpToStaff => warn(session, UP_TO_STAFF),
        Changed::Full => warn(
            session,
            "There’s no room for another site at the moment. We’re sorry. Your name is still yours, so please try again later.",
        ),
        Changed::HasEnough => warn(
            session,
            "You have as many sites as an account can have while we’re in alpha. If you need more, write to post@siglar.no.",
        ),
        Changed::KeptTooMany => warn(session, KEPT_TOO_MANY),
        Changed::Warned => warn(
            session,
            "This account can’t get new sites at the moment, for the same reason as it can’t reserve names. You can see why under “Site names”, or on the page of the organization.",
        ),
        Changed::ManyFromHere(TooMany { wait }) => warn(
            session,
            format!(
                "Many sites have been made from your network today, so please try again in {}. If you share it with others, such as a school or an office, write to post@siglar.no, and we’ll help you right away.",
                hours(wait)
            ),
        ),
        Changed::ManyToday(TooMany { wait }) => warn(
            session,
            format!(
                "So many new sites were made today that we have to take a break. We’re sorry. Your name is still yours, so please try again in {}.",
                hours(wait)
            ),
        ),
        Changed::NotTheirs => return not_found().await,
        Changed::TooMany(too_many) => return slow_down(session, too_many).await,
        Changed::Nobody => return go(SIGN_IN_PAGE),
    }
    go(&address_of(id))
}

#[derive(Debug)]
#[laravel::query]
pub struct Knows {
    knows: String,
}

/// Answers when the page that asks shows something old: 200 then, and 204 when nothing has changed for a while.
/// `hosting.js` asks this, and loads the page again.
pub async fn wait(
    Params(id): Params<Uuid>,
    session: Session,
    Query(Knows { knows }): Query<Knows>,
) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if site_names::find(person.id, id).await?.is_none() {
        return not_found().await;
    }
    let mut waiting = Waiting::begin();
    loop {
        let site = hosting::of_name(id).await?;
        if site.is_none_or(|site| site.mark() != knows) {
            return Ok(StatusCode::OK.into_response());
        }
        if !waiting.more().await {
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
    }
}

#[derive(Debug)]
#[laravel::query]
pub struct Asked {
    /// The hash of the secret that the site made for this sign-in.
    challenge: String,
    /// What the site knows this browser by.
    state: String,
    /// The site needs to know that it's still the same person.
    #[serde(default)]
    fresh: bool,
}

impl Asked {
    /// Both go on to other addresses, so they can only be what our own sites send.
    fn is_ours(&self) -> bool {
        let is_plain = |byte: u8| byte.is_ascii_alphanumeric();
        is_challenge(&self.challenge) && (20..=100).contains(&self.state.len()) && self.state.bytes().all(is_plain)
    }

    /// This address once more, as a value in another one.
    fn again(&self, site: Uuid) -> String {
        let fresh = if self.fresh { "%26fresh%3Dtrue" } else { "" };
        format!(
            "/account/sites/{site}/sign-in%3Fchallenge%3D{}%26state%3D{}{fresh}",
            self.challenge, self.state
        )
    }
}

/// A site sends its visitor here, and we send them back with a code if the site is theirs.
pub async fn sign_in(
    Params(id): Params<Uuid>,
    session: Session,
    Query(asked): Query<Asked>,
    request: Request,
) -> laravel::Result<Response> {
    if !asked.is_ours() {
        return not_found().await;
    }
    let Some(person) = current(&session).await? else {
        return go(&format!("{SIGN_IN_PAGE}?next={}", asked.again(id)));
    };
    // The same for a site that isn't there, so nobody learns which ones are.
    let Some(site) = sign_ins::site_for(person.id, id).await? else {
        let page = page(&session, "site-closed", data! { email => person.email }).await?;
        return Ok(page.with_status(StatusCode::NOT_FOUND));
    };
    let is_fresh = is_fresh(&session, &person).await?;
    if asked.fresh && !is_fresh {
        return confirm_first(&asked.again(id));
    }
    let proved_at = session::fresh_since(&session).filter(|_| is_fresh);
    let code = sign_ins::new_code(by(&person, &request), &site, &asked.challenge, proved_at).await?;
    go(&format!("{}{ENDS}?code={code}&state={}", site.address(), asked.state))
}

/// A site asks who came with a code. It has no session and sets no cookie, and what is wrong isn't explained.
pub async fn exchange(request: Request) -> laravel::Result<Response> {
    let body = request.content().or_abort(400)?;
    let Ok(asked) = serde_json::from_slice::<Exchange>(body.as_ref()) else {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };
    let answer = match sign_ins::exchange(&asked).await? {
        Exchanged::For(visitor) => Json(visitor).into_response(),
        Exchanged::UsedUp => StatusCode::NOT_FOUND.into_response(),
        // Counted only now, so that a good code always works, also when every site asks from one address.
        Exchanged::Unknown => match rate_limits::attempt(WRONG_SITE_CODE, request.ip()).await? {
            Ok(_) => StatusCode::NOT_FOUND.into_response(),
            Err(too_many) => {
                let wait = too_many.wait.as_secs().max(1).to_string();
                let answer = StatusCode::TOO_MANY_REQUESTS.into_response();
                answer.with_header("retry-after", &wait)
            }
        },
    };
    Ok(answer.with_header("cache-control", "no-store"))
}

/// The program that makes sites says how they are, and hears how they should be. To everyone else this address doesn't
/// exist.
pub async fn wishes(request: Request) -> laravel::Result<Response> {
    let body = request.content().or_abort(400)?;
    let keys = config().section::<Hosting>().keys();
    let proof = request.header(HEADER).unwrap_or_default();
    let Some((key, answered)) = Proof::check(&keys, proof, laravel::now().timestamp().as_second(), body.as_ref())
    else {
        return Err(laravel::abort(404));
    };
    let Ok(report) = serde_json::from_slice::<Report>(body.as_ref()) else {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };
    wishes::hear(&report).await?;
    let wishes: Wishes = wishes::after(report.knows.as_deref()).await?;
    let answer = serde_json::to_vec(&wishes)?;
    let proof = answered.prove(key, &answer);
    Ok(answer
        .with_headers([
            ("content-type", "application/json"),
            ("cache-control", "no-store"),
            (HEADER, &proof),
        ])
        .into_response())
}
