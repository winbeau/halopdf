//! Form-dialog patterns on `Dialog` and `Field`: `FormDialog`, `ParamDialog` (a command form is `ParamDialog::command`) and the option, sizing and export dialogs.

mod words;

mod fields;
mod param;
pub(crate) mod rows;

pub use fields::DialogFields; /*G21*/
pub use fields::FieldValue; /*G21*/
pub(in crate) use param::CustomContext; /*G22*/
pub(in crate) use param::CustomRow; /*G22*/
pub(in crate) use param::Enable; /*G22*/
pub use param::NumberUnit; /*G22*/
pub use param::Param; /*G22*/
pub use param::ParamKind; /*G22*/
pub(in crate) use param::encode; /*G22*/
pub(in crate) use param::open_fields; /*G22*/
pub use param::set_color_field; /*G22*/
pub use rows::ParamRows; /*G23*/
pub(in crate) use rows::ParamRowsOutput; /*G23*/
pub(in crate) use words::ParamWords;

pub(crate) mod dialog;
pub(crate) mod form;
mod host_requests;
pub(crate) mod path_row;
pub(crate) mod preview;

pub(in crate) use dialog::BelowRows; /*G24*/
pub(in crate) use dialog::BesideRows; /*G24*/
pub use dialog::DialogLayout; /*G24*/
pub use dialog::HostedParamDialog; /*G24*/
pub use dialog::ParamDialog; /*G24*/
pub(in crate) use dialog::ParamDialogOutput; /*G24*/
pub(in crate) use dialog::ParamDialogWords; /*G24*/
pub use dialog::ParamLayout; /*G24*/
pub use dialog::ParamResult; /*G24*/
pub use dialog::ParamTab; /*G24*/
pub use dialog::ResetFooter; /*G24*/
pub(in crate) use dialog::ResetPick; /*G24*/
pub use dialog::SharedOverlay; /*G24*/
pub use dialog::SharedRows; /*G24*/
pub use dialog::set_param_field; /*G24*/
pub use form::FormButtons; /*G25*/
pub(in crate) use form::FormCx; /*G25*/
pub use form::FormDialog; /*G25*/
pub(in crate) use form::FormDialogWords; /*G25*/
pub(in crate) use form::FormOutput; /*G25*/
pub use host_requests::HostRequests; /*G26*/
pub(in crate) use host_requests::PreviewRequest; /*G26*/
pub(in crate) use path_row::PathRow; /*G27*/
pub(in crate) use path_row::PathRowOutput; /*G27*/
pub(in crate) use path_row::PathRowWords; /*G27*/
pub use preview::PagerStep; /*G28*/
pub use preview::PagerUnit; /*G28*/
pub(in crate) use preview::PaneOverlay; /*G28*/
pub use preview::PanePager; /*G28*/
pub(in crate) use preview::PreviewOutput; /*G28*/
pub use preview::PreviewPane; /*G28*/
pub(in crate) use preview::PreviewPaneStyle; /*G28*/
pub use preview::PreviewState; /*G28*/
pub use preview::PreviewView; /*G28*/
pub(in crate) use preview::PreviewWords; /*G28*/
pub use preview::PreviewZoom; /*G28*/
pub(in crate) use preview::PreviewZoomOutput; /*G28*/

mod size_model;

pub(in crate) use size_model::LinkedSize; /*G29*/
pub(in crate) use size_model::MAX_DOCUMENT_SIDE; /*G29*/
pub(in crate) use size_model::SizeError; /*G29*/
pub(in crate) use size_model::resize_from_scale; /*G29*/
pub(in crate) use size_model::resize_from_side; /*G29*/

pub(crate) mod list_manager;
pub(crate) mod password;
pub(crate) mod report;

