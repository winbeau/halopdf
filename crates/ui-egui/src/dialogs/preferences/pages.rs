//! The pages of Preferences: their settings, in groups, and the values a choice offers.

use halopdf_behavior::IconId;
use halopdf_engine::print::Content;
use halopdf_theme::ModeChoice;
use halopdf_theme::selection::MotionChoice;
use halopdf_ui::contract::Entry;
use halopdf_ui::patterns::preferences::{GroupSpec, PageSpec, RowKind, RowSpec};

use super::{AUTO_ID, FOLLOW_ID, Prefs, date_language_picker_name, picker_text_is_drawable, rgb};
use crate::canvas::{Fit, PageDisplay};
use crate::i18n::{self, Lang};
use crate::scroll_speed::ScrollSpeed;
use crate::state::Mode;
use crate::ui_scale;
use crate::units::Unit;

/// The category that opens the list of keyboard shortcuts, a dialog of its own.
pub(super) const SHORTCUTS: &str = "shortcuts";

pub(super) type Table<'a, T> = Vec<(T, &'static str, &'a str)>;

/// A choice row over `table` (value, id, label) with `current` chosen.
fn choice_row<'a, T: Copy + PartialEq>(key: &'a str, label: &'a str, current: T, table: &Table<'a, T>) -> RowSpec<'a> {
    let value = table.iter().find(|(v, ..)| *v == current).map_or("", |(_, id, _)| *id);
    RowSpec::new(key, label, RowKind::choice(value, table.iter().map(|(_, id, l)| Entry::new(*id, l.to_string())).collect()))
}

/// The value a choice row's `id` stands for.
pub(super) fn lookup<T: Copy>(table: &Table<'_, T>, id: &str) -> Option<T> {
    table.iter().find(|(_, i, _)| *i == id).map(|(v, ..)| *v)
}

pub(super) fn side_table<'a>() -> Table<'a, bool> {
    vec![(false, "left", tl!("Left")), (true, "right", tl!("Right"))]
}

pub(super) fn animation_table<'a>() -> Table<'a, MotionChoice> {
    vec![
        (MotionChoice::System, "system", tl_ctx!("animation effects", "Use system setting")),
        (MotionChoice::Full, "on", tl_ctx!("animation effects", "On")),
        (MotionChoice::Off, "off", tl_ctx!("animation effects", "Off")),
    ]
}

pub(super) fn mode_table<'a>() -> Table<'a, Mode> {
    vec![
        (Mode::AllTools, "all", tl!("All tools")),
        (Mode::Read, "read", tl!("Read")),
        (Mode::Edit, "edit", tl!("Edit")),
        (Mode::Convert, "convert", tl!("Convert")),
        (Mode::Sign, "sign", tl!("E-Sign")),
    ]
}

pub(super) fn layout_table<'a>() -> Table<'a, PageDisplay> {
    vec![(PageDisplay::Single, "single", tl!("Single page")), (PageDisplay::TwoUp, "two-up", tl!("Two-page view"))]
}

pub(super) fn fit_table<'a>() -> Table<'a, Fit> {
    vec![(Fit::Width, "width", tl!("Fit to width")), (Fit::Page, "page", tl!("Zoom to page level")), (Fit::None, "custom", tl!("Custom"))]
}

pub(super) fn theme_table<'a>() -> Table<'a, ModeChoice> {
    vec![(ModeChoice::System, "system", tl!("Sync with system")), (ModeChoice::Light, "light", tl!("Light")), (ModeChoice::Dark, "dark", tl!("Dark"))]
}

/// Whether the pages print grey.
pub(super) fn colour_table<'a>() -> Table<'a, bool> {
    vec![(false, "color", tl_ctx!("printed in", "Colour")), (true, "grayscale", tl!("Grayscale"))]
}

pub(super) fn content_table<'a>() -> Table<'a, Content> {
    vec![
        (Content::Document, "document", tl!("Document")),
        (Content::DocumentAndMarkups, "document_and_markups", tl!("Document and markups")),
        (Content::DocumentAndStamps, "document_and_stamps", tl!("Document and stamps")),
        (Content::FormFieldsOnly, "form_fields_only", tl!("Form fields only")),
    ]
}

