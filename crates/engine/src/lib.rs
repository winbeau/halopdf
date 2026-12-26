//! halopdf-engine — the façade every frontend talks to (architecture §4).
//!
//! Holds open documents, their edit history and the tool catalogue. Frontends never touch the
//! parsing, rendering or editing crates directly.
//!
//! **Editing model.** Each document keeps a `halopdf_cos::Document` (the object graph with a
//! copy-on-write overlay of edits). An edit runs on a clone, and on success the previous state is
//! pushed onto the undo stack (clones share all unchanged data, so this is cheap). After every
//! edit the *working file* is produced by an incremental write — original bytes plus one
//! appended revision — and the view is refreshed from it, so what you see is exactly what Save
//! will write. Saving rebases onto the written bytes, so the next save appends only new edits.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod actions;
pub mod autotag;
mod bates_files;
pub use bates_files::{BATES_AFFIX_CHARS, BATES_MAX_BYTES, BATES_MAX_DIGITS, BATES_MAX_FILES, BatesError, BatesFormat, BatesSpan};
mod bookmarks;
pub mod build_info;
pub mod camera;
pub mod camera_clean;
pub mod camera_edges;
pub mod catalog;
pub mod commands;
mod comments;
pub mod compare;
mod copy_image;
pub use copy_image::{PagePicture, picture_at};
pub mod dates;
mod display_base;
mod document;
mod edit;
mod error;
pub mod export;
mod export_drawings;
mod field_detection;
pub mod field_table;
mod fill_sign;
pub mod find_replace;
mod form_actions;
mod history;
mod image_alpha;
mod layers;
mod level_text;
pub mod links;
mod mark_picture;
mod object_clip;
pub mod ocr;
mod open;
pub mod open_parameters;
pub mod optimizer;
/// Lets text put into documents take Chinese glyphs from fonts installed on this machine. For the
/// application to call as it starts; without it nothing written depends on the machine.
pub use halopdf_fonts::installed::allow as use_installed_fonts;
mod page_damage;
mod page_filter;
mod pictures;
pub mod print_raster;
mod protection;
mod rename;
mod rich_copy;
pub mod scan_clean;
mod scan_colours;
mod scan_cover;
mod scan_fields;
pub mod scan_text;
pub mod seal;
mod selected_text;
mod session;
pub mod signature_image;
pub mod signature_scan;
mod sources;
pub mod spooler;
mod stamp_preview;
pub mod suggest_outline;
#[cfg(test)]
mod test_hooks;
pub mod text_fonts;
mod text_format;
pub mod text_links;
mod text_preview;
pub mod text_script;
pub mod text_style_bookmarks;
mod unread_parts;
mod unread_rest;
pub mod word_count;

use std::sync::Arc;

pub use halopdf_edit::{strip_subset_tag, unspaced_word};
pub use level_text::{LevelText, TextTurn};
pub use links::{
    MAX_REMOTE_DOCUMENT_BYTES, RemoteDocumentPathError, read_remote_document, remote_document_path_is_absolute, resolve_remote_document_path,
};
pub use mark_picture::{MAX_MARK_PICTURE_SIDE, MarkPicture, mark_picture};
pub use rich_copy::RichCopy;
pub use scan_cover::{SCAN_FORMAT_STAYS, hides_only_itself};
pub use signature_image::{ImageSignaturePreview, SignatureImage};
pub use signature_scan::{PhotoRect, ScanError, SignaturePhoto, Turn};
pub use stamp_preview::{CommentLayer, StampPreview};
pub use text_preview::{DraftPreview, ScanDrawer, TextDrafter, TextEditPreview, UnmarkedPages};

pub use halopdf_organize::{
    BoxSpec, FieldConflicts, MAX_IMPORT_BOOKMARKS, OutlineNode, OutlineTree, PageBox, SplitBy, Transition, TransitionSpec, mime_for_name,
    split_ranges, unmapped as outline_unmapped, view_arity as outline_view_arity,
};

pub use halopdf_organize::LabelStyle;
pub use halopdf_organize::Standard;
pub use halopdf_organize::check_custom_key;
pub use halopdf_organize::view::{InitialView, Layout as InitialLayout, Magnification, Navigation};

