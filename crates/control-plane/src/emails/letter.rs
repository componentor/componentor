//! What an email says. It's written when it's sent, so that it's true by then.
//!
//! A letter is a title and some parts. The HTML comes from one template that escapes everything, and the plain text
//! from the same parts, so both always say the same. It says what happened, when, and what to do if it wasn't the
//! owner (Decision 9). It has no name, no other address, no IP address and no picture, and its links lead to ordinary
//! pages, where people sign in as usual (Decisions 5 and 6).

use laravel::config::config;
use laravel::prelude::{data, view};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::outbox::Kind;
use super::{Event, addresses};
use crate::audit::Action;
use crate::changes::describe;
use crate::fair_names::{cases, complaints};
use crate::notices::{self, Notice};
use crate::organizations::ownership::{self, Mine};
use crate::safety::{self, Period};
use crate::session::now;
use crate::sign_in::{Providers, apple};
use crate::{bans, hosting, leaving, no_way_in, people, site_names, staff, unused};

/// Who it's from (Decision 3).
pub(super) const FROM: &str = "account@componentor.com";
/// Where answers go. Someone reads them.
pub const REPLIES_TO: &str = "post@siglar.no";

/// An email, before it's turned into HTML and text.
#[derive(Debug, Clone, Serialize)]
pub struct Letter {
    pub subject: String,
    title: String,
    parts: Vec<Part>,
    /// Why this address gets it.
    why: &'static str,
    /// The front page.
    home: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
enum Part {
    /// Each can have several lines.
    Text(String),
    Strong(String),
    List(Vec<String>),
    Button {
        text: &'static str,
        address: String,
    },
    Link {
        text: &'static str,
        address: String,
    },
}

const ABOUT_SAFETY: &str = "You get this because your address belongs to a Componentor account, or did until lately. We only write about the safety of the account and important changes, so these emails can’t be switched off.";

const ABOUT_THE_ACCOUNT: &str = "You get this because you have a Componentor account. We only write about the safety of the account and important changes, so these emails can’t be switched off.";

const ABOUT_AN_ORGANIZATION: &str = "You get this because you belong to this organization. We only write about it when it needs an owner, so these emails can’t be switched off.";

const ABOUT_A_SITE: &str = "You get this because you can start, stop and delete this site. We only write when it’s stopped or deleted, so these emails can’t be switched off.";

const ABOUT_A_REPORT: &str = "You get this because you work at Componentor.";

impl Letter {
    /// As HTML, for whoever reads it like that.
    pub fn html(&self) -> laravel::Result<String> {
        Ok(view("site::email.letter", data! { letter => self })
            .render()?
            .into_string())
    }

    /// The same as plain text.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = format!("{}\n", self.title);
        for part in &self.parts {
            text.push('\n');
            text += &match part {
                Part::Text(words) | Part::Strong(words) => format!("{words}\n"),
                Part::List(items) => items.iter().map(|item| format!("- {item}\n")).collect(),
                Part::Button { text, address } | Part::Link { text, address } => format!("{text}: {address}\n"),
            };
        }
        text + &format!(
            "\n--\n{}\n\n{NEVER_ASKS}\n\nSiglar Development AS, org. no. 912 000 621. {REPLIES_TO}\n",
            self.why
        )
    }
}

/// Also in the template.
const NEVER_ASKS: &str = "No email from us signs you in, and we never ask for a code or a password.";

