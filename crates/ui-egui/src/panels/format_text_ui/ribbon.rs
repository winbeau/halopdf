//! The font and paragraph controls of the ribbon's Home tab, over what Format text formats: the paragraph open in the
//! editor, the added text being typed or selected, or the style the next added text gets ([`super::current`]). With none
//! of them the controls are off and say what to do; what a target can't take is off with the panel's own reason
//! ([`super::unsupported`]). A pick is applied as the panel applies it ([`super::apply`]).

use craft::behavior::{IconId, Mixed};
#[cfg(not(target_arch = "wasm32"))]
use craft::font_manager::picker::{FontPicker, HostFontGroup, HostFontRow};
use craft::text::ui::character::COLOR_KEY;
use craft::theme::Srgba;
use craft::ui::buttons::{IconButton, PopupMark, ToggleButton};
use craft::ui::contract::{Bind, Entry, Gap, MemoProps, PopupKind, Props, Show as _, TooltipSpec, Trigger, clicked};
use craft::ui::layout_components::Row;
use craft::ui::menu::Menu;
use craft::ui::pickers::ComboBox;
use craft::ui::primitives::{IconMark, IconSpec};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::style::DataColor;
use egui::Ui;

use super::*;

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
}

impl Pick {
    /// The panel's changes that do it; none for a colour, which its picker answers later, nor for a step in size, which depends
    /// on the size there is.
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
            Pick::Color | Pick::Step(_) => return Vec::new(),
            Pick::Size(points) => C::Size(points as f32),
            Pick::Bold(on) => C::FauxBold(on),
            Pick::Italic(on) => C::FauxItalic(on),
            Pick::Underline(on) => C::Underline(on),
            Pick::Strike(on) => C::Strikethrough(on),
            Pick::Superscript(on) => position(on, BaselinePosition::Superscript),
            Pick::Subscript(on) => position(on, BaselinePosition::Subscript),
            Pick::CharSpacing(points) => C::CharSpacing(points as f32),
        };
        vec![FormatTextChange::Character(character)]
    }
}

