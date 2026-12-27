//! Die ausführbare Desktop-App.
//!
//! `--demo` startet mit Testdaten statt mit einem Server.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::rc::Rc;

use rmc_core::{Command, CoreConfig};

fn main() {
    if std::env::args().any(|arg| arg == "--demo") {
        let (commands, events) = rmc_ui::demo::start();
        return rmc_ui::run(commands, events, None);
    }

    // Unter Windows: %LOCALAPPDATA%\rust-matrix-client
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| ".".into())
        .join("rust-matrix-client");
    let settings = data_dir.join("settings.conf");
    let (core, events) = rmc_core::start(CoreConfig { data_dir });
    let commands = Rc::new(move |command: Command| {
        // Schlägt nur beim Beenden fehl.
        core.send(command);
    });
    rmc_ui::run(commands, events, Some(settings));
}
