use std::io::{ErrorKind, IsTerminal as _};

use laravel::Application;
use laravel::config::Section;
use laravel::console::{Console, clap};
use laravel::container::Inject;

use super::folder::PORT;
use super::lasting::Lasting;
use crate::updates::Listens;
#[cfg(unix)]
use crate::updates::link;

/// Whether the server brings its database up to date before it answers. Somebody who runs several copies, or another
/// kind of database, decides when that happens. One program with its own folder does it by itself.
#[derive(Debug, Section)]
pub struct Upgrading {
    #[env("MIGRATE_ON_START", default = false)]
    pub on_start: bool,
}

/// Start the site.
#[derive(clap::Parser)]
#[command(name = "serve")]
pub struct Serve {
    /// The address to listen on. With 0.0.0.0, other computers can reach the site.
    #[arg(long, value_name = "ADDRESS")]
    host: Option<String>,
    /// The port to listen on, such as 8001 if another program uses 8000.
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,
}

#[laravel::console::command(long_running)]
impl Serve {
    async fn handle(
        self,
        app: &Application,
        lasting: Inject<Lasting>,
        listens: Inject<Listens>,
        console: &mut Console,
    ) -> laravel::Result<u8> {
        let settings = app.config();
        #[cfg(unix)]
        link::begin();
        if settings.section::<Upgrading>().on_start {
            if !componentor_migrations::catch_up(console).await? {
                return Ok(1);
            }
            if std::io::stderr().is_terminal() {
                let folder = &settings.app.base_path;
                console.info(format!("Everything on this site is in `{}`.", folder.display()));
            }
        } else if componentor_migrations::is_behind().await.unwrap_or_default() {
            // A server that can't reach its database yet says so elsewhere.
            tracing::warn!("The database isn't up to date with this version. Run `migrate`.");
        }
        #[cfg(unix)]
        if link::is_linked() && !link::may_serve() {
            return Ok(0);
        }
        if let Some(warning) = lasting.warning() {
            tracing::warn!("{warning}");
        }
        let host = self.host.unwrap_or_else(|| settings.server.host.clone());
        let port = self.port.unwrap_or(settings.server.port);
        listens.set(&host, port);
        match app.clone().serve((host.as_str(), port)).await {
            Ok(()) => Ok(0),
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                console.error(format!(
                    "Another program uses port {port}. If it's this site, it's running already: open {}. If not, \
                     choose another port, such as `{PORT} {}`.",
                    settings.app.url,
                    port.checked_add(1).unwrap_or(8000),
                ));
                #[cfg(unix)]
                if link::is_linked() {
                    return Ok(link::NOT_ITS_FAULT);
                }
                Ok(1)
            }
            // What the program itself has to say is of another kind. All others are the system's, about the address.
            #[cfg(unix)]
            Err(error) if link::is_linked() && error.kind() != ErrorKind::Other => {
                console.error(format!("couldn't start on `{host}:{port}`: {error}"));
                Ok(link::NOT_ITS_FAULT)
            }
            Err(error) => Err(laravel::Error::from(error).context(format!("couldn't start on `{host}:{port}`"))),
        }
    }
}