pub use halopdf_content::Matrix;
pub use halopdf_cos::{Algorithm, ObjRef, civil_from_days, effective_password};
pub use halopdf_create::office;
pub use halopdf_create::{
    CONVERTIBLE, CreateError, IMAGE_EXTENSIONS, ImagePage, ImageResolution, OFFICE_EXTENSIONS, PICTURE_EXTENSIONS, SourceKind, TEXT_EXTENSIONS,
    decode_text, source_kind,
};
pub use halopdf_edit::added::{
    CHAR_SPACING_LIMIT as ADDED_CHAR_SPACING_LIMIT, paste_place as added_paste_place, paste_rect as added_paste_rect, text_rect as added_text_rect,
    text_width as added_text_width,
};
pub use halopdf_edit::paragraph_align;
pub use halopdf_edit::{
    Added, AddedImage, AddedText, Align as TextAlign, Background, ColourTarget, ColoursConverted, Content as AddedContent, ConvertColours,
    Family as FontFamily, Hairlines, HairlinesFixed, HeaderFooter, HeaderFooterMark, Ink as TextInk, MarkKind, PrinterMarks, Watermark,
};
pub use halopdf_forms::{
    BorderStyle, CalculatedField, CalculationIssue, CalculationOrder, CheckStyle, Field as FormField, FieldAction, FieldChange, FieldFont,
    FieldKind as FormFieldKind, FieldProps, FieldValue, Form, Look as FieldLook, LookPatch as FieldLookPatch, NewField, PageWidget, TabOrder,
    Trigger as FieldTrigger, Widget as FormWidget, af as form_scripts, appearance as form_appearance,
    appearance::auto_text_size_by as field_auto_text_size_by, appearance::comb_auto_text_size as field_comb_auto_text_size,
    appearance::comb_text_size as field_comb_text_size, calculations_changed as form_calculations_changed, flags as field_flags,
};
pub use halopdf_geom::Tilted;
pub use halopdf_model::view_matrix_for;

pub use halopdf_a11y as a11y;
pub use halopdf_edit::{
    Backdrop, BlockKey, BlockStyle, Decor, FontSource, FormatNote, LetterFonts, PageImage, ParagraphForm, ParagraphPaint, RangeStyle, TextBlock,
    TextFormat, TextLine, TextPaint, block_overlapping, first_undrawable,
};
pub use halopdf_image_codecs as image_codecs;
pub use halopdf_measure as measure;

pub use halopdf_edit::text::TextEditLayout;
pub use halopdf_edit::{EditableObject, MAX_MOVE_OBJECTS, ObjectKind, ObjectTarget};
pub use object_clip::{ObjectClip, ObjectClipboard};

pub use halopdf_fonts::{MAX_SIGNATURE_CHARS, ScriptOutline, script_missing, script_outline, undrawable_message};

/// Comment geometry helpers (text-box line breaking) for frontends.
pub use halopdf_annot::appearance as annot_text;
pub use halopdf_annot::links::{Highlight as LinkHighlight, LinkAction, LinkItem, LinkStyle, LinkZoom};
pub use halopdf_annot::{
    AppearanceCache, AttachIcon, BorderShape, CALLOUT_KNEE_LINE, FillMark, LineEnding, Markup, NOTE_SIZE, NewAnnotation, NoteIcon, OverlayFont,
    OverlayLook, Props as CommentProps, ReviewState, Rgb, Shape, Side as CalloutSide, StampGroup, StampKind, StampShape, StampWords, Style,
    callout_attach, callout_knee, callout_side, rect_quad,
};
pub use halopdf_forms::detect;
pub use halopdf_optimize as optimize;
pub use halopdf_preflight as pdfa;
pub use halopdf_print as print;
pub use halopdf_redact::Elsewhere as RedactionElsewhere;
pub use halopdf_redact::codes::{CODE_SETS as REDACTION_CODE_SETS, CodeSet as RedactionCodeSet};
pub use halopdf_redact::patterns::{
    MAX_WORDS as REDACT_MAX_WORDS, PATTERNS as REDACT_PATTERNS, Pattern as RedactPattern, find as find_pattern, word_list as redact_word_list,
};
pub use halopdf_redact::sanitize::{HIDDEN, Hidden};
pub use halopdf_redact::user_regex::{UserRegex as RedactRegex, VALIDATORS as REDACT_VALIDATORS, Validator as RedactValidator};
pub use halopdf_redact::{Claim as RedactionClaim, Identification as RedactionIdentification};
pub use halopdf_redact::{REDACTED_SUFFIXES, redacted_file_name, unredacted_file_name};
pub use halopdf_sign as sign;
pub use halopdf_sign::{SignOptions, SignatureInfo, Status as SignatureStatus, StatusCaptions, TrustStore};
pub use halopdf_xfdf::Format as DataFormat;
pub use halopdf_xfdf::{Outline as CommentOutline, comment_count, comment_outlines, comments_bounds, is_xfdf_comments};

