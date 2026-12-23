//! The session: the open documents and the operations on them.

use std::sync::{Arc, OnceLock};

use halopdf_cos::{SaveOptions, write_full, write_incremental};
use halopdf_render::{LayerOp, OpenError, ReadingColors, RenderConfig, RenderPool, inspect};

#[cfg(test)]
use crate::check_refresh_panic;
use crate::edit::{EditCtx, check_permission, run_edit};
use crate::history::{Keys, MAX_UNDO, Scope, keys_after, scope_of};
use crate::{
    BookmarkPage, BookmarkRow, CombineSource, Combined, DataFormat, DocId, Document, Edit, EditError, Hairlines, HairlinesFixed, Hidden, ImagePage,
    ImageResolution, LOW_RESOLUTION_PRINT_DPI, Label, ObjectKind, OptimizeReport, RecoverySnapshot, SignOptions, SourceKind, SplitPart,
    StatusCaptions, SummarySort, TrustStore, apply_layer_state, carry_verdict_marks, comment_list, comment_summary, decode_text, display_bytes,
    display_config, editor_signatures, guard, info_fields, local_utc_offset, office_to_pdf, open_source, open_source_with, optimize, outline_rows,
    parse_ymd, print, print_layer_states, print_raster, render_threads, scan_colours, set_default_layer_state, shown_under_redactions, source_kind,
    undrawn_notices, use_layer_choices, writable,
};

mod editing;
mod files;
mod losses;
mod save;
mod view;

pub(crate) use editing::run_checked_edit;
pub use losses::{RedactionLosses, RedactionLossesJob};
pub use save::RecoveryJob;

#[derive(Default)]
pub struct Session {
    pub(crate) docs: Vec<Document>,
    pub(crate) next_id: u64,
    /// Seconds since the Unix epoch, injected so saves are deterministic in tests.
    clock: Option<fn() -> i64>,
    /// Seconds to add to UTC for local time, read from whoever knows the zone (a browser, say).
    /// Separate from `clock` on purpose: `clock` alone is the test shortcut that takes the
    /// injected time AS local time and zeroes the zone, so injecting only it leaves either the
    /// local dates or the UTC ones wrong by the zone's offset.
    utc_offset: Option<fn() -> i64>,
    /// What is trusted for signing: the user's certificates (Acrobat: Trusted Certificates) and the
    /// trust lists they loaded.
    pub(crate) trust: Arc<TrustStore>,
    /// The words signature status layers are drawn with, in the interface language.
    pub(crate) captions: Arc<StatusCaptions>,
    /// Files to combine whose missing pages the user agreed to go without
    /// ([`Self::accept_missing_pages_in`]).
    pub(crate) accepted_sources: Vec<std::sync::Weak<Vec<u8>>>,
    /// How often every open document's signatures were validated again after a trust change.
    #[cfg(test)]
    pub(crate) revalidations: usize,
    /// Preferences ▸ Date format, when not the default (see [`dates`]).
    pub(crate) date_format: Option<String>,
    /// Preferences ▸ Date format ▸ Language, when not following the interface language.
    pub(crate) date_language: Option<String>,
}
