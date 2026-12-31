#![cfg_attr(windows, windows_subsystem = "windows")]
//! One exe, two processes: the resident agent (tray, hotkey, indicator, recognition) and the
//! windows (`--window`, `--settings`), which cost memory only while they are open.

#[cfg_attr(unix, path = "agent_unix.rs")]
mod agent;
/// The same functions over each system.
#[cfg_attr(windows, path = "win.rs")]
#[cfg_attr(unix, path = "unix.rs")]
mod system;
mod window;
mod worker;

fn main() {
    dictaglot::store::adopt_old_folder();
    match std::env::args().nth(1).as_deref() {
        Some("--window") => window::run(window::Page::Main),
        Some("--settings") => window::run(window::Page::Settings),
        _ => agent::run(),
    }
}
