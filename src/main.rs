#![cfg_attr(windows, windows_subsystem = "windows")]
//! One exe, two processes: the resident agent (tray, hotkey, indicator, recognition) and the
//! settings window (`--settings`), which costs memory only while it is open.

#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod settings_window;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() {
    if std::env::args().any(|a| a == "--settings") {
        settings_window::run();
    } else {
        agent::run();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Voice Auto пока работает только в Windows; движок: cargo run --example wav");
}
