//! Preferences: the draft the window edits and the model that applies each change to the app.
//!
//! The window shows the categories first, then one page at a time (`pages.rs` builds them). A change applies at once.

mod pages;

use std::sync::{Arc, Mutex};

use egui::Ui;
use halopdf_behavior::DockSide;
use halopdf_theme::ModeChoice;
use halopdf_theme::color::{Rgba, Srgba};
use halopdf_theme::selection::MotionChoice;
use halopdf_theme::variant::Tone;
use halopdf_ui::contract::{Bind, Show as _, ShowContainer as _};
use halopdf_ui::dialog::DialogHost;
use halopdf_ui::form::Field;
use halopdf_ui::layout_components::Stack;
use halopdf_ui::notices::{Notice, NoticeLayout};
use halopdf_ui::patterns::preferences::{
    PageSpec, PrefValue, PreferencesDraft, PreferencesLayout, PreferencesMode, PreferencesModel, PreferencesState, PreferencesWindow,
};
use halopdf_ui::runtime::env::Label;
use halopdf_ui::text::TextField;
use halopdf_window::policy::TitleBarPref;

use halopdf_engine::print::Content;

use self::pages::{
    animation_table, colour_table, content_table, fit_table, layout_table, lookup, mode_table, reading_presets, side_table, speed_table, theme_table,
    unit_table,
};
use crate::HaloPdfApp;
use crate::canvas::{Fit, ViewDefaults};
use crate::colour_picker::PickerHost;
use crate::i18n::{self, Lang};
use crate::scroll_speed::ScrollSpeed;
use crate::state::Mode;
use crate::ui_scale;
use crate::units::Unit;

/// What the open Preferences window keeps between passes; `HaloPdfApp::preferences` holds it while
/// the window is open.
pub struct PreferencesSession {
    state: PreferencesState,
    draft: PrefsDraft,
    /// The page last reset and the values it had, until another change or the window closes.
    before_reset: Option<(String, PrefsDraft)>,
    /// The dialogs opened from inside the window (the colour picker), run in its own viewport.
    host: DialogHost,
    /// The colours the picker answered, waiting for `Prefs::nested` to write them into the draft.
    answers: Answers,
}

/// Colour answers by row key, filled by the picker's `then` and drained in the same window's pass.
type Answers = Arc<Mutex<Vec<(String, Srgba)>>>;

impl PreferencesSession {
    fn new(app: &HaloPdfApp) -> Self {
        Self {
            state: PreferencesState::default(),
            draft: PrefsDraft::from_app(app),
            before_reset: None,
            host: DialogHost::new(),
            answers: Answers::default(),
        }
    }
}

/// Every setting the window edits, copied from the app when the window opens and applied as it changes.
#[derive(Clone, PartialEq)]
struct PrefsDraft {
    language: String,
    theme: ModeChoice,
    ui_scale: Option<f32>,
    tools_right: bool,
    rail_right: bool,
    animation: MotionChoice,
    reopen_last_session: bool,
    restore_last_view: bool,
    reload_changed_files: bool,
    show_secured_notice: bool,
    recent_limit: usize,
    system_title_bar: bool,
    show_page_edge_shadows: bool,
    reading_colors: halopdf_render::ReadingColors,
    // The picker stays editable even when the custom palette currently equals a preset.
    custom_reading_colors: bool,
    default_mode: Mode,
    view_defaults: ViewDefaults,
    full_screen_fill: bool,
    full_screen_escape_exits: bool,
    show_form_field_reminder: bool,
    highlight_fields: bool,
    always_default_view: bool,
    text_links: bool,
    /// `None` follows the system's region.
    units: Option<Unit>,
    show_rulers: bool,
    show_page_boxes: bool,
    scroll_speed: ScrollSpeed,
    invert_middle_drag: bool,
    author: String,
    hide_empty_highlight_hover: bool,
    flatten_fill_sign_on_save: bool,
    ask_to_lock_signatures: bool,
    date_format: String,
    date_language: Option<String>,
    print: PrintDefaults,
}

/// What the Print dialog starts with that no printer's own last setup decides.
#[derive(Clone, Copy, PartialEq)]
struct PrintDefaults {
    collate: bool,
    grayscale: bool,
    content: Content,
    as_image: bool,
    dpi: f64,
}

impl PrintDefaults {
    fn of(draft: &crate::print_ui::PrintDraft) -> Self {
        Self { collate: draft.collate, grayscale: draft.grayscale, content: draft.content, as_image: draft.as_image, dpi: draft.dpi }
    }
}

