//! `ReorderableSections` (24.4): a sidebar of sections the user folds, hides, pins and drags, over a `SectionLayout`.

use super::layout::{SectionKey, SectionLayout};
use crate::contract::{Bind, Outcome, Pattern, Props as _, Show as _, ShowContainer as _};
use crate::runtime::commands::{CommandSet as _, Commands as _};
use crate::runtime::env::Label;
use craft_behavior::IconId;

/// A button at the end of a section's header (Albums' "+" opens Create Album). A press on it never folds or drags
/// the section; it is reported as [`SectionEvent::Button`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) struct SectionButton {
    /// The id reported in `SectionEvent::Button`.
    pub(in crate) id: &'static str,
    /// The glyph.
    pub(in crate) icon: IconId,
    /// The tooltip and accessible name.
    pub(in crate) label: Label,
}

impl SectionButton {
    /// The header button `id`, showing `icon`, named `label`.
    pub(in crate) fn new(id: &'static str, icon: IconId, label: impl Into<Label>) -> Self {
        SectionButton { id, icon, label: label.into() }
    }
}

/// A section the app registers: its key, its title and what its header and empty body show.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub(in crate) struct SectionSpec {
    /// The section's key.
    pub(in crate) key: SectionKey,
    /// The title in the section's header and in the menu's list of sections.
    pub(in crate) title: Label,
    /// The number of rows in the section: shown at the end of the header while the section is folded.
    pub(in crate) count: Option<usize>,
    /// What an open section with no rows (`count` of 0) shows ("No albums yet").
    pub(in crate) empty_hint: Option<Label>,
    /// The button at the end of the header.
    pub(in crate) button: Option<SectionButton>,
}

impl SectionSpec {
    /// The section `key`, titled `title`, with no count, hint or button.
    pub(in crate) fn new(key: impl Into<SectionKey>, title: impl Into<Label>) -> Self {
        SectionSpec { key: key.into(), title: title.into(), count: None, empty_hint: None, button: None }
    }

    /// What the open section shows while it has no rows.
    #[must_use]
    pub(in crate) fn empty_hint(mut self, hint: impl Into<Label>) -> Self {
        self.empty_hint = Some(hint.into());
        self
    }
}

/// Sidebar sections the user folds, hides, pins and reorders, over the host's [`SectionLayout`].
///
/// - Layout: the shown sections of the layout, pinned first, as the rows of a `SectionStack`; the layout is made to
///   hold exactly the registered sections first. Folding a section writes the layout; so does every event below.
/// - Header: dragging it, or Cmd+] and Cmd+[ in the section (Ctrl off macOS; Shift to the ends), moves the section among
///   the others of its group. At its end, the section's row count in faint caption text while it is folded, then its
///   button ([`SectionSpec::button`]), whose press is reported as `SectionEvent::Button` and never folds or drags.
///   The context request on a header opens the section menu: Hide, Fold or Unfold, Pin or Unpin, Move Up and Move Down as
///   `SectionCommands` rows that run on this section, then a check item per registered section that shows or hides it,
///   then Reset Sections, enabled while the layout is not the usual one.
/// - Body: `body` shows the content of each open section; a section whose count is 0 shows its empty hint first.
/// - Announcement: a move announces the section's new place politely.
#[derive(Pattern)]
pub(in crate) struct ReorderableSections<'a> {
    label: Label,
    layout: Bind<'a, SectionLayout>,
    sections: &'a [SectionSpec],
}

impl<'a> ReorderableSections<'a> {
    /// The sections `sections`, named `label`, arranged as `layout` says.
    pub(in crate) fn new(label: impl Into<Label>, layout: Bind<'a, SectionLayout>, sections: &'a [SectionSpec]) -> Self {
        ReorderableSections { label: label.into(), layout, sections }
    }
}
