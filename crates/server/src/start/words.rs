//! What the program answers before there is an app: its version, what people can ask it for, and a site's settings.
//!
//! The framework has a list of its own under `list`. It has everything that a developer needs, and little of it is for
//! somebody who has a site.

use std::process::ExitCode;

use super::folder::{self, Called};
use crate::backup::sent;
use crate::contact::VERSION;

const SETTINGS: &str = "restore:settings";

/// The commands that people need, in the order in which they need them.
pub const COMMANDS: [(&str, &str); 19] = [
    ("serve", "Start the site. This is what happens without a command, too"),
    ("setup", "Get a link that sets up the site"),
    ("login", "Get a link to sign in with, if you can't sign in otherwise"),
    ("backup", "Put the whole site into one file"),
    ("restore", "Put a backup in the place of the site"),
    (SETTINGS, "Put back a copy of the site's settings, before the backup"),
    ("restore:clean-up", "Delete the sites that `restore` has replaced"),
    (
        "update",
        "Go to the newest version. With `--check`, only say whether there is one",
    ),
    ("rollback", "Go back to the version before"),
    ("plugins", "List the plugins, and what each may do"),
    (
        "plugins:install",
        "Install a plugin from a file, or from the folder `storage/plugins`",
    ),
    ("plugins:update", "Update a plugin to the version in that folder"),
    ("plugins:on", "Turn a plugin on, or bring back one that was removed"),
    ("plugins:off", "Turn a plugin off. It keeps everything that it has"),
    ("plugins:back", "Go back to the version of a plugin from before"),
    ("plugins:remove", "Remove a plugin. It can be brought back for 30 days"),
    (
        "plugins:distrust",
        "Stop trusting a key, and turn off the plugins that are signed with it",
    ),
    ("logout", "Sign everyone out, and disconnect all AI tools"),
    ("migrate", "Bring the database up to date, if you run it yourself"),
];

/// Answer, if this is one that needs no app.
#[must_use]
pub fn answer(called: &Called) -> Option<ExitCode> {
    let words: Vec<_> = called.arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["--version" | "-V", ..] => println!("Componentor {VERSION}"),
        ["help" | "--help" | "-h"] => print!("{}", help()),
        [SETTINGS, "--help" | "-h"] | ["help", SETTINGS] => println!("{SETTINGS_HELP}"),
        [SETTINGS, ref rest @ ..] => return Some(put_back(called, rest)),
        _ => return None,
    }
    Some(ExitCode::SUCCESS)
}

#[must_use]
pub fn help() -> String {
    let width = COMMANDS.iter().map(|(name, _)| name.len()).max().unwrap_or_default();
    let commands: String = COMMANDS
        .iter()
        .map(|(name, what)| format!("  {name:width$}  {what}\n"))
        .collect();
    format!(
        "Componentor {VERSION}\n\n\
         Usage: componentor-server [COMMAND] [OPTIONS]\n\n\
         Without a command, it starts your site.\n\n\
         Commands:\n{commands}\n\
         Options:\n\
         \x20 --port <PORT>      Another port than 8000, when starting the site. It's remembered\n\
         \x20 --host <ADDRESS>   With 0.0.0.0, other computers can reach the site\n\
         \x20 --without-plugins  Start with all plugins off\n\
         \x20 --version          The version\n\n\
         More about one of them: componentor-server backup --help\n\
         All commands, also for developers: componentor-server list\n"
    )
}

const SETTINGS_HELP: &str = "\
Put back a copy of the site's settings, such as on a new server. Do it before you restore the backup.

Usage: componentor-server restore:settings <FILE>

  <FILE>  A copy of `storage/settings.env`. With `-`, it's what is sent to the program, as in
          `restore:settings - < settings.env`

If there are settings already, they stay beside the new ones, in a file whose name ends with the time. It never replaces
the key of a site that is there.";

/// Settings are a few lines.
const LONGEST: u64 = 64 * 1024;

/// The text, if it's all there and can be settings.
fn checked(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() as u64 > LONGEST {
        return Err(format!(
            "This isn't a copy of a site's settings, because it's longer than {} KB. Nothing was changed.",
            LONGEST / 1024
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| "This isn't a copy of a site's settings, because it isn't text. Nothing was changed.".into())
}

fn put_back(called: &Called, rest: &[&str]) -> ExitCode {
    use std::io::{IsTerminal as _, Read as _};

    let read = |from: &mut dyn std::io::Read| {
        let mut text = Vec::new();
        from.take(LONGEST + 1).read_to_end(&mut text).map(|_| text)
    };
    let text = match rest {
        [sent::NAME] if std::io::stdin().is_terminal() => {
            eprintln!("Nothing is sent. Add the settings at the end, as in `{SETTINGS} - < settings.env`.");
            return ExitCode::FAILURE;
        }
        [sent::NAME] => read(&mut std::io::stdin().lock()),
        [file] => std::fs::File::open(file).and_then(|mut file| read(&mut file)),
        _ => {
            eprintln!("{SETTINGS_HELP}");
            return ExitCode::from(2);
        }
    };
    let done = text
        .map_err(|error| format!("The settings can't be read: {error}"))
        .and_then(|text| folder::put_back(called, &checked(text)?));
    match done {
        Ok(put) => {
            println!("{}", put.done);
            if let Some(warning) = put.warning {
                eprintln!("{warning}");
            }
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
