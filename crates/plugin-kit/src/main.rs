//! The command `componentor-plugin`.

use std::path::Path;
use std::process::{Command, ExitCode};

use componentor_plugin_kit::new::New;
use componentor_plugin_kit::{Error, Result, key, new, source};
use componentor_releases::making::SecretKey;

const HELP: &str = "\
Makes plugins for Componentor.

  componentor-plugin new <name>     a new plugin in a folder with this name, such as garden-notes
      --author <name>               who makes it. It's the name that Git knows otherwise
      --sdk <folder>                use the SDK in this folder, and not the one from the internet
  componentor-plugin check          look at plugin.json and the elements as a site does
  componentor-plugin pack           build the plugin, sign it, and make the file that a site installs
      --code <file>                 this WebAssembly, and don't build anything
  componentor-plugin key            say which key you sign with, and where it is
      --name <name>                 what sites call it, when it's made now

`check` and `pack` are for the plugin in this folder.";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn unknown<T>(word: &str) -> Result<T> {
    Err(Error(format!(
        "`{word}` isn't something that this program knows.\n\n{HELP}"
    )))
}

fn run(arguments: &[String]) -> Result<()> {
    let words: Vec<_> = arguments.iter().map(String::as_str).collect();
    let here = Path::new(".");
    match words[..] {
        [] | ["help" | "--help" | "-h", ..] => println!("{HELP}"),
        ["--version" | "-V"] => println!("componentor-plugin {}", env!("CARGO_PKG_VERSION")),
        ["new", slug, ref rest @ ..] if !slug.starts_with('-') => {
            let [author, sdk] = given(rest, ["--author", "--sdk"])?;
            let author = author.map_or_else(who, str::to_owned);
            let new = New {
                slug,
                name: None,
                author: &author,
                sdk: sdk.map(Path::new),
            };
            new::write(here, &new)?;
            println!(
                "The plugin is in the folder {slug}, made by {author}. What it's called and does is in {slug}/plugin.json."
            );
            println!("Next: cd {slug}, and then componentor-plugin pack");
        }
        ["check"] => {
            let manifest = source::check(here)?;
            println!(
                "{} {} is right, as far as plugin.json and the elements go.",
                manifest.slug, manifest.version
            );
        }
        ["pack", ref rest @ ..] => {
            let [code] = given(rest, ["--code"])?;
            pack(here, code.map(Path::new))?;
        }
        ["key", ref rest @ ..] => {
            let [name] = given(rest, ["--name"])?;
            let place = key::usual_place()?;
            let key = signing(&place, || name.map_or_else(who, str::to_owned))?;
            println!(
                "{}\n{}\nIt's in {}",
                key.public().name(),
                key::fingerprint(&key),
                place.display()
            );
        }
        [word, ..] => return unknown(word),
    }
    Ok(())
}

/// The values of these options.
fn given<'a, const N: usize>(rest: &[&'a str], known: [&str; N]) -> Result<[Option<&'a str>; N]> {
    let mut values = [None; N];
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        let Some(at) = known.iter().position(|one| one == word) else {
            return unknown(word);
        };
        let value = rest
            .next()
            .ok_or_else(|| Error(format!("{word} needs something after it")))?;
        values[at] = Some(*value);
    }
    Ok(values)
}

/// What Git calls whoever works here.
fn who() -> String {
    let git = Command::new("git").args(["config", "user.name"]).output();
    let name = git.ok().filter(|git| git.status.success());
    let name = name.and_then(|git| String::from_utf8(git.stdout).ok());
    let name = name.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
    name.unwrap_or_else(|| "Somebody".to_owned())
}

/// The key, which is made when there is none.
fn signing(place: &Path, name: impl FnOnce() -> String) -> Result<SecretKey> {
    if place.exists() {
        return key::read(place);
    }
    let key = key::make(place, &name())?;
    println!("Made a key for you, in {}", place.display());
    println!("Keep a copy of it somewhere safe, and show it to nobody. Sites trust your plugins because of it.\n");
    Ok(key)
}

fn pack(folder: &Path, code: Option<&Path>) -> Result<()> {
    let manifest = source::check(folder)?;
    let key = signing(&key::usual_place()?, || manifest.author.clone())?;
    let (file, package) = source::pack(folder, code, &key)?;
    let size = std::fs::metadata(&file).map_or(0, |file| file.len()).div_ceil(1000);
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    println!("\n{name} is ready to install ({size} kB).");
    println!("Signed by {}: {}", key.public().name(), key::fingerprint(&key));
    let permissions = &package.manifest.permissions;
    if permissions.is_empty() {
        println!("It asks the site for no permissions.");
    }
    for permission in permissions {
        println!("It wants: {permission}");
    }
    Ok(())
}
