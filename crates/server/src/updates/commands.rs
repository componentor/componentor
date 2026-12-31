use std::time::{Duration, Instant};

use componentor_migrations::Release;
use laravel::console::{Console, clap};
use laravel::container::Inject;
use laravel::str::Uuid;

use super::programs::{Last, Programs, Step, this};
use super::{Gone, IMAGE, Status, Unable, Updates, Wish};
use crate::media::Uploads;

/// Go to the newest version, or another one.
#[derive(clap::Parser)]
#[command(name = "update")]
pub struct Update {
    /// The version, such as 0.3.0. Otherwise the newest that this one can go to.
    version: Option<Release>,
    /// Only say whether there is a newer one.
    #[arg(long)]
    check: bool,
    /// Say that you have a copy of the database. Only needed with PostgreSQL, MySQL and MariaDB.
    #[arg(long)]
    copy_exists: bool,
}

/// Go back to the version before.
#[derive(clap::Parser)]
#[command(name = "rollback")]
pub struct Rollback {
    /// The version, such as 0.2.1. Otherwise the newest of the older ones that are kept.
    version: Option<Release>,
    /// Say that you have a copy of the database. Only needed with PostgreSQL, MySQL and MariaDB.
    #[arg(long)]
    copy_exists: bool,
}

#[laravel::console::command]
impl Update {
    async fn handle(
        self,
        updates: Inject<Updates>,
        uploads: Inject<Uploads>,
        console: &mut Console,
    ) -> laravel::Result<u8> {
        if updates.place().err() == Some(Unable::Host) {
            console.error(why_unable(Unable::Host, this()));
            return Ok(1);
        }
        if !updates.is_offered {
            console.error("`COMPONENTOR_UPDATES` is `off`, so this server never asks for new versions.");
            return Ok(1);
        }
        if updates.trust.is_empty() {
            console.error(why_unable(Unable::NoKey, this()));
            return Ok(1);
        }
        if let Err(error) = updates.ask().await? {
            console.error(format!("Couldn't hear about new versions. {error}"));
            return Ok(1);
        }
        let status = updates.status().await?;
        if let Some(withdrawn) = &status.withdrawn {
            console.warn(format!(
                "Componentor {} was withdrawn. {}",
                this(),
                plain(&withdrawn.why)
            ));
        }
        if let Some(behind) = status.behind {
            console.warn(format!(
                "componentor.com says that {behind} is out, but the signed list doesn't have it. Something between this \
                 server and GitHub may be holding the list back."
            ));
        }
        let Some(newest) = status.newest.clone() else {
            console.success(format!("Componentor {} is the newest version.", this()));
            return Ok(0);
        };
        let to = self.version.unwrap_or(newest.version);
        if self.check || to == newest.version {
            console.info(format!("Componentor {} is out. This is {}.", newest.version, this()));
            for line in newest.notes.lines() {
                console.line(plain(line));
            }
        }
        if self.check {
            return Ok(0);
        }
        if to <= this() {
            console.error(format!("This is {}. To go back, use `rollback {to}`.", this()));
            return Ok(1);
        }
        // What is known is for the newest version. A patch on the way to that never changes the database.
        let needs_copy = status.needs_copy.0 && !to.is_same_minor(this());
        go(&updates, &uploads, &status, to, (self.copy_exists, needs_copy), console).await
    }
}

#[laravel::console::command]
impl Rollback {
    async fn handle(
        self,
        updates: Inject<Updates>,
        uploads: Inject<Uploads>,
        console: &mut Console,
    ) -> laravel::Result<u8> {
        let status = updates.status().await?;
        if status.unable == Some(Unable::Container) {
            let Some(to) = self.version else {
                console.error("Say which version, such as `rollback 0.2.1`.");
                return Ok(1);
            };
            console.info(format!(
                "Stop the site, and run `migrate:back {to}` with the image you have now. Then start the image \
                 `{IMAGE}:{to}` with the same volume and settings."
            ));
            return Ok(0);
        }
        let Some(to) = self.version.or(status.before) else {
            console.error("No older version is kept here. They are kept from the first update on.");
            return Ok(1);
        };
        if to >= this() {
            console.error(format!("This is {}, and {to} isn't older.", this()));
            return Ok(1);
        }
        go(
            &updates,
            &uploads,
            &status,
            to,
            (self.copy_exists, status.needs_copy.1),
            console,
        )
        .await
    }
}

/// A terminal does what some signs say.
fn plain(text: &str) -> String {
    text.chars().filter(|sign| !sign.is_control()).collect()
}

