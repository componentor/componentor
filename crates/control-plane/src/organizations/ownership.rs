//! When every owner of an organization is blocked (record 0003, Decision 52 and step 9). Its other members carry on, but
//! nobody can run it. Staff start a search for an owner once, and the rest goes by itself:
//!
//! 1. All admins are asked at the same moment. They have [`TO_ANSWER`].
//! 2. If each has said no or the time is up, everyone else is asked, for as long. [`ending::look`] does that.
//! 3. If nobody wants to, staff can start its end: see [`ending`].
//!
//! The first one who says yes is an owner, and the search is over.
//!
//! **Only those who belonged to it when the search began** are asked, are waited for, and can say yes. A membership has
//! the time when it began, and a new one is never older than the search: see [`Search::joins_at`]. So nobody can come in
//! with a link and take the organization over, and nobody who comes in makes it take longer. Someone who leaves and
//! comes back is new.
//!
//! **Staff take nothing from anyone here.** The blocked owner stays an owner, and could act again if the block is
//! lifted. The new one can change that. Staff who took part in this can't become the owner, see [`Search::can_say_yes`].
//!
//! All of it is forgotten as soon as an owner can act again: see [`forget_if_over`].

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::ending::{self, End};
use super::{
    Membership, ORGANIZATION, Refused, accounts, everyone, lock_organization, lock_owned_by, lock_role, members,
};
use crate::audit::{self, Action};
use crate::bans::{self, Ban};
use crate::fair_names::{self, lock_as_staff};
use crate::people::{self, Asker};
use crate::roles::Role;
use crate::session::now;
use crate::{emails, organizations};

/// How long each group has to answer.
pub const TO_ANSWER: Duration = Duration::from_hours(14 * 24);

/// The databases store whole seconds.
const A_MOMENT: Duration = Duration::from_secs(1);

/// An organization that needs an owner, and how far staff have come.
#[derive(Debug, Clone, db::FromRow)]
pub struct Search {
    pub account_id: Uuid,
    /// Whoever on the staff began it.
    pub(super) asked_by: Uuid,
    asked_at: Timestamp,
    /// Otherwise the others are asked, and the admins no more.
    pub asks_admins: bool,
    /// When the time of those who are asked is over.
    pub until: Timestamp,
    /// When the organization is deleted. Nobody is asked then, but everyone who could be can still say yes.
    pub(super) ends_at: Option<Timestamp>,
}

const SEARCH: [&str; 6] = ["account_id", "asked_by", "asked_at", "asks_admins", "until", "ends_at"];

impl Search {
    /// The time that a membership gets which begins now. The clocks of two copies of the app can differ a little.
    #[must_use]
    pub(super) fn joins_at(&self) -> Timestamp {
        now().max(self.asked_at)
    }

    /// Those who can become the owner: they aren't one, belonged to it when the search began, aren't blocked, and had
    /// no part in this as staff.
    async fn can_say_yes<'a>(
        &self,
        everyone: &'a [Membership],
        blocks: &[Ban],
    ) -> laravel::Result<Vec<&'a Membership>> {
        let mut can = Vec::new();
        for member in everyone {
            let was_there = !member.is_owner() && member.created_at < self.asked_at;
            if was_there && !self.took_part(member.person_id, blocks) && !bans::is_blocked(member.person_id).await? {
                can.push(member);
            }
        }
        Ok(can)
    }

    /// Whether they began this as staff, blocked an owner, or said no to an owner's appeal. Whoever started the
    /// end didn't belong to the organization at that moment, so they are new if they do now.
    fn took_part(&self, person: Uuid, blocks: &[Ban]) -> bool {
        self.asked_by == person
            || blocks
                .iter()
                .any(|ban| ban.banned_by == person || ban.appeal_decided_by == Some(person))
    }

    /// Those of them who are asked now, or were when the time ran out. Also those who have said no.
    async fn asks(&self, everyone: &[Membership], blocks: &[Ban]) -> laravel::Result<Vec<Uuid>> {
        let can = self.can_say_yes(everyone, blocks).await?;
        Ok(can
            .into_iter()
            .filter(|member| (member.role == Role::Admin.as_str()) == self.asks_admins)
            .map(|member| member.person_id)
            .collect())
    }

    fn is_time_up(&self) -> bool {
        self.until <= now()
    }
}

/// The blocks of the owners.
pub(super) async fn blocks_of_owners(everyone: &[Membership]) -> laravel::Result<Vec<Ban>> {
    let mut blocks = Vec::new();
    for owner in everyone.iter().filter(|member| member.is_owner()) {
        blocks.extend(bans::of(owner.person_id).await?);
    }
    Ok(blocks)
}

