//! The page widgets, on halopdf-ui (feature `ui`). Every one reads the document through a small trait or plain values
//! the app passes, and reports what the user did; none owns pages.
//!
//! - `view`: [`PageView`] over the app's [`PageSource`]; overlays draw on its [`PlacedPage`]s.
//! - `thumbnails`: [`PageThumbnails`], the Pages panel and slide strip.
//! - `access`: the AccessKit description of the text on the pages.
//! - `range`: [`PageRangeField`] and [`PageRangeOptions`].
//! - `text_selection`: [`TextSelectTool`], a canvas tool over the app's [`PageTexts`].
//! - `preview`: [`PagePreview`].
//! - `column_bar`: [`ColumnBar`].
//! - `sync_views`: [`SyncedViews`].

pub mod access;
pub mod column_bar;
#[cfg(feature = "screen-testing")]
pub mod fixtures;
pub mod preview;
pub mod range;
pub mod sync_views;
pub mod text_selection;
pub mod thumbnails;
pub mod view;

pub use access::{AccessBuilder, AccessDescriber, AccessPosition, BlockRole};
pub use column_bar::ColumnBar;
pub use preview::PagePreview;
pub use range::{PageRangeChoices, PageRangeField, PageRangeOptions};
pub use sync_views::{Lead, SyncedViews, SyncedViewsState};
pub use text_selection::{
    MarkArea, MarkKind, PageTextSource, PageTexts, TextMark, TextMarks, TextSelectState, TextSelectTool, TextSelection, TextSpan,
};
pub use thumbnails::{
    ORGANIZE_ZOOM, PageThumbnails, THUMBNAIL_ZOOM, ThumbnailArrangement, ThumbnailEvent, ThumbnailMarks, ThumbnailSection, moved_page,
};
pub use view::{
    GoTo, GoToPlace, PageBody, PageInsets, PageRegion, PageRevision, PageSnap, PageSource, PageView, PageViewOutput, PageViewState, PageViewWords,
    PlacedPage,
};
