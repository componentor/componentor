//! Starts plugins.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use super::kept::{self, Sum};
use super::plugin::Plugin;
use super::process::{Beginning, NotReady, Program, compile};
use super::{CannotStart, Launch, Settings, Site};
use crate::limits::MOST_CODE;
use crate::wire::{Start, Unusable};

/// Everything that plugins have in common on one server.
#[derive(Clone)]
pub struct Host(Arc<Common>);

struct Common {
    /// Where finished code is kept.
    folder: PathBuf,
    /// The version of the server.
    version: String,
    launch: Arc<dyn Launch>,
    settings: Settings,
    /// One is compiled at a time, because it takes so much memory.
    compiling: Semaphore,
}

/// Which plugin to run.
#[derive(Clone)]
pub struct Which {
    pub name: String,
    pub file: PathBuf,
    /// The file must still be this one when it's read again.
    pub sum: Sum,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("folder", &self.0.folder)
            .field("version", &self.0.version)
            .field("settings", &self.0.settings)
            .finish_non_exhaustive()
    }
}

fn system(error: impl ToString) -> CannotStart {
    CannotStart::System(error.to_string())
}

async fn on_the_disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CannotStart> + Send + 'static,
) -> Result<T, CannotStart> {
    spawn_blocking(work).await.map_err(system)?
}

fn read(file: &Path) -> Result<Vec<u8>, CannotStart> {
    use io::Read as _;
    let mut wasm = Vec::new();
    fs::File::open(file)
        .and_then(|file| file.take(MOST_CODE as u64 + 1).read_to_end(&mut wasm))
        .map_err(system)?;
    if wasm.len() > MOST_CODE {
        return Err(CannotStart::TooLarge);
    }
    Ok(wasm)
}

impl Host {
    /// `folder` is for finished code. Nobody else may write there. `version` is the server's own, which the programs that
    /// it starts must have too.
    #[must_use]
    pub fn new(folder: PathBuf, version: &str, launch: Arc<dyn Launch>, settings: Settings) -> Self {
        Self(Arc::new(Common {
            folder,
            version: version.to_owned(),
            launch,
            settings,
            compiling: Semaphore::new(1),
        }))
    }

    /// Start a plugin from its WebAssembly file. `site` answers what it asks.
    ///
    /// # Errors
    ///
    /// When it can't be used, or its program can't be started.
    pub async fn start(&self, name: &str, file: &Path, site: Arc<dyn Site>) -> Result<Plugin, CannotStart> {
        let path = file.to_owned();
        let sum = on_the_disk(move || read(&path).map(|wasm| kept::sum(&wasm))).await?;
        self.start_exactly(name, file, sum, site).await
    }

    /// The same, if the file still has this SHA-256. So nobody can change it after it was checked.
    ///
    /// # Errors
    ///
    /// As [`Host::start`], and [`CannotStart::Changed`].
    pub async fn start_exactly(
        &self,
        name: &str,
        file: &Path,
        sum: Sum,
        site: Arc<dyn Site>,
    ) -> Result<Plugin, CannotStart> {
        if !kept::is_name(name) {
            return Err(CannotStart::Name);
        }
        let which = Which {
            name: name.to_owned(),
            file: file.to_owned(),
            sum,
        };
        let program = self.program(&which).await?;
        Ok(Plugin::new(self.clone(), which, program, site))
    }

    pub(super) fn settings(&self) -> &Settings {
        &self.0.settings
    }

    fn beginning<'a>(&'a self, which: &'a Which, start: Start) -> Beginning<'a> {
        Beginning {
            launch: &*self.0.launch,
            version: &self.0.version,
            plugin: &which.name,
            start,
        }
    }

    /// A new program for this plugin.
    pub(super) async fn program(&self, which: &Which) -> Result<Program, CannotStart> {
        let place = kept::place(&self.0.folder, &which.name, &which.sum);
        let kept = {
            let place = place.clone();
            on_the_disk(move || Ok(kept::read(&place))).await?
        };
        let was_kept = kept.is_some();
        let code = match kept {
            Some(code) => code,
            None => self.compile(which, &place).await?,
        };
        match self.run(which, code).await {
            // Of a computer with another processor, for example.
            Err(NotReady::Unusable(Unusable::OtherCode(why))) if was_kept => {
                tracing::info!(plugin = which.name, why, "the finished code is compiled again");
                let code = self.compile(which, &place).await?;
                self.run(which, code).await
            }
            started => started,
        }
        .map_err(|why| match why {
            NotReady::Unusable(Unusable::Plugin(why)) => CannotStart::Plugin(why),
            NotReady::Unusable(Unusable::OtherCode(why)) | NotReady::Ended(why) | NotReady::System(why) => {
                CannotStart::System(why)
            }
        })
    }

    async fn run(&self, which: &Which, code: Vec<u8>) -> Result<Program, NotReady> {
        let memory = self.0.settings.memory;
        let start = Start {
            memory,
            plugin_memory: usize::try_from(memory.saturating_sub(Settings::BESIDES)).unwrap_or(usize::MAX),
            processor: None,
        };
        Program::start(&self.beginning(which, start), code).await
    }

    async fn compile(&self, which: &Which, place: &Path) -> Result<Vec<u8>, CannotStart> {
        let _alone = self.0.compiling.acquire().await.map_err(system)?;
        let (file, sum) = (which.file.clone(), which.sum);
        let wasm = on_the_disk(move || {
            let wasm = read(&file)?;
            if kept::sum(&wasm) != sum {
                return Err(CannotStart::Changed);
            }
            Ok(wasm)
        })
        .await?;
        let time = self.0.settings.compiling_time;
        let start = Start {
            memory: self.0.settings.compiling_memory,
            plugin_memory: 0,
            // The system's own clock, a little after ours.
            processor: Some(time.as_secs() + 2),
        };
        let code = compile(&self.beginning(which, start), wasm, time)
            .await
            .map_err(|why| match why {
                NotReady::Unusable(Unusable::Plugin(why) | Unusable::OtherCode(why)) => CannotStart::Plugin(why),
                NotReady::Ended(why) => CannotStart::Compiling(why),
                NotReady::System(why) => CannotStart::System(why),
            })?;
        let (place, name) = (place.to_owned(), which.name.clone());
        on_the_disk(move || {
            if let Err(error) = kept::write(&place, &code) {
                tracing::warn!(plugin = name, %error, "the finished code can't be kept, so it's made again next time");
            }
            Ok(code)
        })
        .await
    }
}
