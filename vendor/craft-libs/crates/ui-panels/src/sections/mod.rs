//! Sections and title rows: `TitleRow`, `FooterBar`, `Section`, `GroupBox` and `Panel`.

pub(crate) mod footer;
pub(crate) mod group_box;
#[cfg(feature = "suite")]
mod sample;
pub(crate) mod section;
pub(crate) mod title_row;
mod words;

// Panel.
pub(crate) mod panel;

pub(in crate) use footer::DialogButtonLook; /*G34*/
pub use footer::DialogRole; /*G34*/
pub use footer::DropAction; /*G34*/
pub use footer::FooterAction; /*G34*/
pub use footer::FooterBar; /*G34*/
pub use footer::FooterButton; /*G34*/
pub use group_box::GroupBox;
pub use section::Section;
#[doc(hidden)]
pub use title_row::MenuRows;
pub use title_row::HeaderAction; /*G35*/
pub use title_row::HeaderCommand; /*G35*/
pub use title_row::HeaderStrength; /*G35*/
pub use title_row::TitleRow; /*G35*/

pub use panel::Panel; /*G36*/
pub use panel::PanelOutput; /*G36*/

// Reorderable sections.
mod layout;
pub(crate) mod reorderable;

pub(in crate) use layout::SectionEvent; /*G37*/
pub(in crate) use layout::SectionKey; /*G37*/
pub(in crate) use layout::SectionLayout; /*G37*/
pub(in crate) use reorderable::ReorderableSections; /*G38*/
pub(in crate) use reorderable::SectionButton; /*G38*/
pub(in crate) use reorderable::SectionSpec; /*G38*/
