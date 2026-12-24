//! `TabStrip`, `Tab` and `DocumentTabs`.

mod words;

// Tab and the strip rules.
mod rules;
pub(crate) mod tab;

 /*G0*/
pub(in crate) use rules::DocumentTabLook; /*G0*/
 /*G0*/
 /*G0*/
 /*G0*/
pub use rules::TabKind; /*G0*/
 /*G0*/
pub use tab::Tab; /*G1*/
 /*G1*/
pub(in crate) use tab::TabPartEvent; /*G1*/
pub(in crate) use tab::TabRole; /*G1*/
 /*G1*/

// The strip and the document tabs.
pub(crate) mod document;
pub(crate) mod strip;

 /*G2*/
 /*G2*/
 /*G2*/
 /*G2*/
pub(in crate) use strip::StripEnd; /*G3*/
 /*G3*/
 /*G3*/
pub use strip::TabStrip; /*G3*/
pub(in crate) use strip::TabStripOutput; /*G3*/
 /*G3*/
pub use strip::TornOff; /*G3*/
