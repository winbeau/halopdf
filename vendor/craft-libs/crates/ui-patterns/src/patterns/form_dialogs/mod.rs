//! Form-dialog patterns on `Dialog` and `Field`: `FormDialog`, `ParamDialog` (a command form is `ParamDialog::command`) and the option, sizing and export dialogs.

mod words;

mod fields;
mod param;
pub(crate) mod rows;

pub use fields::{DialogFields, FieldValue};
pub use param::{NumberUnit, Param, ParamKind, set_color_field};
pub use rows::{ParamRows, ParamRowsOutput};

pub(crate) mod dialog;
pub(crate) mod form;
mod host_requests;
pub(crate) mod path_row;
pub(crate) mod preview;

pub use dialog::{
    DialogLayout, HostedParamDialog, ParamDialog, ParamLayout, ParamResult, ParamTab, ResetFooter, SharedOverlay, SharedRows, set_param_field,
};
pub use form::{FormButtons, FormDialog};
pub use host_requests::HostRequests;
pub use preview::{PagerStep, PagerUnit, PanePager, PreviewPane, PreviewState, PreviewView, PreviewZoom};

mod size_model;

pub(crate) mod list_manager;
pub(crate) mod password;
pub(crate) mod report;

pub use list_manager::{ActionEnabled, ListManager, ListManagerAction, ListManagerChoice, ListManagerEntry, ListManagerWords};
pub use password::{PasswordDialog, PasswordFields, PasswordPurpose, Secret};

pub(crate) mod file_list;

pub use file_list::{FileList, FileListPicker};

pub(crate) mod sizing;

pub use sizing::Resample;

pub(crate) mod new_document;

pub(crate) mod about;

pub use about::{AboutAppTab, AboutDialog, AboutImage, AboutInfo, AboutLayout, AboutLink, AboutTab, Contributor, Credits, HostedAbout, ModelCredit};

pub(crate) mod guides;
pub(crate) mod properties;

pub use properties::{PropertiesDialog, PropertiesTab, PropertyRow};

// canvas-navigator-a
pub(crate) mod navigator_options;

// End of canvas-navigator-a.

pub(crate) mod export;

// Save PDF.
pub(crate) mod pdf_export;

pub(crate) mod save_for_web;
pub(crate) mod watermark;
