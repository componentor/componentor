//! One folder with everything in it, for whoever starts the program and has set up nothing.
//!
//! Settings are environment variables, for a server that somebody runs with care. Someone who just downloaded the
//! program has none. Then the program makes a folder, writes a key for the site into it, and uses a SQLite database
//! there:
//!
//! | In the folder | What it is |
//! |---|---|
//! | `storage/settings.env` | the site's key and other settings, for its owner only |
//! | `storage/settings.env.older-<time>` | what `restore:settings` replaced there |
//! | `storage/app/database.sqlite` | everything but the pictures |
//! | `storage/app/private/` | the pictures |
//!
//! The folder is `Componentor` in the person's home folder, or what `APP_BASE_PATH` says, as in the image. It's all
//! in `storage/`, so one volume is enough for a container.
//!
//! None of this happens when `DATABASE_URL` is in the environment: then somebody has set up the server themselves.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use laravel::config::Env;
use laravel::crypt::{Cipher, Encrypter};
use laravel::time::Timestamp;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use crate::backup::place;

/// The option of `serve` that is remembered.
pub const PORT: &str = "--port";
const DEFAULT_PORT: &str = "8000";
/// Under the folder. In `storage`, so that it's on the same volume as what the key is for.
const SETTINGS: &str = "storage/settings.env";
const DATABASE: &str = "storage/app/database.sqlite";
/// These begin a site, and all others need one.
const BEGINNERS: [&str; 4] = ["serve", "setup", "migrate", "restore"];
/// What a path may have in the address of a database.
const IN_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// How the program was started.
#[derive(Debug, Clone, Default)]
pub struct Called {
    pub environment: BTreeMap<String, String>,
    /// Without the program's own name.
    pub arguments: Vec<String>,
    /// Built for working on Componentor. Those have their settings in a file of their own.
    pub is_for_developers: bool,
}

impl Called {
    /// Whether the settings are in the site's folder, because nobody has set up anything else.
    fn has_own_folder(&self) -> bool {
        self.get("DATABASE_URL").is_none() && (!self.is_for_developers || self.get("APP_BASE_PATH").is_some())
    }

    /// The folder of a site that can keep other versions of the program (record 0012, Decision 11). None for a container,
    /// which is replaced as a whole, for somebody who works on Componentor, and where nobody has said which folder.
    #[must_use]
    pub fn place_for_programs(&self) -> Option<PathBuf> {
        let has_place = self.has_own_folder() || self.get("APP_BASE_PATH").is_some();
        if !cfg!(unix) || self.is_for_developers || self.get("COMPONENTOR_IN_CONTAINER").is_some() || !has_place {
            return None;
        }
        // The server says what is wrong with it.
        folder(self).ok()
    }

