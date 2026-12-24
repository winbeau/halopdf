//! View > Guides > New Guide, Edit Selected Guides and New Guide Layout: [`NewGuideDialog`] and [`GuideLayoutDialog`]
//! on `FormDialog`, and their `DialogHost` forms.
//!
//! Positions and sizes are lengths: the fields open in the ruler unit ("0 cm") and take any unit Photoshop's fields
//! take ("50%", "2.5 cm", "1in", "12 pt", "3 pc", "100 px"); a bare number is in the ruler unit. Percent is of the
//! target's width for vertical guides, column widths and the left and right margins, and of its height for the rest.
//! [`GuideLayoutOptions::lines`] is the layout calculation, so the dialog's live preview and the app's command make
//! the same `canvas::Guide`s.

#[cfg(feature = "suite")]
pub(crate) mod stories;
#[cfg(feature = "suite")]
pub(crate) mod trials;
