//! `OutputPathRow`: where a render or an export goes, as a template list and the resulting file name as a link.

use crate::contract::{Bind, Props as _, Remember as _};
use crate::runtime::env::Label;
use crate::runtime::requests::PathKind;

/// "Output To", a list of name templates (`[Comp Name].[fileExtension]`) and the resulting file name as a link, for
/// render queues and export dialogs (After Effects' Render Queue).
///
/// - Picking a template sets the value. A click on the file name ("Choose File…" while it is empty) reports a
///   [`PathRequest`] in the output, which the host answers by writing the picked path into the bound value.
/// - Alt-click on the file name edits the template in place: Enter commits a text that is not blank, Escape or moving
///   the focus away leaves the value as it was.
/// - Whether an output may be written (duplicates, protected folders) is the app's check.
#[must_use = "show the row with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct OutputPathRow<'a> {
    value: Bind<'a, String>,
    /// The templates to pick from, as `(template, label)`.
    #[prop]
    templates: Vec<(String, Label)>,
    /// What the file name link picks; a file to write by default.
    #[prop]
    kind: PathKind,
    /// The key of the browse request.
    #[prop(into)]
    key: String,
    /// The row's label; the words' "Output To" without one.
    #[prop(into)]
    label: Option<Label>,
}
