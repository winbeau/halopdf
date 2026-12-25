//! The font and paragraph controls of the ribbon's Home tab, over what Format text formats: the paragraph open in the
//! editor, the added text being typed or selected, or the style the next added text gets ([`super::current`]). With none
//! of them the controls are off and say what to do; what a target can't take is off with the reason
//! ([`super::unsupported`]). A pick is applied as one change ([`super::apply`]).

use egui::Ui;
use halopdf_behavior::{IconId, Mixed, Preview};
#[cfg(not(target_arch = "wasm32"))]
use halopdf_font_manager::picker::{FontPicker, FontPickerKind, FontPickerSettings, HostFontGroup, HostFontRow};
use halopdf_text::ui::character::COLOR_KEY;
use halopdf_theme::Srgba;
use halopdf_ui::buttons::{IconButton, PopupMark, ToggleButton};
use halopdf_ui::contract::{Bind, Entry, Gap, MemoProps, PopupKind, Props, Show as _, ShowContainer as _, Sizing, TooltipSpec, Trigger, clicked};
use halopdf_ui::layout_components::Row;
use halopdf_ui::menu::Menu;
use halopdf_ui::pickers::ComboBox;
use halopdf_ui::primitives::{IconMark, IconSpec};
use halopdf_ui::runtime::requests::ColorRequest;
use halopdf_ui::style::DataColor;

use super::chosen::Chosen;
pub(crate) use super::keys::FormatKey;
use super::{
    BaselinePosition, CHAR_SPACINGS, CharacterChange, Current, EditEvent, FontPick, Format, FormatControl, FormatTextChange, HaloPdfApp,
    LINE_SPACINGS, LineSpacing, PARAGRAPH_SPACINGS, PanelAlign, ParagraphChange, SIZE_RANGE, SIZES, Target, Values, apply, chosen, current,
    font_rows, next_size, painter, preview, recolour, unsupported, values,
};

/// The alignments of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(crate) enum Alignment {
    /// To the left.
    Left,
    /// In the middle.
    Center,
    /// To the right.
    Right,
    /// To both sides.
    Justify,
}

impl Alignment {
    fn panel(self) -> PanelAlign {
        match self {
            Alignment::Left => PanelAlign::Left,
            Alignment::Center => PanelAlign::Center,
            Alignment::Right => PanelAlign::Right,
            Alignment::Justify => PanelAlign::JustifyLeft,
        }
    }
}

/// What a control of the ribbon asks for.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(crate) enum Pick {
    /// Format painter's button.
    Painter,
    /// Clear formatting.
    Clear,
    /// The Font dialog.
    FontDialog,
    /// The installed family the font list is on, to show on the page; `None` once it is on none.
    Preview(Option<String>),
    /// An installed family, in the style picked with it.
    Family(String, Option<String>),
    /// The key of a row above the installed families.
    HostFont(String),
    /// A size in points.
    Size(f64),
    /// The next size up, or down; letters of several sizes each go to the next of their own.
    Step(bool),
    /// Bold on or off.
    Bold(bool),
    /// Italic on or off.
    Italic(bool),
    /// Underline on or off.
    Underline(bool),
    /// Strikethrough on or off.
    Strike(bool),
    /// Superscript on or off.
    Superscript(bool),
    /// Subscript on or off.
    Subscript(bool),
    /// The colour picker for the text.
    Color,
    /// An alignment.
    Align(Alignment),
    /// The line spacing as a multiple; 0 is the paragraph's own.
    LineSpacing(f64),
    /// The space after a paragraph, in points.
    ParagraphSpacing(f64),
    /// The space between characters, in points.
    CharSpacing(f64),
    /// The width of the letters, in percent.
    Scale(f64),
}

