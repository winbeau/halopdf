//! `TabStrip`, `Tab` and `DocumentTabs`.

mod words;

// Tab and the strip rules.
mod rules;
pub(crate) mod tab;

pub use rules::DocumentTabLook; /*G45*/
pub use rules::FitMode; /*G45*/
pub use rules::TabKind; /*G45*/
pub use tab::Tab; /*G46*/
pub use tab::TabPartEvent; /*G46*/
pub use tab::TabRole; /*G46*/

// The strip and the document tabs.
pub(crate) mod document;
pub(crate) mod strip;

pub use document::DocumentTab; /*G47*/
pub use document::DocumentTabs; /*G47*/
pub use document::DocumentTabsEvent; /*G47*/
pub use strip::StripEnd; /*G48*/
pub use strip::TabStrip; /*G48*/
pub use strip::TabStripOutput; /*G48*/
pub use strip::TornOff; /*G48*/
