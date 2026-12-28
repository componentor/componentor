use std::path::Path;
use std::time::Duration;

use laravel::Result;
use laravel::console::{Console, clap};
use laravel::container::{Container, Inject, Registrar};
use laravel::db::{self, Connection, DatabaseManager};
use laravel::foundation::ServiceProvider;
use laravel::time::Timestamp;

use crate::copies::{HOW_TO_SAY_IT, KeepCopy};
use crate::kept::days;
use crate::migrator::{Direction, Migrator, Plan, SetAside, State};
use crate::missing_database::MissingDatabase;
use crate::release::Release;
use crate::sequence::Sequence;

/// Gives an app its sequence of migrations, with the commands to run them.
///
/// It also stops the app from starting on a database that a newer version has changed too much. And while
/// the app runs, it deletes what is set aside once its time is up.
#[derive(Debug, Clone, Copy)]
pub struct Migrations {
    sequence: &'static Sequence,
    copies: Option<&'static dyn KeepCopy>,
    repair: &'static [&'static str],
}

impl Migrations {
    #[must_use]
    pub const fn of(sequence: &'static Sequence) -> Self {
        Self {
            sequence,
            copies: None,
            repair: &[],
        }
    }

    /// Make sure of a copy before the commands change a database.
    #[must_use]
    pub const fn keeping(self, copies: &'static dyn KeepCopy) -> Self {
        Self {
            copies: Some(copies),
            ..self
        }
    }

    /// Start for these commands without looking at the database, because they work also when it's too new for this
    /// program, or missing. Looking would make a new SQLite database where there is none.
    #[must_use]
    pub const fn repaired_by(self, names: &'static [&'static str]) -> Self {
        Self { repair: names, ..self }
    }

    /// Whether the program was started for a command that looks at the database itself.
    fn is_being_repaired(&self) -> bool {
        let mut words = std::env::args_os().skip(1);
        let command = words.find(|word| !word.to_string_lossy().starts_with('-'));
        command.is_some_and(|command| self.repair.iter().any(|name| command == *name))
    }
}

struct Registered {
    sequence: &'static Sequence,
    copies: Option<&'static dyn KeepCopy>,
}

/// The name of the task that deletes what was set aside, in the log and for tests.
const CLEAN_UP: &str = "delete-set-aside";

impl ServiceProvider for Migrations {
    fn register(&self, app: &mut Registrar) {
        app.instance(Registered {
            sequence: self.sequence,
            copies: self.copies,
        });
        // `migrate` and `migrate:status` replace Laravel's.
        app.commands().add::<Migrate>().add::<Back>().add::<Status>();
        app.ticks()
            .every(Duration::from_secs(60 * 60), clean_up)
            .name(CLEAN_UP)
            .immediately();
    }

    async fn boot(&self, _app: &Container) -> Result<()> {
        if self.is_being_repaired() {
            return Ok(());
        }
        match migrator(db::default_connection()?, self.sequence).too_old().await {
            Ok(None) => Ok(()),
            Ok(Some(problem)) => Err(laravel::Error::msg(problem)),
            // Whatever needs the database will say so itself, and some commands don't.
            Err(error) => {
                tracing::warn!("Couldn't check that this version can use the database: {error:#}");
                Ok(())
            }
        }
    }
}

/// Every copy of the app does this now and then, so it needs no cron job.
async fn clean_up(registered: Inject<Registered>) -> Result<()> {
    let deleted = migrator(db::default_connection()?, registered.sequence)
        .clean_up()
        .await?;
    if !deleted.is_empty() {
        tracing::info!(
            "Deleted what was set aside, because its time was up: {}",
            deleted.join(", ")
        );
    }
    Ok(())
}

