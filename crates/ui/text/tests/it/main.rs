#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The screen tests of halopdf-text's interface, folded into the lib's test target.

pub(crate) mod editor;
#[cfg(feature = "find")]
pub(crate) mod find_bar;
#[cfg(feature = "find")]
pub(crate) mod find_matches;
