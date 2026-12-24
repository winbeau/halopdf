//! `SaveForWebDialog`: the Save for Web dialog on `Dialog`, and `HostedSaveForWeb`, the same dialog owned by a
//! `DialogHost`. The app encodes: the dialog asks for the panes it shows with a revision, and the app answers each
//! with a [`WebVariant`].











mod options;
mod panes;

#[cfg(feature = "suite")]
pub(crate) mod stories;

mod hosted;
mod model;

pub(in crate) use model::Animation; /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/
 /*G20*/

craft_ui::words! {
    /// The words of Save for Web, beside the common OK and Cancel.
    pub struct SaveForWebWords {
        title: "saveForWeb.title" = "Save for Web (Legacy)";
        view: "saveForWeb.view" = "Preview";
        settings: "saveForWeb.settings" = "Settings";
        format: "saveForWeb.format" = "Format";
        zoom: "saveForWeb.zoom" = "Zoom";
        unnamed: "saveForWeb.unnamed" = "[Unnamed]";
        save: "saveForWeb.save" = "Save…";
        original: "saveForWeb.original" = "Original";
        optimized: "saveForWeb.optimized" = "Optimized";
        two_up: "saveForWeb.twoUp" = "2-Up";
        four_up: "saveForWeb.fourUp" = "4-Up";
        preset: "saveForWeb.preset" = "Preset";
        color_table: "saveForWeb.colorTable" = "Color Table";
        perceptual: "saveForWeb.perceptual" = "Perceptual";
        selective: "saveForWeb.selective" = "Selective";
        adaptive: "saveForWeb.adaptive" = "Adaptive";
        restrictive: "saveForWeb.restrictive" = "Restrictive (Web)";
        exact: "saveForWeb.exact" = "Exact";
        colors: "saveForWeb.colors" = "Colors";
        dither: "saveForWeb.dither" = "Dither";
        no_dither: "saveForWeb.noDither" = "No Dither";
        diffusion: "saveForWeb.diffusion" = "Diffusion";
        pattern: "saveForWeb.pattern" = "Pattern";
        noise: "saveForWeb.noise" = "Noise";
        amount: "saveForWeb.amount" = "Amount";
        transparency: "saveForWeb.transparency" = "Transparency";
        interlaced: "saveForWeb.interlaced" = "Interlaced";
        web_snap: "saveForWeb.webSnap" = "Web Snap";
        quality: "saveForWeb.quality" = "Quality";
        progressive: "saveForWeb.progressive" = "Progressive";
        optimized_box: "saveForWeb.optimizedBox" = "Optimized";
        lossless: "saveForWeb.lossless" = "Lossless";
        embed_profile: "saveForWeb.embedProfile" = "Embed Color Profile";
        matte: "saveForWeb.matte" = "Matte";
        matte_hex: "saveForWeb.matteHex" = "Matte color";
        convert_srgb: "saveForWeb.convertSrgb" = "Convert to sRGB";
        metadata: "saveForWeb.metadata" = "Metadata";
        metadata_none: "saveForWeb.metadataNone" = "None";
        metadata_copyright: "saveForWeb.metadataCopyright" = "Copyright";
        metadata_contact: "saveForWeb.metadataContact" = "Copyright and Contact Info";
        metadata_all: "saveForWeb.metadataAll" = "All";
        image_size: "saveForWeb.imageSize" = "Image Size";
        width: "saveForWeb.width" = "Width";
        height: "saveForWeb.height" = "Height";
        constrain: "saveForWeb.constrainProportions" = "Constrain proportions";
        size_unit: "saveForWeb.sizeUnit" = "Unit";
        percent: "saveForWeb.percent" = "Percent";
        fit: "saveForWeb.fit" = "Fit";
        actual: "saveForWeb.actual" = "100%";
        /// `{modifier}`: the key held with the wheel to zoom (Ctrl, or Cmd on macOS).
        pan_hint: template "saveForWeb.panHint" = "Drag to pan · {modifier}+scroll to zoom · Double-click to fit";
        play: "saveForWeb.play" = "Play";
        pause: "saveForWeb.pause" = "Pause";
        /// `{frame}` of `{total}` animation frames.
        frame: template "saveForWeb.frame" = "{frame} / {total}";
        /// `{name}`, `{width}` and `{height}`: the Original pane's second caption line.
        original_caption: template "saveForWeb.originalCaption" = "{name}  ·  {width} × {height} px";
        /// `{format}` and `{size}`: an encoded pane's first caption line ("JPG  48.2K").
        encoded_caption: template "saveForWeb.encodedCaption" = "{format}  {size}";
        /// `{seconds}`: an encoded pane's second caption line.
        download: template "saveForWeb.download" = "{seconds} sec @ 56.6 Kbps";
        /// `{count}`: appended to the second line for indexed formats.
        color_count: template "saveForWeb.colorCount" = "  ·  {count} colors";
        /// Appended to the first line when the pane shows a reduced proxy.
        proxy: "saveForWeb.proxy" = "  ·  Proxy preview";
        /// `{name}` and `{number}`: the name of the 4-Up variant panes after the first.
        optimized_variant: template "saveForWeb.optimizedVariant" = "{name} {number}";
        /// `{pane}`, `{first}` and `{second}`: the accessible name of a pane.
        pane_name: template "saveForWeb.paneName" = "{pane}: {first}, {second}";
        /// The pane waits for the app's encode.
        pane_pending: "saveForWeb.panePending" = "Encoding";
        slices: "saveForWeb.slices" = "Slices";
        all_slices: "saveForWeb.allSlices" = "All Slices";
        user_slices: "saveForWeb.userSlices" = "All User Slices";
        selected_slices: "saveForWeb.selectedSlices" = "Selected Slices";
        save_html: "saveForWeb.saveHtml" = "Save HTML and Images";
    }
}

