//! Pure UI behaviours (layer 1): press lifecycle, `ValueDrag`, navigation, item layouts, edit events,
//! `overlay::place`, `fit` and the other rules that read no `Context`.
//!
//! The crate depends on no egui crate: it uses `emath`, `kurbo` (geometry), `serde` (saved data) and the `accesskit`
//! data crate only.
#![warn(missing_docs)]

pub(in crate) mod anchor;

pub(in crate) mod arrangement;
pub mod canvas;
pub(in crate) mod codec;
pub(in crate) mod columns;
pub mod command;
pub mod cursor;
pub(in crate) mod digit_keys;
pub mod divider;
pub(in crate) mod doc_key;
pub mod dock;
pub mod edit_history;
pub(in crate) mod editor;
pub mod eviction;
pub mod fit;
pub(in crate) mod flow;
pub mod focus;
pub mod frame_step;
pub mod grid;
pub mod hit;
pub(in crate) mod input;
pub mod intent;
pub(in crate) mod item_layout;
pub mod item_marquee;
pub mod item_source;
pub mod keys;
pub(in crate) mod label_column;
pub mod layout_memory;
pub(in crate) mod middle_scroll;
pub(in crate) mod monitor;
pub(in crate) mod motion;
pub mod nav;
pub mod one_press;
pub mod overlay;
pub mod part;
pub mod placement;

pub(in crate) mod pixel_size;

pub mod press;
pub mod quantity;
pub(in crate) mod role_rule;
pub mod scroll;
pub mod selection;
pub(in crate) mod sense;
pub(in crate) mod sizing;
pub(in crate) mod typing;
pub mod value;
pub(in crate) mod value_drag;
pub mod wheel;

pub mod geometry;

pub use accesskit::Action as AccessAction; /*G0*/
pub use accesskit::ActionData as AccessData; /*G0*/

pub use anchor::Anchor9;

pub use arrangement::Arrangement;
pub use canvas::CanvasTransform;

pub use canvas::CanvasView; /*G1*/
pub use canvas::RulerUnits; /*G1*/
pub use canvas::Ticks; /*G1*/
pub(in crate) use canvas::ViewHistory; /*G1*/
pub(in crate) use canvas::ViewPlace; /*G1*/
pub use canvas::ZoomLadder; /*G1*/
pub use canvas::resize_cursor; /*G1*/
/// The f64 geometry crate the canvas view and its callers share.
pub use kurbo;

pub use codec::Caret; /*G2*/
pub use codec::Codec; /*G2*/
pub use codec::NotAValue; /*G2*/
pub use codec::NumberCodec; /*G2*/
pub use codec::ParseNote; /*G2*/
pub use codec::PlainText; /*G2*/
pub use codec::decimals_for_step; /*G2*/
pub use columns::ColumnKey; /*G3*/
pub use columns::ColumnWidth; /*G3*/
pub use columns::GridSection; /*G3*/
pub use columns::GridView; /*G3*/
pub use columns::sub_row_cells; /*G3*/
pub use command::CommandFlags; /*G4*/
pub use command::pick_instance; /*G4*/
pub use command::resolve_flags; /*G4*/
pub use cursor::CountMark; /*G5*/
pub use cursor::Cursor; /*G5*/
pub use cursor::CursorBadge; /*G5*/
pub use cursor::CursorIcon; /*G5*/
pub use cursor::CursorPriority; /*G5*/
pub use cursor::IconId; /*G5*/
pub use cursor::PaintedCursor; /*G5*/
pub use cursor::PointerGlyph; /*G5*/
pub use digit_keys::DigitEntry; /*G6*/
pub use digit_keys::DigitKeys; /*G6*/
pub use doc_key::DocKey;
pub use dock::DockSide;
pub use edit_history::EditHistory;
pub use editor::EditorInput; /*G7*/
pub use editor::SurroundingUnit; /*G7*/
pub use flow::Axis; /*G8*/
pub use flow::Flow; /*G8*/
pub use flow::Insets; /*G8*/
pub use focus::CancelRule; /*G9*/
pub use focus::KeyOwner; /*G9*/
pub use focus::OwnerClass; /*G9*/
pub(in crate) use focus::PressFocus; /*G9*/
pub use focus::ScopeKind; /*G9*/
pub use frame_step::FRAME_STEP_MAX; /*G10*/
pub use frame_step::frame_step; /*G10*/
pub use grid::GridCursor; /*G11*/
pub use grid::GridMeasure; /*G11*/
pub(in crate) use grid::resolve_columns; /*G11*/
pub use hit::HitLevel; /*G12*/
pub use hit::HitPriority; /*G12*/
pub use hit::HitShape; /*G12*/
pub use hit::ResolveFor; /*G12*/
pub use hit::Shape; /*G12*/
pub use hit::Winner; /*G12*/
pub use hit::resolve; /*G12*/
pub(in crate) use hit::resolve_mapped; /*G12*/
pub use input::Input;
pub use intent::AccessRequest; /*G13*/
pub use intent::EditCommand; /*G13*/
pub use intent::Granularity; /*G13*/
pub use intent::Intent; /*G13*/
pub use intent::MoveMods; /*G13*/
pub use intent::NavMove; /*G13*/
pub use intent::TextPos; /*G13*/
pub use item_layout::FreeLayout; /*G14*/
pub use item_layout::ItemLayout; /*G14*/
pub(in crate) use item_layout::LineIndex; /*G14*/
pub(in crate) use item_layout::SHEET_ZOOM; /*G14*/
pub use item_layout::SheetLayout; /*G14*/
pub use item_layout::SpanLayout; /*G14*/
pub use item_layout::TileLayout; /*G14*/
pub(in crate) use item_marquee::MarqueeMode; /*G15*/
pub use item_marquee::MarqueeSelect; /*G15*/
pub use item_source::DisplayOrder; /*G16*/
pub use item_source::ItemSource; /*G16*/
pub(in crate) use item_source::Keyed; /*G16*/
pub use item_source::Outline; /*G16*/
pub use item_source::SizeHint; /*G16*/
pub use item_source::keyed; /*G16*/
pub use keys::CopyKeys; /*G17*/
pub use keys::DropOperation; /*G17*/
pub use keys::KeyRole; /*G17*/
pub use keys::ReorderKeys; /*G17*/
pub use label_column::LabelColumn; /*G18*/
pub use label_column::LabelPlacement; /*G18*/
pub(in crate) use layout_memory::SizeTween;
pub use middle_scroll::MiddleButton; /*G19*/
pub use middle_scroll::MiddleScroll; /*G19*/
pub use monitor::Monitor; /*G20*/
pub use monitor::MonitorKey; /*G20*/
pub use motion::MotionKind; /*G21*/
pub use motion::MotionMode; /*G21*/
pub use motion::Playback; /*G21*/
pub use nav::Arrows; /*G22*/
pub use nav::Letters; /*G22*/
pub use nav::NavOutline; /*G22*/
pub use nav::NavShape; /*G22*/
pub use nav::NavState; /*G22*/
pub use nav::NavStep; /*G22*/
pub use nav::Roving; /*G22*/
pub use nav::TypeAhead; /*G22*/
pub use nav::lead_step; /*G22*/
pub use nav::wheel_step; /*G22*/
pub use part::PartKey; /*G23*/
pub use part::PartRef; /*G23*/

