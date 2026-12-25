#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Shared lifecycle mechanics; application state, theme choices and file policy stay in hosts.
#![warn(missing_docs)]
#[cfg(feature = "appearance")]
pub mod appearance;
pub mod autosave;
#[cfg(test)]
mod autosave_tests;
#[cfg(feature = "clipboard")]
pub mod clipboard;
#[cfg(all(test, feature = "clipboard"))]
mod clipboard_tests;
pub mod clock;
pub mod default_app;
#[cfg(test)]
mod default_app_tests;
pub mod logs;
mod message;
pub mod open;
#[cfg(test)]
mod open_tests;
pub mod owner_only;
#[cfg(all(feature = "appearance", unix, not(target_os = "macos")))]
mod process;
#[cfg(feature = "screen")]
pub mod screen;
pub mod session;
#[cfg(test)]
mod session_tests;
pub mod temp;
#[cfg(test)]
mod temp_tests;
pub mod watch;
#[cfg(test)]
mod watch_tests;

pub use message::PlatformText;
