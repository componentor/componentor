//! Setting up a new site, once (record 0001, Decision 77).
//!
//! An unfinished setup on the open internet would belong to whoever finds it first. So it needs a link that
//! only the server's own output has. That goes for `localhost` too: behind a proxy on the same machine, a
//! stranger's request looks exactly like one from there.

use std::io::IsTerminal as _;
use std::net::IpAddr;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_accounts::session::now;
use componentor_core::Actor;
use componentor_core::access::roles;
use componentor_core::content::language::{self, Language};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, values};
use laravel::str::Uuid;

use super::links::{self, About, Purpose};
use super::{BadPasskey, Newcomer, arrive};
use crate::changes::{self, retry};
use crate::{contact, site};

/// Whether the site is set up. Once it is, it stays that way.
pub async fn is_done() -> laravel::Result<bool> {
    Ok(db::table("setup").use_write_connection().count().await? > 0)
}

/// A new link that opens the setup, if the site isn't set up. It takes the place of every earlier one, also for
/// someone who has opened theirs but not finished.
pub async fn new_link() -> laravel::Result<Option<String>> {
    if is_done().await? {
        return Ok(None);
    }
    let link = db::transaction_with_attempts(TRIES, async |_| {
        links::forget_all(Purpose::Setup).await?;
        let (_, link) = links::make(Purpose::Setup, About::default()).await?;
        Ok(link)
    })
    .await?;
    Ok(Some(link))
}

/// Show whoever started the server how to set up the site. The link opens the site, so it's only for someone who is
/// looking. Anywhere but in a terminal, what a server prints is a log, such as that of a container. Logs are kept and
/// sent to other places, so there it only says which command prints a link.
pub async fn show_link() -> laravel::Result<()> {
    if let Some(said) = how_to(std::io::stderr().is_terminal()).await? {
        eprintln!("\n{said}\n");
    }
    Ok(())
}

async fn how_to(someone_is_looking: bool) -> laravel::Result<Option<String>> {
    if someone_is_looking {
        let link = new_link().await?;
        return Ok(link.map(|link| {
            format!(
                "This site isn't set up yet. Open this link to do it:\n\n  {link}\n\n\
                 It works for 24 hours, or until there is a newer one."
            )
        }));
    }
    if is_done().await? {
        return Ok(None);
    }
    // With its folder, because an image has no other way to find it.
    #[cfg(unix)]
    let program = crate::updates::link::started();
    #[cfg(not(unix))]
    let program = std::env::current_exe()?;
    Ok(Some(format!(
        "This site isn't set up yet. To get a link that does it, run this where the server runs, such as inside its \
         container:\n\n  {} setup",
        program.display()
    )))
}

/// What the setup asks for.
#[derive(Debug, Clone, Copy)]
pub struct Site<'a> {
    pub language: crate::languages::Language,
    pub title: &'a str,
    /// Whether the site may tell componentor.com once a day that it's there.
    pub contact: bool,
    pub administrator: Newcomer<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    Done,
    /// Someone was first, or the link has expired.
    TooLate,
    BadPasskey,
}

/// Set up the site, all of it or nothing. `link` is the one that opened the setup, or nothing for a command on
/// the server.
pub async fn finish(link: Option<Uuid>, new: Site<'_>, ip: IpAddr) -> laravel::Result<Finished> {
    let done = retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            // The row has a fixed ID, so of two that finish at the same moment, one fails here.
            db::table("setup").insert(values! { id: 1, finished_at: now() }).await?;
            if let Some(link) = link
                && !links::use_up(Purpose::Setup, link).await?
            {
                return Err(BadLink.into());
            }
            let storage = LaravelStore::new();
            let person = new.administrator;
            let mut changes = changes::by(Actor::user(changes::id(person.id)))?;
            if language::list(&storage).await?.is_empty() {
                let first = Language::new(changes.new_id()?, new.language.tag().parse()?, new.language.name());
                language::start(&storage, &mut changes, first).await?;
            }
            site::set_title(&storage, &mut changes, new.title).await?;
            // In the order of `roles::BUILT_IN`, where the administrator is first.
            let administrator = roles::install(&storage, &mut changes).await?[0];
            arrive(changes, person, administrator, ip).await?;
            links::forget_all(Purpose::Setup).await?;
            contact::choose_first(new.contact).await?;
            super::choose_look(person.id, Some(new.language.tag()), None).await?;
            let by = By { person: person.id, ip };
            audit::record(by, Action::SiteSetUp, None, None).await
        })
        .await
    })
    .await;
    match done {
        Ok(()) => Ok(Finished::Done),
        Err(error) if error.is::<BadPasskey>() => Ok(Finished::BadPasskey),
        Err(error) if error.is::<BadLink>() => Ok(Finished::TooLate),
        Err(error) => {
            if is_done().await? {
                Ok(Finished::TooLate)
            } else {
                Err(error)
            }
        }
    }
}

#[derive(Debug)]
struct BadLink;

impl std::fmt::Display for BadLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the link doesn't work any more")
    }
}

impl std::error::Error for BadLink {}
