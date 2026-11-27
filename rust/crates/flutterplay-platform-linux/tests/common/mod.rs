// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers for the tests: a private `dbus-daemon`. The test never touches the session bus.

#![allow(dead_code)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A private bus. The daemon stops when the value drops.
pub struct Bus {
    _daemon: Daemon,
    _dir: tempfile::TempDir,
    pub address: String,
}

/// A `dbus-daemon` process. It stops when the value drops.
struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_daemon(dir: &Path) -> (Daemon, String) {
    let socket = dir.join("bus");
    let config = dir.join("bus.conf");
    std::fs::write(
        &config,
        format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            socket.display()
        ),
    )
    .unwrap();
    let daemon = Daemon(
        Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .arg("--nofork")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon must be installed"),
    );
    for _ in 0..200 {
        if socket.exists() {
            return (daemon, format!("unix:path={}", socket.display()));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("dbus-daemon did not create its socket");
}

impl Bus {
    pub fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (daemon, address) = start_daemon(dir.path());
        Self {
            _daemon: daemon,
            _dir: dir,
            address,
        }
    }

    /// A new connection to the bus, with its own unique name.
    pub async fn connect(&self) -> zbus::Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

/// Wait until `check` returns a value. Fail after five seconds.
pub async fn eventually<T>(mut check: impl FnMut() -> Option<T>) -> T {
    for _ in 0..200 {
        if let Some(value) = check() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the condition did not become true in five seconds");
}