/// How far a search has come, for staff.
#[derive(Debug, Clone)]
pub struct Progress {
    pub search: Search,
    /// Those who still have time to answer.
    pub waits_for: Vec<Uuid>,
    pub said_no: Vec<Uuid>,
    /// Both groups had their time or have answered, so staff can start the end.
    pub is_nobody_left: bool,
}

pub(super) async fn progress_of(search: Search, everyone: &[Membership], blocks: &[Ban]) -> laravel::Result<Progress> {
    let said_no: Vec<Uuid> = refusals()
        .use_write_connection()
        .filter(col("account_id").eq(search.account_id))
        .pluck("person_id")
        .await?;
    let mut waits_for = match search.is_time_up() || search.ends_at.is_some() {
        true => Vec::new(),
        false => search.asks(everyone, blocks).await?,
    };
    waits_for.retain(|person| !said_no.contains(person));
    Ok(Progress {
        is_nobody_left: !search.asks_admins && waits_for.is_empty(),
        search,
        waits_for,
        said_no,
    })
}

/// Where an organization stands while none of its owners can act.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// Nothing before staff have begun.
    pub progress: Option<Progress>,
    pub end: Option<End>,
    /// An appeal of an owner waits for an answer, and the organization isn't deleted before that.
    pub is_held: bool,
}

/// How it stands with this organization. Nothing if it needs no other owner.
pub async fn standing(organization: Uuid) -> laravel::Result<Option<Standing>> {
    let everyone = everyone(organization).use_write_connection().get().await?;
    if !needs_an_owner(&everyone).await? {
        return Ok(None);
    }
    let blocks = blocks_of_owners(&everyone).await?;
    let is_held = ending::is_held(&blocks);
    let Some(search) = find(organization).await? else {
        return Ok(Some(Standing {
            is_held,
            ..Standing::default()
        }));
    };
    Ok(Some(Standing {
        end: End::of(&search, is_held),
        progress: Some(progress_of(search, &everyone, &blocks).await?),
        is_held,
    }))
}

/// Whether no owner can act, and somebody else belongs to it. An organization that only blocked owners have holds
/// nobody back (Decision 52), so there's nothing to do about it.
pub(super) async fn needs_an_owner(everyone: &[Membership]) -> laravel::Result<bool> {
    let has_owner = super::is_any_owner_left(everyone, Uuid::nil()).await?;
    Ok(!has_owner && everyone.iter().any(|member| !member.is_owner()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Done,
    /// Another member of staff was a moment faster, or it's further than that. Nothing starts over.
    Already,
    /// An owner can act, so it's theirs to decide. Or only owners belong to it.
    NotNeeded,
    /// They must look for appeals by email first, and say so.
    MustLook,
    /// The one who asks isn't staff any more, was signed out, or belongs to the organization.
    NotAllowed,
}

/// Begin the search. `has_looked` says that they looked for an appeal by email from a blocked owner, which we know nothing
/// of here. Whoever calls this must have asked for a fresh check.
pub async fn ask(staff: Asker, organization: Uuid, has_looked: bool) -> laravel::Result<Asked> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, organization).await?.is_none() || !lock_organization(organization).await? {
            return Ok(Asked::NotAllowed);
        }
        let everyone = organizations::everyone_in(organization).await?;
        if !needs_an_owner(&everyone).await? {
            return Ok(Asked::NotNeeded);
        }
        if lock(organization).await?.is_some() {
            return Ok(Asked::Already);
        }
        if !has_looked {
            return Ok(Asked::MustLook);
        }
        // Someone may have joined in this very second, and was there too.
        let last = everyone.iter().map(|member| member.created_at + A_MOMENT).max();
        let mut search = Search {
            account_id: organization,
            asked_by: staff.by.person,
            asked_at: last.map_or_else(now, |last| last.max(now())),
            asks_admins: true,
            until: now() + TO_ANSWER,
            ends_at: None,
        };
        let blocks = blocks_of_owners(&everyone).await?;
        let mut asked = search.asks(&everyone, &blocks).await?;
        if asked.is_empty() {
            search.asks_admins = false;
            asked = search.asks(&everyone, &blocks).await?;
        }
        searches()
            .insert(values! {
                account_id: organization, asked_by: search.asked_by, asked_at: search.asked_at,
                asks_admins: search.asks_admins, until: search.until,
            })
            .await?;
        audit::record(staff.by, Action::OwnershipOffered, Some(organization), None).await?;
        emails::ask_for_an_owner(organization, &asked).await?;
        Ok(Asked::Done)
    })
    .await
}

