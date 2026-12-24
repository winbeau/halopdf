//! Pure canvas geometry in document units: the transform box ([`quad`]), snapping ([`snap`]), the
//! outline being drawn by a lasso ([`draft`]), how a selection combines with the current one
//! ([`selection_op`]), the marquee drag rules ([`marquee`]), direction locking ([`lock`]), the move gesture and stroke lock ([`move_gesture`]),
//! the crop frame ([`crop`]), the area outside a crop frame as convex pieces ([`outside`]) and
//! plane helpers ([`geom`]). Nothing here reads a `Ui`; modifier keys arrive as
//! [`craft_keymap::Mods`].

pub mod crop;
pub(in crate) mod draft;
pub(in crate) mod geom;
pub(in crate) mod lock;
pub(in crate) mod marquee;
pub(in crate) mod move_gesture;
pub(in crate) mod outside;
pub mod quad;
pub(in crate) mod selection_op;
pub(in crate) mod snap;

pub use crop::AspectHold; /*G37*/
pub use crop::CropBox; /*G37*/
pub use crop::CropGuide; /*G37*/
pub use crop::GuideShow; /*G37*/
pub use crop::crop_view; /*G37*/
pub use crop::crop_view_about; /*G37*/
pub(in crate) use crop::hit_rect; /*G37*/
pub use crop::screen_step; /*G37*/
pub use crop::turn_grid; /*G37*/
pub(in crate) use draft::DraftEvent; /*G38*/
pub(in crate) use draft::DraftKind; /*G38*/
pub(in crate) use draft::DraftPoint; /*G38*/
pub(in crate) use draft::DraftReach; /*G38*/
pub(in crate) use draft::OutlineDraft; /*G38*/
pub(in crate) use lock::AXIS_BAND_DEGREES; /*G39*/
pub use lock::Directions; /*G39*/
pub(in crate) use lock::LOCK_HYSTERESIS_DEGREES; /*G39*/
pub(in crate) use lock::axis_or_diagonal; /*G39*/
pub(in crate) use lock::lock_direction; /*G39*/
pub(in crate) use lock::polygon_step; /*G39*/
pub(in crate) use lock::round_to_direction; /*G39*/
pub use lock::turn_to_45; /*G39*/
pub use marquee::Constraint; /*G40*/
pub(in crate) use marquee::MarqueeGesture; /*G40*/
pub(in crate) use marquee::MarqueeRect; /*G40*/
pub(in crate) use marquee::fixed_size_pixels; /*G40*/
pub(in crate) use marquee::marquee_pixels; /*G40*/
pub(in crate) use marquee::square_pixels; /*G40*/
pub use move_gesture::ConstrainStyle; /*G41*/
pub use move_gesture::MoveGesture; /*G41*/
pub(in crate) use move_gesture::MoveValue; /*G41*/
pub use move_gesture::StrokeLock; /*G41*/
pub use outside::outside_pieces;
pub use quad::BoxAllow; /*G42*/
pub(in crate) use quad::BoxDrag; /*G42*/
pub use quad::BoxHandles; /*G42*/
pub use quad::BoxPart; /*G42*/
pub use quad::BoxRules; /*G42*/
pub use quad::BoxState; /*G42*/
pub use quad::Homography; /*G42*/
pub(in crate) use quad::Parts; /*G42*/
pub(in crate) use quad::SKEW_LIMIT; /*G42*/
pub use quad::ScaleRule; /*G42*/
pub use quad::TransformMode; /*G42*/
pub(in crate) use quad::drag; /*G42*/
pub(in crate) use selection_op::SelectionOperation;
pub use snap::SNAP_PX; /*G43*/
pub(in crate) use snap::SnapGesture; /*G43*/
pub use snap::SnapKind; /*G43*/
pub use snap::SnapKinds; /*G43*/
pub use snap::SnapLine; /*G43*/
pub use snap::SnapOptions; /*G43*/
pub use snap::SnapSuspend; /*G43*/
pub use snap::SnapTarget; /*G43*/
pub use snap::SnapTargets; /*G43*/
pub use snap::across_axis; /*G43*/
pub use snap::coordinate_across; /*G43*/
pub use snap::motion_across; /*G43*/