impl PrefsDraft {
    fn from_app(app: &HaloPdfApp) -> Self {
        Self {
            language: app.language.clone(),
            theme: app.theme_preference,
            ui_scale: app.ui_scale,
            tools_right: crate::side_panels::tools_on_right(app),
            rail_right: app.rail_side != DockSide::Start,
            animation: app.animation_effects,
            reopen_last_session: app.reopen_last_session,
            restore_last_view: app.restore_last_view,
            reload_changed_files: app.reload_changed_files,
            show_secured_notice: app.show_secured_notice,
            recent_limit: app.recent_limit,
            system_title_bar: app.title_bar_choice == TitleBarPref::System,
            show_page_edge_shadows: app.show_page_edge_shadows,
            reading_colors: app.reading_colors,
            custom_reading_colors: app.reading_colors.mode_name() == "custom",
            default_mode: app.default_mode,
            view_defaults: app.view_defaults,
            full_screen_fill: app.full_screen_fill,
            full_screen_escape_exits: app.full_screen_escape_exits,
            show_form_field_reminder: app.show_form_field_reminder,
            highlight_fields: app.highlight_fields,
            always_default_view: app.always_default_view,
            text_links: app.text_links,
            units: (!app.units_follow_system).then_some(app.units),
            show_rulers: app.show_rulers,
            show_page_boxes: app.show_page_boxes,
            scroll_speed: app.scroll_speed,
            invert_middle_drag: app.invert_middle_drag,
            author: app.comment_prefs.author.clone(),
            hide_empty_highlight_hover: app.comment_prefs.hide_empty_highlight_hover,
            flatten_fill_sign_on_save: app.flatten_fill_sign_on_save,
            ask_to_lock_signatures: app.ask_to_lock_signatures,
            date_format: app.session.date_format().to_string(),
            date_language: app.session.date_language().map(str::to_string),
            print: PrintDefaults::of(&app.print_draft),
        }
    }

    /// The draft a fresh install starts with: the values `HaloPdfApp::with_host` starts the app with, and the
    /// engine session's own for the date format and date language.
    // PLAN: the app's starting values are literals in `HaloPdfApp::with_host`, not a shared item; this list repeats them.
    fn defaults() -> Self {
        let engine = halopdf_engine::Session::new();
        let prefs = crate::comments::CommentPrefs::default();
        Self {
            language: i18n::AUTO.to_string(),
            theme: ModeChoice::System,
            ui_scale: None,
            tools_right: false,
            rail_right: true,
            animation: MotionChoice::System,
            reopen_last_session: false,
            restore_last_view: true,
            reload_changed_files: true,
            show_secured_notice: true,
            recent_limit: crate::RECENT_FILES_DEFAULT,
            system_title_bar: false,
            show_page_edge_shadows: true,
            reading_colors: Default::default(),
            custom_reading_colors: false,
            default_mode: Mode::AllTools,
            view_defaults: ViewDefaults::default(),
            full_screen_fill: true,
            full_screen_escape_exits: true,
            show_form_field_reminder: true,
            highlight_fields: true,
            always_default_view: false,
            text_links: true,
            units: None,
            show_rulers: false,
            show_page_boxes: false,
            scroll_speed: ScrollSpeed::default(),
            invert_middle_drag: false,
            author: prefs.author,
            hide_empty_highlight_hover: prefs.hide_empty_highlight_hover,
            flatten_fill_sign_on_save: false,
            ask_to_lock_signatures: true,
            date_format: engine.date_format().to_string(),
            date_language: engine.date_language().map(str::to_string),
            print: PrintDefaults::of(&crate::print_ui::PrintDraft::default()),
        }
    }

