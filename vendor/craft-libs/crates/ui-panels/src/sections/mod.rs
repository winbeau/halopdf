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

 /*G0*/
pub use footer::DialogRole; /*G0*/
pub(in crate) use footer::DropAction; /*G0*/
 /*G0*/
 /*G0*/
pub use footer::FooterAction; /*G0*/
pub use footer::FooterBar; /*G0*/
pub use footer::FooterButton; /*G0*/
 /*G0*/
 /*G0*/
pub use group_box::GroupBox; /*G1*/
 /*G1*/
pub use section::Section; /*G2*/
 /*G2*/
 /*G2*/
 /*G3*/
 /*G3*/
 /*G3*/
 /*G3*/
 /*G3*/
#[doc(hidden)]
pub use title_row::MenuRows;
pub use title_row::HeaderAction; /*G4*/
pub(in crate) use title_row::HeaderCommand; /*G4*/
pub use title_row::HeaderStrength; /*G4*/
 /*G4*/
pub use title_row::TitleRow; /*G4*/
 /*G4*/

pub use panel::Panel; /*G5*/
pub use panel::PanelOutput; /*G5*/
 /*G5*/

// Reorderable sections.
mod layout;
pub(crate) mod reorderable;

 /*G6*/
 /*G6*/
 /*G6*/
 /*G6*/
 /*G7*/
 /*G7*/
 /*G7*/
 /*G7*/
 /*G7*/