use bookmarks::outline_rows;
pub use bookmarks::{BookmarkPage, BookmarkRow};
use comments::comment_list;
pub use comments::{SummarySort, comment_kind, comment_summary, comment_type_name};
#[cfg(test)]
use document::page_runs;
pub use document::{Document, EditNotice, TextNotice, XfaForm, display_bytes_for, render_password_for};
use document::{carry_verdict_marks, display_bytes, info_fields, recovered_render_password, same_pages, shown_under_redactions, undrawn_notices};
pub use edit::{BATCH_LABELS, EDIT_LABELS, Edit};
pub use error::{EditError, SourceProblem};
pub use fill_sign::{displayed_offset, text_box_at, typed_signature_graphic, typed_signature_shape};
pub use form_actions::field_object_id;
pub use halopdf_cutout as cutout;
pub use history::Label;
use layers::{apply_layer_state, print_layer_states, print_preview_layers, set_default_layer_state, use_layer_choices};
pub use open::{OpenContext, PreparedDocument};
pub use page_damage::{DamageReport, DamagedPage, LostAnnotations, MissingPages, PageCheck, PageDamage, PagesMissing, Unread};
pub use page_filter::{PageOrientation, PageParity, filter_pages};
pub use pictures::{MarkFile, image_dimensions, plain_photo, ready_picture};
use pictures::{embed_image, fit_picture, mark_source, placed_picture};
use protection::unrestricted;
pub use protection::{Changes, Printing, Protection, SecuritySummary};
pub use rename::{RenameError, new_file_name, rename_target};
pub use selected_text::{FORMAT_SEVERAL, Grown, PageLetters, Unfit};
pub use session::{RecoveryJob, RedactionLosses, RedactionLossesJob, Session};
pub use sources::{CombineSource, Combined, combine_source_check, convert_office, office_to_pdf, source_page_count};
use sources::{open_source, open_source_with};
#[cfg(test)]
use test_hooks::{
    check_refresh_panic, panic_on_refresh, record_full_refresh, record_link_scan, record_marker_scan, reset_secondary_scan_counts,
    secondary_scan_counts, take_full_refreshes,
};
pub use text_format::{FormatPreview, PictureOf, TextPlace};
pub use unread_parts::{PartKind, UnreadPart};
pub use unread_rest::{RestKind, UnreadRest};

mod clock;
mod doc_state;

pub use halopdf_edit::ArrangeOrder;

use clock::{local_utc_offset, parse_ymd};
pub use doc_state::{DocId, ImageEdit, OptimizeReport, RecoverySnapshot, SplitPart, guard, merge_data_files, merge_data_files_with_columns};
use doc_state::{LOW_RESOLUTION_PRINT_DPI, editor_signatures, render_threads, renderer_password, signatures_of, writable};

/// The configuration of the pool that draws the viewer: the document's own, plus installed CJK
/// fonts for fonts a PDF does not embed (`halopdf_render::RenderConfig::system_fonts`). Exports,
/// printing, OCR and automation use the document configuration itself, so nothing drawn with an
/// installed font is saved or printed (docs/development.md "字体和素材的来源").
fn display_config(config: &halopdf_render::RenderConfig) -> halopdf_render::RenderConfig {
    config.clone().on_screen()
}

/// How long a custom stamp's text line may be, in characters (#1741).
pub const MAX_STAMP_LINE: usize = 200;

#[cfg(test)]
mod tests;
