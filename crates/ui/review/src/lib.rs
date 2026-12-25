//! Review: comment threads, annotations and signatures. With the `ui` feature, [`ui`] has the review widgets.
//!
//! Review data is the app's document data: every widget reads it and reports edits; nothing here
//! owns or stores it.
#![warn(missing_docs)]

pub mod annotate;
pub mod comments;
pub mod signature;

#[cfg(feature = "ui")]
pub mod ui;

/// The stories and word sets the integration tests register.
#[cfg(feature = "screen-testing")]
pub mod testing {

    #[cfg(feature = "suite")]
    halopdf_ui::registry!();
}

#[cfg(test)]
pub(crate) mod annotate_tests;

pub use annotate::{
    Annotation, AnnotationGroup, AnnotationHandle, AnnotationHit, AnnotationId, AnnotationKind, AnnotationTool, HandleRule, ShiftLock,
};
#[cfg(feature = "ui")]
pub use annotate::{AnnotationEdit, Placement};
pub use comments::{CommentAnchor, CommentFilter, CommentMessage, CommentSort, CommentThread, PageOrder, ReviewStatus, ReviewerStatus, ThreadId};
pub use signature::{SavedSignature, SignatureDraft, SignatureImage, SignatureTab};

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as halopdf_review;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
