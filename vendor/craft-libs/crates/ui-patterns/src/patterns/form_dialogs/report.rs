//! `ReportDialog`: a summary line, the count of notes and the notes as notices, with a Copy button that hands the
//! notes back as text (an import's warnings, a batch's results).

use crate::contract::Bind;
use crate::runtime::env::Label;
use craft_theme::variant::Tone;

/// One line of the report.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ReportNote {
    /// The note's weight: the notice's icon and colours, and the word that starts its line when the notes are copied.
    pub tone: Tone,
    /// The note's text.
    pub text: Label,
}

/// A report: the title, one summary line, the count of notes, the notes with their tone icons and, in the footer,
/// Copy and OK. Enter and Escape both close it; the body scrolls when the notes outgrow the window.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct ReportDialog<'a> {
    title: Label,
    summary: Label,
    notes: Vec<ReportNote>,
    /// Plain `lines` shown as the notes, in place of ones built with [`ReportNote`]: each line is selectable text,
    /// and Copy hands them back as they are.
    #[prop]
    lines: Vec<Label>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
}