    /// Takes the settings of the page `page` from `other`, and leaves the rest.
    fn take_page(&mut self, page: &str, other: PrefsDraft) {
        match page {
            "general" => {
                self.reopen_last_session = other.reopen_last_session;
                self.restore_last_view = other.restore_last_view;
                self.reload_changed_files = other.reload_changed_files;
                self.recent_limit = other.recent_limit;
                self.show_secured_notice = other.show_secured_notice;
                self.default_mode = other.default_mode;
                self.tools_right = other.tools_right;
                self.rail_right = other.rail_right;
                self.system_title_bar = other.system_title_bar;
            }
            "appearance" => {
                self.theme = other.theme;
                self.ui_scale = other.ui_scale;
                self.animation = other.animation;
                self.show_page_edge_shadows = other.show_page_edge_shadows;
                self.reading_colors = other.reading_colors;
                self.custom_reading_colors = other.custom_reading_colors;
            }
            "language" => {
                self.language = other.language;
                self.units = other.units;
            }
            "view" => {
                self.view_defaults = other.view_defaults;
                self.always_default_view = other.always_default_view;
                self.full_screen_fill = other.full_screen_fill;
                self.full_screen_escape_exits = other.full_screen_escape_exits;
                self.scroll_speed = other.scroll_speed;
                self.invert_middle_drag = other.invert_middle_drag;
            }
            "edit" => {
                self.show_rulers = other.show_rulers;
                self.show_page_boxes = other.show_page_boxes;
                self.text_links = other.text_links;
            }
            "comment" => {
                self.author = other.author;
                self.hide_empty_highlight_hover = other.hide_empty_highlight_hover;
            }
            "fill" => {
                self.show_form_field_reminder = other.show_form_field_reminder;
                self.highlight_fields = other.highlight_fields;
                self.flatten_fill_sign_on_save = other.flatten_fill_sign_on_save;
                self.ask_to_lock_signatures = other.ask_to_lock_signatures;
                self.date_format = other.date_format;
                self.date_language = other.date_language;
            }
            "print" => self.print = other.print,
            _ => {}
        }
    }
}

impl HaloPdfApp {
    /// Opens Preferences, or leaves the open window as it is.
    pub fn open_preferences(&mut self) {
        if self.preferences.is_none() {
            self.preferences = Some(PreferencesSession::new(self));
        }
    }

    /// Opens Preferences, or leaves the open window as it is, showing the page `page` (the id its `PageSpec` has).
    pub fn open_preferences_at(&mut self, page: &str) {
        self.open_preferences();
        if let Some(session) = self.preferences.as_mut() {
            session.state.selected = page.to_string();
        }
    }

    /// Reflect an external format update without replacing the draft's language.
    pub(crate) fn sync_open_date_format(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_format = self.session.date_format().to_owned();
        }
    }

    /// Reflect an external language update without replacing a partially typed pattern.
    pub(crate) fn sync_open_date_language(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_language = self.session.date_language().map(str::to_owned);
        }
    }

    /// Keep a control-channel page-box change in an open Preferences draft.
    pub(crate) fn sync_open_show_page_boxes(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.show_page_boxes = self.show_page_boxes;
        }
    }

    /// Shows the Preferences window for this pass while it is open, and closes it when answered.
    pub(crate) fn show_preferences(&mut self, ui: &mut Ui) {
        let Some(mut session) = self.preferences.take() else {
            return;
        };
        let PreferencesSession { state, draft, before_reset, host, answers } = &mut session;
        let ctx = ui.ctx().clone();
        let output = {
            let mut prefs = Prefs::new(self, draft, before_reset, host, answers, &ctx);
            PreferencesWindow::new(Bind::bound(state))
                .mode(PreferencesMode::Live)
                .layout(PreferencesLayout::Categories)
                // Each row applies as it changes, and Escape leaves the page or closes the window with the typing kept.
                .escape_keeps_typing()
                .show(ui, &mut prefs)
        };
        if let Some(request) = output.pick_color {
            let answers = Arc::clone(answers);
            let key = request.key.clone();
            self.open_colour_picker(PickerHost::Window(host), request, move |_, _, colour| {
                if let Ok(mut queue) = answers.lock() {
                    queue.push((key, colour));
                }
            });
        }
        if output.closed.is_none() {
            self.preferences = Some(session);
        }
    }
}

/// Strings the pages borrow, built once per pass from the app and the draft.
struct Texts {
    auto_scale: String,
    scale_ids: Vec<(String, String)>,
    date_samples: Vec<String>,
    date_follow: String,
    today: Result<String, String>,
    unwritable: String,
    date_help: String,
    date_custom_id: &'static str,
    /// The unit the system's region measures in, as the choice that follows it says.
    system_unit: String,
    dpi_ids: Vec<String>,
    print_dpi: String,
}

