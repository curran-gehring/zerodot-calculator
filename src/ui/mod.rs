//! The Windows front end: one resident Win32 window drawn with Direct2D.

mod gfx;
mod hotkey;
mod layout;
mod theme;
mod window;

pub use window::{fatal, run};
