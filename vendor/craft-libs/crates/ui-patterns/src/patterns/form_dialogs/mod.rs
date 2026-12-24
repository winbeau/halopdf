//! Form-dialog patterns on `Dialog` and `Field`: `FormDialog`, `ParamDialog` (a command form is `ParamDialog::command`) and the option, sizing and export dialogs.

mod words;

mod fields;
mod param;
pub(crate) mod rows;

pub use fields::DialogFields; /*G7*/
pub use fields::FieldValue; /*G7*/
pub use param::NumberUnit; /*G8*/
pub use param::Param; /*G8*/
pub use param::ParamKind; /*G8*/
pub use param::set_color_field; /*G8*/
pub use rows::ParamRows; /*G9*/
pub use rows::ParamRowsOutput; /*G9*/

pub(crate) mod dialog;
pub(crate) mod form;
mod host_requests;
pub(crate) mod path_row;
pub(crate) mod preview;

pub use dialog::DialogLayout; /*G10*/
pub use dialog::HostedParamDialog; /*G10*/
pub use dialog::ParamDialog; /*G10*/
pub use dialog::ParamLayout; /*G10*/
pub use dialog::ParamResult; /*G10*/
pub use dialog::ParamTab; /*G10*/
pub use dialog::ResetFooter; /*G10*/
pub use dialog::SharedOverlay; /*G10*/
pub use dialog::SharedRows; /*G10*/
pub use dialog::set_param_field; /*G10*/
pub(in crate) use form::FormButtons; /*G11*/
pub use form::FormDialog; /*G11*/
pub use host_requests::HostRequests;
pub use preview::PagerStep; /*G12*/
pub use preview::PagerUnit; /*G12*/
pub use preview::PanePager; /*G12*/
pub(in crate) use preview::PreviewPane; /*G12*/
pub use preview::PreviewState; /*G12*/
pub(in crate) use preview::PreviewView; /*G12*/
pub(in crate) use preview::PreviewZoom; /*G12*/

pub(crate) mod list_manager;
pub(crate) mod password;

pub(in crate) use list_manager::ActionEnabled; /*G13*/
pub use list_manager::ListManager; /*G13*/
pub use list_manager::ListManagerAction; /*G13*/
pub use list_manager::ListManagerChoice; /*G13*/
pub use list_manager::ListManagerEntry; /*G13*/
pub use list_manager::ListManagerWords; /*G13*/
pub use password::PasswordDialog; /*G14*/
pub use password::PasswordFields; /*G14*/
pub use password::PasswordPurpose; /*G14*/
pub use password::Secret; /*G14*/

pub(crate) mod file_list;

pub(in crate) use file_list::FileList; /*G15*/
pub(in crate) use file_list::FileListPicker; /*G15*/

pub(crate) mod about;

pub(in crate) use about::AboutAppTab; /*G16*/
pub(in crate) use about::AboutDialog; /*G16*/
pub use about::AboutImage; /*G16*/
pub use about::AboutInfo; /*G16*/
pub(in crate) use about::AboutLayout; /*G16*/
pub use about::AboutLink; /*G16*/
pub use about::AboutTab; /*G16*/
pub use about::Contributor; /*G16*/
pub use about::Credits; /*G16*/
pub use about::HostedAbout; /*G16*/
pub use about::ModelCredit; /*G16*/

pub(crate) mod properties;

pub use properties::PropertiesDialog; /*G17*/
pub use properties::PropertiesTab; /*G17*/
pub use properties::PropertyRow; /*G17*/

// canvas-navigator-a

// End of canvas-navigator-a.

// Save PDF.

pub(crate) mod watermark;
