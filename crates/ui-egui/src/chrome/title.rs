//! The name in the middle of the title bar.

use halopdf_ui::shell::Title;

use crate::HaloPdfApp;

/// The name of what is in front: the document, said to be edited while it has unsaved changes, or Combine files. `None`
/// on Home. A document's is a button: its menu does what the menu of its tab does, as one document alone has no tab.
pub(super) fn of(app: &HaloPdfApp) -> Option<Title> {
    if app.combine_showing() {
        return Some(Title::new(tl!("Combine files")));
    }
    let index = app.active?;
    let name = crate::canvas::tab_label(app, index)?;
    let edited = app.views.get(index).and_then(|view| app.session.get(view.id)).is_some_and(|doc| doc.dirty);
    let name = if edited { crate::i18n::fmt(tl!("{name} — Edited"), &[("name", &name)]) } else { name };
    Some(Title::new(name).action(tl!("Document menu")))
}
