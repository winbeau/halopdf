#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The code came from an app whose lints allow this.
#![allow(clippy::type_complexity)]
//! A small "flow" model every text format maps to and from: paragraphs with a kind (heading,
//! quote, code…), list membership, alignment and formatted inline spans; tables of cells holding
//! blocks. [`to_doc`] and [`from_doc`] convert between it and the full [`Document`].
//!
//! A format reader builds a flow and calls [`to_doc`]; a writer calls [`from_doc`], or [`from_doc_with`] and [`FlowOpts`] for
//! what its format keeps (fields, boxes, paragraph formatting, tracked changes), and walks the flow.
//!
//! ```
//! use halopdf_flow::{FBlock, Flow, Fmt, Inline, Kind, Para, from_doc, to_doc};
//!
//! let p = Para { kind: Kind::Heading(1), inlines: vec![Inline::Text("Title".into(), Fmt::default())], ..Default::default() };
//! let doc = to_doc(&Flow { blocks: vec![FBlock::Para(p)], ..Default::default() });
//! let back = from_doc(&doc);
//! assert!(matches!(&back.blocks[..], [FBlock::Para(p)] if p.kind == Kind::Heading(1) && p.text() == "Title"));
//! ```
//!
//! [`begin_import`] and [`dropped`] report once per kind what an importer leaves out to stay within a limit ([`Dropped`]).

use std::sync::Arc;

use halopdf_wordmodel::numbering::{AbstractNum, Level, ListKind, Num, levels_for};
use halopdf_wordmodel::para::{InlineObject, OBJ, PAGE_BREAK, RubyAlign, Run, ruby_raise};
use halopdf_wordmodel::props::{
    Border, BorderStyle, Borders, CellProps, CharProps, NumRef, ParaProps, PropChange, RowProps, TextColor, Underline, VAlign, VMerge, VertAlign,
};
use halopdf_wordmodel::section::NumFormat;
use halopdf_wordmodel::styles::{Style, StyleKind};
use halopdf_wordmodel::{Align, Block, Blocks, Document, Paragraph, Revision, RevisionKind, Rgb, Table, para_block};

mod from_doc;
mod media;
pub mod odf_object;
mod to_doc;
mod types;

pub use from_doc::{ListCounter, flow_paras, from_doc, from_doc_tracked, from_doc_with, is_mono};
pub use media::{image_px, make_img, sized_img, sniff_image};
pub use to_doc::{part_blocks, to_doc, to_doc_in};
pub use types::{
    BoxLook, Cell, CellPic, Chain, Chart, Conn, FBlock, FTable, Flow, FlowOpts, Fmt, FmtChange, Group, Img, Inline, Kind, Label, ListInfo, MAX_DEPTH,
    MAX_FONT_NAME, MONO_FONT, Meta, Para, RevMark, Spacing, equations_as_text, kept_font, kept_link, shows_nothing,
};
pub use types::{Dropped, begin_import, dropped};

thread_local! {
    /// The kinds of [`Dropped`] already reported for the document being imported on this thread.
    /// Per thread because a document is parsed and built on one, and the parsers drop things
    /// from places that have no log of their own to hand.
    static REPORTED: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ASK and SET show nothing (layout shows no result for them): no text export writes the
    /// result they hold, from the document or from a flow with fields; ODT keeps it.
    #[test]
    fn ask_and_set_fields_export_no_text() {
        let mut doc = halopdf_wordmodel::Document::from_text("Before after");
        if let Ok(p) = doc.para_mut(halopdf_wordmodel::StoryRef::Body, &halopdf_wordmodel::Path::top(0)) {
            for instr in ["SET name other", "ASK other \"Prompt\""] {
                let field = halopdf_wordmodel::para::InlineObject::Field {
                    instr: instr.into(),
                    result: "SECRETVALUE".into(),
                    locked: false,
                    dirty: false,
                    code: false,
                    form: String::new(),
                };
                p.insert_object(7, field, &Default::default()).unwrap();
            }
        }
        let flow = from_doc_with(&doc, FlowOpts { fields: true, ..Default::default() });
        // The flow keeps the result for ODT.
        let kept = flow
            .blocks
            .iter()
            .any(|b| matches!(b, FBlock::Para(p) if p.inlines.iter().any(|i| matches!(i, Inline::Field { result, .. } if result == "SECRETVALUE"))));
        assert!(kept);
    }

    /// The default look's header row is an option of the table style: a table with no style (or a
    /// style the document doesn't have) has an ordinary first row, so RTF doesn't bold it or
    /// repeat it on each page, and HTML doesn't make it `th`. Repeat as header row still does.
    #[test]
    fn look_header_row_needs_a_table_style() {
        use halopdf_wordmodel::{Block, Document, table::Table};
        let first_row_header = |style: Option<&str>, repeat: bool| {
            let mut t = Table::new(2, 2, 200.0);
            t.props.style = style.map(str::to_string);
            assert!(t.props.look.header_row, "the default look has a header row");
            if let Some(r) = t.rows.first_mut() {
                r.props.header = repeat;
            }
            let mut doc = Document::new();
            doc.body = vec![std::sync::Arc::new(Block::Table(t))];
            let flow = from_doc(&doc);
            let Some(FBlock::Table(ft)) = flow.blocks.iter().find(|b| matches!(b, FBlock::Table(_))) else { panic!("no table in {:?}", flow.blocks) };
            assert!(ft.rows.get(1).is_some_and(|r| r.iter().all(|c| !c.header)), "the second row is never a header");
            ft.rows.first().is_some_and(|r| r.iter().all(|c| c.header))
        };
        assert!(first_row_header(Some("TableGrid"), false), "a table style applies the look's header row");
        assert!(!first_row_header(None, false), "no style, no header row");
        assert!(!first_row_header(Some("NoSuchStyle"), false), "a missing style applies nothing");
        assert!(first_row_header(None, true), "Repeat as header row");
    }

    #[test]
    fn list_labels() {
        let mut c = ListCounter::default();
        let o = |level| ListInfo { ordered: true, level, start: 1, ..Default::default() };
        assert_eq!(c.label(o(0)), "1.");
        assert_eq!(c.label(o(1)), "a.");
        assert_eq!(c.label(o(1)), "b.");
        assert_eq!(c.label(o(0)), "2.");
        assert_eq!(c.label(ListInfo { ordered: false, level: 0, start: 1, ..Default::default() }), "•");
    }
}