impl Texts {
    fn new(app: &HaloPdfApp, draft: &PrefsDraft, ctx: &egui::Context) -> Self {
        use halopdf_engine::dates::DATE_FORMATS;
        let native_pixels = ctx.native_pixels_per_point().unwrap_or(1.0);
        let system_text_scale = halopdf_ui::runtime::env::system_text_scale(ctx).unwrap_or(1.0);
        let auto_percent = ui_scale::percent(ui_scale::drawn(None, system_text_scale, native_pixels));
        let sample = |f: &str| format!("{}   {f}", app.date_text(Some(f)).unwrap_or_default());
        let interface = i18n::current().picker_name(|text| picker_text_is_drawable(ctx, text));
        let bad = app.date_text(None).map(|today| halopdf_engine::dates::unwritable(&today)).unwrap_or_default();
        let unwritable = if bad.is_empty() {
            String::new()
        } else {
            i18n::fmt(
                tl!(
                    "{chars} can't be written into the PDF yet: Fill & Sign text is Western European only. Pick a numeric format such as dd.mm.yyyy."
                ),
                &[("chars", &bad)],
            )
        };
        Self {
            auto_scale: i18n::fmt(tl!("Auto ({percent}%)"), &[("percent", &auto_percent.to_string())]),
            scale_ids: ui_scale::PRESETS.iter().map(|p| (p.to_string(), format!("{p}%"))).collect(),
            date_samples: DATE_FORMATS.iter().map(|f| sample(f)).collect(),
            date_follow: i18n::fmt(tl!("Same as interface ({language})"), &[("language", interface)]),
            today: app.date_text(Some(&draft.date_format)),
            unwritable,
            date_help: i18n::fmt(
                tl!(
                    "yyyy or yy year · m or mm month · mmm or mmmm month name · d or dd day · ddd or dddd weekday. H, h, M, s and t are time letters and can't be used on their own: put {escape} before a letter to show it as is."
                ),
                &[("escape", "\\")],
            ),
            date_custom_id: "custom",
            system_unit: i18n::fmt(tl!("Same as the system ({unit})"), &[("unit", Unit::system().label())]),
            dpi_ids: crate::print_ui::IMAGE_DPI.iter().map(|dpi| format!("{dpi:.0}")).collect(),
            print_dpi: format!("{:.0}", draft.print.dpi),
        }
    }
}

/// The id a choice row reports for the "no value" option of the date language and the interface size.
const AUTO_ID: &str = "auto";
/// The date language option that follows the interface language.
const FOLLOW_ID: &str = "";

/// The app's side of the window: maps rows to the draft and the draft to the app.
struct Prefs<'a> {
    app: &'a mut HaloPdfApp,
    draft: &'a mut PrefsDraft,
    before_reset: &'a mut Option<(String, PrefsDraft)>,
    host: &'a mut DialogHost,
    answers: &'a Answers,
    ctx: &'a egui::Context,
    texts: Texts,
}

impl<'a> Prefs<'a> {
    fn new(
        app: &'a mut HaloPdfApp,
        draft: &'a mut PrefsDraft,
        before_reset: &'a mut Option<(String, PrefsDraft)>,
        host: &'a mut DialogHost,
        answers: &'a Answers,
        ctx: &'a egui::Context,
    ) -> Self {
        let texts = Texts::new(app, draft, ctx);
        Self { app, draft, before_reset, host, answers, ctx, texts }
    }
}

fn rgb(c: [u8; 3]) -> Rgba {
    Rgba([c[0], c[1], c[2], 255])
}

/// Whether the interface can draw a language picker's native name in both the body and semibold faces.
fn picker_text_is_drawable(ctx: &egui::Context, text: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (ctx, text);
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.fonts_mut(|fonts| {
            fonts.has_glyphs(&egui::FontId::proportional(13.0), text)
                && fonts.has_glyphs(&egui::FontId::new(13.0, egui::FontFamily::Name("semibold".into())), text)
        })
    }
}

/// The name a date-language option shows: the language's own name when the fonts can draw it, else English.
fn date_language_picker_name(ctx: &egui::Context, l: &halopdf_engine::dates::DateLanguage) -> &'static str {
    if picker_text_is_drawable(ctx, l.name) { l.name } else { i18n::english_name_for_code(l.code) }
}

