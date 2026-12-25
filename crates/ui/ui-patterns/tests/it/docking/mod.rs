//! Docking (20.6): panels and groups dragged through the drag session land on the group and side the pointer is over.

use halopdf_theme::{Contrast, ControlSize, Mode, Variant};
use halopdf_ui::docking::DockSizes;
use halopdf_ui::testing::style::{tokens, with_cx};

pub(crate) mod render;

pub(crate) mod panel_menu;
pub(crate) mod runs;

pub(crate) mod split;

pub(crate) mod drop;
pub(crate) mod drop_preview;
pub(crate) mod drop_session;

pub(crate) mod floating;
pub(crate) mod floating_area;
pub(crate) mod floating_rail;
pub(crate) mod hidden;

pub(crate) mod columns;
pub(crate) mod dock_back;
pub(crate) mod group_view;

pub(crate) mod native;

/// The docking sizes of the default theme with the given divider gap, least pane and strip height.
fn sizes(gap: f32, least_pane: f32, strip: f32) -> DockSizes {
    with_cx(&egui::Context::default(), &tokens(Mode::Light, Contrast::Standard), Variant::SECONDARY, ControlSize::Md, |cx| {
        let mut sizes = DockSizes::style(cx);
        sizes.gap = gap;
        sizes.least_pane = least_pane;
        sizes.strip = strip;
        sizes
    })
}

/// Panel specs that name each panel by its number ("Panel 3"), with every permission.
#[derive(halopdf_ui::contract::PlainData)]
struct Numbered;

impl<P: std::fmt::Display> halopdf_ui::docking::PanelSpecs<P> for Numbered {
    fn spec(&self, panel: &P) -> halopdf_ui::docking::PanelSpec {
        halopdf_ui::docking::PanelSpec::new(format!("Panel {panel}"))
    }
}
