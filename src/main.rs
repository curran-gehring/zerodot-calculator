//! ZeroDot Calculator: a calculator that is already open when you want it.
//!
//! `zerodot --background` starts it hidden (the sign-in entry does this); running it
//! again shows the existing window instead of starting a second copy.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    let background = std::env::args().any(|a| a == "--background");
    if let Err(e) = ui::run(background) {
        ui::fatal(&format!("ZeroDot Calculator could not start: {e}"));
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ZeroDot Calculator's window is Windows-only; the engine (lib) builds everywhere.");
}
