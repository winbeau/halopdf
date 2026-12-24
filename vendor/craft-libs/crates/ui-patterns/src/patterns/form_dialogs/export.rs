//! The export dialogs of the form-dialogs family: Export As, the format options asked after the file name is chosen,
//! and the output path row. The dialogs take plain format descriptions and settings from the app and give settings and
//! a path back; encoding stays in the app.
//!
//! [`export_file_name`] is the pure file-name rule the export dialogs share.

pub(crate) mod path_row;

#[cfg(feature = "suite")]
pub(crate) mod stories;
