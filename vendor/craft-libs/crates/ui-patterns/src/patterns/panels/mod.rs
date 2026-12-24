//! Panel and overlay patterns: `Panel`, `Inspector`, `HistoryPanel`, `ModifierKeysPanel`, `CommandPalette` (a centred
//! box, or in place under a search box through `PaletteFace::InPlace`) and `Tour`.

mod words;

// Inspector.
pub(crate) mod inspector;

pub use inspector::Inspector;

// History and modifier keys.
pub(crate) mod history;
pub(crate) mod modifier_keys;

pub(in crate) use history::HistoryEvent; /*G9*/
pub(in crate) use history::HistoryFooter; /*G9*/
pub(in crate) use history::HistoryKey; /*G9*/
pub(in crate) use history::HistoryPanel; /*G9*/
pub(in crate) use history::HistoryPanelOutput; /*G9*/
pub(in crate) use history::HistoryRow; /*G9*/
pub(in crate) use modifier_keys::ModifierKeysPanel;

// CommandPalette and Tour.
pub(crate) mod palette;
pub(crate) mod tour;

pub use palette::CommandPalette; /*G10*/
pub use palette::PaletteFace; /*G10*/
pub(in crate) use palette::PaletteOutput; /*G10*/
pub(in crate) use tour::Tour; /*G11*/
pub(in crate) use tour::TourEvent; /*G11*/
pub(in crate) use tour::TourOutput; /*G11*/
pub(in crate) use tour::TourStep; /*G11*/
pub(in crate) use words::PanelWords;