impl PreferencesModel for Prefs<'_> {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        self.every_page()
    }

    fn set(&mut self, key: &str, value: PrefValue) {
        // Another change is no longer the page as its reset left it.
        *self.before_reset = None;
        let d = &mut *self.draft;
        match (key, value) {
            ("appearance.mode", PrefValue::Choice(id)) => d.theme = lookup(&theme_table(), &id).unwrap_or(d.theme),
            ("general.language", PrefValue::Choice(id)) => {
                d.language = id;
                // Previews the language; `cancel` installs the saved one again.
                i18n::set_current(Lang::from_pref(&d.language));
            }
            ("general.scale", PrefValue::Choice(id)) => d.ui_scale = id.parse::<u16>().ok().map(|p| f32::from(p) / 100.0),
            ("general.tools_side", PrefValue::Choice(id)) => d.tools_right = lookup(&side_table(), &id).unwrap_or(d.tools_right),
            ("general.rail_side", PrefValue::Choice(id)) => d.rail_right = lookup(&side_table(), &id).unwrap_or(d.rail_right),
            ("general.animation", PrefValue::Choice(id)) => d.animation = lookup(&animation_table(), &id).unwrap_or(d.animation),
            ("general.reopen", PrefValue::Bool(v)) => d.reopen_last_session = v,
            ("general.restore_view", PrefValue::Bool(v)) => d.restore_last_view = v,
            ("general.reload", PrefValue::Bool(v)) => d.reload_changed_files = v,
            ("general.secured_notice", PrefValue::Bool(v)) => d.show_secured_notice = v,
            ("general.recent", PrefValue::Int(v)) => d.recent_limit = usize::try_from(v).unwrap_or(0).min(crate::RECENT_FILES_MAX),
            ("general.title_bar", PrefValue::Bool(v)) => d.system_title_bar = v,
            ("appearance.edge_shadows", PrefValue::Bool(v)) => d.show_page_edge_shadows = v,
            ("view.form_reminder", PrefValue::Bool(v)) => d.show_form_field_reminder = v,
            ("appearance.highlight_fields", PrefValue::Bool(v)) => d.highlight_fields = v,
            ("appearance.reading.mode", PrefValue::Choice(id)) => {
                if id == "custom" {
                    d.custom_reading_colors = true;
                    if d.reading_colors.params.is_none() {
                        d.reading_colors = halopdf_render::ReadingColors::BLACK_ON_WHITE;
                    }
                } else if let Some((.., colors)) = reading_presets().into_iter().find(|(name, ..)| *name == id) {
                    d.custom_reading_colors = false;
                    d.reading_colors = colors;
                }
            }
            ("appearance.reading.text", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.text = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.background", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.background = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.only_black", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.only_black = v;
                }
            }
            ("appearance.reading.line_art", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.line_art = v;
                }
            }
            ("view.mode", PrefValue::Choice(id)) => d.default_mode = lookup(&mode_table(), &id).unwrap_or(d.default_mode),
            ("view.layout", PrefValue::Choice(id)) => d.view_defaults.display = lookup(&layout_table(), &id).unwrap_or(d.view_defaults.display),
            ("view.continuous", PrefValue::Bool(v)) => d.view_defaults.continuous = v,
            ("view.gaps", PrefValue::Bool(v)) => d.view_defaults.page_gaps = v,
            ("view.full_screen_fill", PrefValue::Bool(v)) => d.full_screen_fill = v,
            ("view.full_screen_escape", PrefValue::Bool(v)) => d.full_screen_escape_exits = v,
            ("view.fit", PrefValue::Choice(id)) => d.view_defaults.fit = lookup(&fit_table(), &id).unwrap_or(d.view_defaults.fit),
            ("view.zoom", PrefValue::Int(v)) => {
                d.view_defaults.fit = Fit::None;
                d.view_defaults.zoom = v.clamp(8, 6400) as f64 / 100.0;
            }
            ("view.always", PrefValue::Bool(v)) => d.always_default_view = v,
            ("view.text_links", PrefValue::Bool(v)) => d.text_links = v,
            ("view.show_page_boxes", PrefValue::Bool(on)) => d.show_page_boxes = on,
            ("view.units", PrefValue::Choice(id)) => d.units = lookup(&unit_table(), &id),
            ("view.rulers", PrefValue::Bool(on)) => d.show_rulers = on,
            ("view.scroll_speed", PrefValue::Choice(id)) => d.scroll_speed = lookup(&speed_table(), &id).unwrap_or(d.scroll_speed),
            ("view.invert_middle", PrefValue::Bool(v)) => d.invert_middle_drag = v,
            ("comment.author", PrefValue::Text(v)) => d.author = v.chars().take(crate::MAX_AUTHOR_CHARS).collect(),
            ("comment.hide_hover", PrefValue::Bool(v)) => d.hide_empty_highlight_hover = v,
            ("fill.flatten", PrefValue::Bool(v)) => d.flatten_fill_sign_on_save = v,
            ("fill.ask_lock", PrefValue::Bool(v)) => d.ask_to_lock_signatures = v,
            ("fill.date_preset", PrefValue::Choice(id)) => {
                if id != self.texts.date_custom_id {
                    d.date_format = id;
                }
            }
            ("fill.date_language", PrefValue::Choice(id)) => d.date_language = (id != FOLLOW_ID).then_some(id),
            ("print.collate", PrefValue::Bool(v)) => d.print.collate = v,
            ("print.colour", PrefValue::Choice(id)) => d.print.grayscale = lookup(&colour_table(), &id).unwrap_or(d.print.grayscale),
            ("print.content", PrefValue::Choice(id)) => d.print.content = lookup(&content_table(), &id).unwrap_or(d.print.content),
            ("print.as_image", PrefValue::Bool(v)) => d.print.as_image = v,
            ("print.dpi", PrefValue::Choice(id)) => {
                d.print.dpi = id.parse().ok().filter(|dpi| crate::print_ui::IMAGE_DPI.contains(dpi)).unwrap_or(d.print.dpi);
            }
            _ => {}
        }
    }

    fn custom_row(&mut self, ui: &mut Ui, key: &str) -> bool {
        if key != "fill.date_pattern" {
            return false;
        }
        let before = self.draft.date_format.clone();
        let mut text = self.draft.date_format.clone();
        // The pattern stands in the group's column as its other settings do, what it gives today under it.
        Field::new(tl!("Pattern")).show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| {
                TextField::new(tl!("Pattern"), Bind::bound(&mut text)).limit(halopdf_engine::dates::MAX_DATE_FORMAT_CHARS).show(ui);
                let (tone, line) = match &self.texts.today {
                    Ok(today) => (Tone::Info, i18n::fmt(tl!("Today: {date}"), &[("date", today)])),
                    Err(e) => (Tone::Bad, e.clone()),
                };
                Notice::new(tone, Label::from(line)).layout(NoticeLayout::Inline).show(ui);
                if !self.texts.unwritable.is_empty() {
                    Notice::new(Tone::Warn, Label::from(self.texts.unwritable.clone())).layout(NoticeLayout::Inline).show(ui);
                }
            });
        });
        self.draft.date_format = text;
        let changed = self.draft.date_format != before;
        if changed {
            *self.before_reset = None;
        }
        changed
    }

    fn custom_page(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }

    fn reset_page(&mut self, page: &str) {
        *self.before_reset = Some((page.to_owned(), self.draft.clone()));
        self.set_page(page, PrefsDraft::defaults());
    }

    fn page_at_defaults(&self, page: &str) -> bool {
        let mut reset = self.draft.clone();
        reset.take_page(page, PrefsDraft::defaults());
        reset == *self.draft
    }

    fn can_undo_reset(&self, page: &str) -> bool {
        self.before_reset.as_ref().is_some_and(|(reset, _)| reset == page)
    }

    fn undo_reset(&mut self, page: &str) {
        if let Some((_, before)) = self.before_reset.take_if(|(reset, _)| reset == page) {
            self.set_page(page, before);
        }
    }

    fn open_page(&mut self, page: &str) {
        if page == pages::SHORTCUTS {
            self.app.open_shortcuts(self.ctx);
        }
    }

    fn nested(&mut self, ui: &mut Ui) {
        self.host.run(ui);
        let answered = self.answers.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default();
        for (key, colour) in answered {
            self.set_color(&key, colour);
        }
    }

    fn nested_open(&self) -> bool {
        !self.host.is_empty()
    }
}

