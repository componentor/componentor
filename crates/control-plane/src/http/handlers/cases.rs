//! What the owner of an account sees of a warning about site names, and of what we decided (record 0003, Decision
//! 51). A case of someone else's account is like one that doesn't exist.

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::pages::not_found;
use super::visitor::{asker, current, go, page_with, say, warn};
use crate::appeals::Decides;
use crate::fair_names::cases::{self, Case, CaseName, Outcome, Written};
use crate::organizations;
use crate::people::Person;
use crate::site_names::by_staff;
use crate::words::{LONGEST_APPEAL, Unusable, words};

const SIGN_IN_PAGE: &str = "/sign-in";

/// How many names the notice shows. The page about the warning has them all.
const IN_THE_NOTICE: usize = 5;

/// An open warning, as its notice and its page show it.
#[derive(Debug, Serialize)]
pub struct Warning {
    id: Uuid,
    /// The name of the organization that has the names. Nothing for the person's own account.
    organization: Option<String>,
    /// The first ones.
    names: Vec<String>,
    names_count: usize,
    reason: Option<String>,
    /// Somebody complained. Otherwise it's about how many names there are, or how they were reserved.
    after_complaint: bool,
    /// Nothing until the 14 days start.
    last_day: Option<Timestamp>,
    is_over: bool,
    answer: Option<String>,
    answered_at: Option<Timestamp>,
    longest: usize,
}

impl Warning {
    fn new(case: Case, names: &[CaseName], organization: Option<String>) -> Self {
        Self {
            organization,
            id: case.id,
            names: names.iter().take(IN_THE_NOTICE).map(|name| name.name.clone()).collect(),
            names_count: names.len(),
            after_complaint: case.complaint_id.is_some(),
            last_day: case.last_day(),
            is_over: case.had_time(),
            reason: case.reason,
            answer: case.answer,
            answered_at: case.answered_at,
            longest: LONGEST_APPEAL,
        }
    }
}

/// The warnings that every page of this person begins with. It counts as seen from here on.
pub async fn warnings_for(person: Uuid) -> laravel::Result<Vec<Warning>> {
    let mut warnings = Vec::new();
    for case in cases::show_to(person).await? {
        let names = cases::names_of(case.id).await?;
        let organization = organization(case.account_id).await?;
        warnings.push(Warning::new(case, &names, organization));
    }
    Ok(warnings)
}

async fn organization(account: Uuid) -> laravel::Result<Option<String>> {
    let details = organizations::for_staff(account).await?;
    Ok(details.map(|details| details.name))
}

/// What we decided about someone's names, with a page for each.
#[derive(Debug, Serialize)]
pub struct Decision {
    id: Uuid,
    /// As in [`Warning`].
    organization: Option<String>,
    pub at: Option<Timestamp>,
    /// Some name is still released or frozen because of it.
    stands: bool,
    pub waits_for_us: bool,
}

pub async fn decisions_for(person: Uuid) -> laravel::Result<Vec<Decision>> {
    let mut decisions = Vec::new();
    for case in cases::decided_for(person).await? {
        let names = cases::names_of(case.id).await?;
        decisions.push(Decision {
            id: case.id,
            organization: organization(case.account_id).await?,
            at: case.decided_at,
            stands: names.iter().any(CaseName::is_taken),
            waits_for_us: case.answer_due().is_some(),
        });
    }
    Ok(decisions)
}

fn address_of(id: Uuid) -> String {
    format!("/account/cases/{id}")
}

pub async fn show(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    // The page says all that the notice says, so only the others are above it.
    let mut warnings = warnings_for(person.id).await?;
    warnings.retain(|warning| warning.id != id);
    let Some(case) = cases::find_for(person.id, id).await? else {
        return not_found().await;
    };
    let names = cases::names_of(id).await?;
    let can_appeal = case.appealed_at.is_none() && names.iter().any(CaseName::is_taken);
    let released = by_staff::released_in(case.account_id, id).await?;
    let organization = organization(case.account_id).await?;
    let data = data! {
        names,
        free_from => released.map(|released| released.free_from),
        waits => released.is_some_and(|released| released.waits),
        is_decided => case.decided_at.is_some(),
        decided_at => case.decided_at,
        decision_reason => case.decision_reason.clone(),
        warned_at => case.warned_at,
        appeal => case.appeal.clone(),
        appealed_at => case.appealed_at,
        due => case.answer_due(),
        appeal_answer => case.appeal_answer.clone(),
        appeal_decided_at => case.appeal_decided_at,
        by_the_same => case.appeal_decided_by.is_some() && case.appeal_decided_by == case.decided_by,
        nobody_else => can_appeal && cases::who_decides(&case).await? == Decides::TheSamePerson,
        can_appeal,
        longest => LONGEST_APPEAL,
        any_released => names.iter().any(|name| name.is(Outcome::Released) && name.is_taken()),
        any_frozen => names.iter().any(|name| name.is(Outcome::Frozen) && name.is_taken()),
        warning => Warning::new(case, &names, organization),
    };
    page_with(&session, "case", warnings, data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Text {
    text: Option<String>,
}

/// The two texts that an owner can write differ only in where they go and what we say.
struct Says {
    empty: &'static str,
    done: &'static str,
    already: &'static str,
    over: &'static str,
}

const ANSWER: Says = Says {
    empty: "Please write an answer. Nothing was sent.",
    done: "We’ve got your answer. We read it before we decide.",
    already: "You’ve answered already. This one wasn’t sent.",
    over: "We’ve decided about this already, so your answer wasn’t sent. This page says how you can appeal.",
};

const APPEAL: Says = Says {
    empty: "Please write why we should change what we decided. Nothing was sent.",
    done: "We’ve got your appeal. The answer comes on this page.",
    already: "You’ve sent an appeal already. This one wasn’t sent.",
    over: "There’s nothing here to appeal. Nothing was sent.",
};

pub async fn answer(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let (me, text) = match text_from(id, &session, &request, &ANSWER).await? {
        Ok(written) => written,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let written = cases::answer(asker(&me, &request), id, &text).await?;
    after_writing(id, &session, written, &ANSWER).await
}

pub async fn appeal(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let (me, text) = match text_from(id, &session, &request, &APPEAL).await? {
        Ok(written) => written,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let written = cases::appeal(asker(&me, &request), id, &text).await?;
    after_writing(id, &session, written, &APPEAL).await
}

/// Who asks, and what they wrote. Otherwise where to send them.
async fn text_from(
    id: Uuid,
    session: &Session,
    request: &Request,
    says: &Says,
) -> laravel::Result<Result<(Person, String), Response>> {
    let Some(person) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    if cases::find_for(person.id, id).await?.is_none() {
        return Ok(Err(not_found().await?));
    }
    let form: Text = request.parse()?;
    match words(form.text.as_deref().unwrap_or_default(), LONGEST_APPEAL) {
        Ok(text) => return Ok(Ok((person, text))),
        Err(Unusable::Empty) => warn(session, says.empty),
        Err(Unusable::TooLong) => warn(
            session,
            format!("That’s too long. It can have at most {LONGEST_APPEAL} characters. Nothing was sent."),
        ),
    }
    Ok(Err(go(&address_of(id))?))
}

async fn after_writing(id: Uuid, session: &Session, written: Written, says: &Says) -> laravel::Result<Response> {
    match written {
        Written::Done => say(session, says.done),
        Written::Already => warn(session, says.already),
        Written::Over => warn(session, says.over),
        Written::NotTheirs => return not_found().await,
        Written::Nobody => return go(SIGN_IN_PAGE),
    }
    go(&address_of(id))
}
