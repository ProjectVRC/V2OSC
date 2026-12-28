//! Everything V2OSC decides without touching the system: what a spoken phrase means, what a toggle
//! is called, what a preset sends and how a shared setup file is merged. No Tauri, network, audio
//! or files here, so it builds and tests in seconds.

pub mod actions;
pub mod library;
pub mod matching;
pub mod model;
pub mod names;
pub mod phrases;
mod places;
pub mod retry;
pub mod setup;
pub mod share;
pub mod text;

/// Errors are shown to the user as they are.
pub type Result<T> = std::result::Result<T, String>;
