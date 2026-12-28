//! What whoever runs the server can type (record 0010).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use componentor_accounts::audit::Action;
use componentor_core::files::FilePath;
use componentor_migrations::{Migrator, Release};
use laravel::config::config;
use laravel::console::{Console, command};
use laravel::container::Inject;
use laravel::db::{self, Connection, DatabaseManager};

use super::archive::{Archive, Entry, Holds, Refused};
use super::earlier::{self, Fate, Foreign};
use super::in_use::{Alone, Deleting, InUse, deleting};
use super::make::{self, Wanted, make};
use super::replaced::Current;
use super::restore::{Staged, fill};
use super::upgrade::{folder_beside, free_name, own_folder, own_tool};
use super::{RUNNING, Step, key, owner, place, replaced, sent, stored};
use crate::files::FilesOn;
use crate::migrations::SITE;

/// What a program returns that was told to stop.
const STOPPED: u8 = 130;

/// Put the site into one file: the database and all pictures. The site can go on running meanwhile.
///
/// The file is an ordinary tar file. Whoever has it has everything on the site, also what isn't published and
/// everyone's email address, so keep it as safe as the server. It doesn't have your settings.
#[command("backup")]
pub async fn back_up(
    /// Where to put it. Without this, it goes into the folder `backups` beside the database.
    file: Option<PathBuf>,
    /// Replace the file if it's there.
    #[arg(long)]
    overwrite: bool,
    /// Only the pictures, for a site whose database is copied with its own tool.
    #[arg(long)]
    pictures: bool,
    manager: Inject<DatabaseManager>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let db = db::default_connection()?;
    let database = place::sqlite_file(&db);
    if database.is_none() && !pictures {
        explain_other_databases(&db, console);
        return Ok(1);
    }
    let Some(release) = Migrator::new(db.clone(), &SITE).release().await? else {
        console.error("There is nothing to back up: this database has no site yet.");
        return Ok(1);
    };
    let to = match (file, &database) {
        (Some(file), _) => std::path::absolute(file)?,
        (None, Some(database)) => free_name(&own_folder(database)?, "componentor-", ""),
        (None, None) => {
            console.error("Add where the file should go, such as `backup pictures.tar --pictures`.");
            return Ok(1);
        }
    };
    let files = FilesOn::chosen()?;
    if !may_go_to(&to, database.as_deref(), &files, console)? {
        return Ok(1);
    }
    // Ours to make, also where nobody can, as in the image, which has no shell. Any other folder that isn't there is more
    // likely a wrong name, or a disk that isn't connected.
    let folder = std::path::absolute(place::folder(&to))?;
    if own_folders(database.as_deref()).contains(&folder) {
        place::private_folder(&folder)?;
    }
    if let Err(error) = std::fs::read_dir(&folder)
        && matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
    {
        console.error(format!(
            "There's no folder `{}`, so there is no backup. Make the folder first, or look for a typo in its name. If \
             it's on another disk, look whether that is connected.",
            folder.display()
        ));
        return Ok(1);
    }
    let mut site = None;
    if let Some(database) = &database {
        // Whoever restores this elsewhere with the same storage would find that it's nobody's.
        if let Err(error) = owner::claim(&files, database).await {
            console.warn(format!(
                "Nobody knows now that the pictures belong to this site, because that couldn't be written down. \
                 Another site with the same storage could delete them. What went wrong: {error:#}"
            ));
        }
        site = owner::id(database).ok();
    }
    // A newer version may have changed the database already, while this one still runs.
    let version = release.max(env!("CARGO_PKG_VERSION").parse::<Release>()?);
    let holds = if pictures { Holds::Pictures } else { Holds::Site };
    let wanted = Wanted {
        db: &db,
        manager: &manager,
        files: Some(&files),
        about: make::about(holds, version.to_string())?.from_site(site),
        database: database.as_deref().filter(|_| !pictures),
        to: &to,
        overwrite,
    };
    let mut progress = Progress::default();
    let stop = console.shutdown();
    let say = &mut |step: Step<'_>| progress.say(step, console);
    // Dropping it halfway removes what it wrote.
    let made = tokio::select! {
        made = make(wanted, say) => made,
        () = stop => {
            console.error("Stopped, so there is no backup.");
            return Ok(STOPPED);
        }
    };
    let made = made.map_err(|error| {
        if error.is::<std::io::Error>() {
            error.context("The backup can't be written, so there is none")
        } else {
            error
        }
    })?;
    warn_about(
        "missing",
        &made.missing,
        "They aren't in the backup, because the storage doesn't have them",
        console,
    );
    warn_about(
        "damaged",
        &made.damaged,
        "They aren't what they were when they were uploaded. They're in the backup as they are now. An older backup \
         may have good ones, so keep it",
        console,
    );
    warn_about(
        "unreadable",
        &made.unreadable,
        "The storage has them, but they can't be read, so they aren't in the backup. Look at who may read them, and at \
         the disk. An older backup may have them, so keep it",
        console,
    );
    if let Some(instead) = &made.instead {
        console.error(format!(
            "`{}` wasn't replaced: it {}. {}",
            to.display(),
            instead.why,
            match instead.why {
                Foreign::NoBackup => "Nothing in it was changed.",
                Foreign::Lack(_) => "It may be the only good one, so nothing in it was changed.",
            }
        ));
        console.line(format!("The new backup is `{}`.", instead.at.display()));
        if let Some(older) = &made.older {
            console.line(format!(
                "The one that had this name is `{}` now: it {}.",
                older.at.display(),
                older.why
            ));
            console.line(older.why.may_go());
        }
        if instead.why == Foreign::NoBackup {
            console.line("Look at what that file is. Move it away, or give the backups another name.");
        } else {
            console.line(
                "If something was lost here, restore the earlier one. If all is as it should be, move the earlier one",
            );
            console.line("away, and the next backup gets its name.");
        }
        tell_what_is_kept(&to, console)?;
        return Ok(1);
    }
    let what = if pictures { "The pictures are" } else { "The site is" };
    console.success(format!(
        "{what} backed up, {} in all, with {}.",
        place::size(made.size),
        count(made.pictures, "file of pictures", "files of pictures"),
    ));
    console.line(to.display().to_string());
    if let Some(older) = &made.older {
        console.warn(format!("The earlier `{}` {}.", to.display(), older.why));
        console.line(format!("It was kept, and is now `{}`.", older.at.display()));
        console.line(older.why.may_go());
    }
    if overwrite {
        tell_what_is_kept(&to, console)?;
    }
    let left = make::left_in(place::folder(&to));
    if !left.perhaps.is_empty() {
        console.warn(
            "This disk can't lock files, so nobody can tell whether another backup is still writing these. If none is, \
             delete them, because they can have everyone's data in them:",
        );
        for path in left.perhaps {
            console.line(path.display().to_string());
        }
    }
    if !left.behind.is_empty() {
        console.warn(
            "A backup that was stopped left these behind. They can have everyone's data in them, so delete them:",
        );
        for path in left.behind {
            console.line(path.display().to_string());
        }
    }
    if !pictures {
        console.info(
            "Keep your settings too, in another place: above all APP_KEY and APP_URL. The backup doesn't have them. \
             Without the same APP_KEY nobody's recovery codes work after restoring, and without the same address \
             nobody's passkeys do.",
        );
    }
    Ok(0)
}