pub use pixel_size::PixelSize;

pub use press::Buttons; /*G24*/
pub use press::MultiTouch; /*G24*/
pub use press::PassInput; /*G24*/
pub use press::PointerButton; /*G24*/
pub use press::PointerEvent; /*G24*/
pub use press::PointerKind; /*G24*/
pub use press::PointerSample; /*G24*/
pub(in crate) use press::PressAside; /*G24*/
pub use press::PressCancel; /*G24*/
pub use press::PressMachine; /*G24*/
pub use press::PressPhase; /*G24*/
pub use press::PressPick; /*G24*/
pub use press::PressStart; /*G24*/
pub use press::PressState; /*G24*/
pub(in crate) use press::PressStep; /*G24*/
pub use press::count_clicks; /*G24*/
pub use quantity::Reader;
pub use role_rule::GridFacts; /*G25*/
pub use role_rule::RoleRule; /*G25*/
pub use role_rule::is_checkable; /*G25*/
pub use role_rule::is_selectable; /*G25*/
pub use role_rule::role_violations; /*G25*/
pub use scroll::ScrollPos; /*G26*/
pub use scroll::ScrollSpan; /*G26*/
pub(in crate) use selection::CellAdvance; /*G27*/
pub use selection::CellAt; /*G27*/
pub use selection::CellDirection; /*G27*/
pub use selection::CellRange; /*G27*/
pub use selection::CellSelection; /*G27*/
pub use selection::CellSpace; /*G27*/
pub use selection::PlacedSelection; /*G27*/
pub(in crate) use selection::Positions; /*G27*/
pub use selection::RowAt; /*G27*/
pub use selection::Selection; /*G27*/
pub use selection::SelectionChange; /*G27*/
pub use selection::SelectionModel; /*G27*/
pub use sense::Sense;
pub use sizing::ControlMetrics; /*G28*/
pub use sizing::Metrics; /*G28*/
pub use sizing::Proposal; /*G28*/
pub use typing::EditRun; /*G29*/
pub use typing::Ended; /*G29*/
pub use typing::EscapeRule; /*G29*/
pub use typing::Escaped; /*G29*/
pub use typing::Typed; /*G29*/
pub use typing::TypingRun; /*G29*/
pub use value::Applied; /*G30*/
pub use value::CancelReason; /*G30*/
pub use value::EditEvent; /*G30*/
pub use value::EditEvents; /*G30*/
pub use value::EditPolicy; /*G30*/
pub use value::Gesture; /*G30*/
pub use value::GestureId; /*G30*/
pub use value::GestureNote; /*G30*/
pub use value::GesturePhase; /*G30*/
pub use value::Mixed; /*G30*/
pub use value::Preview; /*G30*/
pub use value::Validity; /*G30*/
pub use value::Value; /*G30*/
pub use value::same_in_f32; /*G30*/
pub use value::same_in_f32_at; /*G30*/
pub use value_drag::DragWarp; /*G31*/
pub use value_drag::ValueDrag; /*G31*/
pub use value_drag::wrap_value; /*G31*/
pub use wheel::GESTURE_GAP; /*G32*/
pub use wheel::Wheel; /*G32*/
pub use wheel::WheelEase; /*G32*/
pub use wheel::WheelFocus; /*G32*/
pub use wheel::WheelGesture; /*G32*/
pub use wheel::WheelNotch; /*G32*/
pub use wheel::WheelPhase; /*G32*/
pub use wheel::WheelRoom; /*G32*/
pub use wheel::WheelSource; /*G32*/
pub use wheel::WheelTaker; /*G32*/
pub use wheel::WheelUnit; /*G32*/

#[cfg(test)]
extern crate self as craft_behavior;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
