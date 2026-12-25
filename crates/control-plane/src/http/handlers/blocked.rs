//! The page that someone who is blocked gets instead of their account (record 0003, Decision 52).

use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::cases;
use super::visitor::{asker, current, go, page, say, warn};
use crate::appeals::Decides;
use crate::bans::{self, Appealed};
use crate::organizations::ending::End;
use crate::organizations::ownership;
use crate::roles::Role;
use crate::words::{LONGEST_APPEAL, Unusable, words};
use crate::{notices, organizations};

pub const PAGE: &str = "/account/blocked";
const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";

pub async fn show(session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let Some(ban) = bans::of(person.id).await? else {
        return go(ACCOUNT);
    };
    let data = data! {
        reason => ban.reason,
        since => ban.banned_at,
        appeal => ban.appeal,
        appealed_at => ban.appealed_at,
        due => ban.answer_due(),
        answer => ban.appeal_answer,
        answered_at => ban.appeal_decided_at,
        // Those who blocked the person looked at the appeal themselves.
        by_the_same => ban.appeal_decided_by == Some(ban.banned_by),
        nobody_else => bans::who_decides(&ban).await? == Decides::TheSamePerson,
        longest => LONGEST_APPEAL,
        has_notices => notices::are_any().await?,
        decisions => cases::decisions_for(person.id).await?,
        belongs_to_any => !organizations::of(person.id).await?.is_empty(),
        ends => ending_with(person.id).await?,
        // Those with other members, who can't run them now.
        is_needed => organizations::that_need(person.id).await?.iter().any(|one| !one.is_alone),
    };
    page(&session, "blocked", data).await
}

/// An organization that will be deleted, because nobody wants to be its owner.
#[derive(Debug, Serialize)]
struct Ending {
    name: String,
    end: End,
    is_yours: bool,
}

async fn ending_with(person: Uuid) -> laravel::Result<Vec<Ending>> {
    let searches = ownership::of_member(person).await?;
    let mut ending = Vec::new();
    for organization in organizations::of(person).await? {
        let search = searches.iter().find(|search| search.account_id == organization.id);
        if let Some(end) = search.and_then(|search| search.end) {
            ending.push(Ending {
                name: organization.name,
                end,
                is_yours: organization.role == Some(Role::Owner),
            });
        }
    }
    Ok(ending)
}

#[derive(Debug)]
#[laravel::input]
pub struct Appeal {
    text: Option<String>,
}

pub async fn appeal(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Appeal = request.parse()?;
    let text = match words(form.text.as_deref().unwrap_or_default(), LONGEST_APPEAL) {
        Ok(text) => text,
        Err(Unusable::Empty) => {
            warn(&session, "Please write why we should lift the block. Nothing was sent.");
            return go(PAGE);
        }
        Err(Unusable::TooLong) => {
            warn(
                &session,
                format!("That’s too long. It can have at most {LONGEST_APPEAL} characters. Nothing was sent."),
            );
            return go(PAGE);
        }
    };
    match bans::appeal(asker(&person, &request), &text).await? {
        Appealed::Done => say(&session, "We’ve got your appeal. The answer comes on this page."),
        Appealed::Already => warn(&session, "You’ve sent an appeal already. This one wasn’t sent."),
        Appealed::NotBlocked => return go(ACCOUNT),
        Appealed::Nobody => return go(SIGN_IN_PAGE),
    }
    go(PAGE)
}
