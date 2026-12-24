//! The window host's fixtures: install inputs that open no OS windows, and the scripted system.

use crate::runtime::InstallSpec;
use craft_host::InlineJobs;
use craft_host::target::ShellInfo;
use std::sync::Arc;

pub(in crate) use crate::runtime::egui::fixture::FullOutput; /*G122*/
pub(in crate) use crate::runtime::egui::fixture::RawInput; /*G122*/
pub(in crate) use crate::runtime::egui::fixture::dragged_id; /*G122*/
 /*G122*/

pub(in crate) use craft_window::system::FakeSystem; /*G123*/
pub(in crate) use craft_window::system::NoWindows; /*G123*/

/// An install spec for the running build's shell and a system with no OS services, with the stories' command sets.
/// Background work runs inline, so what a pass asks for lands in the next pass on every machine and a settled frame
/// is the same on every run.
pub(in crate) fn install_spec() -> InstallSpec {
    InstallSpec::new(ShellInfo::default(), Arc::new(NoWindows)).stories().jobs(Arc::new(InlineJobs))
}

/// Makes the shell of `ctx` run on `os`, for a test of the OS matrix: the key table, the chords shown, the chrome,
/// the capabilities of a native build and egui's own OS all follow it.
pub(in crate) fn set_os(ctx: &egui::Context, os: craft_host::target::Os) {
    crate::runtime::windows::set_os(ctx, os);
}

/// Whether the app runs the move of `viewport`'s window from its move band (`Overlay::moved_by_app`), as the window
/// host knows it in the running pass.
pub(in crate) fn moved_by_app(ctx: &egui::Context, viewport: egui::ViewportId) -> bool {
    crate::runtime::windows::app_moves(ctx, viewport)
}