/// The migrator for the app's database. Read replicas may be behind, so it reads where it writes.
fn migrator(db: Connection, sequence: &'static Sequence) -> Migrator<'static> {
    db.use_write_connection_when_reading(true);
    Migrator::new(db, sequence)
}

/// Run the app's sequence to its end on `db`, for Laravel's `migrate:fresh` and its test databases.
///
/// # Errors
///
/// Fails when a migration does.
///
/// # Panics
///
/// Panics outside an app that has the [`Migrations`] provider.
pub async fn run(db: &Connection) -> Result<()> {
    let sequence = laravel::resolve::<Registered>().await?.sequence;
    // Without our lock, which needs a second connection. Laravel gives a test one, and has a lock of its
    // own on the test's database. `migrate:fresh` has just dropped everything, so nobody can be using it.
    migrator(db.clone(), sequence).forward_alone().await?;
    Ok(())
}

/// Whether migrations are waiting for `migrate`.
///
/// # Errors
///
/// Fails when the database can't be read.
///
/// # Panics
///
/// Panics outside an app that has the [`Migrations`] provider.
pub async fn is_behind() -> Result<bool> {
    let sequence = laravel::resolve::<Registered>().await?.sequence;
    let plan = migrator(db::default_connection()?, sequence).plan_forward(None).await?;
    Ok(!plan.migrations.is_empty())
}

/// Bring the database up to date as `migrate --force` does, for a program that does it by itself when it starts. It
/// only talks about what a person should know. False, with the reason, when a person must say first that there's a
/// copy.
///
/// # Errors
///
/// Fails when a migration does, or the copy before it.
///
/// # Panics
///
/// Panics outside an app that has the [`Migrations`] provider.
pub async fn catch_up(console: &mut Console) -> Result<bool> {
    let registered = laravel::resolve::<Registered>().await?;
    let db = db::default_connection()?;
    let migrator = migrator(db.clone(), registered.sequence);
    let is_new = migrator.release().await?.is_none();
    // Another copy of the program may be migrating, so what the plan says can't be trusted. The run waits for it.
    if let Ok(plan) = migrator.plan_forward(None).await
        && plan.migrations.is_empty()
    {
        return Ok(true);
    }
    let migrator = match registered.copies {
        Some(copies) => {
            if let Some(why) = copies.needs_word(&db).await? {
                console.error(format!("The database must be upgraded for this version. {why}"));
                console.info("Make a copy, and then run `migrate`.");
                return Ok(false);
            }
            migrator.keeping(copies, false)
        }
        None => migrator,
    };
    if !is_new {
        console.info("Upgrading the database to this version. Don't stop this.");
    }
    let ran = migrator
        .forward(None, &mut |line| {
            if !is_new {
                console.step(line);
            }
        })
        .await?;
    if !is_new && !ran.migrations.is_empty() {
        console.success("The database is up to date.");
    }
    Ok(true)
}

/// Run the migrations that haven't run.
#[derive(clap::Parser)]
#[command(name = "migrate")]
struct Migrate {
    /// Stop after this release, such as 1.4.0, instead of the latest.
    #[arg(long, value_name = "RELEASE")]
    to: Option<String>,
    #[command(flatten)]
    how: How,
}

/// Undo the migrations of every release after the given one.
#[derive(clap::Parser)]
#[command(name = "migrate:back")]
struct Back {
    /// The release to go back to, such as 1.4.0.
    release: String,
    /// Go back even if data that an upgrade removed was deleted since. Those tables come back empty, and
    /// those columns with their default.
    #[arg(long)]
    without_data: bool,
    #[command(flatten)]
    how: How,
}

#[derive(clap::Args)]
struct How {
    /// Only say what would happen.
    #[arg(long)]
    plan: bool,
    /// Run without asking for confirmation in production.
    #[arg(long)]
    force: bool,
    /// Say that you have a copy of the database, so that the program neither asks for one nor makes one.
    #[arg(long)]
    copy_exists: bool,
}

#[laravel::console::command]
impl Migrate {
    async fn handle(
        mut self,
        registered: Inject<Registered>,
        manager: Inject<DatabaseManager>,
        console: &mut Console,
    ) -> Result<u8> {
        let to = self.to.as_deref().map(str::parse).transpose()?;
        let db = manager.default_connection()?;
        if let Some(missing) = MissingDatabase::find(&db).await? {
            if self.how.plan {
                console.info(format!(
                    "Database `{}` doesn't exist. `migrate` would create it.",
                    missing.name
                ));
                return Ok(0);
            }
            if !self.how.force && !confirm_creating(&missing.name, console).await? {
                return Ok(1);
            }
            let name = missing.name.clone();
            missing.create(&db, &manager).await?;
            console.success(format!("Database `{name}` created."));
        }
        let migrator = migrator(db.clone(), registered.sequence);
        let plan = migrator.plan_forward(to).await;
        if !self.how.go_on(&plan, &db, registered.copies, console).await? {
            return self.how.stopped(plan);
        }
        let migrator = self.how.with_copies(migrator, registered.copies);
        let ran = migrator.forward(to, &mut |line| console.step(line)).await?;
        match ran.migrations.len() {
            0 => console.info("No pending migrations found."),
            1 => console.success("1 migration ran."),
            many => console.success(format!("{many} migrations ran.")),
        }
        if ran.migrations.iter().any(|migration| !migration.removes.is_empty()) {
            list_set_aside(&migrator.set_aside().await?, Direction::Forward, console);
        }
        Ok(0)
    }
}

#[laravel::console::command]
impl Back {
    async fn handle(mut self, registered: Inject<Registered>, console: &mut Console) -> Result<u8> {
        let to: Release = self.release.parse()?;
        let db = db::default_connection()?;
        let migrator = migrator(db.clone(), registered.sequence);
        if let Some(copies) = registered.copies
            && let Some(database) = migrator.release().await?
            && let Some(newer) = copies.newer(database)
        {
            return leave_to(&newer).await;
        }
        let plan = migrator.plan_back(to).await;
        if !self.how.go_on(&plan, &db, registered.copies, console).await? {
            return self.how.stopped(plan);
        }
        let migrator = self.how.with_copies(migrator, registered.copies);
        let say = &mut |line: &str| console.step(line);
        // The flag covers what the plan showed, and nothing that was deleted since.
        let undone = match &plan {
            Ok(plan) if self.without_data => migrator.back_without_data(to, plan, say).await?,
            _ => migrator.back(to, say).await?,
        };
        match undone.migrations.len() {
            0 => console.info(format!("The database has nothing newer than {to}.")),
            1 => console.success(format!("1 migration undone. The database fits version {to}.")),
            many => console.success(format!("{many} migrations undone. The database fits version {to}.")),
        }
        let lost: Vec<_> = undone.lost().map(|(_, what)| what).collect();
        if !lost.is_empty() {
            console.warn(format!("These came back without their data: {}.", lost.join(", ")));
        }
        list_set_aside(&migrator.set_aside().await?, Direction::Back, console);
        Ok(0)
    }
}

/// Run this same command with another program, and end as it does.
async fn leave_to(program: &Path) -> Result<u8> {
    let mut command = std::process::Command::new(program);
    command.args(std::env::args_os().skip(1));
    let status = tokio::task::spawn_blocking(move || command.status()).await??;
    Ok(status.code().and_then(|code| code.try_into().ok()).unwrap_or(1))
}

impl How {
    /// Show the plan, and ask if needed. False when nothing should run.
    async fn go_on(
        &mut self,
        plan: &Result<Plan>,
        db: &Connection,
        copies: Option<&dyn KeepCopy>,
        console: &mut Console,
    ) -> Result<bool> {
        let plan = match plan {
            Ok(plan) => plan,
            // Another program may be in the middle of migrating. The run itself waits for it, and
            // then finds out whether there really is a problem, and whether a copy is missing.
            Err(_) if !self.plan => return Ok(console.confirm_to_proceed(self.force).await?),
            Err(_) => return Ok(false),
        };
        if !plan.migrations.is_empty() {
            console.info(match plan.direction {
                Direction::Forward => "These migrations run, in this order:",
                Direction::Back => {
                    "These migrations are undone, in this order. What they added is set aside for 30 days:"
                }
            });
            let (after_back, after_upgrade) = (days(Direction::Back), days(Direction::Forward));
            for (index, migration) in plan.migrations.iter().enumerate() {
                let halfway = if migration.halfway { ", continues halfway" } else { "" };
                console.line(format!(
                    "  {}. {} ({}{halfway})",
                    index + 1,
                    migration.name,
                    migration.release
                ));
                if !migration.starts_over.is_empty() {
                    console.line(format!(
                        "     What it had set aside was deleted after {after_back} days, so it starts over: {}",
                        migration.starts_over.join(", ")
                    ));
                }
                if !migration.removes.is_empty() {
                    console.line(format!(
                        "     Removes this, and deletes it after {after_upgrade} days: {}",
                        migration.removes.join(", ")
                    ));
                }
                if !migration.lost.is_empty() {
                    console.line(format!(
                        "     Can't restore this, because its data was deleted: {}",
                        migration.lost.join(", ")
                    ));
                }
                if migration.may_miss_data {
                    console.line("     Changes rows with a function that may miss deleted data.");
                }
            }
            if plan.lost().next().is_some() {
                console.warn(
                    "Some data can't be restored. Its tables come back empty, and its columns with their default in \
                     every row. Going back therefore needs `--without-data`. Only a backup from before the data was \
                     deleted still has it.",
                );
            }
        } else if self.plan {
            console.info("Nothing to do.");
        }
        if self.plan {
            return Ok(false);
        }
        if !plan.migrations.is_empty() && !self.copy_exists && !self.ask_for_copy(db, copies, console).await? {
            return Ok(false);
        }
        Ok(console.confirm_to_proceed(self.force).await?)
    }

    /// Ask whether there is a copy, if this app needs to know. Without a terminal the answer is no.
    async fn ask_for_copy(
        &mut self,
        db: &Connection,
        copies: Option<&dyn KeepCopy>,
        console: &mut Console,
    ) -> Result<bool> {
        let Some(copies) = copies else { return Ok(true) };
        let Some(why) = copies.needs_word(db).await? else {
            return Ok(true);
        };
        console.warn(why);
        self.copy_exists = console
            .confirm("Do you have a copy of the database as it is now?")
            .default(false)
            .await?;
        if !self.copy_exists {
            console.error(HOW_TO_SAY_IT);
        }
        Ok(self.copy_exists)
    }

    fn with_copies<'a>(&self, migrator: Migrator<'a>, copies: Option<&'a dyn KeepCopy>) -> Migrator<'a> {
        match copies {
            Some(copies) => migrator.keeping(copies, self.copy_exists),
            None => migrator,
        }
    }
}

impl How {
    /// The end of a command that [`go_on`](Self::go_on) stopped.
    fn stopped(&self, plan: Result<Plan>) -> Result<u8> {
        plan.map(|_| u8::from(!self.plan))
    }
}

async fn confirm_creating(name: &str, console: &mut Console) -> Result<bool> {
    console.warn(format!("Database `{name}` doesn't exist."));
    let create = console.confirm("Would you like to create it?").default(true).await?;
    if !create {
        console.info("Command cancelled.");
    }
    Ok(create)
}

/// List the migrations and whether they have run.
#[derive(clap::Parser)]
#[command(name = "migrate:status")]
struct Status;

#[laravel::console::command]
impl Status {
    async fn handle(self, registered: Inject<Registered>, console: &mut Console) -> Result<()> {
        let migrator = migrator(db::default_connection()?, registered.sequence);
        let migrations = migrator.status().await?;
        let lost: Vec<_> = migrations
            .iter()
            .flat_map(|migration| migration.lost.iter().map(|what| [what.clone(), migration.name.clone()]))
            .collect();
        let rows = migrations.into_iter().map(|migration| {
            let state = match migration.state {
                State::Pending => "pending".to_owned(),
                State::Done if migration.known => "ran".to_owned(),
                State::Done => "ran by a newer version".to_owned(),
                State::Halfway { finished, of } => format!("stopped after {finished} of {of} changes"),
            };
            [migration.name, migration.release.to_string(), state]
        });
        console.table(["Migration", "Release", "Status"], rows);
        let found = migrator.set_aside().await?;
        list_set_aside(&found, Direction::Back, console);
        list_set_aside(&found, Direction::Forward, console);
        if !lost.is_empty() {
            console.warn("An upgrade removed this, and its data was deleted since. Going back can't restore it:");
            console.table(["Deleted", "Migration"], lost);
        }
        Ok(())
    }
}

/// Say what runs in the direction `by` set aside, and when each thing goes.
fn list_set_aside(found: &[SetAside], by: Direction, console: &mut Console) {
    let days = days(by);
    let mut rows = found
        .iter()
        .filter(|set_aside| set_aside.by == by)
        .map(|set_aside| {
            let when = match set_aside.until {
                Some(until) => day(until),
                None => format!("{days} days after the app next runs"),
            };
            [set_aside.what.clone(), set_aside.migration.clone(), when]
        })
        .peekable();
    if rows.peek().is_none() {
        return;
    }
    let (said, heading) = match by {
        Direction::Back => (
            format!("Going back set this aside. The next upgrade puts it back, until it's deleted after {days} days:"),
            "Set aside",
        ),
        Direction::Forward => (
            format!("An upgrade removed this. Going back needs it, and it's deleted after {days} days:"),
            "Removed",
        ),
    };
    console.info(said);
    console.table([heading, "Migration", "Deleted on"], rows);
}

/// The day of a time in seconds since 1970, in UTC.
fn day(seconds: i64) -> String {
    Timestamp::from_second(seconds).map_or_else(
        |_| "at an unknown time".to_owned(),
        |at| at.to_string().chars().take(10).collect(),
    )
}
