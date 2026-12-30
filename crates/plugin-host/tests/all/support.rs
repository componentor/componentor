//! A host whose programs are those in `tests/program`, and a stand-in for the site.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use componentor_plugin_host::limits::{Limits, Purpose};
use componentor_plugin_host::{Host, Launch, Plugin, RUN, Settings, Site};
use serde_json::{Value, json};
use tokio::process::Child;
use tokio::sync::{OnceCell, Semaphore};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_componentor-plugin-test-program");
/// What `tests/program` says that its version is.
pub const VERSION: &str = "1.2.3";

/// Generous, so that no test fails because the computer is busy.
pub const PATIENT: Limits = Limits {
    own: Duration::from_secs(20),
    all: Duration::from_secs(60),
    ..Purpose::Visitor.limits()
};

/// Build the plugin in `tests/plugin` from its source, once.
pub fn plugin_file() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        // A folder of its own, because Cargo may still use the other one.
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "--locked", "--release", "--package", "componentor-test-plugin"])
            .args(["--target", "wasm32-unknown-unknown", "--target-dir"])
            .arg(&folder)
            .current_dir(env!("CARGO_MANIFEST_DIR"));
        // Flags for this computer, such as those that count which lines are run, are wrong for WebAssembly.
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if text.contains("RUSTFLAGS") || text.contains("WRAPPER") || text.contains("LLVM") {
                cargo.env_remove(&name);
            }
        }
        let built = cargo.output().unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        folder.join("wasm32-unknown-unknown/release/componentor_test_plugin.wasm")
    })
}

/// Starts the programs of the tests instead of this one.
#[derive(Default)]
pub struct Programs {
    /// The program that runs plugins is this liar.
    pub lie: Option<&'static str>,
    /// How many were started of the two kinds.
    pub compilers: AtomicU32,
    pub runners: AtomicU32,
}

#[async_trait]
impl Launch for Programs {
    async fn launch(&self, command: tokio::process::Command) -> io::Result<Child> {
        let asked: Vec<_> = command.as_std().get_args().collect();
        let runs = asked[0] == RUN;
        let count = if runs { &self.runners } else { &self.compilers };
        count.fetch_add(1, Ordering::Relaxed);
        let mut program = tokio::process::Command::new(PROGRAM);
        match self.lie.filter(|_| runs) {
            Some(lie) => program.args(["liar", lie]),
            None => program.args(asked),
        };
        // As the host asks for it.
        program
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    }
}

/// Answers what plugins ask.
pub struct StandIn {
    /// "wait" is answered when somebody opens this.
    pub gate: Semaphore,
    pub asked: AtomicU32,
}

impl Default for StandIn {
    fn default() -> Self {
        Self {
            gate: Semaphore::new(0),
            asked: AtomicU32::new(0),
        }
    }
}

#[async_trait]
impl Site for StandIn {
    async fn answer(&self, plugin: &str, question: Value) -> Result<Value, String> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        match question.as_str() {
            Some("wait") => drop(self.gate.acquire().await.unwrap()),
            Some("slow") => tokio::time::sleep(Duration::from_secs(3)).await,
            Some("no") => return Err("you may not".to_owned()),
            Some("long") => return Ok("x".repeat(2_000_000).into()),
            _ => {}
        }
        Ok(json!({ "plugin": plugin, "asked": question }))
    }
}

/// Finished code is shared by all tests, so that each plugin is only compiled once.
pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("finished-code")
}

/// A host with what it started, and other settings than usual.
pub fn host_with(lie: Option<&'static str>, settings: Settings) -> (Host, Arc<Programs>) {
    let programs = Arc::new(Programs {
        lie,
        ..Programs::default()
    });
    let host = Host::new(folder(), VERSION, Arc::clone(&programs) as _, settings);
    (host, programs)
}

/// The test plugin, with its site.
pub async fn start() -> (Plugin, Arc<StandIn>) {
    start_on(&host_with(None, Settings::default()).0).await
}

pub async fn start_on(host: &Host) -> (Plugin, Arc<StandIn>) {
    // The first one compiles it, and the others wait for that.
    static COMPILED: OnceCell<()> = OnceCell::const_new();
    static USUAL: LazyLock<Host> = LazyLock::new(|| host_with(None, Settings::default()).0);
    COMPILED
        .get_or_init(async || {
            let file = tokio::task::spawn_blocking(plugin_file).await.unwrap();
            USUAL.start("test", file, Arc::new(StandIn::default())).await.unwrap();
        })
        .await;
    let site = Arc::new(StandIn::default());
    let plugin = host.start("test", plugin_file(), Arc::clone(&site) as _).await.unwrap();
    (plugin, site)
}

/// Wait until something is so.
pub async fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    for _ in 0..3_000 {
        if is_so() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("half a minute later, still not: {what}");
}

pub fn is_running(program: u32) -> bool {
    // SAFETY: with 0, it only asks.
    #[allow(unsafe_code)]
    let answer = unsafe { libc::kill(program.cast_signed(), 0) };
    answer == 0
}
