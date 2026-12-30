//! How this server starts the programs that plugins run in. The work is in `componentor-plugin-host`.

use std::io;
use std::path::PathBuf;

use async_trait::async_trait;
use componentor_plugin_host::Launch;
use tokio::process::{Child, Command};

use crate::media::worker::STARTING_PROGRAMS;

/// Starts a plugin's programs as the server starts all others.
#[derive(Debug, Default, Clone)]
pub struct Programs {
    /// Another program than this one. Only tests need it, because they are programs of their own.
    #[doc(hidden)]
    pub instead: Option<PathBuf>,
}

#[async_trait]
impl Launch for Programs {
    async fn launch(&self, mut command: Command) -> io::Result<Child> {
        if let Some(program) = &self.instead {
            let arguments: Vec<_> = command.as_std().get_args().map(ToOwned::to_owned).collect();
            command = Command::new(program);
            command.args(arguments).env_clear().kill_on_drop(true);
            command
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
        }
        crate::updates::link::leave_signals_as_usual(&mut command);
        let _alone = STARTING_PROGRAMS.write().await;
        command.spawn()
    }
}
