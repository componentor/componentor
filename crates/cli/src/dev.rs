//! `componentor dev`: run Componentor locally, and rebuild and restart it when a file changes. With
//! `--control-plane` it runs the service behind componentor.com instead.
//!
//! The first run creates the app's `.env` with a fresh key. The database is whatever that file
//! names, SQLite by default, and new migrations run before every start. When a build fails, the
//! version that last worked keeps running.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;
use std::{env, fs};

use notify::{Event, RecursiveMode, Watcher};

use crate::Result;

/// What the apps are built from, including the files they embed.
const SOURCES: [&str; 9] = ["rs", "toml", "sql", "html", "css", "js", "svg", "txt", "xml"];

/// Editors and formatters write several files at once; wait until they have been quiet this long.
const SETTLE: Duration = Duration::from_millis(150);

/// How often to check that the server is still running.
const HEALTH: Duration = Duration::from_millis(500);

/// The apps that can run. Each has a folder with its own `.env`, key, database and migrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum App {
    Server,
    ControlPlane,
}

impl App {
    pub(crate) fn default_port(self) -> u16 {
        match self {
            Self::Server => 8000,
            Self::ControlPlane => 8001,
        }
    }

    fn package(self) -> &'static str {
        match self {
            Self::Server => "componentor-server",
            Self::ControlPlane => "componentor-control-plane",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Server => "crates/server",
            Self::ControlPlane => "crates/control-plane",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Server => "componentor dev",
            Self::ControlPlane => "componentor dev --control-plane",
        }
    }
}

/// Run an app of the checkout at `root` on `port` until interrupted.
pub(crate) fn run(root: &Path, app: App, port: u16) -> Result<()> {
    check_port(app, port)?;
    let dev = Dev {
        root: root.to_owned(),
        folder: root.join(app.folder()),
        app,
        port,
    };

    // Watch before the first build, so a change made during it isn't missed.
    let (sender, changes) = channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if event.is_ok_and(|event| is_source_change(&event)) {
            // This only fails when the command is already stopping.
            let _ = sender.send(());
        }
    })?;
    for directory in ["crates", "plugins", "vendor/laravel-rust/crates"] {
        watcher.watch(&root.join(directory), RecursiveMode::Recursive)?;
    }

    let mut running = None;
    loop {
        if dev.build()? {
            stop(running.take())?;
            running = dev.start()?;
        } else {
            eprintln!("\nThe build failed. Fix it and save to try again.");
        }
        wait_for_change(&changes, &mut running)?;
        eprintln!("\nSomething changed, rebuilding.");
    }
}

struct Dev {
    root: PathBuf,
    folder: PathBuf,
    app: App,
    port: u16,
}

impl Dev {
    fn build(&self) -> Result<bool> {
        let status = Command::new("cargo")
            .args(["build", "--package", self.app.package(), "--target-dir"])
            .arg(self.root.join("target"))
            .current_dir(&self.root)
            .status()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => "Rust isn't installed. Get it from https://rustup.rs.".into(),
                _ => format!("couldn't run cargo: {error}"),
            })?;
        Ok(status.success())
    }

    /// Prepare the environment and database, then start the server. `None` when preparing failed;
    /// the command that failed has said why.
    fn start(&self) -> Result<Option<Child>> {
        let env_file = self.folder.join(".env");
        if !env_file.exists() {
            fs::copy(self.folder.join(".env.example"), &env_file)?;
        }
        let has_key = fs::read_to_string(&env_file)?
            .lines()
            .any(|line| line.strip_prefix("APP_KEY=").is_some_and(|key| !key.trim().is_empty()));
        if !has_key && !self.command(&["key:generate"])?.status()?.success() {
            return Ok(None);
        }
        if !self.command(&["migrate"])?.status()?.success() {
            return Ok(None);
        }
        let port = self.port.to_string();
        let server = self
            .command(&["serve", "--host", "127.0.0.1", "--port", &port])?
            .spawn()?;
        eprintln!("\nComponentor: http://localhost:{port}  (Ctrl+C stops it)\n");
        Ok(Some(server))
    }

    fn command(&self, arguments: &[&str]) -> Result<Command> {
        let binary = format!("target/debug/{}{}", self.app.package(), env::consts::EXE_SUFFIX);
        let mut command = Command::new(self.root.join(binary));
        command.args(arguments).current_dir(&self.folder).stdin(Stdio::null());
        if self.app == App::ControlPlane {
            // A variable set in the shell wins over `.env`. A `DATABASE_URL` meant for the server
            // must not reach the control plane, so there its own file decides.
            for name in names(&fs::read_to_string(self.folder.join(".env"))?) {
                command.env_remove(name);
            }
        }
        command.env("APP_URL", format!("http://localhost:{}", self.port));
        Ok(command)
    }
}

/// The variables that an `.env` file sets.
fn names(env_file: &str) -> impl Iterator<Item = &str> {
    env_file
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, _)| name.trim().trim_start_matches("export ").trim())
        .filter(|name| !name.is_empty() && !name.starts_with('#'))
}

/// Fail when something else answers on `port`. Browsers may take `localhost` to be the IPv4 or the
/// IPv6 address, so both have to be free.
fn check_port(app: App, port: u16) -> Result<()> {
    let addresses = [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ];
    let answered = addresses
        .iter()
        .any(|address| TcpStream::connect_timeout(address, HEALTH).is_ok());
    match TcpListener::bind(addresses[0]) {
        Ok(_) if !answered => Ok(()),
        Err(error) if error.kind() != ErrorKind::AddrInUse => Err(format!("can't use port {port}: {error}").into()),
        _ => {
            let command = app.command();
            let other = port.checked_add(1).unwrap_or(app.default_port());
            Err(format!(
                "port {port} is already in use by another program. \
                 Choose another one, for example `{command} {other}`."
            )
            .into())
        }
    }
}

