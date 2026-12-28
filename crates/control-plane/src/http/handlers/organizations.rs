//! Organizations, as their members see them (record 0003, Decisions 13, 14, 30, 45 and 52). One that someone doesn't
//! belong to is like one that doesn't exist.

use laravel::config::config;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::invitations;
use super::pages::not_found;
use super::second_step::trusted;
use super::site_names::shown;
use super::visitor::{asker, confirm_first, current, go, is_fresh, page, say, say_with, slow_down, warn};
use crate::appeals::Decides;
use crate::fair_names;
use crate::hosting;
use crate::organizations::ending::End;
use crate::organizations::invitations::Made;
use crate::organizations::members::{self, Changed};
use crate::organizations::ownership::{self, Answered};
use crate::organizations::stops::{self, Appealed};
use crate::organizations::{self, Created, Organization, Refused, Renamed, RuleSet, Unusable};
use crate::people::Person;
use crate::roles::Role;
use crate::sign_in::LONGEST_NAME;
use crate::words::{LONGEST_APPEAL, words};
use crate::{second_step, site_names};

const SIGN_IN_PAGE: &str = "/sign-in";
pub const ORGANIZATIONS: &str = "/account/organizations";
pub const NEW: &str = "/account/organizations/new";

/// How many site names the page shows. The rest are among all names.
const NEWEST_NAMES: u64 = 10;

const NOT_ALLOWED: &str = "Your role in this organization doesn’t allow that. Nothing has changed.";
const LAST_OWNER: &str =
    "An organization always has an owner who can act for it. Make someone else an owner first. Nothing has changed.";

pub fn address_of(id: Uuid) -> String {
    format!("{ORGANIZATIONS}/{id}")
}

fn member_page(id: Uuid, person: Uuid) -> String {
    format!("{}/members/{person}", address_of(id))
}

/// An organization in a list.
#[derive(Debug, Clone, Serialize)]
pub struct Mine {
    id: Uuid,
    name: String,
    role: Option<&'static str>,
    is_open: bool,
    /// They are asked to be an owner.
    asks_you: bool,
    /// It will be deleted, because nobody wants to be its owner.
    end: Option<End>,
    can_say_yes: bool,
}

impl Mine {
    /// It asks them something, will be gone, or can't be opened before they do something.
    pub const fn needs_them(&self) -> bool {
        self.asks_you || self.end.is_some() || !self.is_open
    }
}

pub async fn of(person: Uuid) -> laravel::Result<Vec<Mine>> {
    let searches = ownership::of_member(person).await?;
    Ok(organizations::of(person)
        .await?
        .into_iter()
        .map(|organization| {
            let search = searches.iter().find(|search| search.account_id == organization.id);
            Mine {
                id: organization.id,
                name: organization.name,
                role: organization.role.map(Role::as_str),
                is_open: organization.is_open,
                asks_you: search.is_some_and(|search| search.asked_until.is_some()),
                end: search.and_then(|search| search.end),
                can_say_yes: search.is_some_and(|search| search.can_say_yes),
            }
        })
        .collect())
}

/// Who is signed in and the organization that they ask about, if they can open it. Otherwise what they get instead:
/// one that needs two-factor sign-in has a page that says so.
async fn open(session: &Session, id: Uuid) -> laravel::Result<Result<(Person, Organization), Response>> {
    let Some(person) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    open_for(session, person, id).await
}

async fn open_for(
    session: &Session,
    person: Person,
    id: Uuid,
) -> laravel::Result<Result<(Person, Organization), Response>> {
    let Some(organization) = organizations::find(person.id, id).await? else {
        return Ok(Err(not_found().await?));
    };
    if !organization.is_open {
        let search = ownership::for_member(id, person.id).await?;
        let data = data! {
            id, name => organization.name, asked_until => search.as_ref().and_then(|search| search.asked_until),
            end => search.as_ref().and_then(|search| search.end),
            can_say_yes => search.is_some_and(|search| search.can_say_yes),
        };
        return Ok(Err(page(session, "organization-locked", data).await?));
    }
    Ok(Ok((person, organization)))
}

/// The same after a fresh check, for an owner.
async fn owned(session: &Session, id: Uuid, next: &str) -> laravel::Result<Result<(Person, Organization), Response>> {
    let person = match trusted(session, next).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(Err(elsewhere)),
    };
    Ok(match open_for(session, person, id).await? {
        Ok((_, organization)) if !organization.role.is_some_and(Role::may_run_it) => {
            warn(session, NOT_ALLOWED);
            Err(go(&address_of(id))?)
        }
        opened => opened,
    })
}