impl Pick {
    /// The changes that do it; none for a colour, which its picker answers later, for a step in size, which depends on the size
    /// there is, nor for what isn't a change of one value.
    fn changes(self) -> Vec<FormatTextChange> {
        use CharacterChange as C;
        let position = |on: bool, script| C::Position(if on { script } else { BaselinePosition::Normal });
        let character = match self {
            Pick::Family(family, style) => {
                let style = style.map(|style| FormatTextChange::Character(C::Style(style)));
                return std::iter::once(FormatTextChange::Character(C::Family(family))).chain(style).collect();
            }
            Pick::HostFont(key) => return vec![FormatTextChange::HostFont(key)],
            Pick::Align(align) => return vec![FormatTextChange::Paragraph(ParagraphChange::Align(align.panel()))],
            Pick::LineSpacing(times) => {
                return vec![FormatTextChange::LineSpacing(if times == 0.0 { LineSpacing::Auto } else { LineSpacing::Multiple(times as f32) })];
            }
            Pick::ParagraphSpacing(points) => return vec![FormatTextChange::Paragraph(ParagraphChange::SpaceAfter(points as f32))],
            Pick::Color | Pick::Step(_) | Pick::Painter | Pick::Clear | Pick::Preview(_) | Pick::FontDialog => return Vec::new(),
            Pick::Size(points) => C::Size(points as f32),
            Pick::Bold(on) => C::FauxBold(on),
            Pick::Italic(on) => C::FauxItalic(on),
            Pick::Underline(on) => C::Underline(on),
            Pick::Strike(on) => C::Strikethrough(on),
            Pick::Superscript(on) => position(on, BaselinePosition::Superscript),
            Pick::Subscript(on) => position(on, BaselinePosition::Subscript),
            Pick::CharSpacing(points) => C::CharSpacing(points as f32),
            Pick::Scale(percent) => C::HorizontalScale(percent as f32),
        };
        vec![FormatTextChange::Character(character)]
    }
}

/// Applies `pick` to what Format text formats now, as one change.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, pick: Pick) {
    match &pick {
        Pick::FontDialog => return crate::dialogs::font::open(app),
        Pick::Painter => return painter::press(app, ctx),
        Pick::Clear => return painter::clear(app, ctx),
        #[cfg(not(target_arch = "wasm32"))]
        Pick::Preview(family) => return preview::show(app, family.as_deref()),
        #[cfg(not(target_arch = "wasm32"))]
        Pick::Family(family, _) => {
            preview::pick(app);
            note_font(app, family);
        }
        _ => {}
    }
    let Some(Current { view, target, format, .. }) = current(app) else { return };
    let pick = match (pick, format.text.size) {
        (Pick::Step(up), Some(size)) => match next_size(size, up) {
            Some(size) => Pick::Size(size),
            None => return,
        },
        (Pick::Step(up), None) => {
            match target {
                Target::Paragraph(mut ed) => {
                    if ed.step_sizes(up) {
                        app.format_open_text(ctx, view, *ed);
                    }
                }
                Target::Several(all) => {
                    let stepped = all.into_iter().filter_map(|mut ed| ed.step_sizes(up).then(|| ed.with_its_edit())).collect();
                    app.format_several(ctx, view, stepped);
                }
                _ => {}
            }
            return;
        }
        // The size box says its value again when it is left.
        (Pick::Size(picked), Some(size)) if (picked - size).abs() < 0.01 => return,
        (pick, _) => pick,
    };
    if pick == Pick::Color {
        let [r, g, b] = target.look().color.map(|v| v as f32);
        let request = ColorRequest::new(COLOR_KEY, Srgba::rgb(r, g, b)).title(tl!("Text color"));
        let which = target.recolour();
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, move |app, ctx, color| recolour(ctx, app, view, which, color));
        return;
    }
    let label = tl!("Format text");
    let edits: Vec<_> = pick.changes().into_iter().map(|change| EditEvent::set(Mixed::Mixed, change, label.into(), None)).collect();
    apply(ctx, app, view, target, &edits);
}

/// Puts the installed `family` first among those picked before. A name typed in part, or of a font that isn't here, is no font
/// that was used.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn note_font(app: &mut HaloPdfApp, family: &str) {
    if app.installed_face(family, None, (false, false)).is_some() {
        app.recent_fonts.retain(|recent| recent != family);
        app.recent_fonts.insert(0, family.to_owned());
        app.recent_fonts.truncate(RECENT_FONTS);
    }
}

