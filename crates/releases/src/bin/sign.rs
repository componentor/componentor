//! Makes keys and signs the list of releases. release/sign-release.sh runs it, and says how.
//!
//! ```text
//! componentor-sign new-key <name> <file for the public half>      prints the private half
//! componentor-sign release --key <name> --keys <folder> --list <file> --version <v> --files <folder> --date <day>
//!                          --notes <file> [--notes-nb <file>] [--security] [--replace] --from <v> --database <v>
//! componentor-sign withdraw --key <name> --keys <folder> --list <file> --version <v> --date <day> --why <file>
//!                           [--why-nb <file>]
//!                                                                 both read the private half on their standard input
//! componentor-sign check-list <folder> <list> <version> <files>  whether the list has these files for the version
//! componentor-sign good <folder> <list>                          the newest version of each minor that isn't withdrawn
//! componentor-sign withdrawn <folder> <list>                     every version that is
//! componentor-sign new <folder> <list> [<list that is out>]      what sites install from the first one and not from the other
//! componentor-sign check-keys <folder> <program> ...              whether each program has exactly these keys
//! ```
//!
//! The private half is never an argument, because every program on the computer can read those.

use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;

use componentor_migrations::Release;
use componentor_releases::making::{Draft, SecretKey};
use componentor_releases::{List, Platform, PublicKey, Trust};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<_> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["new-key", name, file] => new_key(name, Path::new(file)),
        ["check-keys", folder, ref programs @ ..] if !programs.is_empty() => check_keys(folder, programs),
        ["check-list", folder, list, version, files] => check_list(folder, list, version, files),
        ["good", folder, list] => good(folder, list),
        ["withdrawn", folder, list] => withdrawn(folder, list),
        ["new", folder, list] => new(folder, list, None),
        ["new", folder, list, out] => new(folder, list, Some(out)),
        ["release", ref rest @ ..] => change(rest, release),
        ["withdraw", ref rest @ ..] => change(rest, withdraw),
        _ => Err("Use release/sign-release.sh, which knows how to call this.".into()),
    };
    if let Err(error) = done {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn new_key(name: &str, file: &Path) -> Result<()> {
    let key = SecretKey::make(name);
    let mut public = OpenOptions::new().write(true).create_new(true).open(file)?;
    public.write_all(key.public().to_text().as_bytes())?;
    println!("{}", key.to_secret_text());
    Ok(())
}

/// What was given: each name with what follows it.
struct Given<'a>(HashMap<&'a str, &'a str>);

impl<'a> Given<'a> {
    fn read(arguments: &[&'a str]) -> Result<Self> {
        let mut given = HashMap::new();
        let mut rest = arguments.iter();
        while let Some(name) = rest.next() {
            let value = match *name {
                "--security" | "--replace" => "yes",
                name if name.starts_with("--") => rest.next().ok_or_else(|| format!("{name} needs a value"))?,
                other => return Err(format!("unknown: {other}").into()),
            };
            given.insert(*name, value);
        }
        Ok(Self(given))
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn get(&self, name: &str) -> Result<&'a str> {
        Ok(self.0.get(name).copied().ok_or_else(|| format!("{name} is missing"))?)
    }

    fn version(&self, name: &str) -> Result<Release> {
        Ok(self.get(name)?.parse::<Release>().map_err(|error| error.to_string())?)
    }

    /// What is in a file, which must be something.
    fn text(&self, name: &str) -> Result<String> {
        let text = fs::read_to_string(self.get(name)?)?.trim().to_owned();
        if text.is_empty() {
            return Err(format!("there is nothing in {}", self.get(name)?).into());
        }
        Ok(text)
    }

    fn text_if_any(&self, name: &str) -> Result<Option<String>> {
        self.has(name).then(|| self.text(name)).transpose()
    }
}

fn keys(folder: &str) -> Result<Vec<PublicKey>> {
    let mut keys = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "pub") {
            let key = PublicKey::read(&fs::read_to_string(&path)?);
            keys.push(key.ok_or_else(|| format!("{} isn't a key", path.display()))?);
        }
    }
    Ok(keys)
}

/// Whether each program has exactly the keys in the folder. Another one in it could install anything on every site.
fn check_keys(folder: &str, programs: &[&str]) -> Result<()> {
    let trust = Trust::new(keys(folder)?);
    for program in programs {
        let found = Trust::found_in(&fs::read(program)?);
        if trust.is_empty() || !trust.is_exactly(&found) {
            let names = Trust::new(found).names().join(", ");
            return Err(format!("{program} has other keys than {folder}: {names:?}").into());
        }
    }
    Ok(())
}

fn open(folder: &str, list: &str) -> Result<List> {
    Ok(Trust::new(keys(folder)?).open(&fs::read_to_string(list)?)?)
}

fn check_list(folder: &str, list: &str, version: &str, files: &str) -> Result<()> {
    let version = version.parse::<Release>().map_err(|error| error.to_string())?;
    let list = open(folder, list)?;
    let release = list
        .find(version)
        .ok_or_else(|| format!("{version} isn't in the list"))?;
    for platform in Platform::ALL {
        let name = platform.archive(version);
        let file = File::open(Path::new(files).join(&name)).map_err(|error| format!("{name}: {error}"))?;
        let found = (file.metadata()?.len(), componentor_releases::sha256(file)?);
        let is_it = |file: &componentor_releases::Download| (file.size, &file.sha256) == (found.0, &found.1);
        if !release.file(platform).is_some_and(is_it) {
            return Err(format!("{name} is another file than the one in the list").into());
        }
    }
    Ok(())
}

