//! The review widgets.
//!
//! - [`comments`] has the [`CommentsPanel`].
//! - [`thread`] has the [`CommentComposer`] and the [`NotePopup`].
//! - [`annotate`] has the [`AnnotateTool`] (a canvas tool) and the [`AnnotationOverlay`].
//! - [`avatar`] has the `Avatar` every person is shown with.
//! - [`signature`] has the [`SignaturePadDialog`] and [`paint_signature`].

pub mod annotate;
pub mod avatar;
pub mod comments;
pub mod signature;
pub mod thread;

pub use annotate::{AnnotateTool, AnnotateWords, AnnotationOverlay, BodyPaint, DrawOptions, PALETTE, SelectOptions};
pub use avatar::Avatar;
pub use comments::{CommentEdit, CommentsHeader, CommentsPanel, CommentsPanelState, comments_filter_menu, comments_more_menu};
pub use signature::{ScanEvent, SignaturePadDialog, SignatureSettings};
pub use thread::{CommentComposer, ComposerClose, ComposerDraft, NOTE_POPUP_LIMITS, NoteDrafts, NotePopup, NotePopupMessage, NoteReplyLook};