/// The only places for backups inside the site's own folders.
fn own_folders(database: Option<&Path>) -> Vec<PathBuf> {
    let mut folders = vec![config().app.base_path.join("storage/backups")];
    folders.extend(database.map(folder_beside));
    folders
}

/// Nothing deletes these by itself, so people must know that they are there.
fn tell_what_is_kept(to: &Path, console: &mut Console) -> laravel::Result<()> {
    let kept = earlier::kept_beside(to)?;
    if kept.is_empty() {
        return Ok(());
    }
    console.info(format!(
        "{} with `.older-` in the name beside it, {} in all. Nothing deletes them by itself, and they still have what \
         was deleted here since, also about people.",
        count(kept.len(), "earlier backup is kept", "earlier backups are kept"),
        place::size(kept.iter().map(|(_, size)| size).sum())
    ));
    Ok(())
}

/// Whether a backup can be written there. `--overwrite` is for an earlier one, and not for what the site needs.
fn may_go_to(to: &Path, database: Option<&Path>, files: &FilesOn, console: &mut Console) -> laravel::Result<bool> {
    let storage = config().app.base_path.join("storage");
    let except = own_folders(database);
    let own = except[except.len() - 1].clone();
    let folders: Vec<_> = files.folder()?.into_iter().chain([storage]).collect();
    if !place::is_the_sites(to, database, &folders, &except) {
        return Ok(true);
    }
    console.error(format!(
        "`{}` belongs to the site itself, so no backup can go there. Choose another place. In the site's own folders, \
         that is only `{}`.",
        to.display(),
        own.display()
    ));
    Ok(false)
}

