//! UI-independent core of typaper: the text buffer, undo history, Typst
//! structure and file handling.
//!
//! The rope in [`Buffer`] is the document. Everything else is derived from it,
//! and saving writes the rope back unchanged.

mod buffer;
pub mod commands;
pub mod config;
mod display;
mod document;
pub mod file;
pub mod format;
mod history;
pub mod movement;
pub mod outline;
mod parse;
pub mod search;

pub use buffer::Buffer;
pub use config::AppConfig;
pub use display::{DisplayLine, GutterMarker, Hide, LineDisplay, build_line_display};
pub use document::{Document, SaveJob, Saved, Selection};
pub use history::EditKind;
pub use parse::LineChange;
