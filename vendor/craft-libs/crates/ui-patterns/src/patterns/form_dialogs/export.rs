//! The export dialogs of the form-dialogs family: Export As, the format options asked after the file name is chosen,
//! and the output path row. The dialogs take plain format descriptions and settings from the app and give settings and
//! a path back; encoding stays in the app.
//!
//! [`export_file_name`] is the pure file-name rule the export dialogs share.

pub(crate) mod as_dialog;
pub(crate) mod options;
pub(crate) mod path_row;

#[cfg(feature = "suite")]
pub(crate) mod stories;


 /*G12*/
 /*G12*/
 /*G12*/
pub(in crate) use options::DdsCompression; /*G13*/
pub(in crate) use options::DdsOptions; /*G13*/
 /*G13*/
 /*G13*/
pub(in crate) use options::FormatOptionsDialog; /*G13*/
 /*G13*/
 /*G13*/
 /*G13*/
pub(in crate) use options::JpegFormat; /*G13*/
 /*G13*/
 /*G13*/
 /*G13*/
pub(in crate) use options::TiffCompression; /*G13*/
 /*G13*/
 /*G13*/
 /*G14*/
 /*G14*/
 /*G14*/


craft_ui::words! {
    /// The words of Export As, beside the common OK and Cancel.
    pub struct ExportWords {
        title: "export.title" = "Export As";
        export: "export.export" = "Export…";
        file_settings: "export.fileSettings" = "File Settings";
        format: "export.format" = "Format";
        quality: "export.quality" = "Quality";
        lossless: "export.lossless" = "Lossless";
        transparency: "export.transparency" = "Transparency";
        image_size: "export.imageSize" = "Image Size";
        scale: "export.scale" = "Scale";
        width: "export.width" = "Width";
        height: "export.height" = "Height";
        constrain: "export.constrain" = "Constrain Proportions";
        metadata: "export.metadata" = "Metadata";
        metadata_none: "export.metadataNone" = "None";
        metadata_exif: "export.metadataExif" = "EXIF";
        metadata_all: "export.metadataAll" = "All";
        color_space: "export.colorSpace" = "Color Space";
        document_profile: "export.documentProfile" = "Document Profile";
        convert_srgb: "export.convertSrgb" = "Convert to sRGB";
        embed_profile: "export.embedProfile" = "Embed Color Profile";
        bits: "export.bits" = "Bits/Pixel";
        auto: "export.auto" = "Auto";
        preview: "export.preview" = "Preview";
        ico_limit: "export.icoLimit" = "ICO is limited to 256 × 256 pixels";
        scale_range: "export.scaleRange" = "Scale must be within 1–1000 percent";
        pixel_range: "export.pixelRange" = "Export size must be within 1–300,000 pixels";
        no_estimate: "export.noEstimate" = "—";
        estimating: "export.estimating" = "…";
        untitled: "export.untitled" = "Untitled";
        scale_all: "export.scaleAll" = "Scale All";
        add_size: "export.addSize" = "Add a size";
        /// `{n}` is the row's number.
        size_n: template "export.sizeN" = "Size {n}";
        suffix: "export.suffix" = "Suffix";
        /// `{n}` is the row's number.
        suffix_n: template "export.suffixN" = "Suffix {n}";
        /// `{n}` is the row's number.
        remove_size: template "export.removeSize" = "Remove size {n}";
        folder_needed: "export.folderNeeded" = "Exporting several sizes at once needs a folder, which this build can't write to; export one size at a time";
        preset: "export.preset" = "Preset";
        new_preset_name: "export.newPresetName" = "Export Preset";
        /// `{size}`: the estimated file size, shown while the exact one is computed.
        estimate: template "export.estimate" = "≈ {size}";
        /// `{width}` and `{height}`: the output size in pixels.
        dimensions: template "export.dimensions" = "{width} × {height} px";
        /// `{format}`: the format's name, `{estimate}`: the size estimate or its placeholder.
        preview_line: template "export.previewLine" = "{format}  {estimate}";
    }
}


/// The file size line under the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum SizeEstimate {
    /// Scaled from an encode of the downscaled proxy: shown with "≈".
    Proxy(u64),
    /// From an encode of the full image.
    Exact(u64),
}