fn explain_other_databases(db: &Connection, console: &mut Console) {
    console.error(format!(
        "Componentor can only copy SQLite databases itself. This site uses {}, which has a tool of its own:",
        db.driver_name()
    ));
    console.line("1. Copy the pictures:   backup pictures.tar --pictures");
    console.line(format!("2. Copy the database:   {}", own_tool(db.driver())));
    console.line("To restore, use the database's own tool first, then `restore pictures.tar`, and then `logout`.");
    console.line("In this order a picture that is deleted meanwhile is only extra. One that is added is missing, so");
    console.line("run step 1 again if people upload while you copy.");
}

/// Put a backup in the place of this site. The site must be stopped.
///
/// The whole backup is checked before anything changes, and the site that was here is kept beside it. Everyone is
/// signed out, and AI tools must be connected again.
#[command("restore")]
pub async fn restore(
    /// The file that `backup` made, or a copy from before an upgrade. With `-`, it's what is sent to the program, as in
    /// `restore - < site.tar`, for a container that can't see the file.
    file: PathBuf,
    /// Don't ask before the site is replaced.
    #[arg(long)]
    force: bool,
    in_use: Inject<InUse>,
    manager: Inject<DatabaseManager>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let db = db::default_connection()?;
    let is_sent = file.as_os_str() == sent::NAME;
    let mut sent_to = None;
    let opened = if is_sent {
        // Beside the database, where there must be room for the site anyway.
        let storage = config().app.base_path.join("storage");
        let folder = place::sqlite_file(&db).map_or(storage, |database| place::folder(&database).to_owned());
        let first = sent::first_part(&folder);
        sent_to = Some(folder);
        first
    } else {
        std::fs::File::open(&file).map_err(|error| cannot_read(&file, &error))
    };
    let mut opened = match opened {
        Ok(opened) => opened,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    // What can be known at once comes before reading all of it, which takes a while for a large one.
    let about = match Archive::about(&mut opened) {
        Ok(about) => about,
        Err(refused) => return Ok(refuse(&refused, console)),
    };
    let program: Release = env!("CARGO_PKG_VERSION").parse()?;
    if about
        .version
        .parse::<Release>()
        .map_or(true, |version| version > program)
    {
        console.error(format!(
            "This backup is from version {}, and this is version {program}. Install that version or a newer one, and \
             restore it with that. Nothing was changed.",
            about.version.escape_debug()
        ));
        return Ok(1);
    }
    let (mut target, mut nobody_knows) = (None, false);
    if about.holds != Holds::Pictures {
        let Some(database) = place::sqlite_file(&db) else {
            console.error(format!(
                "This backup has a SQLite database, and this site uses {}. Restore it to a site with SQLite. Nothing \
                 was changed.",
                db.driver_name()
            ));
            return Ok(1);
        };
        let alone = match in_use.alone(&database)? {
            Alone::Yes(lock) => Some(lock),
            Alone::No => {
                console.error(RUNNING);
                return Ok(1);
            }
            Alone::NobodyKnows => {
                nobody_knows = true;
                console.warn(
                    "This disk can't lock files, so nobody can tell whether the site is running. Go on only when you \
                     have stopped it yourself, and every other program that uses its database.",
                );
                None
            }
        };
        place::same_owner(&database)?;
        db.close().await;
        target = Some((database, alone));
    }

    if let Some(folder) = sent_to {
        console.step("Receiving the backup...");
        let (file, received) = tokio::task::spawn_blocking(move || {
            let received = sent::the_rest(&mut opened, &folder);
            (opened, received)
        })
        .await?;
        if let Err(problem) = received {
            console.error(problem);
            return Ok(1);
        }
        opened = file;
    }
    console.step("Checking the backup...");
    let archive = match tokio::task::spawn_blocking(move || Archive::check(opened)).await? {
        Ok(archive) if archive.about == about => archive,
        Ok(_) => return Ok(refuse(&Refused::Damaged("it was changed meanwhile".into()), console)),
        Err(refused) => return Ok(refuse(&refused, console)),
    };
    match (&archive.database, target) {
        (Some(entry), Some((database, _alone))) => {
            let sure = Sure {
                force,
                nobody_knows,
                is_sent,
            };
            replace(&archive, entry, &database, &manager, sure, console).await
        }
        _ => put_pictures(&archive, &db, console).await,
    }
}

fn cannot_read(file: &Path, error: &std::io::Error) -> String {
    let file = file.display();
    if error.kind() != ErrorKind::PermissionDenied {
        return format!("`{file}` can't be read: {error}.");
    }
    #[cfg(unix)]
    let who = format!(", which is user {} here", rustix::process::getuid().as_raw());
    #[cfg(not(unix))]
    let who = "";
    format!(
        "`{file}` belongs to somebody else, and this program{who}, may not read it. Send it instead, from where you \
         can: `restore - < site.tar`. With Docker, that is `docker run -i --rm` with the site's volume and image, and \
         `restore - < site.tar` at the end. Nothing was changed."
    )
}

fn refuse(refused: &Refused, console: &mut Console) -> u8 {
    console.error(format!("{refused} Nothing was changed."));
    1
}

async fn put_pictures(archive: &Archive, db: &Connection, console: &mut Console) -> laravel::Result<u8> {
    if Migrator::new(db.clone(), &SITE).release().await?.is_none() {
        console.error("This backup has only pictures. Restore the database first, with its own tool.");
        return Ok(1);
    }
    let mut progress = Progress::default();
    let filled = fill(archive, db, &FilesOn::chosen()?, &mut |step| {
        progress.say(step, console)
    })
    .await?;
    console.success(format!(
        "{} restored. {} there already.",
        count(filled.written, "file", "files"),
        filled.were_there
    ));
    warn_about("still damaged", &filled.damaged, STILL_DAMAGED, console);
    if let Some(kept) = filled.kept {
        console.info(format!(
            "Damaged files were replaced. They're kept in `{}.files`, until `restore:clean-up` deletes them.",
            kept.display()
        ));
    }
    if filled.unknown > 0 {
        console.warn(format!(
            "{} left out, because this site doesn't have the pictures. If it should, restore its database first.",
            count(filled.unknown, "file was", "files were")
        ));
    }
    Ok(0)
}

const STILL_DAMAGED: &str = "Neither the backup nor the storage has them as they were uploaded. An older backup may";

/// What the person has said, or must say.
#[derive(Clone, Copy)]
struct Sure {
    force: bool,
    /// Whether the site is stopped.
    nobody_knows: bool,
    /// The backup comes from where an answer would come from.
    is_sent: bool,
}

async fn replace(
    archive: &Archive,
    entry: &Entry,
    database: &Path,
    manager: &DatabaseManager,
    sure: Sure,
    console: &mut Console,
) -> laravel::Result<u8> {
    let knows_key = match &archive.about.key {
        Some(fingerprint) => key::is_known(fingerprint)?,
        None => false,
    };
    let files = FilesOn::chosen()?;
    let mut progress = Progress::default();
    let stop = console.shutdown();
    let say = &mut |step: Step<'_>| progress.say(step, console);
    let mut staged = tokio::select! {
        staged = Staged::prepare(archive, entry, &files, manager, database, knows_key, say) => staged?,
        () = stop => {
            console.error("Stopped. Nothing was changed.");
            return Ok(STOPPED);
        }
    };

    console.info(format!(
        "This backup is from {}, made with version {}.",
        archive.about.made_at.escape_debug(),
        archive.about.version
    ));
    if !knows_key {
        console.warn(
            "It was made with another APP_KEY. Everything is restored but people's recovery codes, which can't work \
             with this one. They are deleted, and people can make new ones in the dashboard. To keep them, stop here, \
             set the APP_KEY of that site or add it to APP_PREVIOUS_KEYS, and restore again. In an empty place, \
             `restore:settings` puts back a copy of its settings before anything else.",
        );
    }
    warn_about(
        "missing",
        &staged.missing,
        "They are neither in the backup nor in the storage",
        console,
    );
    warn_about("damaged", &staged.damaged, STILL_DAMAGED, console);
    if owner::is_anothers(&files, database).await? {
        console.warn(
            "The storage for pictures belongs to another site. If that one is still in use, this one shares its \
             pictures: it can show them and add some, but deletes none. If that one is gone for good and this one \
             takes its place, run `pictures:take-over` afterwards.",
        );
    }
    if owner::is_nobodys(&files).await? {
        console.warn(
            "The storage for pictures doesn't say which site it belongs to. If another site uses it too, stop here and \
             run `backup` there first. Otherwise this one gets it, and deletes pictures that the other still needs.",
        );
    }
    if staged.is_unsure {
        if sure.force {
            console.error(
                "The database here is damaged, and this disk can't tell whether another program has it open. Stop \
                 every program that uses it, and run this again without `--force` and with the name of a file, so that \
                 somebody can say so. Nothing was changed.",
            );
            return Ok(1);
        }
        console.warn(
            "The database here is damaged, and this disk can't tell whether another program has it open. Go on only \
             when you're certain that none does.",
        );
    }
    if (staged.replaces() || sure.nobody_knows) && !sure.force {
        if staged.replaces() {
            console.warn(
                "It takes the place of the site that is here now. People who were removed since then, and roles, \
                 passkeys and passwords that were changed, are again as they were.",
            );
        }
        if sure.is_sent {
            console.error(
                "Nobody can answer whether that's right, because the answer would come from where the backup does. If \
                 it is, add `--force`. Nothing was changed.",
            );
            return Ok(1);
        }
        if !console.confirm("Replace this site?").default(false).await? {
            console.info("Nothing was changed. Where nobody can answer, add `--force`.");
            return Ok(1);
        }
    }
    let stop = console.shutdown();
    let say = &mut |step: Step<'_>| progress.say(step, console);
    tokio::select! {
        put = staged.put_pictures(say) => put?,
        () = stop => {
            console.error("Stopped. The site is as it was.");
            return Ok(STOPPED);
        }
    }
    let restored = staged.change_places(&mut |step| progress.say(step, console)).await?;
    console.success(format!(
        "The site is restored, with {} put back. You can start it now.",
        count(restored.pictures, "file of pictures", "files of pictures")
    ));
    warn_about(
        "still unreadable",
        &restored.stuck,
        "The backup has them, but they couldn't be put in the place of what is there. Look at who may write there, and \
         restore again",
        console,
    );
    console.info("Everyone is signed out, and AI tools must be connected again. `login` makes a link to sign in with.");
    if archive.about.site.is_some() && archive.about.site != owner::id(database).ok() {
        console.info(
            "This is another site than the one that the backup is from, as far as backups can tell. So give its own \
             backups another name: `--overwrite` never replaces those of the other one.",
        );
    }
    if let Some(kept) = restored.kept {
        console.info(format!(
            "What was here is kept in `{}`. When you don't need it any more, `restore:clean-up` deletes it.",
            replaced::shown(&kept).display()
        ));
    }
    Ok(0)
}

/// Delete the sites that `restore` replaced, with the pictures that only they have.
///
/// The server only deletes one by itself when it has run for 90 days since then, the site has everything that is in it,
/// and another good copy stays. Most replaced sites have something of their own, and stay until you run this. The same
/// goes for copies from before an upgrade, which you delete yourself.
#[command("restore:clean-up")]
pub async fn clean_up(
    /// Don't ask before they are deleted.
    #[arg(long)]
    force: bool,
    manager: Inject<DatabaseManager>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let db = db::default_connection()?;
    let kept = replaced::list(&replaced::base(&db))?;
    if kept.is_empty() {
        console.info("There is nothing to delete.");
        return Ok(0);
    }
    let files = FilesOn::chosen()?;
    // With another database, only damaged files are ever kept.
    let mut current = None;
    if let Some(database) = place::sqlite_file(&db) {
        if owner::is_anothers(&files, &database).await? {
            console.error(format!("{} Nothing was deleted.", owner::ANOTHERS));
            return Ok(1);
        }
        match Current::look(&database, &manager).await? {
            Ok(site) => current = Some(site),
            Err(problem) => {
                console.error(format!(
                    "{problem} So the pictures of a replaced site could be all that is left. Nothing was deleted."
                ));
                for one in &kept {
                    console.line(one.shown().display().to_string());
                }
                console.line("To go back to one of these, stop the site and give the file the name of its database:");
                console.line(database.display().to_string());
                return Ok(1);
            }
        }
    }
    for one in &kept {
        let mut line = format!("{} ({}", one.shown().display(), place::size(one.bytes));
        if let Some(current) = &current
            && let Some(only) = current.lacks(one, &manager).await?
        {
            line += &format!(", and {}", count(only.len(), ONLY[0], ONLY[1]));
        }
        console.line(line + ")");
    }
    let known = stored::Pictures::of(&db).await?;
    let mut lost = Vec::new();
    for one in &kept {
        let fate = match &current {
            Some(current) => current.look_at(one, &manager).await?,
            None => replaced::look_at_files(one, &known)?,
        };
        let why = match fate {
            Fate::MayGo => continue,
            Fate::IsKept(why) => why.beside("the site"),
            Fate::Stays(why) => why.to_string(),
        };
        lost.push(format!("`{}` {why}.", one.shown().display()));
    }
    for why in &lost {
        console.warn(why);
    }
    if force && !lost.is_empty() {
        console.error("So only a person can say that it goes: run this without `--force`. Nothing was deleted.");
        return Ok(1);
    }
    if !force {
        if let Some(current) = &current {
            console.info(format!(
                "The site that stays has {} people, {} entries and {} pictures.",
                current.people, current.entries, current.pictures
            ));
        }
        let question = "Delete these for good, with the pictures that only they have?";
        if !console.confirm(question).default(false).await? {
            console.info("Nothing was deleted. Where nobody can answer, add `--force`.");
            return Ok(1);
        }
    }
    // Not while a backup reads the pictures.
    let _alone = match deleting()? {
        Deleting::Allowed(lock) => lock,
        Deleting::NotNow => {
            console.error("A backup is being made, which may need the pictures. Try again when it's done.");
            return Ok(1);
        }
    };
    for one in &kept {
        let shown = one.shown();
        let removed = replaced::remove(one, current.as_ref(), &files, &manager).await?;
        if removed.is_unreadable {
            console.warn(format!(
                "`{}` is damaged, so nobody knows which pictures only it had. If there are any, they stay in the \
                 storage.",
                shown.display()
            ));
        }
        console.success(format!(
            "Deleted `{}` and {}.",
            shown.display(),
            count(removed.pictures, ONLY[0], ONLY[1])
        ));
    }
    if let Some(current) = current {
        current.close().await;
    }
    Ok(0)
}

const ONLY: [&str; 2] = ["picture that only it had", "pictures that only it had"];

/// Let this site delete pictures in a storage that belonged to another one, such as after moving to a new server.
///
/// Two sites with one S3 bucket would delete each other's pictures, so only one of them deletes any. Use it only when
/// the other one is gone for good.
#[command("pictures:take-over")]
pub async fn take_over(
    /// Don't ask before.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let files = FilesOn::chosen()?;
    let database = place::sqlite_file(&db::default_connection()?);
    let Some(database) = database.filter(|_| files.folder().is_ok_and(|folder| folder.is_none())) else {
        console.info("Nothing to do: only sites with SQLite and with pictures in S3 keep track of this.");
        return Ok(0);
    };
    if !force {
        let question = "Is the other site gone for good? If it isn't, this one can delete pictures that it needs.";
        if !console.confirm(question).default(false).await? {
            console.info("Nothing was changed. Where nobody can answer, add `--force`.");
            return Ok(1);
        }
    }
    owner::take_over(&files, &database).await?;
    console.success("The pictures belong to this site now.");
    Ok(0)
}

/// Sign everyone out, disconnect all AI tools, and end all links that were given out.
///
/// Use it after you restored the database with another tool than `restore`: an old database brings back logins that
/// had ended.
#[command("logout")]
pub async fn log_out(console: &mut Console) -> laravel::Result<()> {
    let db = db::default_connection()?;
    db.transaction(async |_| {
        stored::end_logins(&db).await?;
        stored::write_down(&db, Action::EveryoneSignedOut).await
    })
    .await?;
    console
        .success("Everyone is signed out, and AI tools must be connected again. `login` makes a link to sign in with.");
    Ok(())
}

/// Tells whoever waits what is going on. Pictures can be many, so only every tenth part of them is worth a line.
#[derive(Default)]
struct Progress {
    tenths: usize,
}

impl Progress {
    fn say(&mut self, step: Step<'_>, console: &mut Console) {
        match step {
            Step::Migrating(line) => console.step(line),
            Step::DatabaseReady => console.step("Comparing the pictures with those in the storage..."),
            Step::Written => console.step("Checking what was written..."),
            Step::Picture { done, all } => {
                let tenths = 10 * done / all.max(1);
                if tenths > self.tenths && all >= 10 {
                    self.tenths = tenths;
                    console.step(format!("Pictures: {done} of {all} files"));
                }
            }
            _ => {}
        }
    }
}

fn count(number: usize, one: &str, several: &str) -> String {
    match number {
        0 => format!("no {several}"),
        1 => format!("1 {one}"),
        _ => format!("{number} {several}"),
    }
}

/// A few names are enough to look into it.
const SHOWN: usize = 10;

fn warn_about(what: &str, missing: &[FilePath], why: &str, console: &mut Console) {
    if missing.is_empty() {
        return;
    }
    console.warn(format!(
        "{} {what}. {why}:",
        count(missing.len(), "file of a picture is", "files of pictures are")
    ));
    for path in missing.iter().take(SHOWN) {
        console.line(path.as_str());
    }
    if missing.len() > SHOWN {
        console.line(format!("and {} more", missing.len() - SHOWN));
    }
}
