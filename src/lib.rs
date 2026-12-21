//! ZeroDot Calculator engine: parse a typed expression, evaluate it at high precision,
//! and print results for the display, the clipboard and the paper tape.
//! Everything here is platform-neutral and unit-tested; the Windows UI is in `main.rs`.

pub mod dates;
mod editor;
mod eval;
mod format;
pub mod hotkey;
mod lexer;
mod mathline;
mod parser;
mod pretty;
mod query;
mod tape;
pub mod units;

pub use editor::{Editor, EditorView};
pub use eval::{Angle, Calc, CalcError, Number};
pub use mathline::{MathLine, Root};
pub use pretty::pretty;
pub use tape::{TapeLine, TapeSym};

pub(crate) type Span = std::ops::Range<usize>;
