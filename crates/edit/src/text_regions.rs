//! Geometry-based regions and mixed-style rewriting of existing text.

use super::{
    Beside, BlockStyle, Decor, Dict, Document, EditError, EmbeddedFace, Given, HashMap, Lent, LineEdit, MAX_TYPE3_GLYPHS, Matrix, Metrics, Object,
    Op, PdfString, Pieces, RangeStyle, TextBlock, TextLine, Type3Glyph, Typeface, builtin_thai_choice, coincident_ops, content_streams, decor,
    fallback_face, has_kana, japanese_glyph_from, kept_words, needs_type3, no_fallback_font, no_glyph_for, page_dict, paragraph_separator,
    reveal_ops, rewritten_contents, row_break, same_base_font, same_font, source_encodes, source_family, source_program, source_show, source_space,
    source_width, splice, strip_subset_tag, type3_faces, type3_glyph, union, word_lines, write_type3_glyphs,
};

#[path = "text_regions/cells.rs"]
mod cells;
#[path = "text_regions/emphasis.rs"]
mod emphasis;
#[path = "text_regions/grouping.rs"]
mod grouping;
#[path = "text_regions/in_place.rs"]
mod in_place;
#[path = "text_regions/ocr_words.rs"]
mod ocr_words;
#[path = "text_regions/reflow.rs"]
mod reflow;
#[path = "text_regions/styled.rs"]
mod styled;

pub use cells::Anchor;
pub(super) use cells::scanned_anchor;
pub(super) use emphasis::{emphasised, weighted_name};
pub(super) use grouping::{alignment_frame, group_blocks, group_reading_blocks, is_centred};
pub(super) use in_place::rewrite_in_place;
pub(super) use ocr_words::rewrite_changed_words;
pub(super) use reflow::{Layout, changes_widths, is_wide, row_break_marker, spaces_between};
pub(super) use styled::{NewLetters, existing_gap, prepare_letters, rewrite_styled_block, row_sources, source_row_step};
