//! halopdf-platform — L7 operating-system services used by the desktop app (`ui-egui`) and by the
//! executable (`crypto_env`, before anything uses aws-lc).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod crypto_env;
pub mod desktop_theme;
pub mod zone;