/// The admins had their turn, so ask everyone else. Needs the lock on the organization.
pub(super) async fn ask_the_others(mut search: Search, everyone: &[Membership], blocks: &[Ban]) -> laravel::Result<()> {
    search.asks_admins = false;
    one(search.account_id)
        .update(values! { asks_admins: false, until: now() + TO_ANSWER })
        .await?;
    let asked = search.asks(everyone, blocks).await?;
    emails::ask_for_an_owner(search.account_id, &asked).await
}

/// Staff changed their mind: nobody is asked any more, and the organization stays. If they begin again, it's from the
/// beginning. Says whether there was a search, or `None` as in [`Asked::NotAllowed`].
pub async fn stop(staff: Asker, organization: Uuid) -> laravel::Result<Option<bool>> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, organization).await?.is_none() {
            return Ok(None);
        }
        let Some(search) = lock(organization).await? else {
            return Ok(Some(false));
        };
        forget(organization).await?;
        let action = match search.ends_at {
            Some(_) => Action::OrganizationEndCalledOff,
            None => Action::OwnershipOfferTakenBack,
        };
        audit::record(staff.by, action, Some(organization), None).await?;
        Ok(Some(true))
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    /// They are an owner now.
    Accepted,
    Declined,
    /// Nobody asks them: it's too late, they have said no, or an owner can act again.
    Over,
    /// They joined after the search began, or had a part in it as staff.
    CannotBe,
    Refused(Refused),
}

/// A member says whether they want to be an owner. While the organization is about to be deleted, everyone who could
/// have been asked may say yes, also after a no. Whoever calls this must have asked for a fresh check (Decision 44).
pub async fn answer(asker: Asker, organization: Uuid, agrees: bool) -> laravel::Result<Answered> {
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        let role = match lock_role(asker, organization).await? {
            Ok(role) => role,
            Err(refused) => return Ok(Answered::Refused(refused)),
        };
        // They have lost their organizations for now (Decision 52), and would be one more owner who can't act.
        if bans::is_blocked(person).await? {
            return Ok(Answered::Refused(Refused::NotTheirs));
        }
        let everyone = organizations::everyone_in(organization).await?;
        let Some(search) = lock(organization).await? else {
            return Ok(Answered::Over);
        };
        if role == Role::Owner || !needs_an_owner(&everyone).await? {
            return Ok(Answered::Over);
        }
        let blocks = blocks_of_owners(&everyone).await?;
        let can = search.can_say_yes(&everyone, &blocks).await?;
        if !can.iter().any(|member| member.person_id == person) {
            return Ok(Answered::CannotBe);
        }
        let ends = search.ends_at.is_some();
        let is_asked = progress_of(search, &everyone, &blocks)
            .await?
            .waits_for
            .contains(&person);
        if !is_asked && !(ends && agrees) {
            return Ok(Answered::Over);
        }
        if !agrees {
            refusals()
                .insert(values! { account_id: organization, person_id: person })
                .await?;
            audit::record(asker.by, Action::OwnershipDeclined, Some(organization), None).await?;
            return Ok(Answered::Declined);
        }
        // First, so that the log has what follows from it after it.
        audit::record(asker.by, Action::OwnershipAccepted, Some(organization), None).await?;
        members::change_role(organization, person, Role::Owner).await?;
        Ok(Answered::Accepted)
    })
    .await
}

/// What a search means for one member.
#[derive(Debug, Clone)]
pub struct Mine {
    pub account_id: Uuid,
    /// When the search began.
    pub asked_at: Timestamp,
    /// They are asked, and have until then to answer.
    pub asked_until: Option<Timestamp>,
    pub said_no: bool,
    pub end: Option<End>,
    /// They would be the owner if they said yes now.
    pub can_say_yes: bool,
}

/// The searches in the organizations that someone belongs to.
pub async fn of_member(person: Uuid) -> laravel::Result<Vec<Mine>> {
    let theirs = db::table("memberships")
        .select(["account_id"])
        .filter(col("person_id").eq(person));
    let searches: Vec<Search> = searches()
        .use_write_connection()
        .select(SEARCH)
        .filter(col("account_id").is_in(theirs))
        .get()
        .await?;
    let mut all = Vec::new();
    for search in searches {
        let everyone = everyone(search.account_id).use_write_connection().get().await?;
        let blocks = blocks_of_owners(&everyone).await?;
        let end = End::of(&search, ending::is_held(&blocks));
        let can = search.can_say_yes(&everyone, &blocks).await?;
        let can = can.iter().any(|member| member.person_id == person);
        let progress = progress_of(search, &everyone, &blocks).await?;
        let asked_until = progress.waits_for.contains(&person).then_some(progress.search.until);
        all.push(Mine {
            account_id: progress.search.account_id,
            asked_at: progress.search.asked_at,
            said_no: progress.said_no.contains(&person),
            can_say_yes: asked_until.is_some() || end.is_some() && can,
            asked_until,
            end,
        });
    }
    Ok(all)
}