pub use list_manager::ActionEnabled; /*G30*/
pub use list_manager::ListManager; /*G30*/
pub use list_manager::ListManagerAction; /*G30*/
pub use list_manager::ListManagerChoice; /*G30*/
pub use list_manager::ListManagerEntry; /*G30*/
pub(in crate) use list_manager::ListManagerOutput; /*G30*/
pub use list_manager::ListManagerWords; /*G30*/
pub(in crate) use password::PasswordAnswer; /*G31*/
pub use password::PasswordDialog; /*G31*/
pub use password::PasswordFields; /*G31*/
pub(in crate) use password::PasswordFieldsOutput; /*G31*/
pub(in crate) use password::PasswordFiles; /*G31*/
pub(in crate) use password::PasswordOutput; /*G31*/
pub use password::PasswordPurpose; /*G31*/
pub(in crate) use password::PasswordStrength; /*G31*/
pub(in crate) use password::PasswordWords; /*G31*/
pub use password::Secret; /*G31*/
pub(in crate) use report::HostedReport; /*G32*/
pub(in crate) use report::ReportDialog; /*G32*/
pub(in crate) use report::ReportNote; /*G32*/
pub(in crate) use report::ReportOutput; /*G32*/
pub(in crate) use report::ReportWords; /*G32*/

pub(crate) mod file_list;

pub use file_list::FileList; /*G33*/
pub(in crate) use file_list::FileListMode; /*G33*/
pub use file_list::FileListPicker; /*G33*/
pub(in crate) use file_list::FileListPickerOutput; /*G33*/
pub(in crate) use file_list::FileListWords; /*G33*/

pub(crate) mod sizing;

pub(in crate) use sizing::CanvasExtension; /*G34*/
pub(in crate) use sizing::CanvasSize; /*G34*/
pub(in crate) use sizing::CanvasSizeOutput; /*G34*/
pub(in crate) use sizing::CanvasSizeResult; /*G34*/
pub(in crate) use sizing::CanvasSizeValues; /*G34*/
pub(in crate) use sizing::HostedCanvasSize; /*G34*/
pub(in crate) use sizing::HostedImageSize; /*G34*/
pub(in crate) use sizing::ImageSize; /*G34*/
pub(in crate) use sizing::ImageSizeOutput; /*G34*/
pub(in crate) use sizing::ImageSizeResult; /*G34*/
pub(in crate) use sizing::ImageSizeValues; /*G34*/
pub(in crate) use sizing::Resample; /*G34*/
pub(in crate) use sizing::SizingOutput; /*G34*/
pub(in crate) use sizing::SizingWords; /*G34*/

pub(crate) mod new_document;

pub(in crate) use new_document::BACKGROUND_COLOR_KEY; /*G35*/
pub(in crate) use new_document::BackgroundContents; /*G35*/
pub(in crate) use new_document::BitDepth; /*G35*/
pub(in crate) use new_document::ColorMode; /*G35*/
pub(in crate) use new_document::ColorProfiles; /*G35*/
pub(in crate) use new_document::DocumentOptions; /*G35*/
pub(in crate) use new_document::DocumentPreset; /*G35*/
pub(in crate) use new_document::HostedNewDocument; /*G35*/
pub(in crate) use new_document::NewDocumentDialog; /*G35*/
pub(in crate) use new_document::NewDocumentOutput; /*G35*/
pub(in crate) use new_document::NewDocumentPresetWords; /*G35*/
pub(in crate) use new_document::NewDocumentResult; /*G35*/
pub(in crate) use new_document::NewDocumentWords; /*G35*/
pub(in crate) use new_document::Orientation; /*G35*/
pub(in crate) use new_document::PIXEL_ASPECTS; /*G35*/
pub(in crate) use new_document::PresetCategory; /*G35*/
pub(in crate) use new_document::SQUARE_PIXELS; /*G35*/

pub(crate) mod about;