    #[must_use]
    pub fn now() -> Self {
        let text = |text: OsString| text.into_string().ok();
        Self {
            environment: std::env::vars_os()
                .filter_map(|(name, value)| Some((text(name)?, text(value)?)))
                .collect(),
            arguments: std::env::args_os().skip(1).filter_map(text).collect(),
            is_for_developers: cfg!(debug_assertions),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        let value = self.environment.get(name)?;
        (!value.is_empty()).then_some(value)
    }

    /// The command, unless this only asks what there is.
    pub(crate) fn command(&self) -> Option<&str> {
        let asks = |word: &String| matches!(word.as_str(), "--help" | "-h" | "--version" | "-V");
        if self.arguments.iter().any(asks) {
            return None;
        }
        match self.arguments.first() {
            Some(word) if !word.starts_with('-') => {
                Some(word.as_str()).filter(|word| !matches!(*word, "help" | "list" | "key:generate"))
            }
            _ => Some("serve"),
        }
    }

    /// The port in the arguments, if it's one.
    fn port(&self) -> Option<&str> {
        let mut words = self.arguments.iter();
        let found = words.find_map(|word| match word.strip_prefix(PORT)? {
            "" => Some(None),
            rest => rest.strip_prefix('=').map(Some),
        })?;
        let port = found.or_else(|| words.next().map(String::as_str))?;
        port.parse::<u16>().ok().filter(|port| *port != 0).map(|_| port)
    }
}

/// The settings to start with, or nothing when they are in the environment. The error is for people.
///
/// # Errors
///
/// When the folder can't be made or read, or when there is no site in it yet for the command.
pub fn settings() -> Result<Option<Env>, String> {
    let settings = settings_for(&Called::now())?;
    Ok(settings.map(|settings| settings.into_iter().collect()))
}

/// # Errors
///
/// As for [`settings`].
pub fn settings_for(called: &Called) -> Result<Option<BTreeMap<String, String>>, String> {
    if !called.has_own_folder() {
        return Ok(None);
    }
    let folder = folder(called)?;
    let mut all = called.environment.clone();
    all.retain(|_, value| !value.is_empty());
    if let Some(command) = called.command() {
        let begins = BEGINNERS.contains(&command);
        for (name, value) in in_file(&folder, begins, called.get("APP_KEY").is_some())? {
            all.entry(name).or_insert(value);
        }
        if let Some(port) = called.port().filter(|_| command == "serve") {
            all.insert("SERVER_PORT".into(), port.into());
        }
    } else {
        // Whoever asks for help needs no site. The key is for nothing, and so is the database.
        all.entry("APP_KEY".into()).or_insert_with(new_key);
        all.insert("DATABASE_URL".into(), "sqlite::memory:".into());
    }
    let folder = folder
        .to_str()
        .ok_or("The name of the site's folder has signs that can't be read.")?;
    let port = all.get("SERVER_PORT").map_or(DEFAULT_PORT, String::as_str).to_owned();
    let address = format!("http://localhost:{port}");
    let database = format!(
        "sqlite://{}?mode=rwc",
        utf8_percent_encode(&format!("{folder}/{DATABASE}"), IN_PATH)
    );
    for (name, value) in [
        ("APP_NAME", "Componentor"),
        ("APP_ENV", "production"),
        ("APP_DEBUG", "false"),
        ("APP_CIPHER", "aes-256-gcm"),
        ("APP_BASE_PATH", folder),
        ("APP_URL", &address),
        ("SERVER_PORT", &port),
        ("DB_CONNECTION", "default"),
        ("DATABASE_URL", &database),
        ("MIGRATE_ON_START", "true"),
        ("LOG_CHANNEL", "stderr"),
        ("SESSION_DRIVER", "database"),
        ("CACHE_STORE", "database"),
        ("QUEUE_CONNECTION", "database"),
        ("BROADCAST_CONNECTION", "log"),
        ("FILESYSTEM_DISK", "local"),
        ("MAIL_MAILER", "log"),
    ] {
        if !all.contains_key(name) {
            all.insert(name.into(), value.to_owned());
        }
    }
    Ok(Some(all))
}

/// Remember the port that this program was started with, or a link from `login` would lead to another one. It's called when the
/// port is the site's, because one that another program has is no use the next time either. And it's called before the
/// first answer, so that whoever gets one can ask for a link. The site runs without it, too.
pub fn remember_port() {
    if let Err(error) = remember_port_of(&Called::now()) {
        tracing::error!("The port isn't remembered: {error}");
    }
}

/// # Errors
///
/// When the site's own file can't be read or written.
pub fn remember_port_of(called: &Called) -> Result<(), String> {
    let port = called.port().filter(|_| called.command() == Some("serve"));
    let (Some(port), true) = (port, called.has_own_folder()) else {
        return Ok(());
    };
    let file = settings_file(&folder(called)?)?;
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        // Somebody has deleted it since the start. A new one would have no key.
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(cannot("read", &file, &error)),
    };
    if value(&text, "SERVER_PORT", &file)?.as_deref() == Some(port) {
        return Ok(());
    }
    store(&file, &with(&text, "SERVER_PORT", port), false)
        .map(|_| ())
        .map_err(|error| cannot("write", &file, &error))
}

/// What came of [`put_back`].
#[derive(Debug, PartialEq, Eq)]
pub struct PutBack {
    pub done: String,
    /// What a person should look at.
    pub warning: Option<String>,
}

