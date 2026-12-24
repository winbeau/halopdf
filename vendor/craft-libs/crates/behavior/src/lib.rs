//! Pure UI behaviours (layer 1): press lifecycle, `ValueDrag`, navigation, item layouts, edit events,
//! `overlay::place`, `fit` and the other rules that read no `Context`.
//!
//! The crate depends on no egui crate: it uses `emath`, `kurbo` (geometry), `serde` (saved data) and the `accesskit`
//! data crate only.
#![warn(missing_docs)]

pub mod anchor;

pub mod arrangement;
pub mod canvas;
pub mod codec;
pub mod columns;
pub mod command;
pub mod cursor;
pub mod digit_keys;
pub mod divider;
pub mod doc_key;
pub mod dock;
pub mod edit_history;
pub mod editor;
pub mod eviction;
pub mod fit;
pub mod flow;
pub mod focus;
pub mod frame_step;
pub mod grid;
pub mod hit;
pub mod input;
pub mod intent;
pub mod item_layout;
pub mod item_marquee;
pub mod item_source;
pub mod keys;
pub mod label_column;
pub mod layout_memory;
pub mod middle_scroll;
pub mod monitor;
pub mod motion;
pub mod nav;
pub mod one_press;
pub mod overlay;
pub mod part;
pub mod placement;

pub mod pixel_size;

pub mod press;
pub mod quantity;
pub mod role_rule;
pub mod scroll;
pub mod selection;
pub mod sense;
pub mod sizing;
pub mod typing;
pub mod value;
pub mod value_drag;
pub mod wheel;

pub mod geometry;

pub use accesskit::Action as AccessAction; /*G14*/
pub use accesskit::ActionData as AccessData; /*G14*/

pub use anchor::Anchor9;

pub use arrangement::Arrangement;
pub use canvas::CanvasTransform;

pub use canvas::CanvasView; /*G15*/
pub use canvas::RulerUnits; /*G15*/
pub use canvas::Ticks; /*G15*/
pub use canvas::ZoomLadder; /*G15*/
pub use canvas::resize_cursor; /*G15*/
/// The f64 geometry crate the canvas view and its callers share.
pub use kurbo;

pub use codec::Caret; /*G16*/
pub use codec::Codec; /*G16*/
pub use codec::NotAValue; /*G16*/
pub use codec::NumberCodec; /*G16*/
pub use codec::ParseNote; /*G16*/
pub use codec::PlainText; /*G16*/
pub use codec::decimals_for_step; /*G16*/
pub use columns::ColumnKey; /*G17*/
pub use columns::ColumnWidth; /*G17*/
pub use columns::GridSection; /*G17*/
pub use columns::GridView; /*G17*/
pub use columns::sub_row_cells; /*G17*/
pub use command::CommandFlags; /*G18*/
pub use command::pick_instance; /*G18*/
pub use command::resolve_flags; /*G18*/
pub use cursor::CountMark; /*G19*/
pub use cursor::Cursor; /*G19*/
pub use cursor::CursorBadge; /*G19*/
pub use cursor::CursorIcon; /*G19*/
pub use cursor::CursorPriority; /*G19*/
pub use cursor::IconId; /*G19*/
pub use cursor::PaintedCursor; /*G19*/
pub use cursor::PointerGlyph; /*G19*/
pub(in crate) use digit_keys::DigitEntry; /*G20*/
pub(in crate) use digit_keys::DigitKeys; /*G20*/
pub use doc_key::DocKey;
pub use dock::DockSide;
pub use edit_history::EditHistory;
pub use editor::EditorInput; /*G21*/
pub use editor::SurroundingUnit; /*G21*/
pub use flow::Axis; /*G22*/
pub use flow::Flow; /*G22*/
pub use flow::Insets; /*G22*/
pub use focus::CancelRule; /*G23*/
pub use focus::KeyOwner; /*G23*/
pub use focus::OwnerClass; /*G23*/
pub use focus::ScopeKind; /*G23*/
pub use frame_step::FRAME_STEP_MAX; /*G24*/
pub use frame_step::frame_step; /*G24*/
pub use grid::GridCursor; /*G25*/
pub use grid::GridMeasure; /*G25*/
pub use hit::HitLevel; /*G26*/
pub use hit::HitPriority; /*G26*/
pub use hit::HitShape; /*G26*/
pub use hit::ResolveFor; /*G26*/
pub use hit::Shape; /*G26*/
pub use hit::Winner; /*G26*/
pub use hit::resolve; /*G26*/
pub use input::Input;
pub use intent::AccessRequest; /*G27*/
pub use intent::EditCommand; /*G27*/
pub use intent::Granularity; /*G27*/
pub use intent::Intent; /*G27*/
pub use intent::MoveMods; /*G27*/
pub use intent::NavMove; /*G27*/
pub use intent::TextPos; /*G27*/
pub use item_layout::FreeLayout; /*G28*/
pub use item_layout::ItemLayout; /*G28*/
pub use item_layout::SheetLayout; /*G28*/
pub use item_layout::SpanLayout; /*G28*/
pub use item_layout::TileLayout; /*G28*/
pub use item_marquee::MarqueeSelect;
pub use item_source::DisplayOrder; /*G29*/
pub use item_source::ItemSource; /*G29*/
pub use item_source::Outline; /*G29*/
pub use item_source::SizeHint; /*G29*/
pub use item_source::keyed; /*G29*/
pub use keys::CopyKeys; /*G30*/
pub use keys::DropOperation; /*G30*/
pub use keys::KeyRole; /*G30*/
pub use keys::ReorderKeys; /*G30*/
pub use label_column::LabelColumn; /*G31*/
pub use label_column::LabelPlacement; /*G31*/
pub use middle_scroll::MiddleButton; /*G32*/
pub use middle_scroll::MiddleScroll; /*G32*/
pub use monitor::Monitor; /*G33*/
pub use monitor::MonitorKey; /*G33*/
pub use motion::MotionKind; /*G34*/
pub use motion::MotionMode; /*G34*/
pub use motion::Playback; /*G34*/
pub use nav::Arrows; /*G35*/
pub use nav::Letters; /*G35*/
pub use nav::NavOutline; /*G35*/
pub use nav::NavShape; /*G35*/
pub use nav::NavState; /*G35*/
pub use nav::NavStep; /*G35*/
pub use nav::Roving; /*G35*/
pub use nav::TypeAhead; /*G35*/
pub use nav::lead_step; /*G35*/
pub use nav::wheel_step; /*G35*/
pub use part::PartKey; /*G36*/
pub use part::PartRef; /*G36*/