pub(super) fn unit_table<'a>() -> Table<'a, Unit> {
    vec![
        (Unit::Inches, "in", Unit::Inches.label()),
        (Unit::Millimetres, "mm", Unit::Millimetres.label()),
        (Unit::Centimetres, "cm", Unit::Centimetres.label()),
        (Unit::Points, "pt", Unit::Points.label()),
    ]
}

pub(super) fn speed_table<'a>() -> Table<'a, ScrollSpeed> {
    vec![
        (ScrollSpeed::Slow, "slow", tl_ctx!("scroll speed", ScrollSpeed::Slow.label())),
        (ScrollSpeed::Normal, "normal", tl_ctx!("scroll speed", ScrollSpeed::Normal.label())),
        (ScrollSpeed::Fast, "fast", tl_ctx!("scroll speed", ScrollSpeed::Fast.label())),
    ]
}

/// The reading-colour presets by the id `ReadingColors::mode_name` gives them.
pub(super) fn reading_presets() -> [(&'static str, &'static str, halopdf_render::ReadingColors); 5] {
    [
        ("off", tl!("Off"), halopdf_render::ReadingColors::default()),
        ("black-on-white", tl!("Black on white"), halopdf_render::ReadingColors::BLACK_ON_WHITE),
        ("white-on-black", tl!("White on black"), halopdf_render::ReadingColors::WHITE_ON_BLACK),
        ("yellow-on-black", tl!("Yellow on black"), halopdf_render::ReadingColors::YELLOW_ON_BLACK),
        ("green-on-black", tl!("Green on black"), halopdf_render::ReadingColors::GREEN_ON_BLACK),
    ]
}