async fn refused(session: &Session, id: Uuid, why: Refused) -> laravel::Result<Response> {
    match why {
        Refused::Nobody => go(SIGN_IN_PAGE),
        // The page is "not found" for whoever isn't a member any more.
        Refused::NotTheirs => go(&address_of(id)),
        Refused::NotAllowed => {
            warn(session, NOT_ALLOWED);
            go(&address_of(id))
        }
    }
}

/// All that someone belongs to.
pub async fn list(session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    page(
        &session,
        "organizations",
        data! { organizations => of(person.id).await? },
    )
    .await
}

// The organization itself.

pub async fn new(session: Session) -> laravel::Result<Response> {
    if current(&session).await?.is_none() {
        return go(SIGN_IN_PAGE);
    }
    page(&session, "organization-new", data! { longest => LONGEST_NAME }).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Name {
    name: Option<String>,
}

fn explain(why: Unusable) -> String {
    match why {
        Unusable::Empty => "Please write a name. Nothing has changed.".to_owned(),
        Unusable::TooLong => {
            format!("That’s too long. A name can have at most {LONGEST_NAME} characters. Nothing has changed.")
        }
    }
}

pub async fn create(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Name = request.parse()?;
    let name = form.name.unwrap_or_default();
    match organizations::create(asker(&person, &request), &name).await? {
        Created::Done(id) => {
            say(&session, "Your organization is ready. Now you can invite others.");
            go(&address_of(id))
        }
        Created::Unusable(why) => {
            warn(&session, explain(why));
            go(NEW)
        }
        Created::TooMany(too_many) => slow_down(&session, too_many).await,
        Created::Nobody => go(SIGN_IN_PAGE),
    }
}

pub async fn show(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Member {
        id: Uuid,
        name: String,
        /// Only for those who can invite and remove people.
        email: Option<String>,
        role: String,
        joined_at: Timestamp,
        is_you: bool,
        may_change: bool,
        /// The organization needs two-factor sign-in, and they have none. Only for the same people.
        is_shut_out: bool,
    }
    #[derive(Serialize)]
    struct Invited {
        id: Uuid,
        role: String,
        expires_at: Timestamp,
        used_by: Option<String>,
        may_cancel: bool,
        works: bool,
    }

    let (person, organization) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let role = organization.role;
    let may_invite = role.is_some_and(|role| role.may_invite_and_remove(Role::Member));
    let may_run_it = role.is_some_and(Role::may_run_it);
    // A role that this version doesn't know may be anything, so only an owner can change it.
    let may_touch = |theirs: &str| {
        let theirs = Role::from_stored(theirs).unwrap_or(Role::Owner);
        role.is_some_and(|role| role.may_invite_and_remove(theirs))
    };

    let everyone = members::list(id).await?;
    let name_of = |id: Uuid| {
        let member = everyone.iter().find(|member| member.person_id == id);
        member.map(|member| member.name.clone())
    };
    let mut invited = Vec::new();
    if may_invite {
        for invitation in organizations::invitations::list(id).await? {
            let is_used = invitation.used_at.is_some();
            invited.push(Invited {
                id: invitation.id,
                expires_at: invitation.expires_at,
                used_by: invitation
                    .used_by
                    .map(|id| name_of(id).unwrap_or_else(|| "someone who has left".to_owned())),
                may_cancel: !is_used && may_touch(&invitation.role),
                works: is_used || organizations::invitations::works(&invitation).await?,
                role: invitation.role,
            });
        }
    }
    let mut members = Vec::new();
    for member in everyone {
        let is_you = member.person_id == person.id;
        let may_change = if is_you { may_run_it } else { may_touch(&member.role) };
        members.push(Member {
            is_shut_out: may_invite
                && organization.two_factor_since.is_some()
                && !second_step::is_on(member.person_id).await?,
            id: member.person_id,
            name: member.name,
            email: may_invite.then_some(member.email),
            role: member.role,
            joined_at: member.created_at,
            is_you,
            may_change,
        });
    }
    let (names, names_count) = site_names::newest_of(person.id, id, NEWEST_NAMES).await?;
    let may_change_names = role.is_some_and(Role::may_change_names);
    let stop = match may_change_names {
        true => stops::of(id).await?.into_iter().next(),
        false => None,
    };
    let search = ownership::for_member(id, person.id).await?;
    let data = data! {
        id, name => organization.name, role => role.map(Role::as_str), created_at => organization.created_at,
        needs_two_factor => organization.two_factor_since.is_some(),
        members, invited, names => shown(names), names_count, may_invite, may_run_it, may_change_names,
        is_stopped => stop.as_ref().is_some_and(|stop| stop.lifted_at.is_none()),
        was_stopped => stop.as_ref().is_some_and(|stop| stop.lifted_at.is_some()),
        no_new_names_until => fair_names::no_new_names_until(id).await?,
        roles => given_by(role),
        asked_until => search.as_ref().and_then(|search| search.asked_until),
        end => search.as_ref().and_then(|search| search.end),
        can_say_yes => search.is_some_and(|search| search.can_say_yes),
        longest => LONGEST_NAME,
    };
    page(&session, "organization", data).await
}

/// The roles that someone with this role can invite people to.
fn given_by(role: Option<Role>) -> Vec<&'static str> {
    let given = Role::ALL.into_iter();
    given
        .filter(|given| role.is_some_and(|role| role.may_invite_and_remove(*given)))
        .map(Role::as_str)
        .collect()
}

