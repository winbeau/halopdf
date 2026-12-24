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

pub use footer::DialogButtonLook; /*G0*/
pub use footer::DialogRole; /*G0*/
pub(in crate) use footer::DropAction; /*G0*/
pub(in crate) use footer::DropActionOutput; /*G0*/
pub(in crate) use footer::DropActionStyle; /*G0*/
pub use footer::FooterAction; /*G0*/
pub use footer::FooterBar; /*G0*/
pub use footer::FooterButton; /*G0*/
pub(in crate) use footer::FooterDrop; /*G0*/
pub(in crate) use footer::FooterOutput; /*G0*/
pub use group_box::GroupBox; /*G1*/
pub(in crate) use group_box::GroupBoxStyle; /*G1*/
pub use section::Section; /*G2*/
pub(in crate) use section::SectionOutput; /*G2*/
pub(in crate) use section::SectionStyle; /*G2*/
pub(in crate) use stack::SectionStack; /*G3*/
pub(in crate) use stack::SectionStackOutput; /*G3*/
pub(in crate) use stack::SectionStackStyle; /*G3*/
pub(in crate) use stack::StackRows; /*G3*/
pub(in crate) use stack::StackSlot; /*G3*/
#[doc(hidden)]
pub use title_row::MenuRows;
pub use title_row::HeaderAction; /*G4*/
pub use title_row::HeaderCommand; /*G4*/
pub use title_row::HeaderStrength; /*G4*/
pub(in crate) use title_row::TitleOutput; /*G4*/
pub use title_row::TitleRow; /*G4*/
pub(in crate) use title_row::TitleRowStyle; /*G4*/
pub(in crate) use words::SectionWords;

pub use panel::Panel; /*G5*/
pub use panel::PanelOutput; /*G5*/
pub(in crate) use panel::PanelStyle; /*G5*/

// Reorderable sections.
mod layout;
pub(crate) mod reorderable;

pub use layout::SectionEvent; /*G6*/
pub use layout::SectionKey; /*G6*/
pub use layout::SectionLayout; /*G6*/
pub(in crate) use layout::SectionState; /*G6*/
pub use reorderable::ReorderableSections; /*G7*/
pub(in crate) use reorderable::ReorderableSectionsOutput; /*G7*/
pub use reorderable::SectionButton; /*G7*/
pub(in crate) use reorderable::SectionCommands; /*G7*/
pub use reorderable::SectionSpec; /*G7*/
pub(in crate) use words::ReorderableWords;
