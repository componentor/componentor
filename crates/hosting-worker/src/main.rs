//! See the library.

use componentor_hosting_worker::asks::{ControlPlane, forever};
use componentor_hosting_worker::copies::{self, Copies, Which};
use componentor_hosting_worker::docker::Docker;
use componentor_hosting_worker::folder::Folder;
use componentor_hosting_worker::keeper::Keeper;
use componentor_hosting_worker::kubernetes::{Cluster, Kubernetes};
use componentor_hosting_worker::settings::{Settings, With, backup_keys_from_environment, folder_from_environment};
use componentor_hosting_worker::{Result, Trouble, While as _, log, now};
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        [] => {}
        ["begin"] => return said(begin()),
        ["go-on"] => return said(go_on()),
        ["restore", which, ref how @ ..] => return said(restore(which, how)),
        _ => {
            return said(Err(Trouble(
                "the words are `begin`, `go-on` and `restore <id|all> [--from <folder>] [--replace]`".into(),
            )));
        }
    }
    let told_to_stop = async {
        let mut terminate = signal(SignalKind::terminate()).when("listening for a stop")?;
        tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        Ok(())
    };
    // Everything it does can be done again after it was stopped halfway, so there is nothing to wait for.
    let ended: Result<()> = tokio::select! {
        ended = work() => ended,
        ended = told_to_stop => ended,
    };
    said(ended)
}

/// A new machine, where there has never been a site. The program begins by itself once this is done.
fn begin() -> Result<()> {
    let folder = folder_from_environment()?;
    if folder.begin_here()? {
        log("This is the program's own folder from now on.");
    } else {
        log("It was the program's own folder already. Nothing has changed.");
    }
    Ok(())
}

/// Somebody has looked at why the newest image didn't work on a site.
fn go_on() -> Result<()> {
    if folder_from_environment()?.go_on()? {
        log("The newest image is tried again.");
    } else {
        log("No image was refused. Nothing has changed.");
    }
    Ok(())
}

/// Bring sites back from their copies. The program that runs sees it by itself, and makes them.
fn restore(which: &str, how: &[&str]) -> Result<()> {
    let folder = folder_from_environment()?;
    let (mut from, mut replaces) = (folder.copies(), false);
    let mut how = how.iter();
    while let Some(word) = how.next() {
        match (*word, how.as_slice()) {
            ("--replace", _) => replaces = true,
            ("--from", [_, ..]) => from = how.next().expect("it was just seen").into(),
            _ => return Err(Trouble(format!("`{word}` isn't anything that `restore` knows"))),
        }
    }
    let which = match which {
        "all" => Which::All,
        id => Which::One(id.parse().when("that isn't the ID of a site")?),
    };
    let said = copies::restore(&folder, &backup_keys_from_environment()?, &from, which, replaces, now())?;
    let failed = said.iter().filter(|text| text.contains("NOT BROUGHT BACK")).count();
    said.iter().for_each(log);
    if failed > 0 {
        return Err(Trouble(format!("{failed} of {} weren't brought back", said.len())));
    }
    Ok(())
}

fn said(ended: Result<()>) -> std::process::ExitCode {
    match ended {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(trouble) => {
            log(trouble);
            std::process::ExitCode::FAILURE
        }
    }
}

async fn work() -> Result<()> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("this is the first");
    let settings = Settings::from_environment()?;
    let control_plane = ControlPlane::new(&settings.asks, settings.key)?;
    std::fs::create_dir_all(&settings.folder).when("the setting HOSTING_FOLDER")?;
    let mut folder = Folder::new(settings.folder);
    folder.sweep()?;
    if let Some(key) = settings.copies_with {
        folder = folder.clone().with_copies(Copies::new(folder.copies(), key));
    } else {
        log("There's no HOSTING_BACKUP_KEY, so no copies are made.");
    }
    // Before anything is done, so that a wrong setting is seen at once. Without the mark that it's the right one, the
    // program waits for that and says so.
    if folder.is_begun()? {
        folder.all()?;
    }
    log("Asking for sites to make.");
    match settings.with {
        With::Docker => {
            let mut keeper = Keeper::new(Docker::new(folder, settings.template), settings.limits);
            forever(&control_plane, &mut keeper).await;
        }
        With::Kubernetes(with) => {
            let driver = Kubernetes::new(Cluster::around_us()?, folder, settings.template, with);
            let mut keeper = Keeper::new(driver, settings.limits);
            forever(&control_plane, &mut keeper).await;
        }
    }
    Ok(())
}
