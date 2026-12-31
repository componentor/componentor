//! Where anybody can report a site that we run (record 0011, Decision 21). It takes no account and no script.

use laravel::prelude::*;
use serde::Serialize;

use super::visitor::{current, go, page, say, slow_down, warn};
use crate::fair_names::complaints::{self, LONGEST_WHO};
use crate::http::middleware::{said, saying};
use crate::rate_limits::{self, REPORT_A_SITE};
use crate::sign_in::one_line;
use crate::words::{LONGEST_APPEAL, Unusable, words};

pub const REPORT: &str = "/report";

const THANKS: &str = "thanks";

/// What stands in for whoever doesn't say who they are.
const NOBODY_SAID: &str = "They didn’t say.";

#[derive(Debug, Default, Serialize)]
#[laravel::input]
pub struct Report {
    site: Option<String>,
    text: Option<String>,
    who: Option<String>,
}

/// A link can fill in which site it is.
#[derive(Debug)]
#[laravel::query]
pub struct Which {
    site: Option<String>,
}

pub async fn show(
    session: Session,
    Query(Which { site }): Query<Which>,
    request: Request,
) -> laravel::Result<Response> {
    if said(&request, &[THANKS]).is_some() {
        say(
            &session,
            "Thank you. A person at Componentor reads what you wrote, and decides what to do.",
        );
    }
    let typed = Report {
        site: site.map(|site| one_line(&site)),
        ..Report::default()
    };
    form(&session, &typed).await
}

async fn form(session: &Session, typed: &Report) -> laravel::Result<Response> {
    let email = current(session).await?.map(|person| person.email);
    let data = data! { typed, email, longest_who => LONGEST_WHO, longest => LONGEST_APPEAL };
    page(session, "report", data).await
}

pub async fn send(session: Session, request: Request) -> laravel::Result<Response> {
    let form_was: Report = request.parse()?;
    let again = async |problem: &str| {
        warn(&session, problem);
        form(&session, &form_was).await
    };
    let Some(name) = name_in(form_was.site.as_deref().unwrap_or_default()) else {
        return again("Please write the address of the site, such as bakery.componentor.app.").await;
    };
    let text = match words(form_was.text.as_deref().unwrap_or_default(), LONGEST_APPEAL) {
        Ok(text) => text,
        Err(Unusable::Empty) => return again("Please tell us what is wrong with the site.").await,
        Err(Unusable::TooLong) => return again("That text is too long. Please make it shorter.").await,
    };
    let who = match words(form_was.who.as_deref().unwrap_or_default(), LONGEST_WHO) {
        Ok(who) => who,
        Err(Unusable::Empty) => NOBODY_SAID.to_owned(),
        Err(Unusable::TooLong) => return again("How we reach you is too long. Please make it shorter.").await,
    };
    let counted = match rate_limits::attempt(REPORT_A_SITE, request.ip()).await? {
        Ok(counted) => counted,
        Err(too_many) => return slow_down(&session, too_many).await,
    };
    if !complaints::report(&name, &who, &text).await? {
        counted.take_back().await?;
        return again(
            "We don’t host a site with that address. Please look at it once more, or write to post@siglar.no.",
        )
        .await;
    }
    // Most who report have no session where it could wait.
    go(&saying(REPORT, THANKS))
}

/// The name in what somebody copied from their browser, such as `https://bakery.componentor.app/about`.
fn name_in(typed: &str) -> Option<String> {
    let typed = one_line(typed).to_lowercase();
    let address = typed.split_once("://").map_or(typed.as_str(), |(_, address)| address);
    let host = address.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let name = host.split('.').next().unwrap_or_default().trim();
    componentor_hosting_wire::is_name(name).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::name_in;

    #[test]
    fn a_name_is_found_in_what_people_paste() {
        for typed in [
            "bakery",
            " Bakery ",
            "bakery.componentor.app",
            "https://bakery.componentor.app/about?x=1#y",
            "http://bakery.localhost:8000",
        ] {
            assert_eq!(name_in(typed).as_deref(), Some("bakery"), "{typed}");
        }
        for typed in ["", "https://", "not a site", ".", "<b>"] {
            assert_eq!(name_in(typed), None, "{typed}");
        }
    }
}
