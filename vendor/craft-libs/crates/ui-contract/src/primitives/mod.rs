//! Painters, `Draw`, the sensing core, the text adapter and `ImeSurface`.

mod auto_scroll_mark;
pub mod backdrop;
mod content;
mod draw;
mod faces;
mod focus_ring;
#[doc(hidden)]
pub mod glyph;
mod handle;
mod icon;
mod ime_surface;
mod kit;
mod marker;
mod paint_slot;
pub(crate) mod pointer_art;
mod record;
mod reset_mark;
mod rule;
mod scroll_bar;
pub(crate) mod sensing;
mod state_layer;
mod surface;
mod surround;
mod svg_set;
#[doc(hidden)]
pub mod svg_tree;
pub(crate) mod text;
pub(crate) mod text_adapter;
mod text_input;
pub mod textures;

pub use auto_scroll_mark::AutoScrollMark;
pub use content::ContentPainterCx; /*G53*/
pub use content::DocRun; /*G53*/
pub use content::DocText; /*G53*/
pub use content::FaceRun; /*G53*/
pub use draw::Dashes; /*G54*/
pub use draw::DataWidth; /*G54*/
pub use draw::Draw; /*G54*/
pub use draw::PaintShape; /*G54*/
pub use draw::StrokePlace; /*G54*/
pub use draw::StrokeWidth; /*G54*/
pub use draw::WellFill; /*G54*/
pub use faces::FacesCx;
pub use focus_ring::FocusKind; /*G55*/
pub use focus_ring::FocusRing; /*G55*/
pub use handle::Handle; /*G56*/
pub use handle::HandleShape; /*G56*/
pub(crate) use icon::SvgIcon;
pub use icon::Glyph; /*G57*/
pub use icon::IconMark; /*G57*/
pub use icon::IconSet; /*G57*/
pub use icon::IconSource; /*G57*/
pub use icon::IconSpec; /*G57*/
pub use icon::Mirror; /*G57*/
pub use icon::has_icon; /*G57*/
pub use icon::icon_names; /*G57*/
pub use ime_surface::ImeSurface;
pub use kit::Checker; /*G58*/
pub use kit::CheckerArea; /*G58*/
pub use kit::GridAxis; /*G58*/
pub use kit::GridCrowding; /*G58*/
pub use kit::GridInk; /*G58*/
pub use kit::GridLines; /*G58*/
pub use kit::GridLook; /*G58*/
pub use kit::GridStroke; /*G58*/
pub use kit::MAX_LINES; /*G58*/
pub use kit::RulerFace; /*G58*/
pub use kit::Tick; /*G58*/
pub use kit::TickEdge; /*G58*/
pub use kit::TickRank; /*G58*/
pub use kit::ellipse; /*G58*/
pub use kit::fill_polygon; /*G58*/
pub use kit::grid_lines_with; /*G58*/
pub use kit::marching_ants; /*G58*/
pub use kit::outline; /*G58*/
pub use kit::ramp; /*G58*/
pub use kit::swath; /*G58*/
pub use marker::Marker;
pub use paint_slot::PaintSlot;
pub use reset_mark::ResetMark;
pub use rule::RectSide; /*G59*/
pub use rule::Rule; /*G59*/
pub use rule::RuleKind; /*G59*/
pub use scroll_bar::HiddenContent; /*G60*/
pub use scroll_bar::ScrollBar; /*G60*/
pub use sensing::PartResult; /*G61*/
pub use sensing::TextOutcome; /*G61*/
pub use sensing::cancel_press_of; /*G61*/
pub use sensing::member_gesture_running; /*G61*/
pub use state_layer::StateLayer; /*G62*/
pub use state_layer::StateLayerKind; /*G62*/
pub(crate) use surface::{Frames as SurfaceFrames, SurfaceSlot, fit_to_frame};
pub use surface::Surface; /*G63*/
pub use surface::frame_surfaces; /*G63*/
pub use surround::paint_surround;
#[cfg(feature = "testing")]
pub(crate) use svg_set::Layer;
pub use svg_set::AppIcons; /*G64*/
pub use svg_set::IconTone; /*G64*/
pub use svg_set::register_app_icons; /*G64*/
pub use text::ChordText; /*G65*/
pub use text::HAlign; /*G65*/
pub use text::LeastLayout; /*G65*/
pub use text::Span; /*G65*/
pub use text::TextLayout; /*G65*/
pub use text::TextRun; /*G65*/
pub use text::Wrap; /*G65*/
pub use text_input::Completer; /*G66*/
pub use text_input::Completion; /*G66*/
pub use text_input::EditorLine; /*G66*/
pub use text_input::EditorPurpose; /*G66*/
pub use text_input::EditorRun; /*G66*/
pub use text_input::EditorState; /*G66*/
pub use text_input::EditorSurrounding; /*G66*/
pub use text_input::ImeStamp; /*G66*/
pub use text_input::SubmitKey; /*G66*/
pub use text_input::TabKey; /*G66*/
pub use text_input::TextKey; /*G66*/
pub use text_input::TextOptions; /*G66*/
pub use textures::TextureCache;

#[cfg(feature = "testing")]
pub use textures::FakeThumbSource;
pub use textures::CachedTexture; /*G67*/
pub use textures::LoadFailure; /*G67*/
pub use textures::LoadResult; /*G67*/
pub use textures::LoadedPicture; /*G67*/
pub use textures::LoaderOptions; /*G67*/
pub use textures::MAX_TEXTURE; /*G67*/
pub use textures::Priority; /*G67*/
pub use textures::Revision; /*G67*/
pub use textures::Serials; /*G67*/
pub use textures::TextureBudget; /*G67*/
pub(in crate) use textures::TextureKey; /*G67*/
pub use textures::TextureLoader; /*G67*/
pub use textures::TextureState; /*G67*/
pub use textures::TextureStatistics; /*G67*/
pub use textures::TextureStore; /*G67*/
pub use textures::TextureStoreOptions; /*G67*/
pub use textures::ThumbJob; /*G67*/
pub use textures::ThumbPaint; /*G67*/
pub use textures::ThumbRequest; /*G67*/
pub use textures::ThumbSource; /*G67*/
pub use textures::ThumbnailOptions; /*G67*/
pub use textures::Thumbnails; /*G67*/
pub use textures::fit_rect; /*G67*/
pub use textures::texture_factor; /*G67*/
pub use textures::texture_side; /*G67*/

pub use crate::runtime::egui::line_breaks::whole_parts;
pub(crate) use draw::DataMode;
#[doc(hidden)]
pub use draw::DrawEnv;
pub(crate) use draw::surface_look_shapes;
#[doc(hidden)]
pub use record::PaintRecord;
pub(crate) use record::{Adopted, FaceRecord, face_id};
pub(crate) use text::TextEnv;
