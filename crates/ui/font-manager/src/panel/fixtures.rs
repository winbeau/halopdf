//! What the picker's stories show: an in-memory catalog of two bundled faces.

use std::sync::Arc;

use halopdf_font_catalog::{Limits, Os};

use crate::{Catalog, FontEnv, Source};

/// An in-memory catalog of two bundled faces (Ubuntu Light and Hack), no folders scanned.
pub(crate) fn story_catalog() -> Arc<Catalog> {
    let catalog = Arc::new(Catalog::new(FontEnv { os: Os::None, ..FontEnv::default() }).with_font_service(false));
    for bytes in [epaint_default_fonts::UBUNTU_LIGHT, epaint_default_fonts::HACK_REGULAR] {
        let _ = catalog.add_bytes(bytes.to_vec(), Source::Bundled, &Limits::default());
    }
    catalog
}