pub use about::AboutAppTab; /*G36*/
pub use about::AboutDialog; /*G36*/
pub use about::AboutImage; /*G36*/
pub use about::AboutInfo; /*G36*/
pub use about::AboutLayout; /*G36*/
pub use about::AboutLink; /*G36*/
pub(in crate) use about::AboutOutput; /*G36*/
pub use about::AboutTab; /*G36*/
pub(in crate) use about::AboutWords; /*G36*/
pub(in crate) use about::CommitShare; /*G36*/
pub use about::Contributor; /*G36*/
pub(in crate) use about::ContributorSort; /*G36*/
pub use about::Credits; /*G36*/
pub use about::HostedAbout; /*G36*/
pub use about::ModelCredit; /*G36*/
pub(in crate) use about::NameMode; /*G36*/

mod color_choice;
pub(crate) mod guides;
pub(crate) mod properties;

pub(in crate) use guides::GUIDE_LAYOUT_COLOR_KEY; /*G37*/
pub(in crate) use guides::GuideDialogWords; /*G37*/
pub(in crate) use guides::GuideGroup; /*G37*/
pub(in crate) use guides::GuideLayoutDialog; /*G37*/
pub(in crate) use guides::GuideLayoutError; /*G37*/
pub(in crate) use guides::GuideLayoutOptions; /*G37*/
pub(in crate) use guides::GuideLayoutOutput; /*G37*/
pub(in crate) use guides::GuideLayoutPreset; /*G37*/
pub(in crate) use guides::GuideLayoutResult; /*G37*/
pub(in crate) use guides::GuideLayoutValues; /*G37*/
pub(in crate) use guides::GuideLength; /*G37*/
pub(in crate) use guides::GuideRect; /*G37*/
pub(in crate) use guides::GuideTarget; /*G37*/
pub(in crate) use guides::GuideUnits; /*G37*/
pub(in crate) use guides::HostedGuideLayoutDialog; /*G37*/
pub(in crate) use guides::HostedNewGuideDialog; /*G37*/
pub(in crate) use guides::NEW_GUIDE_COLOR_KEY; /*G37*/
pub(in crate) use guides::NewGuideDialog; /*G37*/
pub(in crate) use guides::NewGuideOutput; /*G37*/
pub(in crate) use guides::NewGuideValues; /*G37*/
pub use properties::PropertiesDialog; /*G38*/
pub(in crate) use properties::PropertiesOutput; /*G38*/
pub use properties::PropertiesTab; /*G38*/
pub use properties::PropertyRow; /*G38*/

// canvas-navigator-a
pub(crate) mod navigator_options;

pub(in crate) use navigator_options::NAVIGATOR_PROXY_COLOR_KEY; /*G39*/
pub(in crate) use navigator_options::NavigatorOptionsDialog; /*G39*/
pub(in crate) use navigator_options::NavigatorOptionsDialogOutput; /*G39*/
pub(in crate) use navigator_options::NavigatorOptionsWords; /*G39*/
// End of canvas-navigator-a.

pub(crate) mod export;