impl PreferencesDraft for Prefs<'_> {
    fn differs(&self) -> bool {
        let mut saved = PrefsDraft::from_app(self.app);
        // Opening the custom colour controls is a UI choice, even if no colour has changed.
        saved.custom_reading_colors = self.draft.custom_reading_colors;
        *self.draft != saved
    }

    fn can_ok(&self) -> bool {
        self.texts.today.is_ok()
    }

    fn apply(&mut self) -> Result<(), String> {
        let d = self.draft.clone();
        self.app.date_text(Some(&d.date_format))?;
        let old_defaults = self.app.view_defaults;
        let old_always = self.app.always_default_view;

        // The date settings can still be refused by the session; they go first so a failure leaves the app unchanged.
        self.app.session.set_date_format(&d.date_format).map_err(|_| tl!("The date pattern can't be used.").to_string())?;
        self.app.session.set_date_language(d.date_language.as_deref()).map_err(|_| tl!("The date language can't be used.").to_string())?;

        self.app.set_theme_preference(d.theme);
        self.app.language = d.language;
        i18n::set_current(Lang::from_pref(&self.app.language));
        self.app.ui_scale = d.ui_scale;
        crate::side_panels::set_tools_on_right(self.app, d.tools_right)?;
        crate::side_panels::set_rail_side(self.app, if d.rail_right { DockSide::End } else { DockSide::Start })?;
        self.app.animation_effects = d.animation;
        self.app.reopen_last_session = d.reopen_last_session;
        self.app.restore_last_view = d.restore_last_view;
        self.app.reload_changed_files = d.reload_changed_files;
        self.app.show_secured_notice = d.show_secured_notice;
        self.app.recent_limit = d.recent_limit;
        crate::home::recent::trim(&mut self.app.recent, d.recent_limit);
        let title_bar = if d.system_title_bar { TitleBarPref::System } else { TitleBarPref::Integrated };
        if title_bar != self.app.title_bar_choice {
            self.app.title_bar_choice = title_bar;
            self.app.set_title_bar_choice(self.ctx, title_bar);
            self.app.applied_title_bar = Some(title_bar);
        }
        self.app.show_page_edge_shadows = d.show_page_edge_shadows;
        self.app.set_reading_colors(d.reading_colors);
        self.app.default_mode = d.default_mode;
        self.app.view_defaults = d.view_defaults;
        self.app.full_screen_fill = d.full_screen_fill;
        self.app.full_screen_escape_exits = d.full_screen_escape_exits;
        self.app.show_form_field_reminder = d.show_form_field_reminder;
        self.app.highlight_fields = d.highlight_fields;
        self.app.always_default_view = d.always_default_view;
        self.app.text_links = d.text_links;
        self.app.set_units(d.units);
        self.app.show_rulers = d.show_rulers;
        self.app.show_page_boxes = d.show_page_boxes;
        self.app.scroll_speed = d.scroll_speed;
        self.app.invert_middle_drag = d.invert_middle_drag;
        self.app.comment_prefs.author = d.author;
        self.app.comment_prefs.hide_empty_highlight_hover = d.hide_empty_highlight_hover;
        self.app.flatten_fill_sign_on_save = d.flatten_fill_sign_on_save;
        self.app.ask_to_lock_signatures = d.ask_to_lock_signatures;

        let print = &mut self.app.print_draft;
        PrintDefaults { collate: print.collate, grayscale: print.grayscale, content: print.content, as_image: print.as_image, dpi: print.dpi } =
            d.print;

        let defaults = self.app.view_defaults;
        let changes = ViewPrefChanges {
            always_reset: old_always != self.app.always_default_view,
            layout: old_defaults.display != defaults.display,
            continuous: old_defaults.continuous != defaults.continuous,
            gaps: old_defaults.page_gaps != defaults.page_gaps,
            fit: old_defaults.fit != defaults.fit,
            zoom: old_defaults.zoom != defaults.zoom,
        };
        if self.app.always_default_view && changes.any() {
            for view in &mut self.app.views {
                apply_view_pref_changes(view, &defaults, changes);
            }
        } else if let Some(view) = self.app.active.and_then(|i| self.app.views.get_mut(i)) {
            apply_view_pref_changes(view, &defaults, ViewPrefChanges { always_reset: false, ..changes });
        }
        Ok(())
    }

    fn cancel(&mut self) {
        i18n::set_current(Lang::from_pref(&self.app.language));
    }
}

