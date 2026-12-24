//! The OS's own interface face, for `craft_theme::InterfaceFont::System`.
//!
//! It is read from the installed fonts at run time: fontique's `system-ui` family (San Francisco
//! on macOS, Segoe UI on Windows, fontconfig's `system-ui` match on Linux, which falls back to
//! `sans-serif`), preferring Segoe UI Variable where Windows 11 has it.
//!
//! The face comes from the index of installed fonts the system font provider shares, which is
//! built on a background thread (see `index.rs`). The UI thread doesn't wait for it: a stack
//! built before the face resolves holds [`SYSTEM_UI_REGULAR`] and [`SYSTEM_UI_SEMIBOLD`] without
//! data, draws with the app's faces meanwhile, and is installed again with the face's data at the
//! start of the first pass after it resolves.

use std::task::Poll;

use egui::{Context, FontData};

use crate::runtime::egui::fonts as egui_fonts;

/// The optical size (`opsz`) the system face is set to, in points: the body type size. It holds
/// for text drawn from a bare font id, such as egui's own labels; the formats of type styles set
/// their own size instead. A face without an `opsz` axis ignores it; one whose axis starts above
/// it takes the axis minimum.
pub(in crate) const SYSTEM_UI_OPTICAL_SIZE: f32 = 13.0;

/// The egui name of the system face's regular face, in the proportional family.
pub(in crate) const SYSTEM_UI_REGULAR: &str = "system-ui";
/// The egui name of the system face's semibold face, in the semibold family.
pub(in crate) const SYSTEM_UI_SEMIBOLD: &str = "system-ui:semibold";

/// The OS's interface face at regular and semibold weight.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub(in crate) struct SystemUiFace {
    /// The family's name, e.g. `DejaVu Sans` or `System Font`.
    pub(in crate) family: String,
    /// The regular (400) face.
    pub(in crate) regular: FontData,
    /// The semibold face: a variable face's `wght` 600 instance, else the family's lightest static
    /// face from 600 up (Bold when it has no SemiBold), else the regular face. Never emboldened.
    pub(in crate) semibold: FontData,
    /// The weight [`Self::semibold`] draws at: 400 when it is the regular face.
    pub(in crate) semibold_weight: u16,
}

impl SystemUiFace {
}


pub(in crate) fn system_ui_face() -> Option<&'static SystemUiFace> {
    None
}

/// [`system_ui_face`] without waiting: pending while the index of installed fonts is built, in
/// the background from the first call on. `ctx` repaints when the face resolves, so an app can
/// offer the interface-font setting only where it takes effect, from the frame it is known.
pub(in crate) fn poll_system_ui_face(ctx: &Context) -> Poll<Option<&'static SystemUiFace>> {
    if let Some(face) = resolved() {
        return Poll::Ready(face);
    }
    wait_for(ctx);
    resolved().map_or(Poll::Pending, Poll::Ready)
}

/// The face if it has resolved, without waiting or starting the index.
#[allow(dead_code, unused_imports)]/*K*/ pub(crate) fn resolved() -> Option<Option<&'static SystemUiFace>> {
    Some(None)
}

/// Repaints `ctx` when the face resolves: now if it has, else from the index's built hook. Starts the index.
pub(crate) fn wake_on_resolve(ctx: &Context) {
    if poll_system_ui_face(ctx).is_ready() {
        egui_fonts::wake(ctx);
    }
}

fn wait_for(_ctx: &Context) {}

