//! The installed system fonts: a provider over one index of them, built once per process, and the OS's own interface
//! face.

pub(crate) mod ui_face;

use std::sync::Arc;

use egui::{Context, FontProvider};

/// The provider of the installed system fonts: none, as this build reads no fonts of the system.
pub fn system_font_provider(_locale: &str) -> Option<Arc<dyn FontProvider>> {
    None
}

/// A font provider and the function that starts its index for a context.
type InstalledProvider = (Arc<dyn FontProvider>, fn(&Context));

pub(crate) fn installed_system_font_provider(_locale: &str) -> Option<InstalledProvider> {
    None
}
