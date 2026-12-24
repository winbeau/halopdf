//! Sections and title rows: `TitleRow`, `FooterBar`, `Section`, `GroupBox` and `Panel`.

pub(crate) mod footer;
pub(crate) mod group_box;
#[cfg(feature = "suite")]
mod sample;
pub(crate) mod section;
pub(crate) mod stack;
pub(crate) mod title_row;
mod words;

// Panel.
pub(crate) mod panel;

pub use footer::{DialogButtonLook, DialogRole, DropAction, FooterAction, FooterBar, FooterButton};
pub use group_box::GroupBox;
pub use section::Section;
#[doc(hidden)]
pub use title_row::MenuRows;
pub use title_row::{HeaderAction, HeaderCommand, HeaderStrength, TitleRow};

pub use panel::{Panel, PanelOutput};

// Reorderable sections.
mod layout;
pub(crate) mod reorderable;

pub use layout::{SectionEvent, SectionKey, SectionLayout};
pub use reorderable::{ReorderableSections, SectionButton, SectionSpec};