/// How many of the families picked before the font list has above the others.
pub(crate) const RECENT_FONTS: usize = 8;

/// What the controls show. A value that differs across the selection is `None`.
#[derive(MemoProps)]
pub(crate) struct Shown {
    /// Whether Format painter's brush is in hand, and whether there is a format to take.
    pub(crate) painting: bool,
    pub(crate) can_copy: bool,
    /// Why the text selected on the page can't be formatted.
    pub(crate) not: Option<&'static str>,
    /// Why there is no format to clear.
    clear_off: Option<String>,
    /// The keys that do the same as a control, as the keymap has them now, by what they do.
    #[memo_props(hash = "a fieldless enum and plain text")]
    keys: Vec<(FormatKey, halopdf_keymap::Chord)>,
    /// The font's name; empty when it is mixed.
    family: String,
    size: Option<f64>,
    color: Option<Srgba>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    superscript: Option<bool>,
    subscript: Option<bool>,
    align: Option<Alignment>,
    line_spacing: Option<f64>,
    paragraph_spacing: Option<f64>,
    char_spacing: Option<f64>,
    /// The controls that are off, each with why.
    #[memo_props(hash = "a fieldless enum and plain text")]
    off: Vec<(FormatControl, String)>,
    #[cfg(not(target_arch = "wasm32"))]
    fonts: Fonts,
}

/// The fonts the font box lists.
#[cfg(not(target_arch = "wasm32"))]
#[derive(MemoProps)]
pub(crate) struct Fonts {
    /// The page's fonts, by resource and face.
    sources: Vec<(String, String)>,
    /// Whether the paragraph can keep the fonts it has.
    keep_source: bool,
    /// The key of the row shown as current, when it is none of the installed families.
    current: Option<String>,
    /// Whether installed fonts were found; `None` while they are looked for.
    found: Option<bool>,
    /// Which scan of the installed fonts the catalogue is of: where it lies and how many files it has.
    scan: (usize, usize),
    /// The families picked before, the last one first.
    recent: Vec<String>,
    /// The installed families Chinese is usually set in, each with its name in the interface.
    usual: Vec<(String, String)>,
    /// The installed families.
    #[memo_props(covered_by = "scan", reason = "a scan makes a new catalogue, which nothing changes after")]
    catalog: std::sync::Arc<halopdf_font_catalog::Catalog>,
}

/// The installed fonts: where their catalogue lies and how many they are, and the catalogue.
#[cfg(not(target_arch = "wasm32"))]
type Listed = ((usize, usize), std::sync::Arc<halopdf_font_catalog::Catalog>);

#[cfg(not(target_arch = "wasm32"))]
impl Fonts {
    /// The fonts there are for `target` among those of its page, `sources`, of which `font` is the row it is in.
    pub(crate) fn of(app: &mut HaloPdfApp, target: &Target, font: Option<&FontPick>, sources: Vec<(String, String)>) -> Self {
        let recent = app.recent_fonts.clone();
        let mut fonts = Fonts {
            keep_source: !target.paragraphs_of_page().is_empty(),
            current: font.map(FontPick::key),
            found: None,
            scan: (0, 0),
            catalog: no_fonts().clone(),
            recent,
            usual: app.installed_document_fonts(false).map(super::names::usual).unwrap_or_default(),
            sources,
        };
        fonts.list(app.installed_document_fonts(false).map(Self::listed));
        fonts
    }

    /// The installed fonts as the list takes them: where their catalogue lies and how many there are, and the catalogue.
    pub(crate) fn listed(installed: &crate::files::InstalledFonts) -> Listed {
        ((std::sync::Arc::as_ptr(&installed.catalog).addr(), installed.files.len()), installed.catalog.clone())
    }

