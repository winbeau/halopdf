//! Pages of a document: where they sit on screen and which of them a range names. The document, its layout and its
//! rendering stay in the app.
//!
//! Core modules (no egui):
//! - [`layout`]: page rectangles for one page across, two-page spreads (with or without a cover page) or as many as
//!   fit, continuous or one row at a time; fit width, fit page and fit height; the view defaults a document opens with.
//! - [`range`]: page ranges typed as "1-3, 5", and Acrobat's From/To/Subset ranges.
//!
//! With `ui` (on halopdf-ui), [`ui`] has the widgets: the page view, the thumbnails, the page range field, the text
//! selection layer, the page preview, the column bar, synced views and the accessibility bridge.
//!
//! Lengths are PDF points (1/72 inch) throughout; screen lengths are egui points.
#![warn(missing_docs)]

pub mod layout;
#[cfg(test)]
pub(crate) mod layout_tests;
pub mod range;
#[cfg(test)]
pub(crate) mod range_tests;
#[cfg(feature = "ui")]
pub mod ui;

pub use layout::{
    Fit, LayoutOptions, PageDisplay, PageSpacing, PagedLayout, ViewDefaults, display_token, fit_scale, page_at, parse_display_token, place_pages,
    shown_row, spread_first,
};
pub use range::{PageRange, PageRangeError, PageScope, Subset, format_pages, parse_pages};

/// The stories and trials this crate registers.
#[cfg(feature = "screen-testing")]
pub mod testing {

    #[cfg(feature = "suite")]
    halopdf_ui::registry!();
}

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as halopdf_pages;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