pub async fn rename(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Name = request.parse()?;
    let name = form.name.unwrap_or_default();
    match organizations::rename(asker(&person, &request), id, &name).await? {
        Renamed::Done => say(&session, "The organization has a new name."),
        Renamed::Same => {}
        Renamed::Unusable(why) => warn(&session, explain(why)),
        Renamed::TooMany(too_many) => return slow_down(&session, too_many).await,
        Renamed::Refused(why) => return refused(&session, id, why).await,
    }
    go(&address_of(id))
}

fn two_factor_page(id: Uuid) -> String {
    format!("{}/two-factor", address_of(id))
}

pub async fn about_two_factor(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let (person, organization) = match owned(&session, id, &two_factor_page(id)).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let mut without = 0;
    for member in members::list(id).await? {
        without += usize::from(!second_step::is_on(member.person_id).await?);
    }
    let data = data! {
        id, name => organization.name, is_on => organization.two_factor_since.is_some(), without,
        has_own => second_step::is_on(person.id).await?,
    };
    page(&session, "organization-two-factor", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Rule {
    /// How it should be. So pressing twice doesn't undo it.
    on: bool,
}

pub async fn demand_two_factor(
    Params(id): Params<Uuid>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let person = match trusted(&session, &two_factor_page(id)).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Rule = request.parse()?;
    match organizations::demand_two_factor(asker(&person, &request), id, form.on).await? {
        RuleSet::Done if form.on => say(
            &session,
            "Members now need two-factor sign-in. Those without it can’t open the organization until they set it up. We don’t email them, so tell them yourself.",
        ),
        RuleSet::Done => say(&session, "Members don’t need two-factor sign-in any more."),
        RuleSet::Already => {}
        RuleSet::NeedsOwn => {
            warn(
                &session,
                "Turn on two-factor sign-in for your own account first. Nothing has changed.",
            );
            return go(&two_factor_page(id));
        }
        RuleSet::Refused(why) => return refused(&session, id, why).await,
    }
    go(&address_of(id))
}

fn delete_page(id: Uuid) -> String {
    format!("{}/delete", address_of(id))
}

pub async fn about_deleting(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let (person, organization) = match owned(&session, id, &delete_page(id)).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let data = data! {
        id, name => organization.name, others => members::list(id).await?.len() - 1,
        names_count => site_names::newest_of(person.id, id, 1).await?.1, sites => hosting::of_accounts(&[id]).await?,
    };
    page(&session, "organization-delete", data).await
}

pub async fn delete(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, &delete_page(id)).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match organizations::delete(asker(&person, &request), id).await? {
        Ok(()) => {
            say(&session, "The organization is deleted.");
            go(ORGANIZATIONS)
        }
        Err(why) => refused(&session, id, why).await,
    }
}

// Its members.

/// One member, with what the one who asks can change.
pub async fn member(Params((id, who)): Params<(Uuid, Uuid)>, session: Session) -> laravel::Result<Response> {
    let (person, organization) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let everyone = members::list(id).await?;
    let Some(member) = everyone.into_iter().find(|member| member.person_id == who) else {
        return not_found().await;
    };
    let theirs = Role::from_stored(&member.role).unwrap_or(Role::Owner);
    let role = organization.role;
    let (may_run_it, is_you) = (role.is_some_and(Role::may_run_it), who == person.id);
    let may_remove = !is_you && role.is_some_and(|role| role.may_invite_and_remove(theirs));
    if !may_run_it && !may_remove {
        warn(&session, NOT_ALLOWED);
        return go(&address_of(id));
    }
    let data = data! {
        organization => id, organization_name => organization.name, id => who, name => member.name,
        email => member.email, role => member.role, joined_at => member.created_at, is_you, may_remove, may_run_it,
        roles => Role::ALL.map(Role::as_str),
    };
    page(&session, "organization-member", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Given {
    role: Option<String>,
}

impl Given {
    fn role(&self) -> Option<Role> {
        self.role.as_deref().and_then(Role::from_stored)
    }
}

const NO_ROLE: &str = "Please choose a role. Nothing has changed.";

pub async fn set_role(
    Params((id, who)): Params<(Uuid, Uuid)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let back = member_page(id, who);
    let (person, _) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let form: Given = request.parse()?;
    let Some(role) = form.role() else {
        warn(&session, NO_ROLE);
        return go(&back);
    };
    let fresh = is_fresh(&session, &person).await?;
    let changed = members::set_role(asker(&person, &request), id, who, role, fresh).await?;
    after_change(&session, (id, who), changed, "The role is changed.").await
}

pub async fn remove(
    Params((id, who)): Params<(Uuid, Uuid)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let (person, _) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let fresh = is_fresh(&session, &person).await?;
    let changed = members::remove(asker(&person, &request), id, who, fresh).await?;
    after_change(
        &session,
        (id, who),
        changed,
        "That person isn’t a member any more. We don’t email them about it.",
    )
    .await
}

async fn after_change(
    session: &Session,
    (id, who): (Uuid, Uuid),
    changed: Changed,
    done: &str,
) -> laravel::Result<Response> {
    match changed {
        Changed::NeedsFreshCheck => return confirm_first(&member_page(id, who)),
        Changed::Done => say(session, done),
        Changed::Same => {}
        Changed::LastOwner => warn(session, LAST_OWNER),
        Changed::NoSuchMember => warn(session, "That person isn’t a member any more. Nothing has changed."),
        Changed::Refused(why) => return refused(session, id, why).await,
    }
    go(&address_of(id))
}

/// Also for someone who can't open it.
pub async fn about_leaving(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let Some(organization) = organizations::find(person.id, id).await? else {
        return not_found().await;
    };
    let is_needed = organizations::that_need(person.id)
        .await?
        .iter()
        .any(|needs| needs.id == id);
    let data = data! {
        id, name => organization.name, is_needed, is_open => organization.is_open,
        may_run_it => organization.role.is_some_and(Role::may_run_it),
    };
    page(&session, "organization-leave", data).await
}

pub async fn leave(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let page = format!("{}/leave", address_of(id));
    let fresh = is_fresh(&session, &person).await?;
    match members::leave(asker(&person, &request), id, fresh).await? {
        Changed::NeedsFreshCheck => confirm_first(&page),
        Changed::Done => {
            say(&session, "You’ve left the organization.");
            go(ORGANIZATIONS)
        }
        // That page says so.
        Changed::LastOwner => go(&page),
        Changed::Refused(Refused::Nobody) => go(SIGN_IN_PAGE),
        _ => not_found().await,
    }
}

// Invitations.

/// The link is on the page that answers, and never again.
pub async fn invite(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let (person, organization) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let form: Given = request.parse()?;
    let Some(role) = form.role() else {
        warn(&session, NO_ROLE);
        return go(&address_of(id));
    };
    if role == Role::Owner
        && let Err(elsewhere) = trusted(&session, &address_of(id)).await?
    {
        return Ok(elsewhere);
    }
    let made = organizations::invitations::make(asker(&person, &request), id, role).await?;
    let code = match made {
        Made::Done { code, .. } => code,
        Made::TooMany(too_many) => return slow_down(&session, too_many).await,
        Made::Closed => {
            warn(
                &session,
                "Nobody can join an organization that is about to be deleted. No link was made.",
            );
            return go(&address_of(id));
        }
        Made::Refused(why) => return refused(&session, id, why).await,
    };
    let site = config().app.url.trim_end_matches('/').to_owned();
    let data = data! {
        id, name => organization.name, role => role.as_str(), link => format!("{site}{}#{code}", invitations::PAGE),
        needs_two_factor => organization.two_factor_since.is_some(),
        until => crate::session::now() + organizations::invitations::LASTS,
    };
    page(&session, "invitation-made", data).await
}

pub async fn cancel_invitation(
    Params((id, invitation)): Params<(Uuid, Uuid)>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    match organizations::invitations::cancel(asker(&person, &request), id, invitation).await? {
        Ok(true) => say(
            &session,
            "The invitation is cancelled, and its link doesn’t work any more.",
        ),
        Ok(false) => warn(
            &session,
            "That invitation was over already: someone used it, or its time was up.",
        ),
        Err(why) => return refused(&session, id, why).await,
    }
    go(&address_of(id))
}

// What staff decided.

fn ownership_page(id: Uuid) -> String {
    format!("{}/ownership", address_of(id))
}

/// They are asked whether they want to be an owner, or could still be one before the organization is deleted.
pub async fn about_ownership(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, &ownership_page(id)).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let (person, organization) = match open_for(&session, person, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let search = ownership::for_member(id, person.id).await?;
    let Some(search) = search.filter(|search| search.can_say_yes) else {
        return go(&address_of(id));
    };
    let data = data! { id, name => organization.name, until => search.asked_until, end => search.end };
    page(&session, "organization-ownership", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Agrees {
    agrees: bool,
}

pub async fn answer_ownership(
    Params(id): Params<Uuid>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let person = match trusted(&session, &ownership_page(id)).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Agrees = request.parse()?;
    match ownership::answer(asker(&person, &request), id, form.agrees).await? {
        Answered::Accepted => say(&session, "You’re an owner of this organization now."),
        Answered::Declined => say(&session, "Thank you for the answer. Your role is the same as before."),
        Answered::Over => warn(&session, "Nobody asks you that any more. Nothing has changed."),
        Answered::CannotBe => warn(
            &session,
            "You can’t become the owner this way, for example because you joined after we began to ask. Nothing has changed.",
        ),
        Answered::Refused(why) => return refused(&session, id, why).await,
    }
    go(&address_of(id))
}

fn stop_page(id: Uuid) -> String {
    format!("{}/stop", address_of(id))
}

/// Why the organization can't reserve names, and the appeal. After it was lifted, that and why.
pub async fn stop(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let (_, organization) = match open(&session, id).await? {
        Ok(opened) => opened,
        Err(instead) => return Ok(instead),
    };
    let may_see = organization.role.is_some_and(Role::may_change_names);
    let Some(stop) = stops::of(id).await?.into_iter().next().filter(|_| may_see) else {
        return go(&address_of(id));
    };
    let can_appeal = stop.appealed_at.is_none() && stop.lifted_at.is_none();
    let data = data! {
        id, name => organization.name, longest => LONGEST_APPEAL, can_appeal,
        nobody_else => can_appeal && stops::who_decides(&stop).await? == Decides::TheSamePerson,
        by_the_same => stop.appeal_decided_by == Some(stop.stopped_by),
        due => stop.answer_due(), since => stop.stopped_at, reason => stop.reason, appeal => stop.appeal,
        appealed_at => stop.appealed_at, answer => stop.appeal_answer, answered_at => stop.appeal_decided_at,
        lifted_at => stop.lifted_at, lift_reason => stop.lift_reason,
    };
    page(&session, "organization-stop", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Text {
    text: Option<String>,
}

pub async fn appeal(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Text = request.parse()?;
    let text = match words(form.text.as_deref().unwrap_or_default(), LONGEST_APPEAL) {
        Ok(text) => text,
        Err(crate::words::Unusable::Empty) => {
            warn(
                &session,
                "Please write why we should change what we decided. Nothing was sent.",
            );
            return go(&stop_page(id));
        }
        Err(crate::words::Unusable::TooLong) => {
            warn(
                &session,
                format!("That’s too long. It can have at most {LONGEST_APPEAL} characters. Nothing was sent."),
            );
            return go(&stop_page(id));
        }
    };
    match stops::appeal(asker(&person, &request), id, &text).await? {
        Appealed::Done => say(&session, "We’ve got your appeal. The answer comes on this page."),
        Appealed::Already => warn(
            &session,
            "Someone in your organization has sent an appeal already. This one wasn’t sent.",
        ),
        Appealed::Over => say_with(
            &session,
            "We’ve let the organization reserve names again, so your appeal wasn’t needed.",
            "Reserve a name",
            &format!("/account/names/new?account={id}"),
        ),
        Appealed::Refused(why) => return refused(&session, id, why).await,
    }
    go(&stop_page(id))
}
