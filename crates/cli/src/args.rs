//! What was asked for on the command line.

use crate::dev::App;

pub(crate) const HELP: &str = "\
The Componentor command-line tool. `com` is short for `componentor`.

Usage: componentor <command>

Commands:
  dev [PORT]     Run Componentor locally, rebuilding on every change (default port: 8000)
  dev --control-plane [PORT]
                 The same for the service behind componentor.com (default port: 8001)

Options:
  -h, --help     Show this help
  -V, --version  Show the version
";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help,
    Version,
    Dev { app: App, port: u16 },
}

/// The command in `arguments`, which don't include the program's own name.
pub(crate) fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let arguments: Vec<String> = arguments.into_iter().collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        [] | ["help" | "-h" | "--help"] | ["dev", "-h" | "--help"] => Ok(Command::Help),
        ["-V" | "--version"] => Ok(Command::Version),
        ["dev", ref rest @ ..] => dev(rest),
        [other, ..] => Err(format!("there is no `{other}` command. See `componentor --help`.")),
    }
}

fn dev(arguments: &[&str]) -> Result<Command, String> {
    let (app, port) = match arguments {
        ["--control-plane", port @ ..] | [port @ .., "--control-plane"] => (App::ControlPlane, port),
        port => (App::Server, port),
    };
    match port {
        [] => Ok(Command::Dev {
            app,
            port: app.default_port(),
        }),
        [option] if option.starts_with("--") => {
            Err(format!("`dev` has no `{option}` option. See `componentor --help`."))
        }
        [port] => match port.parse() {
            Ok(port) if port > 0 => Ok(Command::Dev { app, port }),
            _ => Err(format!("`{port}` isn't a port. Use a number from 1 to 65535.")),
        },
        _ => Err("`dev` takes only one port, for example `componentor dev 8080`.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Command, String> {
        super::parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn dev_uses_port_8000_unless_told_otherwise() {
        let app = App::Server;
        assert_eq!(parse("dev"), Ok(Command::Dev { app, port: 8000 }));
        assert_eq!(parse("dev 8080"), Ok(Command::Dev { app, port: 8080 }));
    }

    #[test]
    fn the_control_plane_uses_port_8001_unless_told_otherwise() {
        let app = App::ControlPlane;
        assert_eq!(parse("dev --control-plane"), Ok(Command::Dev { app, port: 8001 }));
        for line in ["dev --control-plane 9001", "dev 9001 --control-plane"] {
            assert_eq!(parse(line), Ok(Command::Dev { app, port: 9001 }));
        }
    }

    #[test]
    fn an_unknown_option_is_refused_by_name() {
        for line in ["dev --server", "dev --control-plane --server"] {
            assert!(parse(line).unwrap_err().contains("`--server`"));
        }
    }

    #[test]
    fn a_bad_port_is_refused_by_name() {
        for port in ["0", "65536", "-1", "web"] {
            assert!(
                parse(&format!("dev {port}"))
                    .unwrap_err()
                    .contains(&format!("`{port}`"))
            );
        }
        assert!(parse("dev 8080 8081").is_err());
    }

    #[test]
    fn help_and_version() {
        for line in ["", "help", "-h", "--help", "dev --help"] {
            assert_eq!(parse(line), Ok(Command::Help));
        }
        assert_eq!(parse("--version"), Ok(Command::Version));
    }

    #[test]
    fn an_unknown_command_is_refused_by_name() {
        assert!(parse("deploy").unwrap_err().contains("`deploy`"));
    }
}