/// Write the letter for one address. `None` when there's nothing to say any more.
pub(super) async fn write(kind: Kind, person: Uuid, address: &str, content: &str) -> laravel::Result<Option<Letter>> {
    match kind {
        Kind::Notice => {
            let Ok(id) = content.parse::<Uuid>() else {
                return Ok(None);
            };
            Ok(notices::find(id).await?.map(about_notice))
        }
        // The account went a moment ago, and has an email about that.
        Kind::Changes if people::find(person).await?.is_none() => Ok(None),
        Kind::Changes => {
            let events: Vec<Event> = serde_json::from_str(content)?;
            let state = State {
                deletion: leaving::waits(person).await?,
                gone_at: no_way_in::until(person).await?,
                period: safety::period(person).await?,
                former_until: addresses::former_until(person, address).await?,
            };
            about_changes(&events, &state).await.map(Some)
        }
        Kind::Deleted => {
            let events: Vec<Event> = serde_json::from_str(content)?;
            about_deletion(&events).await.map(Some)
        }
        Kind::OwnerWanted | Kind::OrganizationEnds => {
            let Ok(organization) = content.parse::<Uuid>() else {
                return Ok(None);
            };
            let mine = ownership::for_member(organization, person).await?;
            // Whoever is blocked learns it on the page about the block.
            let mine = match bans::is_blocked(person).await? {
                true => None,
                false => mine,
            };
            let sites = hosting::of_accounts(&[organization]).await?;
            Ok(mine.and_then(|mine| match kind {
                Kind::OwnerWanted => about_the_question(&mine),
                _ => about_the_end(&mine, sites),
            }))
        }
        Kind::Unused => match unused::is_unused(person).await? {
            Some(last) => Ok(Some(about_unused(last, hosting::go_with(person).await?))),
            None => Ok(None),
        },
        Kind::SiteStopped | Kind::SiteDeleted | Kind::SiteReported => {
            let Ok(about) = content.parse::<Uuid>() else {
                return Ok(None);
            };
            // Whoever is blocked learns what happens on the page about the block.
            if bans::is_blocked(person).await? {
                return Ok(None);
            }
            match kind {
                Kind::SiteStopped => about_a_stopped_site(person, about).await,
                Kind::SiteDeleted => about_a_deleted_site(person, about).await,
                _ => about_a_report(person, about).await,
            }
        }
        Kind::Forget | Kind::Unblock => Ok(None),
    }
}

/// What is true about the account when the email is written.
struct State {
    deletion: Option<Timestamp>,
    /// When it will be deleted because nothing opens it.
    gone_at: Option<Timestamp>,
    period: Option<Period>,
    former_until: Option<Timestamp>,
}

async fn about_changes(events: &[Event], state: &State) -> laravel::Result<Letter> {
    let is_closed = events.iter().any(|event| event.is(Action::NoWayIn));
    if let Some(at) = state.gone_at.filter(|_| is_closed) {
        return about_no_way_in(events, at).await;
    }
    let told = in_words(events).await?;
    let asked = events.iter().any(|event| event.is(Action::DeletionAsked));
    let deletion = state.deletion.filter(|_| asked);
    let mut parts = Vec::new();

    let title = match (deletion, &told[..]) {
        (Some(at), _) => format!("Your account will be deleted on {}", day(at)),
        (None, [one]) => one.text.clone(),
        (None, all) => format!("{} changes in your account", all.len()),
    };
    match &told[..] {
        [one] if deletion.is_none() && one.times == 1 => {
            parts.push(text(format!(
                "This happened in your Componentor account on {}.",
                moment(one.at)
            )));
        }
        all => {
            parts.push(text("This happened in your Componentor account:"));
            parts.push(list(all));
        }
    }
    if let Some(at) = deletion {
        parts.push(text(format!(
            "The account will be deleted on {}. After that, nobody can get it back, not even us. Until then, whoever signs in can keep it.",
            moment(at)
        )));
        parts.extend(about_sites(events, "are deleted with it"));
    }
    if events.iter().any(|event| event.is(Action::ProtectionBegan))
        && let Some(period) = state.period
    {
        parts.push(text(format!(
            "The account has a passkey or two-factor sign-in now. So a login at {} is no longer enough to change it. Until {}, a login that was connected before can still undo that. After that, it can’t.",
            providers_or().await?,
            moment(period.until())
        )));
    }

    parts.push(Part::Strong(
        "If this was you, there’s nothing to do. If it wasn’t:".to_owned(),
    ));
    let mut advice = Vec::new();
    if let Some(period) = state.period {
        advice.push(format!(
            "Sign in with a login that you connected earlier. If we ask for something you don’t have, that page also lets you undo it, until {}.",
            moment(period.until())
        ));
    } else {
        advice.push("Sign in, and disconnect or remove everything that isn’t yours.".to_owned());
    }
    if deletion.is_some() {
        advice.push("Press “Keep my account”. That signs out every other browser too.".to_owned());
    }
    advice.push(secure().await?);
    advice.push("If you can’t get in, answer this email.".to_owned());
    parts.push(Part::List(advice));
    parts.push(Part::Button {
        text: "Open your account",
        address: address("/account"),
    });
    if let Some(until) = state.former_until {
        parts.push(text(format!(
            "This address no longer belongs to the account. We still tell you what happens until {}, in case someone else took it off. After that you hear nothing more.",
            day(until)
        )));
    }
    let subject = match (deletion, &told[..]) {
        (Some(_), _) => title.clone(),
        (None, [one]) => format!("Your account: {}", one.text),
        (None, all) => format!("Your account: {} changes", all.len()),
    };
    Ok(Letter {
        subject,
        title,
        parts,
        why: ABOUT_SAFETY,
        home: address("/"),
    })
}