/// What to do instead, for a person.
fn why_unable(unable: Unable, to: Release) -> String {
    match unable {
        Unable::NoKey => {
            "This program was built without our release key, so it can't tell which versions are ours. Download the \
             newest one from componentor.com."
                .into()
        }
        Unable::Host => "Whoever runs this server for the site changes its version.".into(),
        Unable::Container => format!(
            "A container can't change its own version. Get the new image with `docker pull {IMAGE}:{}`, \
             and start it with the same volume and settings.",
            to.minor()
        ),
        Unable::NoFolder => "This server has settings of its own, and they don't say where to keep the versions. Set \
                             APP_BASE_PATH to a folder that the site can write to."
            .into(),
        Unable::NotWritable => {
            "The site can't write to its folder `storage/programs`. Give the user that runs the site \
                                the right to, or download the new version yourself."
                .into()
        }
        Unable::NoLocks => "The disk with `storage/programs` can't lock files, so the site doesn't change its version \
                            by itself there. Download the new version yourself."
            .into(),
        Unable::NoBuild => "There's no ready program for this kind of computer. Build the new version yourself.".into(),
        Unable::NoStarter => "This program was built for working on Componentor.".into(),
        Unable::OtherUser => {
            "This runs as root, and others than root can write where the versions are kept. Run it as the \
                              user that the site belongs to."
                .into()
        }
    }
}

async fn go(
    updates: &Updates,
    uploads: &Uploads,
    status: &Status,
    to: Release,
    (mut copy_exists, needs_copy): (bool, bool),
    console: &mut Console,
) -> laravel::Result<u8> {
    let programs = match updates.place() {
        Ok(programs) => programs,
        Err(unable) => {
            console.error(why_unable(unable, to));
            return Ok(1);
        }
    };
    if needs_copy && !copy_exists {
        console.warn("This can change the database, and Componentor can't copy this kind of database itself.");
        copy_exists = console
            .confirm("Do you have a copy of the database as it is now?")
            .default(false)
            .await?;
        if !copy_exists {
            console.error("Make a copy first. Where nobody can answer, add `--copy-exists`.");
            return Ok(1);
        }
    }
    let is_serving = programs.is_started() == Some(true);
    let id = updates.want(None, to, copy_exists).await?;
    if is_serving {
        console.info(format!(
            "The site changes from {} to {to} now. That can take a minute.",
            status.this
        ));
        let Some(last) = wait_for(programs, id, console).await? else {
            console.error("The site has stopped. It goes on with this when you start it.");
            return Ok(1);
        };
        return Ok(tell(&last, console));
    }
    let wish = Wish {
        id,
        by_hand: true,
        waits: false,
        copy_exists,
    };
    match updates.go(to, wish, uploads).await? {
        Gone::Begun => {
            console.success(format!(
                "Componentor {to} is ready. The site uses it when you start it."
            ));
            Ok(0)
        }
        Gone::NotYet => {
            console.error("A backup or another update is under way. Try again when it's done.");
            Ok(1)
        }
        Gone::Failed(why) => {
            console.error(format!("It didn't work ({}). {}", why.what.as_str(), why.detail));
            updates.give_up(programs, to, wish, why);
            Ok(1)
        }
    }
}

/// Wait for the server, which writes down what came of it. Nothing when it's gone.
async fn wait_for(programs: &Programs, id: Uuid, console: &mut Console) -> laravel::Result<Option<Last>> {
    let mut waits_since = Some(Instant::now());
    loop {
        // First, because it writes before it ends.
        let is_gone = programs.is_started() == Some(false);
        let state = programs.read()?;
        let step = state.as_ref().and_then(|state| Some(state.switch.as_ref()?.step));
        if let Some(last) = state.and_then(|state| state.last)
            && last.id == id
        {
            return Ok(Some(last));
        }
        if waits_since.is_some_and(|since| since.elapsed() > Duration::from_secs(10)) && step == Some(Step::Planned) {
            console.info(
                "It waits for something that is still under way, such as a slow download from the version before. That can \
                 take up to an hour.",
            );
            waits_since = None;
        }
        if is_gone {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn tell(last: &Last, console: &mut Console) -> u8 {
    if last.worked {
        console.success(format!("The site uses Componentor {} now.", last.to));
        return 0;
    }
    let (what, detail) = last
        .why
        .as_ref()
        .map_or(("other", ""), |why| (why.what.as_str(), why.detail.as_str()));
    console.error(format!(
        "Componentor {} didn't work here ({what}). The site uses {} as before. {detail}",
        last.to, last.from
    ));
    1
}