    /// Lists the installed fonts, once they are known.
    pub(crate) fn list(&mut self, listed: Option<Listed>) {
        if let Some((scan, catalog)) = listed.filter(|(scan, _)| *scan != self.scan || self.found.is_none()) {
            (self.scan, self.catalog, self.found) = (scan, catalog, Some(scan.1 > 0));
        }
    }

    /// What the font of the row `pick` is called.
    pub(crate) fn name_of(&self, pick: &FontPick) -> Option<String> {
        match pick {
            FontPick::Family(family) => Some(family.label().to_owned()),
            FontPick::Resource(resource) => self.sources.iter().find(|(own, _)| own == resource).map(|(_, face)| face.clone()),
            _ => None,
        }
    }

    /// None of the rows above the installed families is current any more, but that of `key` if there is one.
    pub(crate) fn pick(&mut self, key: Option<String>) {
        self.current = key;
    }
}

/// The catalogue of the font box before the installed fonts are known.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn no_fonts() -> &'static std::sync::Arc<halopdf_font_catalog::Catalog> {
    static EMPTY: std::sync::OnceLock<std::sync::Arc<halopdf_font_catalog::Catalog>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(|| {
        let catalog = std::sync::Arc::new(halopdf_font_catalog::Catalog::of_files(Vec::new()));
        let _ = catalog.families();
        catalog
    })
}

/// Every control of the two groups.
const CONTROLS: [FormatControl; 13] = [
    FormatControl::Font,
    FormatControl::Size,
    FormatControl::Color,
    FormatControl::Align,
    FormatControl::Bold,
    FormatControl::Italic,
    FormatControl::Underline,
    FormatControl::Superscript,
    FormatControl::Subscript,
    FormatControl::LineSpacing,
    FormatControl::ParagraphSpacing,
    FormatControl::HorizontalScale,
    FormatControl::CharSpacing,
];

impl Shown {
    /// What the controls show now: the values of what Format text formats, or every control off.
    pub(crate) fn of(app: &mut HaloPdfApp, ctx: &egui::Context) -> Self {
        let painting = app.painter.is_some();
        let keys = FormatKey::ALL.into_iter().filter_map(|key| Some((key, key.chord(ctx)?))).collect();
        let Some(Current { target, format, sources, .. }) = current(app) else {
            return Shown { painting, keys, ..Self::off_for(chosen::why_not(app)) };
        };
        let Values { character, paragraph, line_spacing, font } = values(&target, &format, &sources);
        let position = character.position;
        let is = |wanted: BaselinePosition| position.map(|position| position == wanted);
        #[cfg(not(target_arch = "wasm32"))]
        let fonts = Fonts::of(app, &target, font.as_ref(), sources);
        #[cfg(target_arch = "wasm32")]
        let _ = font;
        Shown {
            painting,
            can_copy: painter::can_copy(Some(&target)),
            not: None,
            clear_off: matches!(&target, Target::Paragraph(ed) if ed.over_scan())
                .then(|| tl!("Text on a scan has no formatting of its own to clear").to_owned()),
            keys,
            family: character.family.clone().unwrap_or_default(),
            size: character.size.map(f64::from),
            color: character.color.map(Srgba::from),
            bold: character.faux_bold,
            italic: character.faux_italic,
            underline: character.underline,
            strike: character.strikethrough,
            superscript: is(BaselinePosition::Superscript),
            subscript: is(BaselinePosition::Subscript),
            align: paragraph.align.map(|align| match align {
                PanelAlign::Left => Alignment::Left,
                PanelAlign::Center => Alignment::Center,
                PanelAlign::Right => Alignment::Right,
                _ => Alignment::Justify,
            }),
            line_spacing: line_spacing.map(|spacing| if let LineSpacing::Multiple(times) = spacing { f64::from(times) } else { 0.0 }),
            paragraph_spacing: paragraph.space_after.map(f64::from),
            char_spacing: character.char_spacing.map(f64::from),
            off: reasons(&target),
            #[cfg(not(target_arch = "wasm32"))]
            fonts,
        }
    }

