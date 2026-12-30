//! What the tests start instead of the server: the real programs, and some that do what they like.
//!
//! A plugin that broke out of the engine has full control of its program. That can't be tried with a real hole, so here
//! our own code takes the plugin's place, behind the same walls.

#[cfg(unix)]
mod attempts;
#[cfg(unix)]
mod liar;
#[cfg(unix)]
mod server;

fn main() {
    #[cfg(unix)]
    {
        componentor_plugin_host::run_if_asked("1.2.3");
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["attempts", walls, ref rest @ ..] => attempts::run(walls, rest),
            ["liar", lie] => liar::run(lie),
            ["server", plugin, folder] => server::run(plugin, folder),
            ["nothing"] => {}
            _ => panic!("{arguments:?}"),
        }
    }
}
