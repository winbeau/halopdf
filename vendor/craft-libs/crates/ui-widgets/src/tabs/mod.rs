//! `TabStrip`, `Tab` and `DocumentTabs`.

mod words;

// Tab and the strip rules.
mod rules;
pub(crate) mod tab;

pub(in crate) use rules::CloseSide; /*G0*/
pub use rules::DocumentTabLook; /*G0*/
pub use rules::FitMode; /*G0*/
pub(in crate) use rules::OverflowMenu; /*G0*/
pub(in crate) use rules::OverflowPlace; /*G0*/
pub use rules::TabKind; /*G0*/
pub(in crate) use rules::close_side; /*G0*/
pub use tab::Tab; /*G1*/
pub(in crate) use tab::TabOutput; /*G1*/
pub(in crate) use tab::TabPartEvent; /*G1*/
pub use tab::TabRole; /*G1*/
pub(in crate) use tab::TabStyle; /*G1*/
pub(in crate) use words::TabWords;

// The strip and the document tabs.
pub(crate) mod document;
pub(crate) mod strip;

pub use document::DocumentTab; /*G2*/
pub use document::DocumentTabs; /*G2*/
pub use document::DocumentTabsEvent; /*G2*/
pub(in crate) use document::DocumentTabsOutput; /*G2*/
pub use strip::StripEnd; /*G3*/
pub(in crate) use strip::StripLayout; /*G3*/
pub(in crate) use strip::TabRoles; /*G3*/
pub use strip::TabStrip; /*G3*/
pub use strip::TabStripOutput; /*G3*/
pub(in crate) use strip::TabStripStyle; /*G3*/
pub use strip::TornOff; /*G3*/
pub(in crate) use words::StripWords;
