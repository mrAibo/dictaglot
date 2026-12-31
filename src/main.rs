#![cfg_attr(windows, windows_subsystem = "windows")]
//! One exe, two processes: the resident agent (tray, hotkey, indicator, recognition) and the
//! windows (`--window`, `--settings`), which cost memory only while they are open.

#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod window;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--window") => window::run(window::Page::Main),
        Some("--settings") => window::run(window::Page::Settings),
        _ => agent::run(),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Voice Auto пока работает только в Windows; движок: cargo run --example wav");
}
