//! `TabStrip`, `Tab` and `DocumentTabs`.

mod words;

// Tab and the strip rules.
mod rules;
pub(crate) mod tab;

pub use rules::{DocumentTabLook, FitMode, TabKind};
pub use tab::{Tab, TabPartEvent, TabRole};

// The strip and the document tabs.
pub(crate) mod document;
pub(crate) mod strip;

pub use document::{DocumentTab, DocumentTabs, DocumentTabsEvent};
pub use strip::{StripEnd, TabStrip, TabStripOutput, TornOff};