/// Put back a copy of a site's own file, such as on a new computer. The error says why it wasn't done.
///
/// This comes before the site itself, so it isn't one of the app's commands: those need a key to begin with. A file
/// that is there is never lost. It gets another name.
///
/// # Errors
///
/// When it isn't one, or when there is a site with another key.
pub fn put_back(called: &Called, text: &str) -> Result<PutBack, String> {
    if !called.has_own_folder() {
        return Err("The settings of this site are environment variables, so there's no file to put them in.".into());
    }
    let folder = folder(called)?;
    let file = settings_file(&folder).map_err(|problem| format!("{problem} Nothing was changed."))?;
    let sent = Path::new("settings.env");
    let new = read(text, sent)?;
    let key = first(&new, "APP_KEY").filter(|key| is_key(key));
    let Some(key) = key else {
        return Err("This isn't a copy of a site's settings, because it has no APP_KEY. Nothing was changed.".into());
    };
    let old_text = match std::fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(cannot("read", &file, &error)),
    };
    let old = old_text
        .as_deref()
        .map(|old| read(old, &file).map_err(|problem| format!("{problem} Nothing was changed.")))
        .transpose()?
        .unwrap_or_default();
    if first(&old, "APP_KEY").is_some_and(|old| old != key)
        && let Some(place) = place_of_a_site(&folder, &old)
    {
        return Err(format!(
            "The site here has another key: {place}. What is encrypted with that key couldn't be read any more. Put \
             settings back before the site itself, in an empty place. Nothing was changed.",
        ));
    }
    // The program and most editors end the last line, so this one may be only a part of what it was.
    let last = new.last().filter(|_| !text.ends_with('\n'));
    let warning = last.map(|(name, _)| {
        format!(
            "The last line, which begins with {name}, has no line break at its end. If the copy was cut off there, that \
             value is wrong, and more may be missing. Look at it in `{}`.",
            file.display()
        )
    });
    if old_text.as_deref() == Some(text) {
        let done = format!("The settings in `{}` are the same already.", file.display());
        return Ok(PutBack { done, warning });
    }
    let storage = place::folder(&file);
    place::private_folder(storage).map_err(|error| cannot("write in", storage, &error))?;
    let kept = match &old_text {
        Some(old) => Some(keep(&file, old).map_err(|error| cannot("write in", storage, &error))?),
        None => None,
    };
    if !store(&file, text, old_text.is_none()).map_err(|error| cannot("write", &file, &error))? {
        return Err(format!(
            "Another program has just made `{}`. Nothing was changed.",
            file.display()
        ));
    }
    let mut done = format!("The settings are in `{}`.", file.display());
    if let Some(kept) = kept {
        write!(done, " Those that were there are in `{}`.", kept.display()).expect("a text takes everything");
        for (what, names) in differences(&old, &new) {
            write!(done, "\n{what}: {}", names.join(", ")).expect("a text takes everything");
        }
    }
    Ok(PutBack { done, warning })
}

/// Where a site is that needs the key in these settings, for people. A database that the settings name counts whatever
/// it is, because it can be on another disk or another server, and doesn't have to answer now.
fn place_of_a_site(folder: &Path, settings: &[(String, String)]) -> Option<String> {
    if first(settings, "DATABASE_URL").is_some() {
        // Not the address itself, because it can have a password in it.
        return Some("its settings name a database with DATABASE_URL".to_owned());
    }
    folder
        .join(DATABASE)
        .symlink_metadata()
        .is_ok()
        .then(|| format!("it's in `{}`", folder.display()))
}