pub use pixel_size::PixelSize;

pub use press::Buttons; /*G37*/
pub use press::MultiTouch; /*G37*/
pub use press::PassInput; /*G37*/
pub use press::PointerButton; /*G37*/
pub use press::PointerEvent; /*G37*/
pub use press::PointerKind; /*G37*/
pub use press::PointerSample; /*G37*/
pub use press::PressCancel; /*G37*/
pub use press::PressMachine; /*G37*/
pub use press::PressPhase; /*G37*/
pub use press::PressPick; /*G37*/
pub use press::PressStart; /*G37*/
pub use press::PressState; /*G37*/
pub use press::count_clicks; /*G37*/
pub use quantity::Reader;
pub use role_rule::GridFacts; /*G38*/
pub use role_rule::RoleRule; /*G38*/
pub use role_rule::is_checkable; /*G38*/
pub use role_rule::is_selectable; /*G38*/
pub use role_rule::role_violations; /*G38*/
pub use scroll::ScrollPos; /*G39*/
pub use scroll::ScrollSpan; /*G39*/
pub(in crate) use selection::CellAdvance; /*G40*/
pub use selection::CellAt; /*G40*/
pub use selection::CellDirection; /*G40*/
pub use selection::CellRange; /*G40*/
pub use selection::CellSelection; /*G40*/
pub use selection::CellSpace; /*G40*/
pub use selection::PlacedSelection; /*G40*/
pub(in crate) use selection::Positions; /*G40*/
pub use selection::RowAt; /*G40*/
pub use selection::Selection; /*G40*/
pub use selection::SelectionChange; /*G40*/
pub use selection::SelectionModel; /*G40*/
pub use sense::Sense;
pub use sizing::ControlMetrics; /*G41*/
pub use sizing::Metrics; /*G41*/
pub use sizing::Proposal; /*G41*/
pub use typing::EditRun; /*G42*/
pub use typing::Ended; /*G42*/
pub use typing::EscapeRule; /*G42*/
pub use typing::Escaped; /*G42*/
pub use typing::Typed; /*G42*/
pub use typing::TypingRun; /*G42*/
pub use value::Applied; /*G43*/
pub use value::CancelReason; /*G43*/
pub use value::EditEvent; /*G43*/
pub use value::EditEvents; /*G43*/
pub use value::EditPolicy; /*G43*/
pub use value::Gesture; /*G43*/
pub use value::GestureId; /*G43*/
pub use value::GestureNote; /*G43*/
pub use value::GesturePhase; /*G43*/
pub use value::Mixed; /*G43*/
pub use value::Preview; /*G43*/
pub use value::Validity; /*G43*/
pub use value::Value; /*G43*/
pub use value::same_in_f32; /*G43*/
pub use value::same_in_f32_at; /*G43*/
pub use value_drag::DragWarp; /*G44*/
pub use value_drag::ValueDrag; /*G44*/
pub use value_drag::wrap_value; /*G44*/
pub use wheel::GESTURE_GAP; /*G45*/
pub use wheel::Wheel; /*G45*/
pub use wheel::WheelEase; /*G45*/
pub use wheel::WheelFocus; /*G45*/
pub use wheel::WheelGesture; /*G45*/
pub use wheel::WheelNotch; /*G45*/
pub use wheel::WheelPhase; /*G45*/
pub use wheel::WheelRoom; /*G45*/
pub use wheel::WheelSource; /*G45*/
pub use wheel::WheelTaker; /*G45*/
pub use wheel::WheelUnit; /*G45*/

#[cfg(test)]
extern crate self as craft_behavior;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
