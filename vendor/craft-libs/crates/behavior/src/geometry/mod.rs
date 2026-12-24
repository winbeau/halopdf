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
 /*G37*/
pub use crop::screen_step; /*G37*/
pub use crop::turn_grid; /*G37*/
 /*G38*/
 /*G38*/
 /*G38*/
 /*G38*/
 /*G38*/
 /*G39*/
pub(in crate) use lock::Directions; /*G39*/
 /*G39*/
 /*G39*/
 /*G39*/
 /*G39*/
 /*G39*/
pub(in crate) use lock::turn_to_45; /*G39*/
pub use marquee::Constraint; /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
pub(in crate) use marquee::square_pixels; /*G40*/
pub(in crate) use move_gesture::ConstrainStyle; /*G41*/
pub(in crate) use move_gesture::MoveGesture; /*G41*/
 /*G41*/
 /*G41*/
pub use outside::outside_pieces;
pub(in crate) use quad::BoxAllow; /*G42*/
pub(in crate) use quad::BoxDrag; /*G42*/
pub(in crate) use quad::BoxHandles; /*G42*/
pub use quad::BoxPart; /*G42*/
pub(in crate) use quad::BoxRules; /*G42*/
pub(in crate) use quad::BoxState; /*G42*/
pub(in crate) use quad::Homography; /*G42*/
pub(in crate) use quad::Parts; /*G42*/
 /*G42*/
pub(in crate) use quad::ScaleRule; /*G42*/
pub(in crate) use quad::TransformMode; /*G42*/
pub(in crate) use quad::drag; /*G42*/
pub use snap::SNAP_PX; /*G43*/
 /*G43*/
pub(in crate) use snap::SnapKind; /*G43*/
pub use snap::SnapKinds; /*G43*/
pub use snap::SnapLine; /*G43*/
pub use snap::SnapOptions; /*G43*/
pub use snap::SnapSuspend; /*G43*/
pub(in crate) use snap::SnapTarget; /*G43*/
pub use snap::SnapTargets; /*G43*/
pub use snap::across_axis; /*G43*/
pub use snap::coordinate_across; /*G43*/
pub use snap::motion_across; /*G43*/