/// Nobody can sign in any more, so there's nothing to do but to answer.
async fn about_no_way_in(events: &[Event], at: Timestamp) -> laravel::Result<Letter> {
    let title = format!("Your account will be deleted on {}", day(at));
    let mut parts = vec![
        text("This happened in your Componentor account:"),
        list(&in_words(events).await?),
        text(format!(
            "That was the only way to sign in, so nobody can open the account any more, not even us. It will be deleted on {}, unless an organization with other members or a site that runs still needs it.",
            moment(at)
        )),
    ];
    parts.extend(about_sites(events, "belong to it"));
    parts.push(Part::Strong(
        "If you still need something from it, answer this email before then.".to_owned(),
    ));
    parts.push(text("You can make a new account with another login. If that one has the same email address, it works after this one is deleted."));
    Ok(Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_SAFETY,
        home: address("/"),
    })
}

async fn secure() -> laravel::Result<String> {
    Ok(format!(
        "Change the password of your {} account, and sign out its other devices there.",
        providers_or().await?
    ))
}

/// Those that people can have a login at.
async fn providers_or() -> laravel::Result<&'static str> {
    let has_apple = laravel::resolve::<Providers>().await?.has(apple::KEY);
    Ok(if has_apple {
        "Google, GitHub or Apple"
    } else {
        "Google or GitHub"
    })
}

async fn about_deletion(events: &[Event]) -> laravel::Result<Letter> {
    let (last, before): (Vec<_>, Vec<_>) = events.iter().cloned().partition(|event| {
        [
            Action::AccountDeleted,
            Action::AccountRemoved,
            Action::UnusedAccountDeleted,
        ]
        .into_iter()
        .any(|action| event.is(action))
    });
    let mut parts = Vec::new();
    if let Some(event) = last.last() {
        let why = if event.is(Action::AccountRemoved) {
            " There was nothing in it, and its login opens another account now."
        } else if event.is(Action::UnusedAccountDeleted) {
            " Nobody had signed in for 24 months, and we wrote to you about it 30 days before."
        } else {
            ""
        };
        parts.push(text(format!(
            "It was deleted on {}.{why} Nobody can get it back, not even us.",
            moment(event.at)
        )));
        parts.extend(about_sites(std::slice::from_ref(event), "were deleted with it"));
    }
    let before = in_words(&before).await?;
    if !before.is_empty() {
        parts.push(text("Shortly before that:"));
        parts.push(list(&before));
    }
    if last.iter().any(|event| event.is(Action::UnusedAccountDeleted)) {
        parts.push(text("You can make a new one at any time."));
    } else {
        parts.push(Part::Strong(
            "If this was you, there’s nothing to do. If it wasn’t:".to_owned(),
        ));
        parts.push(Part::List(vec![
            secure().await?,
            "Answer this email, and tell us what happened.".to_owned(),
        ]));
    }
    parts.push(text("This is the last email about that account."));
    Ok(Letter {
        subject: "Your Componentor account is deleted".to_owned(),
        title: "Your account is deleted".to_owned(),
        parts,
        why: ABOUT_SAFETY,
        home: address("/"),
    })
}

/// The sites that go with an account, as they were when that was last decided.
fn about_sites(events: &[Event], how: &str) -> Vec<Part> {
    let Some(event) = events.iter().rfind(|event| !event.sites.is_empty()) else {
        return Vec::new();
    };
    vec![text(format!("These sites {how}:")), Part::List(event.sites.clone())]
}