    /// What the bar beside the text selected on the page shows of it, `chosen`: whether it is bold, and its colour.
    pub(crate) fn of_selection(ctx: &egui::Context, chosen: Option<&Chosen>) -> Self {
        let keys = FormatKey::ALL.into_iter().filter_map(|key| Some((key, key.chord(ctx)?))).collect();
        let target = match chosen {
            Some(Chosen::Text(all)) if !all.is_empty() => super::selected_target(all),
            Some(Chosen::Not(why)) => return Shown { keys, ..Self::off_for(Some(why)) },
            _ => return Shown { keys, ..Self::off() },
        };
        let format = Format::of(&target, &[]);
        let character = values(&target, &format, &[]).character;
        Shown { keys, bold: character.faux_bold, color: character.color.map(Srgba::from), off: reasons(&target), ..Self::off() }
    }

    /// Nothing to format: every control is off and says how to choose some text.
    pub(crate) fn off() -> Self {
        Self::off_for(None)
    }

    /// Every control off, for the reason `not` where text is selected that can't be formatted.
    fn off_for(not: Option<&'static str>) -> Self {
        let why = not.unwrap_or(tl!("Select the text to format first"));
        Shown {
            painting: false,
            can_copy: false,
            not,
            clear_off: None,
            keys: Vec::new(),
            family: String::new(),
            size: None,
            color: None,
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strike: Some(false),
            superscript: Some(false),
            subscript: Some(false),
            align: None,
            line_spacing: None,
            paragraph_spacing: None,
            char_spacing: None,
            off: CONTROLS.iter().map(|&control| (control, why.to_owned())).collect(),
            #[cfg(not(target_arch = "wasm32"))]
            fonts: Fonts {
                sources: Vec::new(),
                keep_source: false,
                current: None,
                found: None,
                scan: (0, 0),
                recent: Vec::new(),
                usual: Vec::new(),
                catalog: no_fonts().clone(),
            },
        }
    }

    /// The tooltip of a control called `name` that `key` does the same as: "Bold (⌘B)", as every command's says its key.
    pub(crate) fn tip(&self, ui: &Ui, name: &str, key: Option<FormatKey>) -> String {
        let chord = key.and_then(|key| self.keys.iter().find(|(own, _)| *own == key));
        let os = halopdf_ui::runtime::windows::os_of(ui.ctx());
        chord.map_or_else(|| name.to_owned(), |(_, chord)| halopdf_ui::contract::tooltip::with_chord(name, chord, os))
    }

    /// Why `control` is off.
    fn reason(&self, control: FormatControl) -> Option<&str> {
        self.off.iter().rev().find(|(off, _)| *off == control).map(|(_, why)| why.as_str())
    }
}

/// The controls `target` can't have used on it, each with why.
fn reasons(target: &Target) -> Vec<(FormatControl, String)> {
    unsupported(target).into_iter().map(|(control, why)| (control, why.to_owned())).collect()
}

/// Why `control` can't be used on `target`.
pub(crate) fn why_off(target: &Target, control: FormatControl) -> Option<String> {
    reasons(target).into_iter().rev().find(|(off, _)| *off == control).map(|(_, why)| why)
}

/// `component`, whose tooltip is `tip`, off for `reason` when there is one, which the tooltip says below that.
fn gated<P: Props>(component: P, tip: &str, reason: Option<&str>) -> P {
    let spec = TooltipSpec::new(tip.to_owned());
    match reason {
        Some(why) => component.enabled(false).tooltip(spec.disabled_text(format!("{tip}\n{why}"))),
        None => component.tooltip(spec),
    }
}

/// `component`, whose name stands beside it, off for `reason` when there is one, which is its tooltip then.
pub(crate) fn off_for<P: Props>(component: P, name: &str, reason: Option<&str>) -> P {
    match reason {
        Some(why) => component.enabled(false).tooltip(TooltipSpec::new(name.to_owned()).disabled_text(why.to_owned())),
        None => component,
    }
}

