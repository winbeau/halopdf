//! Panel and overlay patterns: `Panel`, `Inspector`, `HistoryPanel`, `ModifierKeysPanel`, `CommandPalette` (a centred
//! box, or in place under a search box through `PaletteFace::InPlace`) and `Tour`.

mod words;

// Inspector.
pub(crate) mod inspector;

pub(in crate) use inspector::Inspector;

// History and modifier keys.
pub(crate) mod history;
pub(crate) mod modifier_keys;

 /*G9*/
 /*G9*/
 /*G9*/
 /*G9*/
 /*G9*/
 /*G9*/

// CommandPalette and Tour.
pub(crate) mod palette;
pub(crate) mod tour;

pub(in crate) use palette::CommandPalette; /*G10*/
 /*G10*/
 /*G10*/
pub(in crate) use tour::Tour; /*G11*/
 /*G11*/
 /*G11*/
 /*G11*/
