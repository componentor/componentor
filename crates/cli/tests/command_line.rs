//! The command as people run it.

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const COMPONENTOR: &str = env!("CARGO_BIN_EXE_componentor");
const COM: &str = env!("CARGO_BIN_EXE_com");

fn run(program: &str, arguments: &[&str], directory: &Path) -> Output {
    Command::new(program)
        .args(arguments)
        .current_dir(directory)
        .output()
        .unwrap()
}

/// A new, empty folder, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("componentor-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, file: &str, contents: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn both_names_answer_and_mistakes_fail() {
    let nowhere = Folder::new("nowhere");
    for program in [COMPONENTOR, COM] {
        let help = run(program, &["--help"], &nowhere.0);
        assert!(help.status.success());
        assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: componentor"));

        let version = run(program, &["--version"], &nowhere.0);
        assert!(version.status.success());
        let expected = concat!("componentor ", env!("CARGO_PKG_VERSION"), "\n");
        assert_eq!(String::from_utf8_lossy(&version.stdout), expected);

        for (arguments, reason) in [
            (["fly"].as_slice(), "there is no `fly` command"),
            (&["dev"], "isn't inside a copy of Componentor's source code"),
        ] {
            let refused = run(program, arguments, &nowhere.0);
            assert_eq!(refused.status.code(), Some(1), "{arguments:?}");
            assert!(refused.stdout.is_empty(), "problems don't go to standard output");
            let message = String::from_utf8_lossy(&refused.stderr).into_owned();
            assert!(
                message.starts_with("componentor: ") && message.contains(reason),
                "{message}"
            );
        }
    }
}

/// A stand-in for the server. It notes every command it's given, and serves one line of text.
const SERVER: &str = r#"
use std::{env, fs, io::{Read, Write}, net::TcpListener, thread, time::Duration};

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let mut log = fs::OpenOptions::new().append(true).create(true).open("commands.log").unwrap();
    writeln!(log, "{}", arguments.join(" ")).unwrap();
    match arguments[0].as_str() {
        "key:generate" => fs::write(".env", "APP_KEY=secret\n").unwrap(),
        "serve" => {
            // Never outlives a test that failed.
            thread::spawn(|| { thread::sleep(Duration::from_secs(300)); std::process::exit(0) });
            let listener = TcpListener::bind(("127.0.0.1", arguments[4].parse::<u16>().unwrap())).unwrap();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4];
                if stream.read_exact(&mut request).is_err() { continue }
                if &request == b"stop" { return }
                let _ = write!(stream, "VERSION {}", env::var("APP_URL").unwrap());
            }
        }
        _ => {}
    }
}
"#;

struct Running {
    process: Child,
    port: u16,
}

impl Running {
    fn ask(&self, word: &str) -> Option<String> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).ok()?;
        stream.write_all(word.as_bytes()).ok()?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).ok()?;
        Some(answer)
    }

    /// Whether the server answers as `version`.
    fn serves(&self, version: &str) -> bool {
        self.ask("show") == Some(format!("{version} http://localhost:{}", self.port))
    }

    /// Call `save` until `done`. Once is enough for the command, but a busy Mac may tell it about a
    /// saved file much later, or never.
    fn save_until(&mut self, save: impl Fn(), done: impl Fn(&Self) -> bool) {
        for _ in 0..12 {
            save();
            let saved = Instant::now();
            while saved.elapsed() < Duration::from_secs(10) {
                if done(self) {
                    return;
                }
                assert!(self.process.try_wait().unwrap().is_none(), "the command stopped");
                sleep(Duration::from_millis(50));
            }
        }
        panic!("the command didn't react");
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // The command first, or it would report that its server stopped.
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = self.ask("stop");
    }
}

/// `componentor dev` over a small project with the same folders as this one.
#[test]
fn dev_prepares_serves_and_rebuilds_and_outlives_a_broken_build() {
    let project = Folder::new("dev");
    let app = "crates/server";
    let source = format!("{app}/src/main.rs");
    let manifest = "[package]\nname = \"componentor-server\"\nedition = \"2024\"\n";
    project.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/server\"]\nresolver = \"3\"\n",
    );
    project.write(&format!("{app}/Cargo.toml"), manifest);
    project.write(&format!("{app}/.env.example"), "APP_KEY=\n");
    project.write(&source, &SERVER.replace("VERSION", "first"));
    fs::create_dir_all(project.0.join("vendor/laravel-rust/crates")).unwrap();
    fs::create_dir_all(project.0.join("plugins")).unwrap();
    let commands = || fs::read_to_string(project.0.join(app).join("commands.log")).unwrap_or_default();

    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let process = Command::new(COMPONENTOR)
        .args(["dev", &port.to_string()])
        .current_dir(project.0.join(app))
        .stdout(Stdio::null())
        .stderr(fs::File::create(project.0.join("messages.log")).unwrap())
        .spawn()
        .unwrap();
    let mut running = Running { process, port };

    running.save_until(|| {}, |running| running.serves("first"));
    let first = commands();
    let serve = format!("serve --host 127.0.0.1 --port {port}");
    assert!(
        first.starts_with("key:generate\n"),
        "a new `.env` gets a key first: {first}"
    );
    assert_eq!(
        first.lines().last(),
        Some(&*serve),
        "everything is prepared before it serves"
    );

    let failed = || {
        let messages = fs::read_to_string(project.0.join("messages.log")).unwrap();
        messages.contains("The build failed.")
    };
    running.save_until(|| project.write(&source, "fn main() { not Rust }"), |_| failed());
    assert!(running.serves("first"), "the version that works keeps running");
    assert_eq!(commands(), first, "nothing restarted");

    let new = SERVER.replace("VERSION", "second");
    running.save_until(|| project.write(&source, &new), |running| running.serves("second"));
    let second = commands();
    let second = second.strip_prefix(&first).unwrap();
    assert!(!second.contains("key:generate"), "the key is kept: {second}");
    assert!(second.lines().any(|line| line == serve));
}