/// A button that shows and changes one on/off value, and the key that does the same.
fn toggle(ui: &mut Ui, shown: &Shown, control: FormatControl, on: Option<bool>, (name, icon, key): Named) -> Option<bool> {
    let value = on.map_or(Mixed::Mixed, Mixed::Same);
    let button = ToggleButton::new(name, Bind::given(value)).icon(IconId::new(icon)).icon_only();
    gated(button, &shown.tip(ui, name, key), shown.reason(control)).show(ui).events.committed().copied()
}

/// The name of a control, its icon, and the key that does the same.
type Named = (&'static str, &'static str, Option<FormatKey>);

/// The font box and the font size.
pub(crate) fn font_row(ui: &mut Ui, shown: &Shown, larger_smaller: bool) -> Option<Pick> {
    let mut picked = None;
    Row::new().gap(Gap::Tight).show(ui, |ui, _| {
        picked = font_box(ui, shown);
        let sizes: Vec<Entry<String>> = SIZES.iter().map(|size| size_text(*size)).map(|text| Entry::new(text.clone(), text)).collect();
        let text = shown.size.map(size_text).unwrap_or_default();
        let name = tl!("Font size");
        let size = gated(ComboBox::new(name, Bind::given(text), &sizes), name, shown.reason(FormatControl::Size)).show(ui);
        let typed = size.edit.events.committed().and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok());
        if let Some(size) = typed.filter(|size| SIZE_RANGE.contains(size)) {
            picked = Some(Pick::Size(size));
        }
        if larger_smaller {
            let steps = [
                (tl!("Increase font size"), "fluent-font-increase", FormatKey::Larger),
                (tl!("Decrease font size"), "fluent-font-decrease", FormatKey::Smaller),
            ];
            for (name, icon, key) in steps {
                let up = key == FormatKey::Larger;
                let tip = shown.tip(ui, name, Some(key));
                let button = gated(IconButton::new(IconId::new(icon)).label(name), &tip, shown.reason(FormatControl::Size));
                let last = shown.size.is_some_and(|now| next_size(now, up).is_none());
                let button = if last { button.enabled(false) } else { button };
                if clicked(&button.show(ui).response) {
                    picked = Some(Pick::Step(up));
                }
            }
            let name = tl!("Clear formatting");
            let off = shown.reason(FormatControl::Size).or(shown.clear_off.as_deref());
            let button = gated(IconButton::new(IconId::new("fluent-text-clear-formatting")).label(name), name, off);
            if clicked(&button.show(ui).response) {
                picked = Some(Pick::Clear);
            }
        }
    });
    picked
}