/// `last` is when they last signed in.
fn about_unused(last: Timestamp, sites: Vec<String>) -> Letter {
    let on = day(now() + unused::TOLD_BEFORE);
    let title = format!("Your unused account will be deleted on {on}");
    let mut parts = vec![
        text(format!(
            "The last time anyone signed in to your Componentor account was on {}. We delete accounts that nobody has used for 24 months.",
            day(last)
        )),
        Part::Strong(format!("To keep it, sign in once before {on}. That’s all.")),
        Part::Button {
            text: "Sign in",
            address: address("/sign-in"),
        },
        text(
            "If you do nothing, the account and everything in it is deleted, and your site names are released. Nobody can get it back after that, not even us.",
        ),
    ];
    if !sites.is_empty() {
        parts.push(text(
            "These sites were stopped more than 24 months ago, and are deleted with it:",
        ));
        parts.push(Part::List(sites));
    }
    Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_SAFETY,
        home: address("/"),
    }
}

/// The page about the organization has its name, and leads on to the answer.
fn organization_button(mine: &Mine) -> Part {
    Part::Button {
        text: "Open the organization",
        address: address(&format!("/account/organizations/{}", mine.account_id)),
    }
}

fn about_the_question(mine: &Mine) -> Option<Letter> {
    let until = mine.asked_until?;
    let title = "Do you want to be the owner of an organization?".to_owned();
    let parts = vec![
        text(format!(
            "Nobody can act as the owner of an organization that you belong to on Componentor. On {}, we asked you and maybe others in it to be its owner.",
            day(until - ownership::TO_ANSWER)
        )),
        Part::Strong(format!("You have until {} to answer.", moment(until))),
        text(
            "The first one who says yes becomes the owner. An owner can change roles, change the name and delete the organization. It’s up to you: if you say no or do nothing, your role stays the same.",
        ),
        organization_button(mine),
        text("If nobody says yes, we can delete the organization. We tell its members at least 30 days before."),
    ];
    Some(Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_AN_ORGANIZATION,
        home: address("/"),
    })
}

fn about_the_end(mine: &Mine, sites: Vec<String>) -> Option<Letter> {
    let end = mine.end?;
    let title = format!("An organization you belong to will be deleted on {}", day(end.at));
    let mut parts = vec![text(format!(
        "Nobody can act as the owner of an organization that you belong to on Componentor, and nobody we asked wanted to be its owner. So it will be deleted on {}. Its site names are released then, and after 7 days anyone can reserve them. Nobody can get the organization back after that, not even us.",
        moment(end.at)
    ))];
    if !sites.is_empty() {
        parts.push(text("These sites are deleted with it:"));
        parts.push(Part::List(sites));
    }
    if mine.can_say_yes {
        parts.push(Part::Strong(
            "To keep it, become its owner before then. The first one who does decides about it from then on."
                .to_owned(),
        ));
        parts.push(text(
            "Sign in, open the organization, and follow the link at the top of its page.",
        ));
    } else {
        parts.push(text(
            "It stays if one of those we could ask becomes its owner before then. You aren’t one of them, for example because you joined after we began to ask.",
        ));
    }
    parts.push(organization_button(mine));
    parts.push(text(
        "Until then, nobody new can join. The day can move to a later one, but never to an earlier one. The page of the organization always has the right one.",
    ));
    Some(Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_AN_ORGANIZATION,
        home: address("/"),
    })
}

async fn about_a_stopped_site(person: Uuid, name: Uuid) -> laravel::Result<Option<Letter>> {
    let Some(name) = site_names::find(person, name).await? else {
        return Ok(None);
    };
    let Some(case) = name.frozen_in.or(name.released_in) else {
        return Ok(None);
    };
    let why = cases::find(case).await?.and_then(|case| case.decision_reason);
    let title = format!("We’ve stopped the site {}", name.name);
    let mut parts = vec![text(
        "Someone at Componentor has decided that the name of this site can’t be used at the moment, so nobody can open the site. Everything on it is still there.",
    )];
    if let Some(why) = why {
        parts.push(Part::Strong("Why:".to_owned()));
        parts.push(text(why));
    }
    parts.push(text(
        "If you think that this is wrong, tell us why on the page below. We look at it again, and answer within 14 days.",
    ));
    parts.push(Part::Button {
        text: "See what we decided",
        address: address(&format!("/account/cases/{case}")),
    });
    Ok(Some(about_a_site(title, parts)))
}

