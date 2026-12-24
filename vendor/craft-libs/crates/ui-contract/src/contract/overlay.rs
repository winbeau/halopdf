//! Chapter 15: the `Overlay` data, its presets, popup handles, `OverlayUi` and the overlay host.
//!
//! One host (`host`) creates the egui layer through `runtime::egui::areas` and applies rank, backdrop, fit, scroll,
//! dismissal and the focus scope. `OverlayUi::show` and the tooltip and toast hosts run it.

pub(in crate) use crate::runtime::overlay::OpenFilter; /*G1*/
pub(in crate) use crate::runtime::overlay::any_open; /*G1*/
pub use crate::runtime::overlay::close_popups; /*G1*/
pub(in crate) use crate::runtime::overlay::family; /*G1*/
pub(in crate) use crate::runtime::overlay::is_open; /*G1*/
pub(in crate) use crate::runtime::overlay::request_close; /*G1*/
pub(in crate) use crate::runtime::overlay::top; /*G1*/

pub(crate) mod container_open;
mod dismissal;
mod host;
mod opener;
mod place;
mod placement;
pub(crate) mod popups;
mod props;
mod toggles;
mod ui;

pub use container_open::Popup;
pub(crate) use container_open::{opener_open, set_opener_open};
pub(in crate) use host::paint_frame_layers;
pub(crate) use host::{Layer, forget_layer, host, host_window};
pub(crate) use opener::{LayerFloor, anchor_floor};
pub(in crate) use opener::Opener; /*G2*/
pub use opener::Trigger; /*G2*/
pub use place::Anchor; /*G3*/
pub use place::FloatPlace; /*G3*/
pub use place::OverlayFit; /*G3*/
pub use place::Place; /*G3*/
pub use place::Resize; /*G3*/
pub use place::ResizeEdges; /*G3*/
pub use place::SizeLimits; /*G3*/
pub use place::ViewportShare; /*G3*/
pub(in crate) use placement::PopupRegion; /*G4*/
pub use placement::layer_room; /*G4*/
pub(crate) use placement::{measuring_room, region_for, resolve_anchor, screen_for};
pub(crate) use popups::dwell;
pub use popups::HOLD; /*G5*/
pub use popups::Overlays; /*G5*/
pub use popups::PopupHandle; /*G5*/
pub(crate) use popups::{apply_closes, begin_owner, note_layer_closed, open_map, popup_layer_open, popup_shown, popups_shown, write_open};
pub use props::Dismiss; /*G6*/
pub use props::Outside; /*G6*/
pub use props::Overlay; /*G6*/
pub use props::PlacementChange; /*G6*/
pub use props::PlacementKind; /*G6*/
pub(crate) use toggles::{ToggleDecl, drive_toggles, has_toggle_nodes};
pub(crate) use ui::OverlayOwner;
pub use ui::OverlayUi;
