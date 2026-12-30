//! A server as small as can be, which starts its own file for the two programs, as the real one does.

use std::io::{self, Read as _};
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_host::{Host, Launch, Settings, Site};
use serde_json::{Value, json};
use tokio::process::{Child, Command};

struct AsAsked;

#[async_trait]
impl Launch for AsAsked {
    async fn launch(&self, mut command: Command) -> io::Result<Child> {
        command.spawn()
    }
}

struct Nobody;

#[async_trait]
impl Site for Nobody {
    async fn answer(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("nobody asks here".to_owned())
    }
}

/// It writes what the plugin answered and the number of its program, and stays until its input is closed.
pub fn run(plugin: &str, folder: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    runtime.unwrap().block_on(async {
        // The test changes the files first.
        io::stdin().read_exact(&mut [0]).unwrap();
        let host = Host::new(folder.into(), "1.2.3", Arc::new(AsAsked), Settings::default());
        let plugin = host.start("test", Path::new(plugin), Arc::new(Nobody)).await.unwrap();
        let answer = plugin.call(Purpose::Background, "title", &json!("A walk...")).await;
        println!("{} {}", plugin.program(), answer.unwrap());
        let _ = io::stdin().read(&mut [0]);
    });
}