impl Prefs<'_> {
    /// Every page, those about the user first and those about documents after them.
    pub(super) fn every_page(&self) -> Vec<PageSpec<'_>> {
        let (personal, documents) = (tl!("Personal"), tl!("Documents"));
        let page = |id, title, section, icon: &'static str, groups| PageSpec::grouped(id, title, groups).category(section, IconId::new(icon));
        vec![
            page("general", tl!("General"), personal, "fluent-settings-32", self.general_groups()),
            page("appearance", tl_ctx!("theme", "Appearance"), personal, "fluent-color-32", self.appearance_groups())
                .footnote(tl!("Colours are remapped while rendering; the document itself never changes.")),
            page("language", tl!("Language & units"), personal, "fluent-globe-32", self.language_groups()),
            page("view", tl_ctx!("preferences", "View"), documents, "fluent-eye-32", self.view_groups()),
            page("edit", tl!("Editing"), documents, "fluent-edit-32", self.edit_groups()),
            page("comment", tl!("Comments"), documents, "fluent-comment-text-32", self.comment_groups()),
            page("fill", tl!("Forms & signatures"), documents, "fluent-form-32", self.fill_groups()),
            page("print", tl!("Print"), documents, "fluent-print-32", self.print_groups())
                .footnote(tl!("The Print dialog starts with these. Paper, scale and two-sided printing are kept for each printer.")),
            PageSpec::elsewhere(SHORTCUTS, tl!("Keyboard shortcuts")).category(documents, IconId::new("fluent-keyboard-24")),
        ]
    }

    fn general_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let mut files = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        {
            files.push(RowSpec::new(
                "general.reopen",
                tl!("Reopen the files that were open when HaloPDF last closed"),
                RowKind::Bool(d.reopen_last_session),
            ));
            files.push(RowSpec::new(
                "general.restore_view",
                tl!("Restore the last view (page, zoom and page display) when a document is opened again"),
                RowKind::Bool(d.restore_last_view),
            ));
            files.push(RowSpec::new(
                "general.reload",
                tl!("Reload documents when their files change on disk"),
                RowKind::Bool(d.reload_changed_files),
            ));
        }
        files.push(RowSpec::new("general.secured_notice", tl!("Show a notice when a document is secured"), RowKind::Bool(d.show_secured_notice)));
        #[cfg(not(target_arch = "wasm32"))]
        files.push(
            RowSpec::new("general.recent", tl!("Recent files to keep"), RowKind::int(d.recent_limit as i64, 0..=crate::RECENT_FILES_MAX as i64))
                .help(tl!("Lowering this forgets the oldest files. At 0 there is no list.")),
        );
        let window = vec![
            choice_row("view.mode", tl!("Default workspace mode"), d.default_mode, &mode_table())
                .help(tl!("Used when opening PDFs. An explicit launch or control mode takes precedence for the session.")),
            choice_row("general.tools_side", tl!("Tools panel side"), d.tools_right, &side_table()),
            choice_row("general.rail_side", tl!("Navigation rail side"), d.rail_right, &side_table()),
            RowSpec::new("general.title_bar", tl!("Use system title bar"), RowKind::Bool(d.system_title_bar))
                .help(tl!(
                    "Show a basic title bar for the window buttons instead of the tab strip. GNOME doesn't draw title bars for apps, so this one doesn't follow its theme."
                ))
                .visible(self.app.system_title_bar_available(self.ctx)),
        ];
        vec![GroupSpec::new(Some(tl!("Files")), files), GroupSpec::new(Some(tl!("Window")), window)]
    }

    fn appearance_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let t = &self.texts;
        let mut scales = vec![Entry::new(AUTO_ID, t.auto_scale.clone())];
        scales.extend(t.scale_ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())));
        let scale = d.ui_scale.map_or(AUTO_ID, |f| {
            t.scale_ids.iter().find(|(id, _)| id.parse::<u32>().is_ok_and(|p| p == ui_scale::percent(f))).map_or(AUTO_ID, |(id, _)| id.as_str())
        });
        let interface = vec![
            choice_row("appearance.mode", tl!("Appearance Mode"), d.theme, &theme_table()).keywords(tl_ctx!("theme", "Appearance")),
            RowSpec::new("general.scale", tl!("Interface size"), RowKind::choice(scale, scales))
                .help(tl!("Auto follows the system's text size. Pages always render at the display's full resolution.")),
            choice_row("general.animation", tl!("Animation effects"), d.animation, &animation_table()),
            RowSpec::new("appearance.edge_shadows", tl!("Show Page Edge Shadows"), RowKind::Bool(d.show_page_edge_shadows)),
        ];

        let mode = if d.custom_reading_colors { "custom" } else { d.reading_colors.mode_name() };
        let mut modes: Vec<_> = reading_presets().iter().map(|(id, label, _)| Entry::new(*id, *label)).collect();
        modes.push(Entry::new("custom", tl!("Custom")));
        let custom = mode == "custom";
        let (text, background, only_black, line_art) =
            d.reading_colors.params.map_or(([0, 0, 0], [255, 255, 255], false, true), |p| (p.text, p.background, p.only_black, p.line_art));
        let reading = vec![
            RowSpec::new("appearance.reading.mode", tl!("Reading colours"), RowKind::choice(mode, modes)),
            RowSpec::new("appearance.reading.text", tl!("Text"), RowKind::Color(rgb(text))).enabled(custom),
            RowSpec::new("appearance.reading.background", tl!("Page background"), RowKind::Color(rgb(background))).enabled(custom),
            RowSpec::new("appearance.reading.only_black", tl!("Only change the colour of black text or line art"), RowKind::Bool(only_black))
                .enabled(custom),
            RowSpec::new("appearance.reading.line_art", tl!("Change the colour of line art as well as text"), RowKind::Bool(line_art))
                .enabled(custom),
        ];
        vec![GroupSpec::new(Some(tl!("Interface")), interface), GroupSpec::new(Some(tl!("Reading colours")), reading)]
    }

    fn language_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let mut languages = vec![Entry::new(i18n::AUTO, tl!("Auto"))];
        let drawable = |text: &str| picker_text_is_drawable(self.ctx, text);
        languages.extend(Lang::for_picker_by(|l| l.picker_name(drawable)).into_iter().map(|l| Entry::new(l.code(), l.picker_name(drawable))));
        let language = if Lang::from_code(&d.language).is_some() { d.language.as_str() } else { i18n::AUTO };
        let mut units = vec![Entry::new(AUTO_ID, self.texts.system_unit.clone())];
        units.extend(unit_table().into_iter().map(|(_, id, label)| Entry::new(id, label)));
        let unit = d.units.map_or(AUTO_ID, |unit| unit_table().into_iter().find(|(u, ..)| *u == unit).map_or(AUTO_ID, |(_, id, _)| id));
        let rows = vec![
            RowSpec::new("general.language", tl!("Interface language"), RowKind::choice(language, languages)),
            RowSpec::new("view.units", tl!("Units"), RowKind::choice(unit, units)).help(tl!("For page sizes and margins.")),
        ];
        vec![GroupSpec::new(None, rows)]
    }

    fn view_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let v = &d.view_defaults;
        let pages = vec![
            choice_row("view.layout", tl!("Default page display"), v.display, &layout_table()),
            RowSpec::new("view.continuous", tl!("Continuous scrolling"), RowKind::Bool(v.continuous)),
            RowSpec::new("view.gaps", tl!("Show gaps between pages"), RowKind::Bool(v.page_gaps))
                .help(tl!("Hide gaps to join page edges. Margins inside the PDF remain unchanged.")),
            choice_row("view.fit", tl!("Default zoom"), v.fit, &fit_table())
                .help(tl!("Used when a PDF doesn't ask for a layout or zoom. Continuous scrolling never snaps between pages.")),
            RowSpec::new("view.zoom", tl!("Custom zoom (%)"), RowKind::int((v.zoom * 100.0).round() as i64, 8..=6400)),
            RowSpec::new("view.always", tl!("Always use my default zoom and page layout"), RowKind::Bool(d.always_default_view)),
        ];
        let full_screen = vec![
            RowSpec::new("view.full_screen_fill", tl!("Full screen fills the screen with one page at a time"), RowKind::Bool(d.full_screen_fill))
                .help(tl!("Turn off to keep the page display, such as continuous scrolling, in full screen.")),
            RowSpec::new("view.full_screen_escape", tl!("Esc leaves full screen"), RowKind::Bool(d.full_screen_escape_exits))
                .help(tl!("Turn off so that only Ctrl+L (⌃⌘F on macOS) leaves full screen, as for a kiosk display.")),
        ];
        let scrolling = vec![
            choice_row("view.scroll_speed", tl!("Scroll speed"), d.scroll_speed, &speed_table()).help(tl!("Of the mouse wheel and the arrow keys.")),
            RowSpec::new("view.invert_middle", tl!("Invert middle-button drag"), RowKind::Bool(d.invert_middle_drag))
                .help(tl!("Panning or auto-scrolling with the middle (wheel) button moves the page the other way.")),
        ];
        vec![
            GroupSpec::new(Some(tl!("Page display")), pages),
            GroupSpec::new(Some(tl!("Full screen")), full_screen),
            GroupSpec::new(Some(tl_ctx!("preferences", "Scrolling")), scrolling),
        ]
    }

    fn edit_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let rows = vec![
            RowSpec::new("view.rulers", tl!("Show rulers"), RowKind::Bool(d.show_rulers)),
            RowSpec::new("view.show_page_boxes", tl!("Show art, trim and bleed boxes"), RowKind::Bool(d.show_page_boxes))
                .help(tl!("Box edge marks: bleed has one tick, trim has two, and art has three.")),
            RowSpec::new("view.text_links", tl!("Open web and email addresses written in the page text"), RowKind::Bool(d.text_links))
                .help(tl!("Only web (http, https) and email addresses open, and HaloPDF asks first, as for other links.")),
        ];
        vec![GroupSpec::new(None, rows)]
    }

    fn comment_groups(&self) -> Vec<GroupSpec<'_>> {
        let d = &*self.draft;
        let rows = vec![
            RowSpec::new("comment.author", tl!("Name on new comments"), RowKind::Text(d.author.as_str())),
            RowSpec::new(
                "comment.hide_hover",
                tl!("Hide hover previews for highlights without comment text"),
                RowKind::Bool(d.hide_empty_highlight_hover),
            ),
        ];
        vec![GroupSpec::new(None, rows)]
    }

    fn fill_groups(&self) -> Vec<GroupSpec<'_>> {
        use halopdf_engine::dates::{DATE_FORMATS, DATE_LANGUAGES};
        let d = &*self.draft;
        let t = &self.texts;
        let preset = DATE_FORMATS.iter().position(|f| *f == d.date_format).and_then(|i| DATE_FORMATS.get(i).copied()).unwrap_or(t.date_custom_id);
        let mut presets: Vec<_> = DATE_FORMATS.iter().zip(&t.date_samples).map(|(f, sample)| Entry::new(*f, sample.clone())).collect();
        presets.push(Entry::new(t.date_custom_id, tl!("Custom")));
        let mut languages = vec![Entry::new(FOLLOW_ID, t.date_follow.clone())];
        languages.extend(DATE_LANGUAGES.iter().map(|l| Entry::new(l.code, date_language_picker_name(self.ctx, l))));
        let language = d.date_language.as_deref().filter(|c| DATE_LANGUAGES.iter().any(|l| l.code == *c)).unwrap_or(FOLLOW_ID);
        let forms = vec![
            RowSpec::new("view.form_reminder", tl!("Show form field reminder"), RowKind::Bool(d.show_form_field_reminder)),
            RowSpec::new("appearance.highlight_fields", tl!("Highlight fields"), RowKind::Bool(d.highlight_fields)),
        ];
        let saving = vec![
            RowSpec::new("fill.flatten", tl!("Flatten Fill & Sign when saving"), RowKind::Bool(d.flatten_fill_sign_on_save))
                .help(tl!("Text, marks and signatures become part of the page. Other comments stay editable.")),
            RowSpec::new(
                "fill.ask_lock",
                tl!("Otherwise, ask on the first save after a signature is placed"),
                RowKind::Bool(d.ask_to_lock_signatures),
            )
            .enabled(!d.flatten_fill_sign_on_save),
        ];
        let dates = vec![
            RowSpec::new("fill.date_preset", tl!("Fill & Sign dates"), RowKind::choice(preset, presets)).keywords(tl!("Date format")),
            RowSpec::new("fill.date_pattern", tl!("Pattern"), RowKind::CustomRows).keywords(tl!("Date format")).help(t.date_help.as_str()),
            RowSpec::new("fill.date_language", tl!("Language"), RowKind::choice(language, languages)).keywords(tl!("Date format")),
        ];
        vec![
            GroupSpec::new(Some(tl!("Form fields")), forms),
            GroupSpec::new(Some(tl_ctx!("preferences", "Saving")), saving),
            GroupSpec::new(Some(tl!("Dates")), dates),
        ]
    }

    fn print_groups(&self) -> Vec<GroupSpec<'_>> {
        let print = self.draft.print;
        let rows = vec![
            choice_row("print.colour", tl!("Colour"), print.grayscale, &colour_table()),
            RowSpec::new("print.collate", tl!("Collate copies"), RowKind::Bool(print.collate)),
            choice_row("print.content", tl!("Comments & Forms"), print.content, &content_table()),
            RowSpec::new("print.as_image", tl!("Print as image"), RowKind::Bool(print.as_image)).help(tl!(
                "Use it when a printer skips text, shading or transparency. The print is no longer searchable text; printed in grayscale, the pictures are grey."
            )),
            RowSpec::new("print.dpi", tl!("Resolution"), RowKind::choice(self.texts.print_dpi.as_str(), self.dpi_entries())).enabled(print.as_image),
        ];
        vec![GroupSpec::new(None, rows)]
    }

    /// The resolutions of Print as image, named by their dots per inch.
    fn dpi_entries(&self) -> Vec<Entry<&str>> {
        self.texts.dpi_ids.iter().map(|id| Entry::new(id.as_str(), format!("{id} dpi"))).collect()
    }
}
