//! What the system refuses a plugin's program, by trying it from inside.

use std::error::Error;
use std::net::{TcpListener, UdpSocket};
use std::os::unix::net::UnixListener;
use std::time::Duration;

use crate::parent::Plugin;
use crate::wire::{Attempts, FromPlugin, Start};

static SECRET: &str = "secret";

pub fn run(small: &[u8]) -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "linux")]
    {
        println!("Landlock's version here: {:?}", crate::alone::linux::landlock_version());
        println!(
            "lsm: {:?}",
            std::fs::read_to_string("/sys/kernel/security/lsm").map_err(|error| error.to_string())
        );
        println!("kernel: {}", std::fs::read_to_string("/proc/version")?.trim());
        for line in std::fs::read_to_string("/proc/self/status")?.lines() {
            if ["Uid", "CapEff", "NoNewPrivs", "Seccomp:"]
                .iter()
                .any(|name| line.starts_with(name))
            {
                println!("{line}");
            }
        }
        println!();
    }
    let sets: &[&[&str]] = if cfg!(target_os = "linux") {
        &[
            &[],
            &["limits"],
            &["landlock"],
            &["seccomp"],
            &["landlock", "limits", "seccomp"],
        ]
    } else {
        &[
            &[],
            &["limits"],
            &["pure-computation"],
            &["sandbox"],
            &["limits", "sandbox"],
        ]
    };
    let folder = std::env::temp_dir().join(format!("plugin-trial-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let result = tried(sets, &folder, small);
    std::fs::remove_dir_all(&folder)?;
    result
}

fn tried(sets: &[&[&str]], folder: &std::path::Path, small: &[u8]) -> Result<(), Box<dyn Error>> {
    let (file, socket) = (folder.join("database.sqlite"), folder.join("socket"));
    let _unix = UnixListener::bind(&socket)?;
    let (tcp, udp) = (TcpListener::bind("127.0.0.1:0")?, UdpSocket::bind("127.0.0.1:0")?);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut ways: Vec<(Vec<String>, String)> = Vec::new();
    for set in sets {
        std::fs::write(&file, SECRET)?;
        std::fs::write(folder.join("other"), "x")?;
        let start = Start {
            walls: set.iter().map(|&wall| wall.to_owned()).collect(),
            no_new_code: set.contains(&"seccomp"),
            attempts: Some(Attempts {
                address: SECRET.as_ptr() as usize,
                program: std::env::current_exe()?.display().to_string(),
                file: file.display().to_string(),
                folder: folder.display().to_string(),
                socket: socket.display().to_string(),
                tcp: tcp.local_addr()?.port(),
                udp: udp.local_addr()?.port(),
            }),
            ..Start::default()
        };
        let mut plugin = Plugin::begin(&start, small, Duration::from_secs(20))?;
        for round in 0..2 {
            match plugin.hear() {
                Ok(FromPlugin::Walls(walls)) => {
                    for (name, result) in walls {
                        println!("- {}, {name}: {result}", set.join(" + "));
                    }
                }
                Ok(FromPlugin::Attempted(attempts)) => {
                    for (index, (name, result)) in attempts.into_iter().enumerate() {
                        if rows.len() <= index {
                            rows.push(vec![name]);
                        }
                        rows[index].push(result);
                    }
                }
                other => return Err(format!("{set:?}, {round}: {other:?}").into()),
            }
        }
        // And the plugin still has to work behind the walls.
        let ready = plugin.wait_until_ready();
        let works = ready.map_err(|error| error.to_string()).and_then(|_| {
            let input =
                serde_json::value::to_raw_value(&serde_json::json!({ "id": 1 })).map_err(|error| error.to_string())?;
            plugin
                .call("ask", &input, crate::parent::VISITOR, crate::calls::site)
                .map_err(|error| error.to_string())?
        });
        ways.push((
            start.walls,
            works.map_or_else(
                |error| format!("no: {}", error.split_whitespace().collect::<Vec<_>>().join(" ")),
                |_| "yes".to_owned(),
            ),
        ));
        plugin.end(true)?;
    }
    let names: Vec<_> = ways
        .iter()
        .map(|(set, _)| {
            if set.is_empty() {
                "no walls".to_owned()
            } else {
                set.join(" + ")
            }
        })
        .collect();
    println!(
        "\n| Tried from inside | {} |\n|{}",
        names.join(" | "),
        " --- |".repeat(names.len() + 1)
    );
    for row in rows {
        println!("| {} |", row.join(" | "));
    }
    let works: Vec<_> = ways.into_iter().map(|(_, works)| works).collect();
    println!("| **The plugin compiles and answers** | {} |", works.join(" | "));
    Ok(())
}
