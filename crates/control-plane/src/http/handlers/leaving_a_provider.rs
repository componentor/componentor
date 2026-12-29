//! Leaving a provider that wants its permission back (record 0003, Decision 40), which is Apple.
//!
//! We keep none of its tokens. So whoever disconnects the login, or deletes the account, can go there once more, and the
//! token that comes back cancels the permission. Whoever can't or won't do that leaves just the same, and hears where
//! to take the permission away themselves.

use std::time::Duration;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::{resolve, task};
use serde::Serialize;

use super::account::disconnect;
use super::second_step::trusted;
use super::security::SECURITY;
use super::visitor::{asker, confirm_first, go, page, warn};
use super::your_data::{self, DELETE};
use crate::people::{self, Person};
use crate::session;
use crate::sign_in::{Attempt, Identity, Permission, Provider, Providers, Purpose};

/// How long the provider may take. The person has left by then, whatever it says.
const PATIENCE: Duration = Duration::from_secs(10);

/// What came of the permission.
#[derive(Debug, Clone, Serialize)]
pub struct Goodbye {
    /// What people call the provider.
    provider: &'static str,
    is_done: bool,
    /// Where they can do it themselves.
    page: &'static str,
}

impl Goodbye {
    /// For whoever leaves without going there.
    pub fn without(provider: &dyn Provider) -> Option<Self> {
        Some(Self {
            provider: provider.name(),
            is_done: false,
            page: provider.wants_permission_back()?,
        })
    }

    /// Give the permission back. Only after the change here is saved: if that fails, nobody has left.
    pub async fn say(provider: &dyn Provider, permission: Permission) -> Option<Self> {
        let answer = task::timeout(PATIENCE, provider.give_back(permission)).await;
        let is_done = matches!(answer, Ok(Ok(())));
        if let Ok(Err(why)) = answer {
            tracing::warn!(
                provider = provider.name(),
                "a permission couldn't be cancelled: {why:?}"
            );
        } else if !is_done {
            tracing::warn!(
                provider = provider.name(),
                "a permission couldn't be cancelled: it took too long"
            );
        }
        Self::without(provider).map(|goodbye| Self { is_done, ..goodbye })
    }

    /// A sentence for the next page, and a link if there's something left to do.
    pub fn words(&self) -> (String, Option<(String, &'static str)>) {
        let name = self.provider;
        if self.is_done {
            return (format!(" {name} no longer shares anything with us."), None);
        }
        (
            format!(" {name} still lists Componentor among the apps that you use it for."),
            Some((format!("Remove it at {name}"), self.page)),
        )
    }
}

/// Where the two ways to disconnect such a login are.
pub fn disconnecting(id: Uuid) -> String {
    format!("/account/logins/{id}/disconnect")
}

/// The two ways to disconnect a login.
pub async fn about_disconnecting(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, SECURITY).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let logins = people::logins(person.id).await?;
    let providers = resolve::<Providers>().await?;
    let login = logins.into_iter().find(|login| login.id == id);
    let Some((login, provider)) = login
        .and_then(|login| Some((providers.get(&login.provider)?, login)))
        .map(|(provider, login)| (login, provider))
    else {
        return go(SECURITY);
    };
    if provider.wants_permission_back().is_none() {
        return go(SECURITY);
    }
    let data = data! { id, key => provider.key(), login => provider.name(), email => login.email };
    page(&session, "disconnect", data).await
}

/// They are back from the provider, and it's them: leave, and give the permission back.
pub async fn finish(
    session: &Session,
    request: &Request,
    person: Person,
    attempt: &Attempt,
    identity: &Identity,
    provider: &dyn Provider,
    permission: Option<Permission>,
) -> laravel::Result<Response> {
    let back = match attempt.login {
        Some(id) if attempt.purpose == Purpose::Disconnect => disconnecting(id),
        _ => DELETE.to_owned(),
    };
    // The fresh check was at the start, and may have ended while they were away. A login proves too little for someone
    // with a passkey or a second step.
    if !super::visitor::is_fresh(session, &person).await? {
        return confirm_first(&back);
    }
    let Some(proof) = session::fresh_proof(session) else {
        return confirm_first(&back);
    };
    let theirs = people::login_of(person.id, identity).await?;
    let is_right = match attempt.purpose {
        Purpose::Disconnect => theirs.as_ref().is_some_and(|login| Some(login.id) == attempt.login),
        _ => theirs.is_some(),
    };
    if !is_right {
        warn(
            session,
            format!(
                "That was another {} login than the one that’s connected here. Nothing has changed.",
                provider.name()
            ),
        );
        return go(&back);
    }
    let goodbye = permission.map(|permission| (provider, permission));
    match attempt.purpose {
        Purpose::Disconnect => {
            let id = attempt.login.or_abort(400)?;
            disconnect(session, &person, asker(&person, request), id, proof, goodbye).await
        }
        purpose => {
            let at_once = purpose == Purpose::DeleteAtOnce;
            your_data::leave(session, asker(&person, request), proof, at_once, goodbye).await
        }
    }
}
