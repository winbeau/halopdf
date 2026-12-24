//! `SettingsNotices` (20.3): what the user is told when settings can't be saved or couldn't be read. The count of
//! failed saves and the messages are a value the app owns (`SettingsNoticeState`); the pattern shows the notices
//! that value calls for.

use crate::runtime::env::Label;

/// The outcome of one save attempt that did something.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum SaveResult {
    /// The save failed; the text is the cause.
    Failed(String),
    /// The save wrote the settings.
    Saved,
}

/// A message for the status bar, with its tone.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum SettingsStatus {
    /// A save failed; the text is the cause.
    SaveFailed(String),
    /// A save worked after failures.
    Saved,
    /// The unreadable file was kept at this path.
    MovedAside(String),
    /// The store will not save, for this reason.
    ReadOnly(String),
}

/// The settings messages of one app run, owned by the app.
///
/// - **Load** (`loaded`): settings that did not fit their type were reset, and a notice names them. A file that
///   did not parse was moved aside, and a read-only store says so, both in the status line.
/// - **Save** (`ticked`, with every save attempt that did something): the first failure puts a message in the
///   status line; the `SAVE_NOTICE_AFTER`th failure in a row adds the "can't be saved" notice; the next success
///   says "saved" and removes the notices.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct SettingsNoticeState {
    failures: u32,
    status: Option<SettingsStatus>,
    cant_save: Option<String>,
    reset: Vec<String>,
}

/// The notices a `SettingsNoticeState` calls for, newest problem first: an error notice when saving keeps failing
/// and a warning when stored settings were reset. Nothing shows when there are none. The notices cannot be
/// dismissed; they go when the problem does.
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct SettingsNotices {
    /// The app's name for the messages; "The app" without one.
    #[prop(into)]
    app: Label,
    cant_save: Option<String>,
    reset: Vec<String>,
}
