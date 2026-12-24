//! `List` and its rows: `ListRow`, `FindingsList`, `EventList` and `UndoList`.

pub(crate) mod events;
pub(crate) mod findings;
mod predicate;
#[doc(hidden)]
pub mod row;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod toggle;
mod tree;
pub(crate) mod undo;
pub(crate) mod view;
#[cfg(feature = "suite")]
pub(crate) mod view_stories;
mod view_words;
mod words;

pub use findings::{Finding, Findings, FindingsList, FindingsSummary, Severity};
pub use predicate::{DropTest, RowTest, RowText};
pub(crate) use row::RowThumb;
pub use row::{
    CellStatus, HueTarget, ListRow, ListRowStyle, RowEvent, RowInk, RowStyleCx, ThumbAspect, ThumbPaint, ThumbSize, ThumbTarget, TrailingFace,
    TrailingPart, TreeLeaves,
};
pub use toggle::{ToggleCell, ToggleFace, ToggleState};
pub use tree::OpenSet;
pub use view::{DocumentRows, List};
pub use view_words::FindingsWords;
