//! Die ausführbare Desktop-App.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Bis `rmc_core::start` vorliegt, läuft die App mit Testdaten.
    let (commands, events) = rmc_ui::demo::start();
    rmc_ui::run(commands, events);
}
