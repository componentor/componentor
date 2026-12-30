//! What whoever runs the server can do without a browser (record 0001, Decision 77). They can read the
//! database already, so these give them nothing new.

use std::net::{IpAddr, Ipv4Addr};

use componentor_accounts::audit::{self, Action};
use componentor_accounts::people::TRIES;
use componentor_core::access::roles::ADMINISTRATOR;
use componentor_core::access::users::address;
use laravel::console::{Console, command};
use laravel::db;

use super::links::{self, About, Purpose};
use super::setup::{self, Finished, Site};
use super::{Newcomer, WayIn, list, name, with_email};
use crate::languages::Language;
use crate::{changes, contact};

/// Set up the site without a browser. Without a title, it prints the link to the setup page.
#[command("setup")]
pub async fn set_up(
    /// The site's title.
    #[arg(long, requires_all = ["name", "email"])]
    title: Option<String>,
    /// The first administrator's name.
    #[arg(long, requires = "title")]
    name: Option<String>,
    /// The first administrator's email address.
    #[arg(long, requires = "title")]
    email: Option<String>,
    /// The site's language: `en` or `nb`.
    #[arg(long, default_value = "en")]
    language: String,
    /// Don't let the site tell componentor.com once a day that it's there. You can change this in the settings.
    #[arg(long)]
    no_contact: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    // The site makes its database when it starts, and only knows its port once it has. A link from before that could
    // lead to another port.
    if componentor_migrations::is_behind().await.unwrap_or_default() && !setup::is_done().await.unwrap_or_default() {
        console.error("The site hasn't started yet. Start it, wait until it says its address, and run this again.");
        console.info("If your site doesn't change its database by itself, run `migrate` first.");
        return Ok(1);
    }
    if setup::is_done().await? {
        console.error("This site is already set up. Use `login` to sign in to it.");
        return Ok(1);
    }
    let Some(title) = title else {
        if let Some(link) = setup::new_link().await? {
            // Both to the same place. What goes to two can be shown in another order, such as by `docker exec`.
            console.line("Open this link within 24 hours to set up the site:");
            console.line(link);
        }
        return Ok(0);
    };
    let (Some(title), Some(name)) = (self::name(&title), self::name(name.as_deref().unwrap_or_default())) else {
        console.error("The title and the name can't be empty, or longer than 100 letters.");
        return Ok(1);
    };
    let Some(email) = address(email.as_deref().unwrap_or_default()) else {
        console.error("That isn't an email address.");
        return Ok(1);
    };
    let Some(language) = Language::from_tag(&language) else {
        console.error("The language must be `en` or `nb`.");
        return Ok(1);
    };
    let administrator = Newcomer {
        id: changes::uuid(changes::new_id()?),
        name: &name,
        email: &email,
        way_in: WayIn::ServerLinks,
    };
    let site = Site {
        language,
        title: &title,
        contact: contact::is_offered() && !no_contact,
        administrator,
    };
    // Nobody's address: it was done on the server itself.
    if setup::finish(None, site, IpAddr::V4(Ipv4Addr::LOCALHOST)).await? != Finished::Done {
        console.error("Someone else has just set up this site.");
        return Ok(1);
    }
    console.success("The site is set up.");
    if site.contact {
        console.info(
            "It shares basic usage data with componentor.com once a day: a random number and its version. Turn it off in \
             the settings, under Version.",
        );
    }
    print_sign_in_link(administrator.id, console).await?;
    Ok(0)
}

/// Print a link that signs in one of the site's users. It works once, for 15 minutes.
#[command("login")]
pub async fn log_in(
    /// The user's email address. It can be left out if the site has one administrator.
    email: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let person = match email {
        Some(typed) => {
            let found = match address(&typed) {
                Some(email) => with_email(&email).await?,
                None => None,
            };
            if found.is_none() {
                console.error("No user has that email address.");
            }
            found
        }
        None => {
            let users = list().await?;
            let mut administrators = users.iter().filter(|user| user.role.as_deref() == Some(ADMINISTRATOR));
            match (administrators.next(), administrators.next()) {
                (Some(only), None) => Some(only.id),
                (None, _) => {
                    console.error("This site isn't set up yet. Use `setup` first.");
                    None
                }
                _ => {
                    console.error("This site has several administrators. Add the email address of one.");
                    None
                }
            }
        }
    };
    let Some(person) = person else { return Ok(1) };
    print_sign_in_link(person, console).await?;
    Ok(0)
}

async fn print_sign_in_link(person: laravel::str::Uuid, console: &mut Console) -> laravel::Result<()> {
    let link = db::transaction_with_attempts(TRIES, async |_| {
        let about = About {
            person: Some(person),
            ..About::default()
        };
        let (_, link) = links::make(Purpose::SignIn, about).await?;
        audit::record_by_app(person, Action::SignInLinkMade).await?;
        Ok(link)
    })
    .await?;
    // Both to the same place, as in `set_up`.
    console.line("Open this link within 15 minutes to sign in. It works once:");
    console.line(link);
    Ok(())
}