fn good(folder: &str, list: &str) -> Result<()> {
    let list = open(folder, list)?;
    let mut minors: Vec<String> = Vec::new();
    for release in list.releases.iter().filter(|release| release.withdrawn.is_none()) {
        let minor = release.version.minor();
        if !minors.contains(&minor) {
            println!("{}", release.version);
            minors.push(minor);
        }
    }
    Ok(())
}

fn withdrawn(folder: &str, list: &str) -> Result<()> {
    for release in open(folder, list)?.releases {
        if release.withdrawn.is_some() {
            println!("{}", release.version);
        }
    }
    Ok(())
}

/// What must be out before a list is. A version that was in the list before, with the same files, was looked at then. So a
/// list that only withdraws something waits for nothing.
fn new(folder: &str, list: &str, out: Option<&str>) -> Result<()> {
    let list = open(folder, list)?;
    let out = match out.map(|out| open(folder, out)) {
        Some(Ok(out)) if out.number > list.number => {
            return Err(format!(
                "list {} is out already, and this is only list {}. Get the newer one first",
                out.number, list.number
            )
            .into());
        }
        // Sites that have heard the one that is out don't listen to another one with its number.
        Some(Ok(out)) if out.number == list.number && out != list => {
            return Err(format!(
                "another list {} is out already. Take that one, make your change to it again, and sign it",
                out.number
            )
            .into());
        }
        Some(Ok(out)) => Some(out),
        Some(Err(error)) => {
            // Sites don't listen to it either, so another one should take its place.
            eprintln!("The list that is out can't be used: {error}");
            None
        }
        None => None,
    };
    for release in list.releases.iter().filter(|release| release.withdrawn.is_none()) {
        let before = out.as_ref().and_then(|out| out.find(release.version));
        let is_known = before.is_some_and(|before| {
            before.withdrawn.is_none()
                && Platform::ALL
                    .into_iter()
                    .all(|platform| before.file(platform) == release.file(platform))
        });
        if !is_known {
            println!("{}", release.version);
        }
    }
    Ok(())
}

/// Change the list and sign it.
fn change(arguments: &[&str], change: impl FnOnce(&mut Draft, &Given<'_>) -> Result<()>) -> Result<()> {
    let given = Given::read(arguments)?;
    let keys = keys(given.get("--keys")?)?;
    let mut secret = String::new();
    std::io::stdin().read_to_string(&mut secret)?;
    let key = SecretKey::read(given.get("--key")?, &secret).ok_or("the private key can't be read")?;
    if !keys.contains(&key.public()) {
        return Err("no program knows this key: its public half isn't in release/keys".into());
    }
    let trust = Trust::new(keys);
    let list = Path::new(given.get("--list")?);
    let mut draft = match fs::read_to_string(list) {
        Ok(before) => {
            // Sites that have heard one key don't listen to those before it any more.
            let names = trust.names();
            let place = |name: &str| names.iter().position(|one| *one == name);
            let last = trust.open(&before)?.key;
            if place(&last) > place(given.get("--key")?) {
                return Err(format!("the list is signed with key {last}, so sites would refuse an earlier one").into());
            }
            Draft::after(&before, &trust)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Draft::default(),
        Err(error) => return Err(error.into()),
    };
    change(&mut draft, &given)?;
    let signed = draft.sign(&key, given.get("--date")?);
    // What a site will do with it.
    let read = trust.open(&signed)?;
    // At once, so that nobody reads half of it.
    let new = list.with_extension("new");
    fs::write(&new, signed)?;
    fs::rename(new, list)?;
    println!(
        "List {} has {} releases. The newest that sites install is {}.",
        read.number,
        read.releases.len(),
        read.newest()
            .map_or("none".into(), |release| release.version.to_string())
    );
    Ok(())
}

fn release(draft: &mut Draft, given: &Given<'_>) -> Result<()> {
    let version = given.version("--version")?;
    let files = Path::new(given.get("--files")?);
    let mut downloads = Vec::new();
    for platform in Platform::ALL {
        let path = files.join(platform.archive(version));
        let file = File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let size = file.metadata()?.len();
        downloads.push((platform, size, componentor_releases::sha256(file)?));
    }
    let (notes, notes_nb) = (given.text("--notes")?, given.text_if_any("--notes-nb")?);
    if given.has("--replace") {
        draft.remove(version);
    }
    draft.add(
        version,
        given.get("--date")?,
        (&notes, notes_nb.as_deref()),
        given.has("--security"),
        (given.version("--from")?, given.version("--database")?),
        &downloads,
    )?;
    Ok(())
}

fn withdraw(draft: &mut Draft, given: &Given<'_>) -> Result<()> {
    let (why, why_nb) = (given.text("--why")?, given.text_if_any("--why-nb")?);
    draft.withdraw(
        given.version("--version")?,
        given.get("--date")?,
        &why,
        why_nb.as_deref(),
    )?;
    Ok(())
}
