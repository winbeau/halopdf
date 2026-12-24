//! Form-dialog patterns on `Dialog` and `Field`: `FormDialog`, `ParamDialog` (a command form is `ParamDialog::command`) and the option, sizing and export dialogs.

mod words;

mod fields;
mod param;
pub(crate) mod rows;

pub(in crate) use fields::DialogFields; /*G21*/
pub(in crate) use fields::FieldValue; /*G21*/
 /*G22*/
 /*G22*/
pub(in crate) use param::Enable; /*G22*/
pub(in crate) use param::NumberUnit; /*G22*/
pub(in crate) use param::Param; /*G22*/
pub(in crate) use param::ParamKind; /*G22*/
pub(in crate) use param::encode; /*G22*/
pub(in crate) use param::open_fields; /*G22*/
pub(in crate) use param::set_color_field; /*G22*/
pub(in crate) use rows::ParamRows; /*G23*/
pub(in crate) use rows::ParamRowsOutput; /*G23*/

pub(crate) mod dialog;
pub(crate) mod form;
mod host_requests;
pub(crate) mod path_row;
pub(crate) mod preview;

 /*G24*/
 /*G24*/
pub(in crate) use dialog::DialogLayout; /*G24*/
pub(in crate) use dialog::HostedParamDialog; /*G24*/
pub(in crate) use dialog::ParamDialog; /*G24*/
 /*G24*/
 /*G24*/
pub(in crate) use dialog::ParamLayout; /*G24*/
pub(in crate) use dialog::ParamResult; /*G24*/
pub(in crate) use dialog::ParamTab; /*G24*/
pub(in crate) use dialog::ResetFooter; /*G24*/
 /*G24*/
pub(in crate) use dialog::SharedOverlay; /*G24*/
pub(in crate) use dialog::SharedRows; /*G24*/
pub(in crate) use dialog::set_param_field; /*G24*/
 /*G25*/
 /*G25*/
pub(in crate) use form::FormDialog; /*G25*/
 /*G25*/
 /*G25*/
pub(in crate) use host_requests::HostRequests; /*G26*/
 /*G26*/
 /*G27*/
 /*G27*/
 /*G27*/
pub(in crate) use preview::PagerStep; /*G28*/
pub(in crate) use preview::PagerUnit; /*G28*/
 /*G28*/
pub(in crate) use preview::PanePager; /*G28*/
 /*G28*/
pub(in crate) use preview::PreviewPane; /*G28*/
 /*G28*/
pub(in crate) use preview::PreviewState; /*G28*/
 /*G28*/
 /*G28*/
pub(in crate) use preview::PreviewZoom; /*G28*/
 /*G28*/

mod size_model;

 /*G29*/
 /*G29*/
 /*G29*/
 /*G29*/
 /*G29*/

pub(crate) mod list_manager;
pub(crate) mod password;
pub(crate) mod report;

 /*G30*/
pub(in crate) use list_manager::ListManager; /*G30*/
pub(in crate) use list_manager::ListManagerAction; /*G30*/
pub(in crate) use list_manager::ListManagerChoice; /*G30*/
pub(in crate) use list_manager::ListManagerEntry; /*G30*/
 /*G30*/
pub use list_manager::ListManagerWords; /*G30*/
 /*G31*/
pub(in crate) use password::PasswordDialog; /*G31*/
pub(in crate) use password::PasswordFields; /*G31*/
 /*G31*/
 /*G31*/
 /*G31*/
pub(in crate) use password::PasswordPurpose; /*G31*/
 /*G31*/
 /*G31*/
pub(in crate) use password::Secret; /*G31*/
 /*G32*/
pub(in crate) use report::ReportDialog; /*G32*/
 /*G32*/
 /*G32*/
 /*G32*/

pub(crate) mod file_list;

pub(in crate) use file_list::FileList; /*G33*/
 /*G33*/
 /*G33*/
 /*G33*/
 /*G33*/

pub(crate) mod sizing;

 /*G34*/
pub(in crate) use sizing::CanvasSize; /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
pub(in crate) use sizing::ImageSize; /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/
 /*G34*/

pub(crate) mod new_document;

 /*G35*/
 /*G35*/
pub(in crate) use new_document::BitDepth; /*G35*/
pub(in crate) use new_document::ColorMode; /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/
pub(in crate) use new_document::Orientation; /*G35*/
 /*G35*/
 /*G35*/
 /*G35*/

pub(crate) mod about;

 /*G36*/
pub(in crate) use about::AboutDialog; /*G36*/
pub(in crate) use about::AboutImage; /*G36*/
pub(in crate) use about::AboutInfo; /*G36*/
 /*G36*/
pub(in crate) use about::AboutLink; /*G36*/
 /*G36*/
pub(in crate) use about::AboutTab; /*G36*/
 /*G36*/
 /*G36*/
pub(in crate) use about::Contributor; /*G36*/
 /*G36*/
pub(in crate) use about::Credits; /*G36*/
pub(in crate) use about::HostedAbout; /*G36*/
pub(in crate) use about::ModelCredit; /*G36*/
 /*G36*/

mod color_choice;
pub(crate) mod guides;
pub(crate) mod properties;

 /*G37*/
 /*G37*/
 /*G37*/
pub(in crate) use guides::GuideLayoutDialog; /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
 /*G37*/
pub(in crate) use guides::NewGuideDialog; /*G37*/
 /*G37*/
 /*G37*/
pub(in crate) use properties::PropertiesDialog; /*G38*/
 /*G38*/
pub(in crate) use properties::PropertiesTab; /*G38*/
pub(in crate) use properties::PropertyRow; /*G38*/

// canvas-navigator-a
pub(crate) mod navigator_options;

 /*G39*/
pub(in crate) use navigator_options::NavigatorOptionsDialog; /*G39*/
 /*G39*/
 /*G39*/
// End of canvas-navigator-a.

pub(crate) mod export;

pub(in crate) use export::DdsCompression; /*G40*/
pub(in crate) use export::DdsOptions; /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
pub(in crate) use export::FormatOptionsDialog; /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
pub(in crate) use export::JpegFormat; /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
 /*G40*/
pub(in crate) use export::TiffCompression; /*G40*/
 /*G40*/
 /*G40*/

// Save PDF.
pub(crate) mod pdf_export;

 /*G41*/
 /*G41*/
 /*G41*/
 /*G41*/
 /*G41*/
 /*G41*/
 /*G41*/
 /*G41*/

pub(crate) mod save_for_web;
pub(crate) mod watermark;

pub(in crate) use save_for_web::Animation; /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G42*/
 /*G43*/
 /*G43*/
pub(in crate) use watermark::Watermark; /*G43*/
 /*G43*/
 /*G43*/
 /*G43*/
 /*G43*/