/// Applies `pick` to what Format text formats now, as one change.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, pick: Pick) {
    let Some(Current { view, target, format, .. }) = current(app) else { return };
    let pick = match (pick, format.text.size) {
        (Pick::Step(up), Some(size)) => match next_size(size, up) {
            Some(size) => Pick::Size(size),
            None => return,
        },
        (Pick::Step(up), None) => {
            if let Target::Paragraph(mut ed) = target
                && ed.step_sizes(up)
            {
                app.apply_line_format(ctx, view, *ed);
            }
            return;
        }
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

/// What the controls show. A value that differs across the selection is `None`.
#[derive(MemoProps)]
pub(crate) struct Shown {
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
struct Fonts {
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
    /// The installed families.
    #[memo_props(covered_by = "scan", reason = "a scan makes a new catalogue, which nothing changes after")]
    catalog: std::sync::Arc<craft::font_catalog::Catalog>,
}

/// The catalogue of the font box before the installed fonts are known.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn no_fonts() -> &'static std::sync::Arc<craft::font_catalog::Catalog> {
    static EMPTY: std::sync::OnceLock<std::sync::Arc<craft::font_catalog::Catalog>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(|| {
        let catalog = std::sync::Arc::new(craft::font_catalog::Catalog::of_files(Vec::new()));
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
    pub(crate) fn of(app: &mut HaloPdfApp) -> Self {
        let Some(Current { target, format, sources, .. }) = current(app) else { return Self::off() };
        let Values { character, paragraph, line_spacing, font } = values(&target, &format, &sources);
        let position = character.position;
        let is = |wanted: BaselinePosition| position.map(|position| position == wanted);
        #[cfg(not(target_arch = "wasm32"))]
        let fonts = {
            let installed = app.installed_document_fonts(false);
            Fonts {
                keep_source: matches!(target, Target::Paragraph(_)),
                current: font.as_ref().map(FontPick::key),
                found: installed.map(|fonts| !fonts.files.is_empty()),
                scan: installed.map_or((0, 0), |fonts| (std::sync::Arc::as_ptr(&fonts.catalog).addr(), fonts.files.len())),
                catalog: installed.map_or_else(|| no_fonts().clone(), |fonts| fonts.catalog.clone()),
                sources,
            }
        };
        #[cfg(target_arch = "wasm32")]
        let _ = font;
        Shown {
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

    /// Nothing to format: every control is off and says how to choose some text.
    pub(crate) fn off() -> Self {
        let why = tl!("Choose Edit text and click the text to format, or select added text");
        Shown {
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
            fonts: Fonts { sources: Vec::new(), keep_source: false, current: None, found: None, scan: (0, 0), catalog: no_fonts().clone() },
        }
    }

    /// Why `control` is off.
    fn reason(&self, control: FormatControl) -> Option<&str> {
        self.off.iter().rev().find(|(off, _)| *off == control).map(|(_, why)| why.as_str())
    }
}

/// The controls `target` can't have used on it, each with why.
fn reasons(target: &Target) -> Vec<(FormatControl, String)> {
    let general = |(control, _)| (control, tl!("This isn't available for the selected text yet").to_owned());
    unsupported(target).into_iter().map(general).chain(style_reasons(target)).collect()
}

/// Why `control` can't be used on `target`.
pub(super) fn why_off(target: &Target, control: FormatControl) -> Option<String> {
    reasons(target).into_iter().rev().find(|(off, _)| *off == control).map(|(_, why)| why)
}

/// The reasons of the panel that say more than that a control isn't there yet: a document font has its own style, and lines
/// can't be drawn along every text.
fn style_reasons(target: &Target) -> Vec<(FormatControl, String)> {
    let own = |control: &FormatControl| matches!(control, FormatControl::Bold | FormatControl::Italic | FormatControl::Underline);
    unsupported(target).into_iter().filter(|(control, _)| own(control)).map(|(control, why)| (control, why.as_str().to_owned())).collect()
}

/// `component`, named `name`, off for `reason` when there is one.
fn gated<P: Props>(component: P, name: &str, reason: Option<&str>) -> P {
    let tip = TooltipSpec::new(name.to_owned());
    match reason {
        Some(why) => component.enabled(false).tooltip(tip.disabled_text(why.to_owned())),
        None => component.tooltip(tip),
    }
}

/// A button that shows and changes one on/off value.
fn toggle(ui: &mut Ui, shown: &Shown, control: FormatControl, on: Option<bool>, name: &'static str, icon: &'static str) -> Option<bool> {
    let value = on.map_or(Mixed::Mixed, Mixed::Same);
    let button = ToggleButton::new(name, Bind::given(value)).icon(IconId::new(icon)).icon_only();
    gated(button, name, shown.reason(control)).show(ui).events.committed().copied()
}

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
            let steps = [(tl!("Increase font size"), "fluent-font-increase", true), (tl!("Decrease font size"), "fluent-font-decrease", false)];
            for (name, icon, up) in steps {
                let button = gated(IconButton::new(IconId::new(icon)).label(name), name, shown.reason(FormatControl::Size));
                let last = shown.size.is_some_and(|now| next_size(now, up).is_none());
                let button = if last { button.enabled(false) } else { button };
                if clicked(&button.show(ui).response) {
                    picked = Some(Pick::Step(up));
                }
            }
        }
    });
    picked
}

/// A size as the box shows it: as many decimals as it needs, two at most.
fn size_text(size: f64) -> String {
    let text = format!("{size:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(not(target_arch = "wasm32"))]
fn font_box(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let fonts = &shown.fonts;
    let name = tl!("Font");
    let groups = font_rows(Some(&fonts.sources), fonts.keep_source, fonts.found);
    let groups: Vec<HostFontGroup<'_>> = groups.iter().map(|rows: &Vec<HostFontRow>| HostFontGroup::new(None, rows)).collect();
    // Off, the box is empty and says nothing; of a text with several fonts it says so to a screen reader.
    let off = shown.reason(FormatControl::Font).is_some();
    let family = if shown.family.is_empty() && !off { Mixed::Mixed } else { Mixed::Same(shown.family.clone()) };
    let mut picker = FontPicker::new(name, Bind::given(family), &fonts.catalog).host(&groups).blank_mixed();
    if let Some(key) = &fonts.current {
        picker = picker.current_host(key.clone());
    }
    let out = gated(picker, name, shown.reason(FormatControl::Font)).show(ui);
    match (out.host_picked, out.picked) {
        (Some(key), _) => Some(Pick::HostFont(key)),
        (None, Some(family)) => Some(Pick::Family(family, out.picked_style)),
        (None, None) => None,
    }
}

/// A browser has no installed fonts: the standard families.
#[cfg(target_arch = "wasm32")]
fn font_box(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let entries: Vec<Entry<String>> = STANDARD.iter().map(|font| Entry::new(font.label().to_owned(), font.label())).collect();
    let name = tl!("Font");
    let family = if shown.family.is_empty() { Mixed::Mixed } else { Mixed::Same(shown.family.clone()) };
    let select = craft::ui::pickers::Select::new(name, Bind::given(family), &entries);
    let picked = gated(select, name, shown.reason(FormatControl::Font)).show(ui).events.committed().cloned();
    picked.map(|family| Pick::Family(family, None))
}

/// Bold, italic, underline, strikethrough, subscript and superscript.
pub(crate) fn style_buttons(ui: &mut Ui, shown: &Shown) -> Option<Pick> {
    let bold = toggle(ui, shown, FormatControl::Bold, shown.bold, tl!("Bold"), "fluent-text-bold").map(Pick::Bold);
    let italic = toggle(ui, shown, FormatControl::Italic, shown.italic, tl!("Italic"), "fluent-text-italic").map(Pick::Italic);
    let underline = toggle(ui, shown, FormatControl::Underline, shown.underline, tl!("Underline"), "fluent-text-underline").map(Pick::Underline);
    // What takes an underline takes a strikethrough.
    let strike = toggle(ui, shown, FormatControl::Underline, shown.strike, tl!("Strikethrough"), "fluent-text-strikethrough").map(Pick::Strike);
    let sub = toggle(ui, shown, FormatControl::Subscript, shown.subscript, tl!("Subscript"), "fluent-text-subscript").map(Pick::Subscript);
    let sup = toggle(ui, shown, FormatControl::Superscript, shown.superscript, tl!("Superscript"), "fluent-text-superscript").map(Pick::Superscript);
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
        for (align, name, icon) in [
            (Alignment::Left, tl!("Align left"), "fluent-text-align-left"),
            (Alignment::Center, tl!("Center"), "fluent-text-align-center"),
            (Alignment::Right, tl!("Align right"), "fluent-text-align-right"),
            (Alignment::Justify, tl!("Justify"), "fluent-text-align-justify"),
        ] {
            if toggle(ui, shown, FormatControl::Align, Some(shown.align == Some(align)), name, icon).is_some() {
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
