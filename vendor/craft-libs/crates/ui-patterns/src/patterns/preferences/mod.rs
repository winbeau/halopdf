//! The preferences model: the rows the host builds each frame, the trait the host implements, the search and the
//! settings document that adapts an app's settings struct to them.
//!
//! - [`PageSpec`], [`GroupSpec`], [`RowSpec`], [`RowKind`], [`PrefValue`]: the row model the host builds each frame
//!   from its settings and its draft. The library keeps no copy of the values.
//! - [`PreferencesModel`]: what the app implements: pages, edits, reset, custom rows and nested dialogs.
//!   [`PreferencesDraft`] adds the draft's apply, cancel and differs for a window with OK, Cancel and Apply.
//! - [`PreferencesPage`]: the search, page list and shown page, applying each edit to the model at once.
//! - [`PreferencesWindow`]: the page in a modal window with OK, Cancel and Apply over a [`PreferencesDraft`].
//! - [`PreferencesWords`]: every caption of the window.
//! - [`PathSetting`]: a path setting for a custom row or page, typed or picked through the host's file service.
//! - [`SettingsDocument`]: a [`PreferencesModel`] built from the app's settings struct, one row per setting by type,
//!   labels from the key, with [`SettingRule`]s and the [`StandardPage`]s.
//! - [`matches`](fn@matches), [`list_pages`], [`row_shown`], [`shown_position`]: the search rule on the shared matcher,
//!   public so hosts and tests share it.

mod words;

// The model, the trait, the search and the settings document.
mod document;
mod model;
mod search;

pub(in crate) use document::CustomSettings; /*G0*/
pub(in crate) use document::PageInfo; /*G0*/
pub(in crate) use document::RuleKind; /*G0*/
pub(in crate) use document::SettingRule; /*G0*/
pub(in crate) use document::SettingsDocument; /*G0*/
pub(in crate) use document::SettingsDraft; /*G0*/
pub(in crate) use document::StandardPage; /*G0*/
pub(in crate) use document::setting_label; /*G0*/
pub(in crate) use model::Closed; /*G1*/
pub use model::GroupSpec; /*G1*/
pub use model::PageSpec; /*G1*/
pub use model::PrefValue; /*G1*/
pub use model::PreferencesDraft; /*G1*/
pub use model::PreferencesModel; /*G1*/
pub(in crate) use model::PreferencesOutput; /*G1*/
pub use model::RowKind; /*G1*/
pub use model::RowSpec; /*G1*/
pub(in crate) use search::Listed; /*G2*/
pub(in crate) use search::list_pages; /*G2*/
pub(in crate) use search::matches; /*G2*/
pub(in crate) use search::row_matches; /*G2*/
pub(in crate) use search::row_shown; /*G2*/
pub(in crate) use search::shown_position; /*G2*/
pub use words::PreferencesWords; /*G3*/
pub(in crate) use words::SettingsDocumentWords; /*G3*/

// The page, the window around it and their rows.
mod categories;
pub(crate) mod page;
pub(crate) mod path_setting;
mod rows;
pub(crate) mod window;

pub use page::PreferencesLayout; /*G4*/
pub use page::PreferencesPage; /*G4*/
pub(in crate) use page::PreferencesPageOutput; /*G4*/

pub(in crate) use path_setting::PathSetting; /*G5*/
pub(in crate) use path_setting::PathSettingOutput; /*G5*/

pub(in crate) use window::DEFAULT_SIZE; /*G6*/
pub(in crate) use window::MIN_SIZE; /*G6*/
pub use window::PreferencesMode; /*G6*/
pub use window::PreferencesState; /*G6*/
pub use window::PreferencesWindow; /*G6*/
