//! See the library.

use componentor_hosting_worker::asks::{ControlPlane, forever};
use componentor_hosting_worker::docker::Docker;
use componentor_hosting_worker::folder::Folder;
use componentor_hosting_worker::keeper::Keeper;
use componentor_hosting_worker::kubernetes::{Cluster, Kubernetes};
use componentor_hosting_worker::settings::{Settings, With, folder_from_environment};
use componentor_hosting_worker::{Result, Trouble, While as _, log};
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    if let Some(word) = std::env::args().nth(1) {
        return said(if word == "begin" {
            begin()
        } else {
            Err(Trouble(format!("there's only the word `begin`, and no `{word}`")))
        });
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
    let folder = Folder::new(settings.folder);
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
