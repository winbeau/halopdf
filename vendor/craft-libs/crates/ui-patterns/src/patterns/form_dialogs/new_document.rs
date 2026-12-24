//! `NewDocumentDialog`: File > New. Category tabs over a grid of preset cards, a details column, saved presets and the
//! document settings the app creates the document from.

mod cards;
mod details;
mod presets;
#[cfg(feature = "suite")]
pub(crate) mod stories;

use crate::contract::Remember as _;






 /*G17*/
pub(in crate) use presets::BitDepth; /*G17*/
pub(in crate) use presets::ColorMode; /*G17*/
 /*G17*/
 /*G17*/
 /*G17*/
 /*G17*/
pub(in crate) use presets::Orientation; /*G17*/
 /*G17*/
 /*G17*/
 /*G17*/


craft_ui::words! {
    /// The words of New Document, beside the common OK and Cancel and the names of the built-in presets (`NewDocumentPresetWords`).
    pub struct NewDocumentWords {
        title: "newDocument.title" = "New Document";
        create: "newDocument.create" = "Create";
        close: "newDocument.close" = "Close";
        tabs: "newDocument.tabs" = "Preset Categories";
        cards: "newDocument.cards" = "Blank Document Presets";
        saved_list: "newDocument.savedList" = "Saved Presets";
        delete: "newDocument.delete" = "Delete";
        recent: "newDocument.recent" = "Recent";
        saved: "newDocument.saved" = "Saved";
        photo: "newDocument.photo" = "Photo";
        print: "newDocument.print" = "Print";
        art: "newDocument.art" = "Art & Illustration";
        web: "newDocument.web" = "Web";
        mobile: "newDocument.mobile" = "Mobile";
        film: "newDocument.film" = "Film & Video";
        clipboard: "newDocument.clipboard" = "Clipboard";
        custom: "newDocument.custom" = "Custom";
        untitled: "newDocument.untitled" = "Untitled-1";
        name: "newDocument.name" = "Name";
        width: "newDocument.width" = "Width";
        height: "newDocument.height" = "Height";
        width_unit: "newDocument.widthUnit" = "Width Unit";
        height_unit: "newDocument.heightUnit" = "Height Unit";
        resolution_unit: "newDocument.resolutionUnit" = "Resolution Unit";
        portrait: "newDocument.portrait" = "Portrait";
        landscape: "newDocument.landscape" = "Landscape";
        artboards: "newDocument.artboards" = "Artboards";
        resolution: "newDocument.resolution" = "Resolution";
        color_mode: "newDocument.colorMode" = "Color Mode";
        depth: "newDocument.depth" = "Depth";
        profile: "newDocument.profile" = "Color Profile";
        /// `{name}` is the working profile's name.
        working_profile: template "newDocument.workingProfile" = "Working: {name}";
        working: "newDocument.working" = "Working";
        background: "newDocument.background" = "Background Contents";
        white: "newDocument.white" = "White";
        black: "newDocument.black" = "Black";
        background_color: "newDocument.backgroundColor" = "Background Color";
        transparent: "newDocument.transparent" = "Transparent";
        custom_color: "newDocument.customColor" = "Custom…";
        custom_swatch: "newDocument.customSwatch" = "Custom background color";
        /// The icon right of Name that opens the naming pane, and the pane's header.
        save_preset_title: "newDocument.savePresetTitle" = "Save Document Preset";
        /// The naming pane's button that saves the preset.
        save_preset: "newDocument.savePreset" = "Save Preset";
        preset_name: "newDocument.presetName" = "Preset Name";
        /// The name the naming pane proposes: `{n}` is the first number no saved preset has.
        saved_name: template "newDocument.savedName" = "Saved {n}";
        no_saved: "newDocument.noSaved" = "No saved presets yet.";
        too_many: "newDocument.tooMany" = "At most 256 document presets can be saved";
        bitmap: "newDocument.bitmap" = "Bitmap";
        grayscale: "newDocument.grayscale" = "Grayscale";
        rgb_color: "newDocument.rgbColor" = "RGB Color";
        cmyk_color: "newDocument.cmykColor" = "CMYK Color";
        lab_color: "newDocument.labColor" = "Lab Color";
        depth_1: "newDocument.depth1" = "1 bit";
        depth_8: "newDocument.depth8" = "8 bit";
        depth_16: "newDocument.depth16" = "16 bit";
        depth_32: "newDocument.depth32" = "32 bit (float)";
        orientation: "newDocument.orientation" = "Orientation";
        pixel_aspect: "newDocument.pixelAspect" = "Pixel Aspect Ratio";
        square_pixels: "newDocument.pixelAspectSquare" = "Square Pixels";
        d1_dv_ntsc: "newDocument.pixelAspectD1DvNtsc" = "D1/DV NTSC (0.91)";
        d1_dv_pal: "newDocument.pixelAspectD1DvPal" = "D1/DV PAL (1.09)";
        d1_dv_ntsc_widescreen: "newDocument.pixelAspectD1DvNtscWidescreen" = "D1/DV NTSC Widescreen (1.21)";
        hdv_1080: "newDocument.pixelAspectHdv1080" = "HDV 1080/DVCPRO HD 720 (1.33)";
        d1_dv_pal_widescreen: "newDocument.pixelAspectD1DvPalWidescreen" = "D1/DV PAL Widescreen (1.46)";
        anamorphic_2_to_1: "newDocument.pixelAspectAnamorphic2To1" = "Anamorphic 2:1 (2)";
        dvcpro_hd_1080: "newDocument.pixelAspectDvcproHd1080" = "DVCPRO HD 1080 (1.5)";
        /// `{n}` is how many cards the open tab lists.
        presets_heading: template "newDocument.presetsHeading" = "Blank Document Presets ({n})";
        preset_details: "newDocument.presetDetails" = "Preset Details";
        default_size: "newDocument.defaultSizePlain" = "Default Size";
        /// `{app}` is the application's name.
        default_size_named: template "newDocument.defaultSize" = "Default {app} Size";
        /// A card's size line: `{width}`, `{height}`, `{unit}` and `{resolution}`.
        size_line: template "newDocument.sizeLine" = "{width} × {height} {unit} @ {resolution}";
        /// A recent card's hover text: `{title}`, `{size}`, `{mode}` and `{background}`.
        recent_detail: template "newDocument.recentDetail" = "{title} · {size} · {mode} · {background}";
        /// A saved preset's second line: `{size}`, `{mode}` and `{depth}`.
        saved_detail: template "newDocument.savedDetail" = "{size} · {mode}, {depth}";
    }
}