/// The same for one organization.
pub async fn for_member(organization: Uuid, person: Uuid) -> laravel::Result<Option<Mine>> {
    let all = of_member(person).await?;
    Ok(all.into_iter().find(|mine| mine.account_id == organization))
}

/// An organization that nobody can run.
#[derive(Debug, Clone, db::FromRow)]
pub struct WithoutOwner {
    pub id: Uuid,
    pub name: String,
}

/// The organizations whose owners are all blocked while somebody else belongs to them, by age. Without those of the
/// member of staff who asks.
pub async fn without_owner(staff: Uuid) -> laravel::Result<Vec<WithoutOwner>> {
    let blocked = db::table("bans")
        .select(["person_id"])
        .filter(col("lifted_at").is_null() & col("account_deleted_at").is_null());
    let of = || db::table("memberships").select(["account_id"]);
    let with_others = of().filter(col("role").ne(people::OWNER));
    let with_an_owner = of().filter(col("role").eq(people::OWNER) & col("person_id").is_not_in(blocked));
    let own = of().filter(col("person_id").eq(staff));
    accounts()
        .use_write_connection()
        .select(["id", "name"])
        .filter(col("kind").eq(ORGANIZATION))
        .filter(col("id").is_in(with_others) & col("id").is_not_in(with_an_owner) & col("id").is_not_in(own))
        .order_by(col("id"))
        .limit(fair_names::cases::SHOWN)
        .get()
        .await
}

/// Someone's block was lifted, so the organizations that they own have an owner again. Needs the person's lock.
pub(crate) async fn owner_is_back(person: Uuid) -> laravel::Result<()> {
    for organization in lock_owned_by(person).await? {
        forget_if_over(organization).await?;
    }
    Ok(())
}

/// If the organization needs no other owner, forget the search, and let it stay. Says whether that is so. Needs the
/// lock on it, and must follow everything that can give it an owner who can act.
pub(super) async fn forget_if_over(organization: Uuid) -> laravel::Result<bool> {
    if needs_an_owner(&organizations::everyone_in(organization).await?).await? {
        return Ok(false);
    }
    if let Some(search) = lock(organization).await? {
        forget(organization).await?;
        if search.ends_at.is_some() {
            audit::record_by_app_about(search.asked_by, Action::OrganizationEndDropped, organization).await?;
        }
    }
    Ok(true)
}

/// They have another role now, or none, so their no doesn't matter any more.
pub(super) async fn forget_for(organization: Uuid, person: Uuid) -> laravel::Result<()> {
    refusals()
        .filter(col("account_id").eq(organization) & col("person_id").eq(person))
        .delete()
        .await?;
    Ok(())
}

/// Everyone can say yes again, so nobody needs to know who said no.
pub(super) async fn forget_refusals(organization: Uuid) -> laravel::Result<()> {
    refusals().filter(col("account_id").eq(organization)).delete().await?;
    Ok(())
}

pub(super) async fn forget(organization: Uuid) -> laravel::Result<()> {
    forget_refusals(organization).await?;
    one(organization).delete().await?;
    Ok(())
}

pub(super) async fn organization_deleted(organization: Uuid) -> laravel::Result<()> {
    old_offers().filter(col("account_id").eq(organization)).delete().await?;
    forget(organization).await
}

pub(super) async fn person_deleted(person: Uuid) -> laravel::Result<()> {
    old_offers().filter(col("person_id").eq(person)).delete().await?;
    refusals().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

pub(super) async fn find(organization: Uuid) -> laravel::Result<Option<Search>> {
    one(organization).use_write_connection().select(SEARCH).first().await
}

/// The search for a decision. Needs the lock on the organization.
pub(super) async fn lock(organization: Uuid) -> laravel::Result<Option<Search>> {
    one(organization).select(SEARCH).lock_for_update().first().await
}

pub(super) fn one(organization: Uuid) -> Builder {
    searches().filter(col("account_id").eq(organization))
}

pub(super) fn searches() -> Builder {
    db::table("owner_searches")
}

fn refusals() -> Builder {
    db::table("owner_refusals")
}

/// Whom the version before this one asked. Nothing here reads or fills it, but what is deleted leaves nothing behind. The
/// release that removes the table removes this too.
fn old_offers() -> Builder {
    db::table("ownership_offers")
}