fn is_source_change(event: &Event) -> bool {
    !event.kind.is_access()
        && event.paths.iter().any(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| SOURCES.contains(&extension))
        })
}

/// Wait until a source file has changed, and say so if the server stops by itself meanwhile.
fn wait_for_change(changes: &Receiver<()>, running: &mut Option<Child>) -> Result<()> {
    loop {
        match changes.recv_timeout(HEALTH) {
            Ok(()) => break,
            Err(RecvTimeoutError::Disconnected) => return Err("stopped watching for changes".into()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some(server) = running
            && let Some(status) = server.try_wait()?
        {
            eprintln!("\nThe server stopped by itself ({status}). Save a file to start it again.");
            *running = None;
        }
    }
    while changes.recv_timeout(SETTLE).is_ok() {}
    Ok(())
}

fn stop(server: Option<Child>) -> Result<()> {
    if let Some(mut server) = server {
        // An error here means it has already exited.
        let _ = server.kill();
        server.wait()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use notify::EventKind;
    use notify::event::{AccessKind, ModifyKind};

    use super::*;

    fn event(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(path.into())
    }

    #[test]
    fn only_written_sources_trigger_a_rebuild() {
        let modified = EventKind::Modify(ModifyKind::Any);
        for path in ["src/lib.rs", "Cargo.toml", "resources/site/home.css", "favicon.svg"] {
            assert!(is_source_change(&event(modified, path)), "{path}");
        }
        for path in ["storage/app/database.sqlite", "storage/logs/app.log", ".env", "src"] {
            assert!(!is_source_change(&event(modified, path)), "{path}");
        }
        assert!(!is_source_change(&event(
            EventKind::Access(AccessKind::Any),
            "src/lib.rs"
        )));
    }

    #[test]
    fn each_app_has_its_own_settings() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        for app in [App::Server, App::ControlPlane] {
            let manifest = fs::read_to_string(root.join(app.folder()).join("Cargo.toml")).unwrap();
            assert!(manifest.contains(&format!("name = \"{}\"", app.package())));
            assert!(root.join(app.folder()).join(".env.example").is_file());
        }
        assert_ne!(App::Server.default_port(), App::ControlPlane.default_port());
    }

    #[test]
    fn the_shell_cannot_set_what_the_control_planes_own_file_sets() {
        let root = env::temp_dir().join(format!("componentor-dev-{}", std::process::id()));
        let folder = root.join(App::ControlPlane.folder());
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(".env"),
            "# A=1\nDATABASE_URL=sqlite://a?b=c\n\nSERVER_PORT=8001\n",
        )
        .unwrap();
        let dev = Dev {
            root: root.clone(),
            folder,
            app: App::ControlPlane,
            port: 9001,
        };
        let command = dev.command(&["serve"]).unwrap();
        let mut set: Vec<_> = command
            .get_envs()
            .map(|(name, value)| (name.to_str().unwrap(), value.and_then(|value| value.to_str())))
            .collect();
        set.sort_unstable();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(
            set,
            [
                ("APP_URL", Some("http://localhost:9001")),
                ("DATABASE_URL", None),
                ("SERVER_PORT", None)
            ]
        );
    }

    #[test]
    fn a_port_in_use_is_refused_by_name() {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            // Containers may have no IPv6.
            let Ok(listener) = TcpListener::bind(address) else {
                continue;
            };
            let port = listener.local_addr().unwrap().port();
            for app in [App::Server, App::ControlPlane] {
                let error = check_port(app, port).unwrap_err().to_string();
                assert!(error.contains(&format!("port {port} is already in use")), "{error}");
                assert!(error.contains(&format!("`{} ", app.command())), "{error}");
            }
        }
    }

    #[cfg(unix)]
    fn child(command: &str) -> Child {
        Command::new("sh").args(["-c", command]).spawn().unwrap()
    }

    #[test]
    #[cfg(unix)]
    fn a_server_that_stops_by_itself_is_noticed_and_a_change_ends_the_wait() {
        let (sender, changes) = channel();
        let mut running = Some(child("exit 3"));
        let saving = std::thread::spawn(move || {
            std::thread::sleep(HEALTH * 3);
            // Saving two files counts as one change.
            sender.send(()).unwrap();
            sender.send(()).unwrap();
            sender
        });

        wait_for_change(&changes, &mut running).unwrap();

        assert!(running.is_none(), "it isn't running anymore");
        let sender = saving.join().unwrap();
        assert!(changes.try_recv().is_err(), "both changes were taken in at once");
        drop(sender);
        assert!(
            wait_for_change(&changes, &mut running).is_err(),
            "nothing can change anymore"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_running_server_is_kept_while_waiting_and_stopped_when_replaced() {
        let (sender, changes) = channel();
        let mut running = Some(child("exec sleep 60"));
        let id = running.as_ref().unwrap().id().to_string();
        let runs = || {
            let found = Command::new("kill").args(["-0", &id]).stderr(Stdio::null()).status();
            found.unwrap().success()
        };
        sender.send(()).unwrap();

        wait_for_change(&changes, &mut running).unwrap();
        assert!(running.is_some() && runs());

        stop(running).unwrap();
        assert!(!runs());
        stop(None).unwrap();
    }
}
