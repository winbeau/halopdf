//! Pure canvas geometry in document units: the transform box ([`quad`]), snapping ([`snap`]), the
//! outline being drawn by a lasso ([`draft`]), how a selection combines with the current one
//! ([`selection_op`]), the marquee drag rules ([`marquee`]), direction locking ([`lock`]), the move gesture and stroke lock ([`move_gesture`]),
//! the crop frame ([`crop`]), the area outside a crop frame as convex pieces ([`outside`]) and
//! plane helpers ([`geom`]). Nothing here reads a `Ui`; modifier keys arrive as
//! [`craft_keymap::Mods`].

pub mod crop;
pub mod lock;
pub mod marquee;
pub mod move_gesture;
pub mod outside;
pub mod quad;
pub mod snap;

pub use crop::AspectHold; /*G9*/
pub use crop::CropBox; /*G9*/
pub use crop::CropGuide; /*G9*/
pub use crop::GuideShow; /*G9*/
pub use crop::crop_view; /*G9*/
pub use crop::crop_view_about; /*G9*/
pub use crop::screen_step; /*G9*/
pub use crop::turn_grid; /*G9*/
pub use lock::Directions; /*G10*/
pub(in crate) use lock::axis_or_diagonal; /*G10*/
pub(in crate) use lock::lock_direction; /*G10*/
pub use lock::turn_to_45; /*G10*/
pub use marquee::Constraint;
pub use move_gesture::ConstrainStyle; /*G11*/
pub use move_gesture::MoveGesture; /*G11*/
pub(in crate) use move_gesture::StrokeLock; /*G11*/
pub use outside::outside_pieces;
pub use quad::BoxAllow; /*G12*/
pub use quad::BoxHandles; /*G12*/
pub use quad::BoxPart; /*G12*/
pub use quad::BoxRules; /*G12*/
pub use quad::BoxState; /*G12*/
pub use quad::Homography; /*G12*/
pub use quad::ScaleRule; /*G12*/
pub use quad::TransformMode; /*G12*/
pub(in crate) use quad::drag; /*G12*/
pub use snap::SNAP_PX; /*G13*/
pub use snap::SnapKind; /*G13*/
pub use snap::SnapKinds; /*G13*/
pub use snap::SnapLine; /*G13*/
pub use snap::SnapOptions; /*G13*/
pub use snap::SnapSuspend; /*G13*/
pub use snap::SnapTarget; /*G13*/
pub use snap::SnapTargets; /*G13*/
pub use snap::across_axis; /*G13*/
pub use snap::coordinate_across; /*G13*/
pub use snap::motion_across; /*G13*/
