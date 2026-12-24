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
mod tool;

pub(in crate) use auto_scroll_mark::AutoScrollMark;
pub use content::ContentPainterCx; /*G95*/
pub use content::DocRun; /*G95*/
pub use content::DocText; /*G95*/
pub use content::FaceRun; /*G95*/
pub use draw::Dashes; /*G96*/
pub(in crate) use draw::DataStrokeWidth; /*G96*/
pub use draw::DataWidth; /*G96*/
pub use draw::Draw; /*G96*/
pub use draw::PaintShape; /*G96*/
pub(in crate) use draw::StrokeColor; /*G96*/
pub use draw::StrokePlace; /*G96*/
pub use draw::StrokeWidth; /*G96*/
pub use draw::WellFill; /*G96*/
pub use faces::FacesCx;
pub use focus_ring::FocusKind; /*G97*/
pub use focus_ring::FocusRing; /*G97*/
pub use handle::Handle; /*G98*/
pub use handle::HandleShape; /*G98*/
pub(crate) use icon::SvgIcon;
pub use icon::Glyph; /*G99*/
pub use icon::IconMark; /*G99*/
pub(in crate) use icon::IconSet; /*G99*/
pub(in crate) use icon::IconSource; /*G99*/
pub use icon::IconSpec; /*G99*/
pub use icon::Mirror; /*G99*/
pub use icon::has_icon; /*G99*/
pub use icon::icon_names; /*G99*/
pub(in crate) use ime_surface::ImeSurface;
pub use kit::Checker; /*G100*/
pub use kit::CheckerArea; /*G100*/
pub use kit::GridAxis; /*G100*/
pub use kit::GridCrowding; /*G100*/
pub use kit::GridInk; /*G100*/
pub use kit::GridLines; /*G100*/
pub use kit::GridLook; /*G100*/
pub use kit::GridStroke; /*G100*/
pub use kit::MAX_LINES; /*G100*/
pub use kit::RulerFace; /*G100*/
pub use kit::Tick; /*G100*/
pub use kit::TickEdge; /*G100*/
pub use kit::TickRank; /*G100*/
pub(in crate) use kit::dashed; /*G100*/
pub(in crate) use kit::drop_mark; /*G100*/
pub use kit::ellipse; /*G100*/
pub use kit::fill_polygon; /*G100*/
pub(in crate) use kit::grid_lines; /*G100*/
pub use kit::grid_lines_with; /*G100*/
pub use kit::marching_ants; /*G100*/
pub(in crate) use kit::outline; /*G100*/
pub use kit::ramp; /*G100*/
pub use kit::swath; /*G100*/
pub(in crate) use kit::ticks; /*G100*/
pub use marker::Marker; /*G101*/
pub(in crate) use marker::MarkerSize; /*G101*/
pub use paint_slot::PaintSlot;
pub(in crate) use pointer_art::painted_image;
pub(in crate) use reset_mark::ResetMark;
pub use rule::RectSide; /*G102*/
pub use rule::Rule; /*G102*/
pub use rule::RuleKind; /*G102*/
pub(in crate) use scroll_bar::HiddenContent; /*G103*/
pub use scroll_bar::ScrollBar; /*G103*/
pub(in crate) use sensing::PartResult; /*G104*/
pub(in crate) use sensing::TextOutcome; /*G104*/
pub use sensing::cancel_press_of; /*G104*/
pub use sensing::member_gesture_running; /*G104*/
pub(in crate) use state_layer::StateLayer; /*G105*/
pub(in crate) use state_layer::StateLayerKind; /*G105*/
pub(crate) use surface::{Frames as SurfaceFrames, SurfaceSlot, fit_to_frame};
pub use surface::Surface; /*G106*/
pub use surface::frame_surfaces; /*G106*/
pub use surround::paint_surround;
#[cfg(feature = "testing")]
pub(crate) use svg_set::Layer;
pub use svg_set::AppIcons; /*G107*/
pub use svg_set::IconTone; /*G107*/
pub use svg_set::register_app_icons; /*G107*/
pub use text::ChordText; /*G108*/
pub use text::HAlign; /*G108*/
pub(in crate) use text::LayoutRun; /*G108*/
pub(in crate) use text::LeastLayout; /*G108*/
pub(in crate) use text::ReadingMeasure; /*G108*/
pub use text::Span; /*G108*/
pub use text::TextLayout; /*G108*/
pub use text::TextRun; /*G108*/
pub use text::Wrap; /*G108*/
pub use text_input::Completer; /*G109*/
pub use text_input::Completion; /*G109*/
pub use text_input::EditorLine; /*G109*/
pub use text_input::EditorPurpose; /*G109*/
pub use text_input::EditorRun; /*G109*/
pub use text_input::EditorState; /*G109*/
pub use text_input::EditorSurrounding; /*G109*/
pub use text_input::ImeStamp; /*G109*/
pub use text_input::SubmitKey; /*G109*/
pub use text_input::TabKey; /*G109*/
pub use text_input::TextKey; /*G109*/
pub use text_input::TextOptions; /*G109*/
pub use textures::TextureCache;
pub(in crate) use tool::ToolIcon;

#[cfg(feature = "testing")]
pub use textures::FakeThumbSource;
pub use textures::CachedTexture; /*G110*/
pub use textures::LoadFailure; /*G110*/
pub use textures::LoadResult; /*G110*/
pub use textures::LoadedPicture; /*G110*/
pub use textures::LoaderOptions; /*G110*/
pub use textures::MAX_TEXTURE; /*G110*/
pub use textures::Priority; /*G110*/
pub use textures::Revision; /*G110*/
pub use textures::Serials; /*G110*/
pub(in crate) use textures::StateLook; /*G110*/
pub use textures::TextureBudget; /*G110*/
pub(in crate) use textures::TextureKey; /*G110*/
pub use textures::TextureLoader; /*G110*/
pub use textures::TextureState; /*G110*/
pub use textures::TextureStatistics; /*G110*/
pub use textures::TextureStore; /*G110*/
pub use textures::TextureStoreOptions; /*G110*/
pub(in crate) use textures::TextureWords; /*G110*/
pub(in crate) use textures::ThumbFit; /*G110*/
pub use textures::ThumbJob; /*G110*/
pub use textures::ThumbPaint; /*G110*/
pub(in crate) use textures::ThumbRender; /*G110*/
pub use textures::ThumbRequest; /*G110*/
pub use textures::ThumbSource; /*G110*/
pub use textures::ThumbnailOptions; /*G110*/
pub use textures::Thumbnails; /*G110*/
pub(in crate) use textures::fit_image; /*G110*/
pub use textures::fit_rect; /*G110*/
pub(in crate) use textures::reduce_image; /*G110*/
pub use textures::texture_factor; /*G110*/
pub use textures::texture_side; /*G110*/
pub(in crate) use textures::thumb_image; /*G110*/

pub use crate::runtime::egui::line_breaks::whole_parts;
pub(crate) use draw::DataMode;
#[doc(hidden)]
pub use draw::DrawEnv;
pub(crate) use draw::surface_look_shapes;
#[doc(hidden)]
pub use record::PaintRecord;
pub(crate) use record::{Adopted, FaceRecord, face_id};
pub(crate) use text::TextEnv;