impl Prefs<'_> {
    /// Gives the page `page` the settings it has in `other`, a new interface language at once.
    fn set_page(&mut self, page: &str, other: PrefsDraft) {
        self.draft.take_page(page, other);
        i18n::set_current(Lang::from_pref(&self.draft.language));
    }
}

#[derive(Clone, Copy, Default)]
struct ViewPrefChanges {
    always_reset: bool,
    layout: bool,
    continuous: bool,
    gaps: bool,
    fit: bool,
    zoom: bool,
}

impl ViewPrefChanges {
    /// Whether any default or the "always" switch changed.
    fn any(self) -> bool {
        self.always_reset || self.layout || self.continuous || self.gaps || self.fit || self.zoom
    }
}

fn apply_view_pref_changes(view: &mut crate::DocView, defaults: &ViewDefaults, changes: ViewPrefChanges) {
    if changes.always_reset || changes.gaps {
        view.view.page_gaps = defaults.page_gaps;
    }
    if let Some(saved) = view.saved_display_mut() {
        if changes.always_reset || changes.layout {
            saved.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            saved.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            saved.fit = defaults.fit;
            if defaults.fit == Fit::None {
                saved.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            saved.fit = Fit::None;
            saved.zoom = defaults.zoom;
        }
    } else {
        // The page view's next pass takes the display, fit and zoom from its state and keeps the current page in view.
        let shown = &mut view.view;
        if changes.always_reset || changes.layout {
            shown.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            shown.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            shown.fit = defaults.fit;
            if defaults.fit == Fit::None {
                shown.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            shown.fit = Fit::None;
            shown.zoom = defaults.zoom;
        }
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use super::*;

    /// The keys of the settings before the pages were categories: five pages, two of them long.
    const OLD_KEYS: [&str; 40] = [
        "appearance.edge_shadows",
        "appearance.highlight_fields",
        "appearance.reading.background",
        "appearance.reading.line_art",
        "appearance.reading.mode",
        "appearance.reading.only_black",
        "appearance.reading.text",
        "comment.author",
        "comment.hide_hover",
        "fill.ask_lock",
        "fill.date_language",
        "fill.date_pattern",
        "fill.date_preset",
        "fill.flatten",
        "general.animation",
        "general.language",
        "general.rail_side",
        "general.recent",
        "general.reload",
        "general.reopen",
        "general.restore_view",
        "general.scale",
        "general.secured_notice",
        "general.title_bar",
        "general.tools_side",
        "view.always",
        "view.continuous",
        "view.fit",
        "view.form_reminder",
        "view.full_screen_escape",
        "view.full_screen_fill",
        "view.gaps",
        "view.invert_middle",
        "view.layout",
        "view.mode",
        "view.scroll_speed",
        "view.show_page_boxes",
        "view.text_links",
        "view.units",
        "view.zoom",
    ];

    /// `run` on the model of an open window over a fresh app, in a pass of egui, as the window runs it.
    fn with_prefs(run: impl Fn(&mut Prefs<'_>)) {
        let mut app = HaloPdfApp::for_unit_tests();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        let mut session = PreferencesSession::new(&app);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            let PreferencesSession { draft, before_reset, host, answers, .. } = &mut session;
            run(&mut Prefs::new(&mut app, draft, before_reset, host, answers, &ctx));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn every_setting_is_on_one_page_and_no_page_is_long() {
        with_prefs(|prefs| {
            let pages = prefs.pages();
            let keys: Vec<&str> = pages.iter().flat_map(|page| &page.groups).flat_map(|group| &group.rows).map(|row| row.key).collect();
            for key in OLD_KEYS {
                assert_eq!(keys.iter().filter(|k| **k == key).count(), 1, "{key}");
            }
            let mut added: Vec<&str> = keys.iter().copied().filter(|key| !OLD_KEYS.contains(key)).collect();
            added.sort_unstable();
            assert_eq!(added, ["appearance.mode", "print.as_image", "print.collate", "print.colour", "print.content", "print.dpi", "view.rulers"]);
            for page in &pages {
                assert!(page.icon.is_some() && page.section.is_some(), "{} is among the categories", page.id);
                assert!(page.elsewhere || (1..=10).contains(&page.groups.iter().map(|g| g.rows.len()).sum::<usize>()), "{}", page.id);
            }
        });
    }

    /// Reset and its undo reach every setting of a page: a setting left out of `take_page` would keep its value.
    #[test]
    fn a_reset_reaches_every_setting_of_its_page() {
        with_prefs(|prefs| {
            let pages: Vec<String> = prefs.pages().iter().map(|page| page.id.to_owned()).collect();
            for page in pages {
                prefs.reset_page(&page);
                let fresh = prefs.draft.clone();
                let changes = prefs.pages().iter().find(|shown| shown.id == page).map(changed_values).unwrap_or_default();
                for (key, value) in changes {
                    prefs.set(&key, value.clone());
                    assert!(*prefs.draft != fresh, "{key} changes with {value:?}");
                    assert!(!prefs.page_at_defaults(&page), "{key} is no setting of {page}");
                    let changed = prefs.draft.clone();
                    prefs.reset_page(&page);
                    assert!(*prefs.draft == fresh && prefs.page_at_defaults(&page), "{key} is reset with {page}");
                    assert!(prefs.can_undo_reset(&page));
                    prefs.undo_reset(&page);
                    assert!(*prefs.draft == changed, "{key} comes back");
                    prefs.reset_page(&page);
                }
            }
        });
    }

    /// Another value for each row of `page` that has one of its own.
    fn changed_values(page: &PageSpec<'_>) -> Vec<(String, PrefValue)> {
        use halopdf_ui::patterns::preferences::RowKind;
        let mut values = Vec::new();
        for row in page.groups.iter().flat_map(|group| &group.rows).filter(|row| row.enabled) {
            let value = match &row.kind {
                RowKind::Bool(on) => PrefValue::Bool(!on),
                RowKind::Int { value, .. } => PrefValue::Int(value + 1),
                RowKind::Text(text) => PrefValue::Text(format!("{text}x")),
                RowKind::Choice { value, options, .. } => {
                    let other = options.iter().filter_map(|option| option.value()).find(|id| *id != value && **id != "custom");
                    PrefValue::Choice((*other.unwrap_or_else(|| panic!("{} has one option", row.key))).to_owned())
                }
                _ => continue,
            };
            values.push((row.key.to_owned(), value));
        }
        values
    }
}