async fn about_a_deleted_site(person: Uuid, name: Uuid) -> laravel::Result<Option<Letter>> {
    let Some(name) = site_names::find(person, name).await? else {
        return Ok(None);
    };
    // It can be back by now.
    let deleted_at = hosting::of_name(name.id).await?.and_then(|site| site.deleted_at);
    let Some(until) = deleted_at.map(|at| at + hosting::KEPT_FOR) else {
        return Ok(None);
    };
    let title = format!("The site {} is deleted", name.name);
    let parts = vec![
        text(format!(
            "Someone deleted it from an account that you have a part in, or you did it yourself. We keep a backup until {}, and until then it can be brought back as it was. After that we erase the backup, and nobody can bring it back.",
            moment(until)
        )),
        Part::Strong("If this was meant, there’s nothing to do. If it wasn’t, bring the site back:".to_owned()),
        Part::Button {
            text: "Open the page of the site",
            address: address(&format!("/account/names/{}", name.id)),
        },
    ];
    Ok(Some(about_a_site(title, parts)))
}

fn about_a_site(title: String, parts: Vec<Part>) -> Letter {
    Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_A_SITE,
        home: address("/"),
    }
}

async fn about_a_report(person: Uuid, complaint: Uuid) -> laravel::Result<Option<Letter>> {
    let complaint = complaints::find(complaint).await?;
    let Some(complaint) = complaint.filter(|complaint| complaint.closed_at.is_none()) else {
        return Ok(None);
    };
    if !staff::is_staff(person).await? || complaints::is_own(person, &complaint).await? {
        return Ok(None);
    }
    let title = format!("Somebody has reported the site {}", complaint.name);
    let parts = vec![
        text("What they say is on the page of the report, where you also decide about it."),
        Part::Button {
            text: "Read the report",
            address: address(&format!("/staff/complaints/{}", complaint.id)),
        },
    ];
    Ok(Some(Letter {
        subject: title.clone(),
        title,
        parts,
        why: ABOUT_A_REPORT,
        home: address("/"),
    }))
}

fn about_notice(notice: Notice) -> Letter {
    let mut parts = vec![text(notice.text)];
    if let (Some(from), Some(terms), Some(changes)) = (notice.applies_at, &notice.link, &notice.changes_link) {
        parts.push(Part::Strong(format!("The new terms apply from {}.", day(from))));
        parts.push(Part::Button {
            text: "Read the new terms",
            address: address(terms),
        });
        parts.push(Part::Link {
            text: "See what has changed",
            address: address(changes),
        });
        parts.push(text("If you don’t agree, you can delete your account before then."));
        parts.push(Part::Link {
            text: "Delete your account",
            address: address("/account/delete"),
        });
    } else if let Some(link) = &notice.link {
        parts.push(Part::Button {
            text: "Read more",
            address: address(link),
        });
    }
    Letter {
        subject: notice.title.clone(),
        title: notice.title,
        parts,
        why: ABOUT_THE_ACCOUNT,
        home: address("/"),
    }
}

/// What happened, the oldest first.
struct Told {
    text: String,
    at: Timestamp,
    times: u32,
}

async fn in_words(events: &[Event]) -> laravel::Result<Vec<Told>> {
    let providers = laravel::resolve::<Providers>().await?;
    Ok(events
        .iter()
        // The letter says that in a paragraph of its own.
        .filter(|event| !event.is(Action::ProtectionBegan))
        .map(|event| {
            let login = event
                .login
                .as_deref()
                .map(|key| providers.name(key))
                .unwrap_or_default();
            Told {
                text: describe(&event.what, &login),
                at: event.at,
                times: event.times,
            }
        })
        .collect())
}

fn list(all: &[Told]) -> Part {
    let line = |one: &Told| match one.times {
        1 => format!("{}, {}", one.text, moment(one.at)),
        times => format!("{}, {times} times, last on {}", one.text, moment(one.at)),
    };
    Part::List(all.iter().map(line).collect())
}

impl Event {
    fn is(&self, action: Action) -> bool {
        self.what == action.as_str()
    }
}

fn text(words: impl Into<String>) -> Part {
    Part::Text(words.into())
}

fn day(at: Timestamp) -> String {
    at.strftime("%B %-d, %Y").to_string()
}

fn moment(at: Timestamp) -> String {
    at.strftime("%B %-d, %Y at %H:%M UTC").to_string()
}

/// The whole address of a page. A notice can also link somewhere else.
fn address(path: &str) -> String {
    if path.starts_with('/') {
        format!("{}{path}", config().app.url.trim_end_matches('/'))
    } else {
        path.to_owned()
    }
}
