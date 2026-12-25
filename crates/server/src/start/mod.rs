//! Starting the program (record 0008, Decisions 4 and 5).
//!
//! | Module | What it does |
//! |---|---|
//! | `folder` | settings for whoever starts the program and has set up nothing: one folder with everything in it |
//! | `serve` | the command `serve`, which brings the site's own database up to date first |
//! | `words` | what the program answers before there is an app, such as its help |
//! | `lasting` | whether the site's files are still there after the container is gone |

pub mod folder;
pub mod lasting;
mod serve;
pub mod words;

use laravel::config::config;
use laravel::config::filesystems::DiskConfig;
use laravel::container::Registrar;
use laravel::db;
use laravel::foundation::ServiceProvider;
use laravel::time::ToSpan;

use crate::backup::place;
use lasting::Lasting;

#[derive(Debug)]
pub struct StartServiceProvider;

impl ServiceProvider for StartServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.commands().add::<serve::Serve>();
        // Ticks begin when the server listens, and never when it couldn't.
        app.ticks()
            .every(20.hours(), folder::remember_port)
            .name("start:remember-port")
            .immediately()
            .when(|host| host.is_server());
        app.singleton(async |_| Ok(Lasting::of(&folders()?)));
    }
}

/// Where the site keeps what nobody can make again, on this computer. Nothing, when it's all somewhere else.
fn folders() -> laravel::Result<Vec<std::path::PathBuf>> {
    let database = place::sqlite_file(&db::default_connection()?).map(|file| place::folder(&file).to_owned());
    let settings = config();
    let files = &settings.filesystems;
    let has_files = matches!(files.disks.get(&files.default), Some(DiskConfig::Local(_)));
    let storage = has_files.then(|| settings.app.base_path.join("storage"));
    Ok(database.into_iter().chain(storage).collect())
}
