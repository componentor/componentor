//! What the forms with a new password share.

use laravel::prelude::*;

use super::visit::Visit;
use crate::people::passwords::{self, About, Hash, Typed};
use crate::site;

/// What came of a password that someone chose.
pub enum Chosen {
    Good(Hash),
    /// The name of the text that says why it won't do.
    No(&'static str),
    /// Too many are being hashed at this moment.
    Refused(Response),
}

/// Check a new password, and hash it. `title` is the name of a site that is being set up.
pub async fn choose(
    visit: &Visit,
    typed: Option<&Typed>,
    name: &str,
    email: &str,
    title: Option<&str>,
) -> laravel::Result<Chosen> {
    let Some(typed) = typed.filter(|typed| !typed.is_empty()) else {
        return Ok(Chosen::No("password-needed"));
    };
    let site = match title {
        Some(title) => title.to_owned(),
        None => site::title().await?,
    };
    let about = About {
        email,
        name,
        site: &site,
    };
    if let Some(wrong) = passwords::refusal(typed, about) {
        return Ok(Chosen::No(wrong));
    }
    Ok(match passwords::make(typed).await? {
        Ok(hash) => Chosen::Good(hash),
        Err(too_many) => Chosen::Refused(visit.slow_down(too_many).await?),
    })
}

/// How a form with [`WayIn`](crate::people::WayIn) in it was sent, so that it comes back the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Passkey,
    Password,
}

impl Way {
    /// Only the passkey script fills in a reply. Without one, the browser may have no script, so the password must show.
    pub fn of(reply: Option<&str>) -> Self {
        match reply {
            None | Some("") => Self::Password,
            Some(_) => Self::Passkey,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passkey => "passkey",
            Self::Password => "password",
        }
    }
}