/// Keep a copy of a file beside it, only for its owner, under a name that nothing has.
fn keep(file: &Path, text: &str) -> std::io::Result<PathBuf> {
    let first = place::beside(file, &format!(".older-{}", place::stamp_of(Timestamp::now())));
    // Each has the second in its name, so hardly more than one is ever taken.
    for number in 1..100 {
        let older = match number {
            1 => first.clone(),
            _ => place::beside(&first, &format!("-{number:02}")),
        };
        if store(&older, text, true)? {
            return Ok(older);
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// The names of the settings that are others after this, and never what they are.
fn differences(old: &[(String, String)], new: &[(String, String)]) -> Vec<(&'static str, Vec<String>)> {
    let names = |all: &[(String, String)]| -> BTreeSet<String> {
        let names = all.iter().map(|(name, _)| name);
        names.filter(|name| first(all, name).is_some()).cloned().collect()
    };
    let (before, after) = (names(old), names(new));
    let is_other = |name: &&String| first(old, name) != first(new, name);
    let lists = [
        (
            "Changed",
            before.intersection(&after).filter(is_other).cloned().collect(),
        ),
        ("New", after.difference(&before).cloned().collect()),
        (
            "Not there any more",
            before.difference(&after).cloned().collect::<Vec<_>>(),
        ),
    ];
    lists.into_iter().filter(|(_, names)| !names.is_empty()).collect()
}

/// Whether the cipher that we use takes it.
fn is_key(key: &str) -> bool {
    let bytes = key
        .strip_prefix("base64:")
        .and_then(|key| BASE64_STANDARD.decode(key).ok());
    bytes.is_some_and(|bytes| bytes.len() == 32)
}

/// The site's folder, as a whole path.
fn folder(called: &Called) -> Result<PathBuf, String> {
    let folder = match (called.get("APP_BASE_PATH"), called.get("HOME")) {
        (Some(folder), _) => PathBuf::from(folder),
        (None, Some(home)) => Path::new(home).join("Componentor"),
        (None, None) => {
            return Err("There's no home folder to keep the site in. Name a folder for it with APP_BASE_PATH.".into());
        }
    };
    std::path::absolute(&folder).map_err(|error| format!("`{}` can't be used: {error}", folder.display()))
}

/// The site's own file. When somebody made it a link, this is what it leads to, so that the link stays.
fn settings_file(folder: &Path) -> Result<PathBuf, String> {
    let file = folder.join(SETTINGS);
    let Ok(leads_to) = std::fs::read_link(&file) else {
        return Ok(file);
    };
    file.canonicalize().map_err(|error| {
        let (file, leads_to) = (file.display(), leads_to.display());
        if error.kind() == ErrorKind::NotFound {
            format!(
                "`{file}` is a link to `{leads_to}`, and nothing is there. Is a disk missing? Put the settings back \
                 there. Or delete the link, and put back a copy of them with `restore:settings`."
            )
        } else {
            format!("`{file}` is a link to `{leads_to}`, and that can't be used: {error}.")
        }
    })
}

/// How often to look again at what other programs change at the same moment. Each time, one of them was done.
const TRIES: usize = 10;

/// What the site's own file says. It's made if this may begin a site.
fn in_file(folder: &Path, begins: bool, has_key: bool) -> Result<Vec<(String, String)>, String> {
    let file = settings_file(folder)?;
    let has_database = folder.join(DATABASE).symlink_metadata().is_ok();
    // Another copy of the program may make the file at the same moment. Then this reads what that one wrote.
    for _ in 0..TRIES {
        let old = match std::fs::read_to_string(&file) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(cannot("read", &file, &error)),
        };
        if old.is_none() && !has_database && !begins {
            return Err(format!(
                "There's no site in `{}` yet. Start the program without a command to make one, or name the site's \
                 folder with APP_BASE_PATH.",
                folder.display()
            ));
        }
        let mut text = old.clone().unwrap_or_else(|| NEW.to_owned());
        if !has_key && value(&text, "APP_KEY", &file)?.is_none() {
            if has_database {
                // With a new key, what is encrypted with the old one can't be read, and nobody would know why.
                return Err(format!(
                    "The site in `{}` has a database, but its key is gone. If you have a copy of its settings, put it \
                     back with `restore:settings`. Or put the old APP_KEY in `{}`. If it's lost, put in a new one from \
                     `key:generate --show`. Then only the recovery codes stop working.",
                    folder.display(),
                    file.display(),
                ));
            }
            if value(&text, "DATABASE_URL", &file)?.is_some() {
                // The same, for a site that is somewhere else.
                return Err(format!(
                    "`{}` names a database with DATABASE_URL, but has no APP_KEY. If there's a site in that database, \
                     put back a copy of its settings with `restore:settings`, or its old APP_KEY. If it's a new one, \
                     add an APP_KEY from `key:generate --show`.",
                    file.display(),
                ));
            }
            text = with(&text, "APP_KEY", &new_key());
        }
        if begins {
            for needed in ["storage/app/private", "storage/logs"] {
                let needed = folder.join(needed);
                place::private_folder(&needed).map_err(|error| cannot("write in", &needed, &error))?;
            }
            if old.as_ref() != Some(&text)
                && !store(&file, &text, old.is_none()).map_err(|error| cannot("write", &file, &error))?
            {
                continue;
            }
        }
        return read(&text, &file);
    }
    Err(format!(
        "Other programs make `{}` and take it away again all the time. Stop them, and start again.",
        file.display()
    ))
}

fn value(text: &str, name: &str, file: &Path) -> Result<Option<String>, String> {
    Ok(first(&read(text, file)?, name).map(str::to_owned))
}

/// As for the environment, the first one counts.
fn first<'a>(settings: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut there = settings.iter().filter(|(_, value)| !value.is_empty());
    there.find_map(|(known, value)| (known == name).then_some(value.as_str()))
}

const NEW: &str = "\
# The settings of this site. Environment variables with the same names count for more than this file.
#
# APP_KEY encrypts what the site keeps secret. Keep a copy of this file in another place than the backups of the site,
# and don't show it to anyone.
";

fn new_key() -> String {
    Encrypter::generate_key(Cipher::Aes256Gcm)
}

fn read(text: &str, file: &Path) -> Result<Vec<(String, String)>, String> {
    let lines = dotenvy::from_read_iter(text.as_bytes());
    // The error would have the line, and that could be the key.
    lines.collect::<Result<_, _>>().map_err(|_| {
        format!(
            "A line in `{}` isn't a setting. Each is like NAME=value.",
            file.display()
        )
    })
}

/// The text with one setting changed, or added at its end. All else stays, also what people wrote.
fn with(text: &str, name: &str, value: &str) -> String {
    let line = format!("{name}={value}");
    let is_it = |line: &str| line.split_once('=').is_some_and(|(known, _)| known.trim() == name);
    let mut lines: Vec<_> = text.lines().map(|old| if is_it(old) { &line } else { old }).collect();
    if !text.lines().any(is_it) {
        lines.push(&line);
    }
    lines.join("\n") + "\n"
}

/// Write the file, whole or not at all, and only for its owner. False when it should be new and somebody else has just
/// made it.
fn store(file: &Path, text: &str, is_new: bool) -> std::io::Result<bool> {
    // A name of its own. In two containers with the same volume, the programs often have the same number.
    let mut random = [0; 8];
    getrandom::fill(&mut random)?;
    let new = place::beside(file, &format!(".{:016x}", u64::from_ne_bytes(random)));
    let done = (|| {
        let mut writing = place::private_file(&new)?;
        writing.set_len(0)?;
        writing.write_all(text.as_bytes())?;
        writing.sync_all()?;
        if is_new {
            match std::fs::hard_link(&new, file) {
                Ok(()) => {
                    place::remove(&new)?;
                    return place::sync_folder(place::folder(file)).map(|()| true);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(false),
                // Not every disk has links.
                Err(_) if file.symlink_metadata().is_ok() => return Ok(false),
                Err(_) => {}
            }
        }
        std::fs::rename(&new, file)?;
        place::sync_folder(place::folder(file)).map(|()| true)
    })();
    if !matches!(done, Ok(true)) {
        let _ = place::remove(&new);
    }
    done
}

fn cannot(what: &str, path: &Path, error: &std::io::Error) -> String {
    let path = path.display();
    if matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    ) {
        #[cfg(unix)]
        let who = format!(" The program runs as user {}.", rustix::process::getuid().as_raw());
        #[cfg(not(unix))]
        let who = "";
        return format!(
            "This may not {what} `{path}`, and the site must be kept somewhere.{who} Give that user the folder, or \
             name another with APP_BASE_PATH."
        );
    }
    format!("Can't {what} `{path}`: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called(folder: &Path, arguments: &[&str]) -> Called {
        Called {
            environment: BTreeMap::from([("HOME".into(), folder.to_str().unwrap().into())]),
            arguments: arguments.iter().map(|&word| word.into()).collect(),
            is_for_developers: false,
        }
    }

    fn with(mut called: Called, name: &str, value: &str) -> Called {
        called.environment.insert(name.into(), value.into());
        called
    }

    fn start(folder: &Path, arguments: &[&str]) -> BTreeMap<String, String> {
        settings_for(&called(folder, arguments)).unwrap().unwrap()
    }

    /// As if the site had been started.
    fn has_run(folder: &Path) {
        std::fs::write(folder.join("Componentor").join(DATABASE), "x").unwrap();
    }

    #[test]
    fn whoever_has_set_up_nothing_gets_a_folder_with_everything() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("Componentor");
        let first = start(home.path(), &[]);
        assert_eq!(first["APP_BASE_PATH"], folder.to_str().unwrap());
        assert_eq!(first["APP_URL"], "http://localhost:8000");
        assert_eq!(first["APP_ENV"], "production");
        assert_eq!(first["APP_DEBUG"], "false");
        assert_eq!(first["MIGRATE_ON_START"], "true");
        assert!(first["APP_KEY"].starts_with("base64:"));
        assert!(
            !first.contains_key("SERVER_HOST"),
            "only this computer can reach it, as is usual"
        );
        has_run(home.path());
        for again in [&[][..], &["login"], &["backup", "/x.tar"], &["serve"]] {
            assert_eq!(start(home.path(), again), first, "{again:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&folder), 0o700);
            assert_eq!(mode(&folder.join(SETTINGS)), 0o600);
        }
        let beside = std::fs::read_dir(folder.join("storage")).unwrap().count();
        assert_eq!(beside, 3, "app, logs and settings.env, and nothing half-written");
    }

    #[test]
    fn whoever_has_set_it_up_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let own = with(called(home.path(), &[]), "DATABASE_URL", "postgres://a");
        assert_eq!(settings_for(&own).unwrap(), None);
        let mut developer = called(home.path(), &[]);
        developer.is_for_developers = true;
        assert_eq!(settings_for(&developer).unwrap(), None);
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_environment_counts_for_more_than_the_file_and_the_file_for_more_than_what_is_usual() {
        let home = tempfile::tempdir().unwrap();
        start(home.path(), &[]);
        let file = home.path().join("Componentor").join(SETTINGS);
        let text =
            std::fs::read_to_string(&file).unwrap() + "APP_URL=https://a.example\nSERVER_HOST='0.0.0.0'\n# Mine\n";
        std::fs::write(&file, &text).unwrap();
        let from_file = start(home.path(), &[]);
        assert_eq!(
            (&*from_file["APP_URL"], &*from_file["SERVER_HOST"]),
            ("https://a.example", "0.0.0.0")
        );
        let own = with(called(home.path(), &[]), "APP_URL", "https://b.example");
        let own = with(own, "SERVER_HOST", "");
        let own = settings_for(&own).unwrap().unwrap();
        assert_eq!(
            (&*own["APP_URL"], &*own["SERVER_HOST"]),
            ("https://b.example", "0.0.0.0")
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "it's only written when something changes"
        );
    }

    /// As [`start`], and then the site can be reached.
    fn runs(folder: &Path, arguments: &[&str]) -> BTreeMap<String, String> {
        let got = start(folder, arguments);
        remember_port_of(&called(folder, arguments)).unwrap();
        got
    }

    /// Or a link from `login` would lead to another port than the one that the site is on.
    #[test]
    fn the_port_is_remembered_with_all_else_in_the_file() {
        let home = tempfile::tempdir().unwrap();
        start(home.path(), &[]);
        has_run(home.path());
        let file = home.path().join("Componentor").join(SETTINGS);
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + "# Mine\n").unwrap();
        for (arguments, port) in [
            (&["--port", "8001"][..], "8001"),
            (&["login"], "8001"),
            (&["serve", "--port=8002"], "8002"),
            (&["--host", "0.0.0.0"], "8002"),
            // It says itself what is wrong with these.
            (&["--port", "many"], "8002"),
            (&["--port"], "8002"),
            // Not an option of this one.
            (&["backup", "--port", "9"], "8002"),
        ] {
            let got = runs(home.path(), arguments);
            assert_eq!(got["APP_URL"], format!("http://localhost:{port}"), "{arguments:?}");
            assert_eq!(got["SERVER_PORT"], port, "{arguments:?}");
        }
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# Mine\n"));
        assert_eq!(text.matches("SERVER_PORT").count(), 1);
        assert_eq!(text.matches("APP_KEY=").count(), 1);
    }

    /// Another program had it.
    #[test]
    fn a_port_that_the_site_never_got_is_not_remembered() {
        let home = tempfile::tempdir().unwrap();
        runs(home.path(), &["--port", "8001"]);
        has_run(home.path());
        assert_eq!(start(home.path(), &["--port", "8002"])["SERVER_PORT"], "8002");
        assert_eq!(start(home.path(), &[])["SERVER_PORT"], "8001");
    }

    #[test]
    fn a_copy_of_the_settings_goes_back_where_there_is_no_other_site() {
        let [old, new] = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let key = start(old.path(), &[])["APP_KEY"].clone();
        let copy = std::fs::read_to_string(old.path().join("Componentor").join(SETTINGS)).unwrap() + "# Mine\n";
        let put = |copy: &str| put_back(&called(new.path(), &["restore:settings"]), copy);
        for wrong in ["", "APP_KEY=\n", "APP_KEY=base64:c2hvcnQ=\n", "not settings\n"] {
            let problem = put(wrong).unwrap_err();
            assert!(!problem.contains("not settings"), "{problem}");
        }
        assert_eq!(std::fs::read_dir(new.path()).unwrap().count(), 0);

        assert_eq!(put(&copy).unwrap().warning, None);
        // Also when the program was started there first, as long as there's no site.
        std::fs::remove_dir_all(new.path().join("Componentor")).unwrap();
        assert_ne!(start(new.path(), &[])["APP_KEY"], key);
        put(&copy).unwrap();
        assert_eq!(start(new.path(), &[])["APP_KEY"], key);
        let file = new.path().join("Componentor").join(SETTINGS);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), copy);

        has_run(new.path());
        put(&copy).unwrap();
        let other = format!("APP_KEY={}\n", new_key());
        assert!(put(&other).unwrap_err().contains("another key"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), copy);
        // The key was lost, and somebody finds the copy.
        std::fs::remove_file(&file).unwrap();
        put(&copy).unwrap();
        assert_eq!(start(new.path(), &["login"])["APP_KEY"], key);

        let own = with(called(new.path(), &[]), "DATABASE_URL", "postgres://a");
        put_back(&own, &copy).unwrap_err();
    }

    /// Everything beside the settings that has their name.
    fn kept(home: &Path) -> Vec<PathBuf> {
        let there = std::fs::read_dir(home.join("Componentor/storage")).unwrap();
        let mut names: Vec<_> = there.map(|entry| entry.unwrap().path()).collect();
        names.retain(|path| path.to_str().unwrap().contains("settings.env."));
        names.sort();
        names
    }

    #[test]
    fn settings_that_are_replaced_are_kept_and_what_changes_is_named() {
        let home = tempfile::tempdir().unwrap();
        start(home.path(), &[]);
        let file = home.path().join("Componentor").join(SETTINGS);
        let put = |text: &str| put_back(&called(home.path(), &["restore:settings"]), text);
        let [one, two] = [(); 2].map(|()| new_key());

        // The site is somewhere else, and only its settings say so.
        for address in ["sqlite:///elsewhere/my.sqlite", "postgres://me:secret-4@db/site"] {
            let old = format!("APP_KEY={one}\nDATABASE_URL={address}\nMAIL_PASSWORD=secret-1\n");
            std::fs::write(&file, &old).unwrap();
            let problem = put(&format!("APP_KEY={two}\n")).unwrap_err();
            assert!(
                problem.contains("another key") && problem.contains("DATABASE_URL"),
                "{problem}"
            );
            assert!(
                !problem.contains("secret") && !problem.contains("elsewhere"),
                "{problem}"
            );
            assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
            assert_eq!(kept(home.path()), [""; 0].map(PathBuf::from));
        }

        // With the same key, whoever does it hears what is another setting now.
        let old = std::fs::read_to_string(&file).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let copy = format!("# Mine\nAPP_KEY={one}\nDATABASE_URL=sqlite://secret-2\nMAIL_HOST=secret-3\n");
        let said = put(&copy).unwrap().done;
        for (what, names) in [
            ("Changed", "DATABASE_URL"),
            ("New", "MAIL_HOST"),
            ("Not there any more", "MAIL_PASSWORD"),
        ] {
            assert!(
                said.contains(&format!("{what}: {names}\n")) || said.ends_with(&format!("{what}: {names}")),
                "{said}"
            );
        }
        assert!(!said.contains("secret") && !said.contains("APP_KEY"), "{said}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), copy);
        let first = kept(home.path());
        assert_eq!(first.len(), 1);
        assert!(said.contains(first[0].to_str().unwrap()), "{said}");
        assert_eq!(std::fs::read_to_string(&first[0]).unwrap(), old);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&first[0]).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }

        // Nothing changes the second time. And however fast it goes, each one that was there is kept.
        assert!(put(&copy).unwrap().done.contains("the same already"));
        for (number, text) in [&old, &copy, &old].into_iter().enumerate() {
            put(text).unwrap();
            assert_eq!(kept(home.path()).len(), number + 2);
        }
        let all: Vec<_> = kept(home.path())
            .iter()
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect();
        assert_eq!(all.iter().filter(|text| **text == old).count(), 2);
        assert_eq!(all.iter().filter(|text| **text == copy).count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_and_one_that_leads_nowhere_is_named() {
        use std::os::unix::fs::symlink;
        let [home, elsewhere] = [(); 2].map(|()| tempfile::tempdir().unwrap());
        let real = elsewhere.path().join("my.env");
        let file = home.path().join("Componentor").join(SETTINGS);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = format!("APP_KEY={}\n", new_key());
        for to in [&real, &file] {
            // To nothing, and to itself.
            symlink(to, &file).unwrap();
            for command in ["serve", "login", "restore"] {
                let problem = settings_for(&called(home.path(), &[command])).unwrap_err();
                assert!(
                    problem.contains("is a link to") && problem.contains(to.to_str().unwrap()),
                    "{problem}"
                );
            }
            let problem = put_back(&called(home.path(), &["restore:settings"]), &text).unwrap_err();
            assert!(
                problem.contains("is a link to") && problem.contains("Nothing was changed"),
                "{problem}"
            );
            remember_port_of(&called(home.path(), &["serve", "--port", "8001"])).unwrap_err();
            assert!(file.is_symlink() && !real.exists());
            std::fs::remove_file(&file).unwrap();
        }
        symlink(&real, &file).unwrap();
        std::fs::write(&real, "").unwrap();
        assert!(start(home.path(), &[])["APP_KEY"].starts_with("base64:"));
        remember_port_of(&called(home.path(), &["serve", "--port", "8001"])).unwrap();
        assert!(std::fs::read_to_string(&real).unwrap().contains("SERVER_PORT=8001"));
        put_back(&called(home.path(), &["restore:settings"]), &text).unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), text);
        assert!(file.is_symlink());
    }

    #[test]
    fn settings_that_may_be_cut_off_are_named() {
        let home = tempfile::tempdir().unwrap();
        let put = |text: &str| put_back(&called(home.path(), &["restore:settings"]), text);
        let whole = format!("APP_KEY={}\nMAIL_PASSWORD=a-long-secret\n", new_key());
        let cut = &whole[..whole.len() - 5];
        let warning = put(cut).unwrap().warning.unwrap();
        assert!(
            warning.contains("MAIL_PASSWORD") && !warning.contains("a-long"),
            "{warning}"
        );
        // Again, because it's still so.
        assert!(put(cut).unwrap().warning.is_some());
        assert_eq!(put(&whole).unwrap().warning, None);
    }

    #[test]
    fn a_command_for_a_site_that_is_not_there_makes_nothing() {
        let home = tempfile::tempdir().unwrap();
        for command in ["login", "backup", "restore:clean-up", "migrate:status"] {
            let problem = settings_for(&called(home.path(), &[command])).unwrap_err();
            assert!(problem.contains("There's no site in"), "{problem}");
        }
        for asks in [
            &["--help"][..],
            &["list"],
            &["backup", "--help"],
            &["key:generate", "--show"],
        ] {
            assert!(start(home.path(), asks)["APP_KEY"].starts_with("base64:"));
        }
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_lost_key_is_never_replaced_by_itself() {
        let home = tempfile::tempdir().unwrap();
        start(home.path(), &[]);
        has_run(home.path());
        let file = home.path().join("Componentor").join(SETTINGS);
        for text in ["", "APP_KEY=\n", "# Nothing\n"] {
            std::fs::write(&file, text).unwrap();
            let problem = settings_for(&called(home.path(), &[])).unwrap_err();
            assert!(problem.contains("its key is gone"), "{problem}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        std::fs::remove_file(&file).unwrap();
        settings_for(&called(home.path(), &[])).unwrap_err();
        // The site is somewhere else, and only its settings say so.
        std::fs::remove_file(home.path().join("Componentor").join(DATABASE)).unwrap();
        let text = "DATABASE_URL=sqlite:///elsewhere/my.sqlite\n";
        std::fs::write(&file, text).unwrap();
        let problem = settings_for(&called(home.path(), &[])).unwrap_err();
        assert!(
            problem.contains("DATABASE_URL") && !problem.contains("elsewhere"),
            "{problem}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        has_run(home.path());
        std::fs::remove_file(&file).unwrap();
        // A container can have its key in the environment.
        let own = with(called(home.path(), &["login"]), "APP_KEY", "base64:x");
        assert_eq!(settings_for(&own).unwrap().unwrap()["APP_KEY"], "base64:x");
    }

    #[test]
    fn a_broken_file_is_named_without_what_is_in_it() {
        let home = tempfile::tempdir().unwrap();
        start(home.path(), &[]);
        let file = home.path().join("Componentor").join(SETTINGS);
        std::fs::write(&file, "APP_KEY=base64:secret\nthis is secret\n").unwrap();
        let problem = settings_for(&called(home.path(), &[])).unwrap_err();
        assert!(
            problem.contains("settings.env") && !problem.contains("secret"),
            "{problem}"
        );
    }

    #[test]
    fn a_folder_with_any_name_works() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("Kaffe & kake? 100% #1");
        let own = with(called(home.path(), &[]), "APP_BASE_PATH", folder.to_str().unwrap());
        let got = settings_for(&own).unwrap().unwrap();
        assert!(
            got["DATABASE_URL"].contains("/Kaffe%20%26%20kake%3F%20100%25%20%231/storage/"),
            "{got:?}"
        );
        let nobody = Called::default();
        assert!(settings_for(&nobody).unwrap_err().contains("APP_BASE_PATH"));
    }

    #[test]
    fn of_two_that_begin_at_once_both_get_the_same_key() {
        for _ in 0..20 {
            let home = tempfile::tempdir().unwrap();
            let start = || {
                std::thread::scope(|scope| {
                    let both = [0, 1].map(|_| scope.spawn(|| start(home.path(), &[])));
                    both.map(|one| one.join().unwrap()["APP_KEY"].clone())
                })
            };
            let [one, two] = start();
            assert_eq!(one, two);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_not_ours_is_named() {
        use std::os::unix::fs::PermissionsExt as _;
        if rustix::process::getuid().is_root() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let problem = settings_for(&called(home.path(), &[])).unwrap_err();
        std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(problem.contains("The program runs as user"), "{problem}");
    }
}
