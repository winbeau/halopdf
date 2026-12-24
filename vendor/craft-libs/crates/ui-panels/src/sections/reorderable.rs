//! `ReorderableSections` (24.4): a sidebar of sections the user folds, hides, pins and drags, over a `SectionLayout`.

use crate::contract::Props as _;
use crate::runtime::commands::CommandSet as _;

#[cfg(feature = "suite")]
pub(crate) mod stories;

/// The commands of a section, run on the section that holds the focus: its header menu rows and any chord the keymap
/// binds. Showing a hidden section is a row of the menu, one per section, because a hidden section cannot hold focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, craft_ui_macros::CommandSet)]
#[command(prefix = "section", scope = "section")]
#[non_exhaustive]
pub(in crate) enum SectionCommands {
    /// Hide the section from the sidebar.
    #[command(label = "Hide Section")]
    Hide,
    /// Fold the section shut.
    #[command(label = "Fold Section")]
    Fold,
    /// Open a folded section.
    #[command(label = "Unfold Section")]
    Unfold,
    /// Keep the section above the sections that are not pinned.
    #[command(label = "Pin Section")]
    Pin,
    /// Release a pinned section.
    #[command(label = "Unpin Section")]
    Unpin,
    /// Move the section one place up.
    #[command(label = "Move Section Up")]
    MoveUp,
    /// Move the section one place down.
    #[command(label = "Move Section Down")]
    MoveDown,
    /// Put every section back in the usual arrangement: registration order, shown, open and not pinned.
    #[command(label = "Reset Sections")]
    Reset,
}

