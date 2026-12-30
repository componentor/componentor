use std::process::ExitCode;

use app::start::folder::{self, Called};
use app::start::words;
use app::updates;

fn main() -> ExitCode {
    // What this program makes is only for the user it runs as: the database has everyone's email address, and all drafts.
    // It's for the whole program, so it's set while there is one thread. It changes no file that is there already.
    #[cfg(unix)]
    rustix::process::umask(rustix::fs::Mode::RWXG | rustix::fs::Mode::RWXO);
    // Before everything that follows: the server starts itself again for each picture. That program has nothing else to do. It must
    // not read settings, make a folder, upgrade a database or take a lock.
    componentor_pictures::worker::run_if_asked(app::contact::VERSION);
    // The same for each plugin, and for compiling one (record 0018).
    #[cfg(unix)]
    componentor_plugin_host::run_if_asked(app::contact::VERSION);
    // Its settings have the key of the site, and that program is one of the same user.
    componentor_pictures::worker::hide();
    let called = Called::now();
    if let Some(answered) = updates::answer(&called) {
        return answered;
    }
    // Before anything has asked for much.
    componentor_pictures::worker::keep_little();
    if let Some(answered) = words::answer(&called) {
        return answered;
    }
    let ended = match folder::settings() {
        Ok(Some(own)) => app::configure().replace_env(own).run(),
        Ok(None) => app::configure().run(),
        Err(problem) => {
            eprintln!("{problem}");
            // About a file or a folder, and never about this version.
            #[cfg(unix)]
            if updates::link::has_starter() {
                return ExitCode::from(updates::link::NOT_ITS_FAULT);
            }
            ExitCode::FAILURE
        }
    };
    #[cfg(unix)]
    let ended = updates::elsewhere::say(&called, ended);
    ended
}