/// A size as the box shows it: as many decimals as it needs, two at most.
pub(crate) fn size_text(size: f64) -> String {
    let text = format!("{size:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(not(target_arch = "wasm32"))]
fn font_box(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    font_list(ui, &shown.fonts, (&shown.family, shown.reason(FormatControl::Font)), true)
}

/// What the key of a family among the usual ones starts with, before the family.
#[cfg(not(target_arch = "wasm32"))]
const USUAL: &str = "family:";

/// The font box with the list of `fonts`, on `family` (empty for several), off for `reason`. With `all` its list can also load
/// fonts and go back to the text's own.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn font_list(ui: &mut Ui, fonts: &Fonts, (family, reason): (&str, Option<&str>), all: bool) -> Option<Pick> {
    use halopdf_font_manager::picker::HostFontKind;
    let name = tl!("Font");
    let mut groups = font_rows(&fonts.sources, (fonts.keep_source, fonts.current.as_deref()), fonts.found);
    if !fonts.usual.is_empty() {
        let rows = fonts.usual.iter().map(|(family, name)| HostFontRow::face(format!("{USUAL}{family}"), name.clone(), None)).collect();
        groups.insert(1.min(groups.len()), (Some(tl!("Common Chinese fonts")), rows));
    }
    if !all {
        groups.iter_mut().for_each(|(_, rows)| rows.retain(|row| matches!(row.kind, HostFontKind::Face(_))));
        groups.retain(|(_, rows)| !rows.is_empty());
    }
    let groups: Vec<HostFontGroup<'_>> = groups.iter().map(|(heading, rows)| HostFontGroup::new(heading.map(Into::into), rows)).collect();
    let mut settings = FontPickerSettings::default();
    (settings.recent, settings.recent_limit) = (fonts.recent.clone(), RECENT_FONTS);
    // Off, the box is empty and says nothing; of a text with several fonts it says so to a screen reader.
    let family = if family.is_empty() && reason.is_none() { Mixed::Mixed } else { Mixed::Same(family.to_owned()) };
    let mut picker = FontPicker::new(name, Bind::given(family), &fonts.catalog).host(&groups).blank_mixed();
    // Word's font box: each family in its own face, those picked before first of all.
    picker = picker.kind(FontPickerKind::Plain).names_in_face().settings(Bind::given(settings));
    if let Some(key) = &fonts.current {
        picker = picker.current_host(key.clone());
    }
    // Off the ribbon the box has its name beside it, and is as wide as the row.
    let out = if all { gated(picker, name, reason) } else { off_for(picker.sizing(Sizing::FillWidth), name, reason) }.show(ui);
    match (out.host_picked, out.picked, out.preview) {
        (Some(key), ..) => Some(match key.strip_prefix(USUAL) {
            Some(family) => Pick::Family(family.to_owned(), None),
            None => Pick::HostFont(key),
        }),
        (None, Some(family), _) => Some(Pick::Family(family, out.picked_style)),
        (None, None, Preview::Shows(family)) => Some(Pick::Preview(Some(family))),
        (None, None, Preview::Ended) => Some(Pick::Preview(None)),
        (None, None, _) => None,
    }
}

/// A browser has no installed fonts: the standard families.
#[cfg(target_arch = "wasm32")]
fn font_box(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let entries: Vec<Entry<String>> = STANDARD.iter().map(|font| Entry::new(font.label().to_owned(), font.label())).collect();
    let name = tl!("Font");
    let family = if shown.family.is_empty() { Mixed::Mixed } else { Mixed::Same(shown.family.clone()) };
    let select = halopdf_ui::pickers::Select::new(name, Bind::given(family), &entries);
    let picked = gated(select, name, shown.reason(FormatControl::Font)).show(ui).events.committed().cloned();
    picked.map(|family| Pick::Family(family, None))
}

/// Bold and the text's colour, as the bar beside the text selected on the page begins with them.
pub(crate) fn bar_buttons(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let bold = toggle(ui, shown, FormatControl::Bold, shown.bold, (tl!("Bold"), "fluent-text-bold", Some(FormatKey::Bold))).map(Pick::Bold);
    bold.or(color_button(ui, shown))
}

/// Bold, italic, underline, strikethrough, subscript and superscript.
pub(crate) fn style_buttons(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let mut button = |control, on, name, icon, key| toggle(ui, shown, control, on, (name, icon, key));
    let bold = button(FormatControl::Bold, shown.bold, tl!("Bold"), "fluent-text-bold", Some(FormatKey::Bold)).map(Pick::Bold);
    let italic = button(FormatControl::Italic, shown.italic, tl!("Italic"), "fluent-text-italic", Some(FormatKey::Italic)).map(Pick::Italic);
    let line = FormatControl::Underline;
    let underline = button(line, shown.underline, tl!("Underline"), "fluent-text-underline", Some(FormatKey::Underline)).map(Pick::Underline);
    // What takes an underline takes a strikethrough.
    let strike = button(line, shown.strike, tl!("Strikethrough"), "fluent-text-strikethrough", Some(FormatKey::Strike)).map(Pick::Strike);
    let sub = button(FormatControl::Subscript, shown.subscript, tl!("Subscript"), "fluent-text-subscript", None).map(Pick::Subscript);
    let sup = button(FormatControl::Superscript, shown.superscript, tl!("Superscript"), "fluent-text-superscript", None).map(Pick::Superscript);
    bold.or(italic).or(underline).or(strike).or(sub).or(sup)
}

/// The text's colour, on the button's bar; a press opens the colour picker.
pub(crate) fn color_button(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let name = tl!("Text color");
    let mut icon = IconSpec::svg(IconId::new("fluent-text-color"));
    if let Some(color) = shown.color {
        icon = icon.with_mark(IconMark::weighted_bar(DataColor::new(egui::Color32::from(color)), 3.0));
    }
    let button = gated(IconButton::new(icon).label(name).popup(PopupKind::Dialog), name, shown.reason(FormatControl::Color)).show(ui);
    clicked(&button.response).then_some(Pick::Color)
}

/// The four alignments; the one the paragraph has is on.
pub(crate) fn align_buttons(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let mut picked = None;
    Row::new().gap(Gap::Tight).show(ui, |ui, _| {
        for (align, name, icon, key) in [
            (Alignment::Left, tl!("Align left"), "fluent-text-align-left", FormatKey::Left),
            (Alignment::Center, tl!("Center"), "fluent-text-align-center", FormatKey::Center),
            (Alignment::Right, tl!("Align right"), "fluent-text-align-right", FormatKey::Right),
            (Alignment::Justify, tl!("Justify"), "fluent-text-align-justify", FormatKey::Justify),
        ] {
            if toggle(ui, shown, FormatControl::Align, Some(shown.align == Some(align)), (name, icon, Some(key))).is_some() {
                picked = Some(Pick::Align(align));
            }
        }
    });
    picked
}

/// One menu of spacings.
struct Spacing<'a> {
    control: FormatControl,
    name: &'static str,
    icon: &'static str,
    presets: &'a [f64],
    now: Option<f64>,
}