pub(in crate) use export::DdsCompression; /*G40*/
pub(in crate) use export::DdsOptions; /*G40*/
pub(in crate) use export::ExportAsDialog; /*G40*/
pub(in crate) use export::ExportAsOutput; /*G40*/
pub(in crate) use export::ExportAsResult; /*G40*/
pub(in crate) use export::ExportFormat; /*G40*/
pub(in crate) use export::ExportFormatDefaults; /*G40*/
pub(in crate) use export::ExportMetadata; /*G40*/
pub(in crate) use export::ExportOptions; /*G40*/
pub(in crate) use export::ExportOptionsKind; /*G40*/
pub(in crate) use export::ExportOutput; /*G40*/
pub(in crate) use export::ExportPreview; /*G40*/
pub(in crate) use export::ExportProfile; /*G40*/
pub(in crate) use export::ExportSize; /*G40*/
pub(in crate) use export::ExportWords; /*G40*/
pub(in crate) use export::FormatOptions; /*G40*/
pub(in crate) use export::FormatOptionsDialog; /*G40*/
pub(in crate) use export::FormatOptionsOutput; /*G40*/
pub(in crate) use export::FormatOptionsWords; /*G40*/
pub(in crate) use export::HostedExportAs; /*G40*/
pub(in crate) use export::HostedFormatOptions; /*G40*/
pub(in crate) use export::JpegFormat; /*G40*/
pub(in crate) use export::JpegOptions; /*G40*/
pub(in crate) use export::JpegPreset; /*G40*/
pub(in crate) use export::OutputPathOutput; /*G40*/
pub(in crate) use export::OutputPathRow; /*G40*/
pub(in crate) use export::OutputPathWords; /*G40*/
pub(in crate) use export::ScaleRow; /*G40*/
pub(in crate) use export::ScaleSize; /*G40*/
pub(in crate) use export::SizeEstimate; /*G40*/
pub(in crate) use export::TargaOptions; /*G40*/
pub(in crate) use export::TiffCompression; /*G40*/
pub(in crate) use export::TiffOptions; /*G40*/
pub(in crate) use export::jpeg_quality_percent; /*G40*/

// Save PDF.
pub(crate) mod pdf_export;

pub(in crate) use pdf_export::PdfArtboards; /*G41*/
pub(in crate) use pdf_export::PdfExportDialog; /*G41*/
pub(in crate) use pdf_export::PdfExportOutput; /*G41*/
pub(in crate) use pdf_export::PdfExportResult; /*G41*/
pub(in crate) use pdf_export::PdfExportWords; /*G41*/
pub(in crate) use pdf_export::PdfPresetEvent; /*G41*/
pub(in crate) use pdf_export::PdfSection; /*G41*/
pub(in crate) use pdf_export::RangeError; /*G41*/

pub(crate) mod save_for_web;
pub(crate) mod watermark;

pub(in crate) use save_for_web::Animation; /*G42*/
pub(in crate) use save_for_web::ColorTable; /*G42*/
pub(in crate) use save_for_web::Dither; /*G42*/
pub(in crate) use save_for_web::HostedSaveForWeb; /*G42*/
pub(in crate) use save_for_web::MATTE_COLOR_KEY; /*G42*/
pub(in crate) use save_for_web::PALETTE_COLOR_KEY; /*G42*/
pub(in crate) use save_for_web::SAVE_PATH_KEY; /*G42*/
pub(in crate) use save_for_web::SaveForWebDialog; /*G42*/
pub(in crate) use save_for_web::SaveForWebOptions; /*G42*/
pub(in crate) use save_for_web::SaveForWebOutput; /*G42*/
pub(in crate) use save_for_web::SaveForWebResult; /*G42*/
pub(in crate) use save_for_web::SaveForWebWords; /*G42*/
pub(in crate) use save_for_web::WantedVariant; /*G42*/
pub(in crate) use save_for_web::WebFormat; /*G42*/
pub(in crate) use save_for_web::WebMetadata; /*G42*/
pub(in crate) use save_for_web::WebPane; /*G42*/
pub(in crate) use save_for_web::WebPictures; /*G42*/
pub(in crate) use save_for_web::WebPreset; /*G42*/
pub(in crate) use save_for_web::WebSlice; /*G42*/
pub(in crate) use save_for_web::WebSlices; /*G42*/
pub(in crate) use save_for_web::WebVariant; /*G42*/
pub(in crate) use save_for_web::WebView; /*G42*/
pub(in crate) use watermark::ROTATIONS; /*G43*/
pub(in crate) use watermark::WATERMARK_IMAGE_KEY; /*G43*/
pub(in crate) use watermark::Watermark; /*G43*/
pub(in crate) use watermark::WatermarkOutput; /*G43*/
pub(in crate) use watermark::WatermarkSettings; /*G43*/
pub(in crate) use watermark::WatermarkStyle; /*G43*/
pub(in crate) use watermark::WatermarkWords; /*G43*/