/// The menus of the line, paragraph and character spacing.
pub(crate) fn spacing_menus(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let lines: Vec<f64> = std::iter::once(0.0).chain(LINE_SPACINGS).collect();
    let line = Spacing {
        control: FormatControl::LineSpacing,
        name: tl!("Line spacing"),
        icon: "fluent-text-line-spacing",
        presets: &lines,
        now: shown.line_spacing,
    };
    let paragraph = Spacing {
        control: FormatControl::ParagraphSpacing,
        name: tl!("Paragraph spacing"),
        icon: "fluent-text-paragraph",
        presets: &PARAGRAPH_SPACINGS,
        now: shown.paragraph_spacing,
    };
    let characters = Spacing {
        control: FormatControl::CharSpacing,
        name: tl!("Character spacing"),
        icon: "own-letter-spacing",
        presets: &CHAR_SPACINGS,
        now: shown.char_spacing,
    };
    let points = |value: f64| crate::i18n::fmt(tl!("{n} pt"), &[("n", &size_text(value))]);
    let times = |value: f64| if value == 0.0 { tl!("Auto").to_owned() } else { size_text(value) };
    let mut picked = None;
    Row::new().gap(Gap::Tight).show(ui, |ui, _| {
        let line = spacing_menu(ui, shown, &line, times).map(Pick::LineSpacing);
        let paragraph = spacing_menu(ui, shown, &paragraph, points).map(Pick::ParagraphSpacing);
        let characters = spacing_menu(ui, shown, &characters, points).map(Pick::CharSpacing);
        picked = line.or(paragraph).or(characters);
    });
    picked
}

/// A button whose menu lists the presets of `spacing`, the current one marked.
fn spacing_menu(ui: &mut Ui, shown: &Shown, spacing: &Spacing<'_>, text: impl Fn(f64) -> String) -> Option<f64> {
    let Spacing { control, name, icon, presets, now } = *spacing;
    let button = IconButton::new(IconId::new(icon)).label(name).popup(PopupKind::Menu).popup_mark(PopupMark::Menu);
    let button = gated(button, name, shown.reason(control)).show(ui).response;
    let same = |value: f64| now.is_some_and(|now| (now - value).abs() < 0.005);
    let entries: Vec<Entry<usize>> = presets.iter().enumerate().map(|(at, value)| Entry::new(at, text(*value)).checked(same(*value))).collect();
    let picked = Menu::new(name).values().opened_by(&button, Trigger::Press).pick(ui, &entries).picked?;
    presets.get(picked).copied()
}
