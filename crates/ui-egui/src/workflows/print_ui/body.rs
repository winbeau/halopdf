//! The Print dialog's rows: the app's sections for `HostedPrint`, and the conversion between the
//! draft and the dialog's field values.
//!
//! The draft is the model; the fields are what the rows edit. Printer, copies and collate live in
//! `HostedPrint`'s `PrintPanel`; colour and two-sided printing are rows here, kept the same as
//! `State::settings`, which automation also sets.
//!
//! A choice of up to four options is a group of radio buttons, a longer one a pop-up menu.

use craft::print::ui::{PrintSection, SectionPlace};
use craft::theme::variant::Tone;
use craft_ui::buttons::Button;
use craft_ui::contract::{Bind, Politeness, Props as _, Show as _, ShowContainer as _, clicked};
use craft_ui::display::{Shade, Text};
use craft_ui::layout_components::Row;
use craft_ui::notices::{Notice, NoticeLayout};
use craft_ui::patterns::form_dialogs::{DialogFields, Param, ParamKind};
use craft_ui::runtime::env::{Label, UnitKind};
use craft_ui::style::TypeRole;
use craft_ui::text::{NumberField, TextField};
use halopdf_engine::print::{self, Binding, BookletSubset, Content, Orientation, PageOrder, SizeMode, Subset, spool};

use super::draft::{CUSTOM_SCALE, Handling, IMAGE_DPI, PrintDraft, Which};
use super::groups::{Group, colour_name, content_name, duplex_name, handling_name, orientation_name, size_name, subset_name};
use super::presets::MAX_NAME_CHARS;
use crate::print_paper::CustomPaper;
use crate::units::Unit;

const WHICH: [(Which, &str); 6] = [
    (Which::All, "all"),
    (Which::Current, "current"),
    (Which::Selected, "selected"),
    (Which::Span, "span"),
    (Which::Range, "range"),
    (Which::Area, "area"),
];
const HANDLING: [(Handling, &str); 5] = [
    (Handling::Size, "size"),
    (Handling::Poster, "poster"),
    (Handling::Multiple, "multiple"),
    (Handling::Booklet, "booklet"),
    (Handling::Label, "label"),
];
const SUBSET: [(Subset, &str); 3] = [(Subset::All, "all"), (Subset::Odd, "odd"), (Subset::Even, "even")];
const ORIENTATION: [(Orientation, &str); 3] =
    [(Orientation::Auto, "auto"), (Orientation::Portrait, "portrait"), (Orientation::Landscape, "landscape")];
const ORDER: [(PageOrder, &str); 5] = [
    (PageOrder::Horizontal, "horizontal"),
    (PageOrder::HorizontalReversed, "horizontal_reversed"),
    (PageOrder::Vertical, "vertical"),
    (PageOrder::VerticalReversed, "vertical_reversed"),
    (PageOrder::CutStack, "cut_stack"),
];
const BOOKLET: [(BookletSubset, &str); 3] =
    [(BookletSubset::BothSides, "both"), (BookletSubset::FrontOnly, "front"), (BookletSubset::BackOnly, "back")];
const BINDING: [(Binding, &str); 2] = [(Binding::Left, "left"), (Binding::Right, "right")];
const CONTENT: [(Content, &str); 4] = [
    (Content::Document, "document"),
    (Content::DocumentAndMarkups, "document_and_markups"),
    (Content::DocumentAndStamps, "document_and_stamps"),
    (Content::FormFieldsOnly, "form_fields_only"),
];
const DUPLEX: [(Option<spool::Duplex>, &str); 4] = [
    (None, "default"),
    (Some(spool::Duplex::Off), "off"),
    (Some(spool::Duplex::LongEdge), "long_edge"),
    (Some(spool::Duplex::ShortEdge), "short_edge"),
];
/// The pages-per-sheet counts the dialog offers.
pub(super) const PER_SHEET: [usize; 5] = [2, 4, 6, 9, 16];
/// The id of the typed columns by rows grid among the pages-per-sheet choices.
const CUSTOM_GRID: &str = "custom";
/// The presets row's ids beside `PRESET` and a preset's name: the settings of a fresh install, settings no preset
/// has, and the two entries that act.
const PRESET_DEFAULT: &str = "default";
const PRESET_NONE: &str = "none";
const PRESET_SAVE: &str = "save";
const PRESET_DELETE: &str = "delete";
const PRESET: &str = "preset.";

fn id_of<T: Copy + PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
    table.iter().find(|(v, _)| *v == value).map_or("", |(_, id)| id)
}

fn value_of<T: Copy>(table: &[(T, &'static str)], id: &str) -> Option<T> {
    table.iter().find(|(_, i)| *i == id).map(|(v, _)| *v)
}

/// The sizing tab a `handling.<id>` action names.
pub(super) fn handling_from_id(id: &str) -> Option<Handling> {
    value_of(&HANDLING, id)
}

fn lbl(text: impl AsRef<str>) -> Label {
    Label::from(text.as_ref().to_owned())
}

/// A row label: the dialog's captions end in a colon, a row's label does not.
fn row_label(text: impl AsRef<str>) -> Label {
    lbl(text.as_ref().trim_end_matches(':'))
}

/// The options of a choice row: `labelled` pairs each value with its caption, the ids come from `table`.
fn options<T: Copy + PartialEq>(table: &[(T, &'static str)], labelled: Vec<(T, Label)>) -> Vec<(String, Label)> {
    labelled.into_iter().map(|(v, l)| (id_of(table, v).to_owned(), l)).collect()
}

/// The options of `table` in its order, each captioned by `name`.
fn named<T: Copy + PartialEq>(table: &[(T, &'static str)], name: impl Fn(T) -> &'static str) -> Vec<(String, Label)> {
    table.iter().map(|(value, id)| ((*id).to_owned(), lbl(name(*value)))).collect()
}

fn choice(key: &str, label: Label, options: Vec<(String, Label)>, current: &str) -> Param {
    Param::new(key, label, ParamKind::choice(options, Some(current.to_owned())))
}

/// A choice of up to four options: radio buttons beside the caption, one under another.
fn radios(key: &str, label: Label, options: Vec<(String, Label)>, current: &str) -> Param {
    Param::new(key, label, ParamKind::radio(options, Some(current.to_owned()))).captioned_options()
}

fn check(key: &str, label: Label, on: bool) -> Param {
    Param::new(key, label, ParamKind::bool(on))
}

fn number(key: &str, label: Label, (lo, hi): (f64, f64), value: f64, step: f64, decimals: u32, unit: UnitKind) -> Param {
    Param::new(key, label, ParamKind::number(Some(lo), Some(hi), value, step, decimals)).unit(unit)
}

fn note(key: &str, text: impl AsRef<str>) -> Param {
    Param::read_only_text(key, Label::default(), lbl(text))
}

/// A small muted line under the control above it.
fn aside(key: &str, text: impl AsRef<str>) -> Param {
    let text = lbl(text);
    Param::custom(key, Label::default(), move |ui, _, _| Text::new(text.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui))
}

/// What is wrong with the controls above it.
fn fault(key: &str, text: impl AsRef<str>) -> Param {
    alert(key, Tone::Bad, text)
}

/// What to know about the control above it, under that control.
fn alert(key: &str, tone: Tone, text: impl AsRef<str>) -> Param {
    let text = lbl(text);
    Param::custom(key, Label::default(), move |ui, _, _| {
        Notice::new(tone, text.clone()).layout(NoticeLayout::Inline).announce(Politeness::Polite).show(ui).response
    })
}

fn unit_kind(unit: Unit) -> UnitKind {
    match unit {
        Unit::Inches => UnitKind::Inches,
        Unit::Millimetres => UnitKind::Millimetres,
        Unit::Centimetres => UnitKind::Centimetres,
        Unit::Points => UnitKind::Points,
    }
}

/// A row of push buttons under the controls above it; a press files its id as the dialog's action. Each button is the
/// id, its caption, whether it is enabled and its tooltip.
fn button_row(key: &str, label: Label, buttons: Vec<(&'static str, Label, bool, Option<Label>)>) -> Param {
    Param::custom(key, label, move |ui, _, cx| {
        let mut last = None;
        Row::new().wrap(true).show(ui, |ui, _| {
            for (id, text, enabled, tip) in &buttons {
                let mut button = Button::new(text.clone()).enabled(*enabled).id_salt(*id);
                if let Some(tip) = tip {
                    button = button.tooltip(tip.clone());
                }
                let shown = button.show(ui);
                if clicked(&shown) {
                    cx.request_action(*id);
                }
                last = Some(shown);
            }
        });
        last.map_or_else(|| ui.response(), |b| b.response)
    })
}

/// What the dialog has to say beside its rows, besides what the draft tells.
#[derive(Default)]
pub(super) struct Alerts {
    /// The spooler listed no printer.
    pub no_printers: bool,
    /// Some of the pages to print can't be read in full.
    pub damage: Option<String>,
    /// Why nothing can be printed, and the group whose settings are to blame.
    pub fault: Option<(Group, String)>,
}

impl Alerts {
    fn fault_in(&self, group: Group) -> Option<Param> {
        self.fault.as_ref().filter(|(at, _)| *at == group).map(|(_, text)| fault("note.fault", text))
    }
}

/// The dialog's sections for this draft. `has_area` offers the selected area.
pub(super) fn build(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit, has_area: bool, alerts: Alerts) -> Vec<PrintSection> {
    let mut sections = vec![printer_section(d, &alerts)];
    if d.show_driver_options
        && let Some(section) = driver_section(d)
    {
        sections.push(section);
    }
    sections.push(pages_section(d, sizes.len(), units, has_area, &alerts));
    let groups = [
        (Group::Paper, paper_params(d, sizes, units)),
        (Group::Layout, layout_params(d)),
        (Group::Sides, sides_params(d)),
        (Group::More, more_params(d)),
    ];
    for (group, mut params) in groups {
        params.extend(alerts.fault_in(group));
        sections.push(PrintSection::new(group.title(), params).fold(group.action(), d.is_open(group)).summary(d.summary(group)));
    }
    sections
}

/// Under the printer list: what went wrong with it, and the presets.
fn printer_section(d: &PrintDraft, alerts: &Alerts) -> PrintSection {
    let mut params = Vec::new();
    if let Some(e) = &d.driver_error {
        params.push(fault("note.error", crate::i18n::fmt(tl!("Couldn't open the printer's preferences: {e}"), &[("e", e)])));
    }
    // The spooler answered with no printer at all (#160): say so, rather than leaving Save as PDF looking like the only
    // thing HaloPDF can do.
    if alerts.no_printers {
        params.push(alert(
            "note.no_printers",
            Tone::Warn,
            tl!("No printers were found. Check that the printer is installed and the print spooler is running, then open Print again."),
        ));
    }
    params.push(preset_row(d));
    if d.preset_name.is_some() {
        params.push(preset_name_row(d));
    }
    PrintSection::new(lbl(tl!("Printer")), params).place(SectionPlace::Printer)
}

/// The id of the preset the draft's settings are those of.
fn preset_id(d: &PrintDraft) -> String {
    match d.matching_preset() {
        Some(preset) => format!("{PRESET}{}", preset.name),
        None if d.is_default_setup() => PRESET_DEFAULT.to_owned(),
        None => PRESET_NONE.to_owned(),
    }
}

/// The presets, and what can be done with them: the list says which one the settings are, or that they are none's.
fn preset_row(d: &PrintDraft) -> Param {
    let current = preset_id(d);
    let mut entries = vec![(PRESET_DEFAULT.to_owned(), lbl(tl!("Default settings")))];
    if current == PRESET_NONE {
        entries.push((PRESET_NONE.to_owned(), lbl(tl!("Custom settings"))));
    }
    let saved = entries.len();
    entries.extend(d.presets.iter().map(|preset| (format!("{PRESET}{}", preset.name), lbl(&preset.name))));
    let actions = entries.len();
    entries.push((PRESET_SAVE.to_owned(), lbl(tl!("Save current settings as a preset…"))));
    if let Some(preset) = d.matching_preset() {
        entries.push((PRESET_DELETE.to_owned(), lbl(crate::i18n::fmt(tl!("Delete the preset {name}"), &[("name", &preset.name)]))));
    }
    let row = choice("preset", lbl(tl!("Presets")), entries, &current).separated_at(actions);
    if saved < actions { row.separated_at(saved) } else { row }
}

/// The name of the preset being saved. Enter saves it, and prints nothing.
fn preset_name_row(d: &PrintDraft) -> Param {
    let ready = d.preset_name.as_deref().is_some_and(|name| d.can_save_preset(name));
    Param::custom("preset_name", lbl(tl!("Preset name")), move |ui, fields, cx| {
        let mut name = fields.text("preset_name").unwrap_or_default().to_owned();
        let mut asked = None;
        let shown = Row::new().show(ui, |ui, _| {
            let field = TextField::new(lbl(tl!("Preset name")), Bind::bound(&mut name)).limit(MAX_NAME_CHARS).submits().show(ui);
            if field.submitted && ready {
                asked = Some("preset.add");
            }
            if clicked(&Button::new(lbl(tl!("Save"))).enabled(ready).id_salt("preset.add").show(ui)) {
                asked = Some("preset.add");
            }
            if clicked(&Button::new(lbl(tl!("Cancel"))).id_salt("preset.cancel").show(ui)) {
                asked = Some("preset.cancel");
            }
        });
        if fields.text("preset_name") != Some(name.as_str()) {
            fields.set("preset_name", name);
        }
        if let Some(id) = asked {
            cx.request_action(id);
        }
        shown.output
    })
}

/// The paper: the list (standard, driver-detected and custom sizes), what can be done with it, and its orientation.
fn paper_params(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit) -> Vec<Param> {
    let detecting = d.papers_loading();
    let mut params = Vec::new();
    let mut papers: Vec<(String, Label)> = d.papers.iter().map(|(name, _)| (name.clone(), lbl(tl!(name)))).collect();
    let mut separator = papers.len();
    papers.extend(d.custom_papers.iter().map(|p| (p.name.clone(), lbl(format!("{} ({})", p.name, units.size(p.width, p.height))))));
    if detecting {
        papers.insert(0, ("detecting".to_owned(), lbl(tl!("Detecting paper…"))));
        separator += 1;
    }
    let mut paper = Param::new("paper", lbl(tl!("Paper size")), ParamKind::choice(papers, Some(d.paper_name())));
    if !d.custom_papers.is_empty() {
        paper = paper.separated_at(separator);
    }
    if detecting {
        paper = paper.disabled_option("detecting", lbl(tl!("The printer's paper sizes are still being read")));
    }
    params.push(paper);
    // The page's own size under the paper's, to compare them.
    if let Some(source) = sizes.get(d.current_page).copied() {
        params.push(aside("note.pdf_page", crate::i18n::fmt(tl!("PDF page: {size}"), &[("size", &units.size(source.0, source.1))])));
    }
    params.extend(paper_actions(d, sizes, units));
    let orientations = named(&ORIENTATION, orientation_name);
    params.push(radios("orientation", lbl(tl!("Orientation")), orientations, id_of(&ORIENTATION, d.orientation)).options_in_row());
    params
}

/// What can be done with the paper: a size of one's own (`Custom…` and its form), Remove for such a paper, the driver's
/// Page Setup and Match page at 100%.
fn paper_actions(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit) -> Vec<Param> {
    let browser = d.printer.as_deref() == Some(crate::web_print::BROWSER_PRINTER);
    let has_printer = d.printer.is_some() && !browser;
    let mut params = Vec::new();
    // Only the buttons that are relevant on this platform and for this document.
    let mut buttons = vec![("custom", lbl(tl!("Custom…")), true, Some(lbl(tl!("Add a paper size of your own to the list"))))];
    if d.paper_is_custom() {
        buttons.push(("paper.remove", lbl(tl!("Remove")), true, Some(lbl(tl!("Take this paper size off the list")))));
    }
    if spool::HAS_PRINTER_PREFERENCES {
        let page_setup_tip = tl!(
            "Selects paper size and orientation from the printer driver. For paper tray, print quality or other driver defaults, use Properties…"
        );
        buttons.push(("paper.setup", lbl(tl!("Page Setup…")), has_printer, Some(lbl(page_setup_tip))));
    }
    if let Some(source) = sizes.get(d.current_page).copied()
        && d.matching_paper(source).is_some()
    {
        buttons.push(("paper.match", lbl(tl!("Match page at 100%")), true, None));
    }
    params.push(button_row("paper_actions", Label::default(), buttons));

    // The form of a paper of one's own, shown while `Custom…` is toggled open.
    let sides = (0.0, crate::print_paper::MAX_SIDE * units.per_point());
    let kind = unit_kind(units);
    let decimals = units.decimals() as u32;
    params.push(Param::new("custom_name", lbl(tl!("Name")), ParamKind::text(String::new())).visible_when("custom_open", true));
    params.push(number("custom_width", lbl(tl!("Width")), sides, 0.0, units.speed(), decimals, kind).visible_when("custom_open", true));
    params.push(number("custom_height", lbl(tl!("Height")), sides, 0.0, units.speed(), decimals, kind).visible_when("custom_open", true));
    let accepted = typed_custom_paper(d, units).is_some();
    params.push(
        button_row(
            "custom_buttons",
            Label::default(),
            vec![("custom.add", lbl(tl!("Add")), accepted, None), ("custom.cancel", lbl(tl!("Cancel")), true, None)],
        )
        .visible_when("custom_open", true),
    );

    params
}

/// The paper the custom row has typed, when the paper list would take it.
pub(super) fn typed_custom_paper(d: &PrintDraft, units: Unit) -> Option<CustomPaper> {
    let (name, width, height) = d.custom_new.as_ref()?;
    let side = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok().map(|v| v / units.per_point());
    CustomPaper::new(name, side(width)?, side(height)?)
}

/// Printer properties: the driver's options grouped as the driver groups them, on a card of their own while Properties…
/// is open. `None` while the driver's options have not been asked for.
fn driver_section(d: &PrintDraft) -> Option<PrintSection> {
    let section = |params: Vec<Param>| {
        PrintSection::new(lbl(tl!("Printer properties")), params)
            .place(SectionPlace::Card)
            .button("driver.reset", lbl(tl!("Reset to printer defaults")), !d.driver_choices.is_empty())
            .button("driver.done", lbl(tl!("Done")), true)
    };
    if d.driver_options.is_none() && d.driver_options_loading.is_some() {
        return Some(section(vec![note("note.driver_loading", tl!("Reading the printer's settings…"))]));
    }
    let (_, driver) = d.driver_options.as_ref()?;
    if driver.is_empty() {
        return Some(section(vec![note("note.driver_none", tl!("This printer offers no settings of its own."))]));
    }
    let mut params = Vec::new();
    for chunk in driver.chunk_by(|a, b| a.group == b.group) {
        let group = chunk.first().map_or("", |o| o.group.as_str());
        if !group.is_empty() {
            // Option and group names are the driver's own text.
            params.push(Param::section(lbl(group)));
        }
        for o in chunk {
            let current = d.driver_choices.get(&o.key).unwrap_or(&o.default);
            let opts = o.choices.iter().map(|(k, l)| (k.clone(), lbl(l))).collect();
            params.push(choice(&driver_key(&o.key), lbl(&o.label), opts, current));
        }
    }
    Some(section(params))
}

/// The field key of a driver option.
fn driver_key(option: &str) -> String {
    format!("driver.{option}")
}

/// Beside the preview, under Copies: which pages to print. What is wrong with the choice, and which of the pages can't
/// be read in full, is said right under it.
fn pages_section(d: &PrintDraft, count: usize, units: Unit, has_area: bool, alerts: &Alerts) -> PrintSection {
    let selected = if d.selected.is_empty() { tl!("Selected pages").to_owned() } else { format!("{} ({})", tl!("Selected pages"), d.selected.len()) };
    let mut entries = options(
        &WHICH,
        vec![
            (Which::All, lbl(tl!("All"))),
            (Which::Current, lbl(tl!("Current page"))),
            (Which::Selected, lbl(selected)),
            (Which::Span, lbl(tl_ctx!("page range", "From"))),
            (Which::Range, lbl(tl!("Page range"))),
        ],
    );
    // Offered only when an area was chosen with Snapshot (its menu's Print area…).
    if let (true, Some((page, a))) = (has_area, d.area) {
        let text = crate::i18n::fmt(
            tl!("Selected area (page {page}, {size})"),
            &[("page", &(page + 1).to_string()), ("size", &units.size(a[2] - a[0], a[3] - a[1]))],
        );
        entries.push((id_of(&WHICH, Which::Area).to_owned(), lbl(text)));
    }
    let mut which = radios("which", lbl(tl!("Pages")), entries, id_of(&WHICH, d.which));
    if d.selected.is_empty() {
        which = which.disabled_option(id_of(&WHICH, Which::Selected), lbl(tl!("Select pages in the Pages pane first, then open Print.")));
    }
    let (from, range) = (id_of(&WHICH, Which::Span), id_of(&WHICH, Which::Range));
    let mut params =
        vec![which, span_row(count).under_option(from).beside_previous(), range_row(count).under_option(range).visible_when("which", range)];
    params.extend(alerts.fault_in(Group::Pages));
    // Printing changes no file, so it goes on; the page view may draw a page that prints blank, so it is said here.
    if let Some(damage) = &alerts.damage {
        let said = lbl(damage);
        params.push(
            Param::custom("note.damaged_pages", Label::default(), move |ui, _, _| {
                Notice::new(Tone::Warn, said.clone()).layout(NoticeLayout::Inline).announce(Politeness::Polite).show(ui).response
            })
            .full_width(),
        );
    }
    PrintSection::new(Group::Pages.title(), params).place(SectionPlace::Pages).fold(Group::Pages.action(), d.is_open(Group::Pages))
}

/// "From [1] to [12]": the two numbers after their radio button. Typing one picks the button.
fn span_row(count: usize) -> Param {
    Param::custom("span", Label::default(), move |ui, fields, _| {
        let last = count.max(1) as f64;
        let field = |ui: &mut egui::Ui, name: &str, value: f64| {
            NumberField::new(lbl(name), Bind::given(Some(value)))
                .range(1.0..=last)
                .step(1.0)
                .commit_decimals(0)
                .show(ui)
                .edit
                .value()
                .copied()
                .flatten()
        };
        let (from, to) = (fields.number("first_page").unwrap_or(1.0), fields.number("last_page").unwrap_or(last));
        let mut typed = [None, None];
        let shown = Row::new().show(ui, |ui, _| {
            typed[0] = field(ui, tl!("First page"), from);
            Text::new(lbl(tl_ctx!("page range", "to"))).show(ui);
            typed[1] = field(ui, tl!("Last page"), to);
        });
        for (key, page) in ["first_page", "last_page"].into_iter().zip(typed) {
            if let Some(page) = page {
                fields.set(key, page.round());
                fields.set("which", id_of(&WHICH, Which::Span));
            }
        }
        shown.output
    })
    .companions(["first_page", "last_page"])
}

/// The typed pages, under their radio button: page labels ("iii") and numbers, with ranges.
fn range_row(count: usize) -> Param {
    Param::custom("range", lbl(tl!("Page range")), move |ui, fields, _| {
        let mut typed = fields.text("range").unwrap_or_default().to_owned();
        let hint = if count > 7 { "1-3, 5, 8".to_owned() } else { format!("1-{count}") };
        let shown = TextField::new(lbl(tl!("Page range")), Bind::bound(&mut typed)).placeholder(lbl(hint)).show(ui);
        if fields.text("range") != Some(typed.as_str()) {
            fields.set("range", typed);
        }
        shown.response
    })
    .full_width()
}

/// How large the pages print and how they are laid on the sheets, with the options of the chosen way.
fn layout_params(d: &PrintDraft) -> Vec<Param> {
    let on = |way: &'static str| move |p: Param| p.visible_when("handling", way);
    let (size, poster, multiple, booklet, label) = (on("size"), on("poster"), on("multiple"), on("booklet"), on("label"));
    let mut ways = choice("handling", lbl(tl!("Layout")), named(&HANDLING, handling_name), id_of(&HANDLING, d.handling));
    if d.which == Which::Area {
        let others = HANDLING.iter().filter(|(way, _)| *way != Handling::Size);
        ways = others.fold(ways, |ways, (_, id)| ways.disabled_option(*id, lbl(tl!("A selected area prints on a sheet of its own."))));
    }
    let mut params = vec![ways];

    // What the driver may still change is said on the scale itself.
    let scale_tip = lbl(format!(
        "{}\n{}",
        tl!("Printer paper and scaling may differ. Check driver settings."),
        tl!("Drawing scale changes. Use Actual size for full-scale plans.")
    ));
    let sizes = [SizeMode::Fit, SizeMode::Actual, SizeMode::Shrink, SizeMode::Custom(d.custom_scale)]
        .map(|mode| (print::names::size_mode(mode).to_owned(), lbl(size_name(mode))));
    params.push(size(radios("size", lbl(tl!("Scale")), sizes.to_vec(), print::names::size_mode(d.size))).tooltip(scale_tip));
    let scale = (*CUSTOM_SCALE.start(), *CUSTOM_SCALE.end());
    params.push(
        size(number("custom_scale", lbl(tl!("Custom scale")), scale, d.custom_scale, 1.0, 0, UnitKind::Percent))
            .visible_when("size", "custom")
            .under_option("custom")
            .beside_previous(),
    );

    params.push(label(aside(
        "note.label",
        tl!("Cuts each page to its printed area, turns it upright and fits it to the sheet without stretching. One label per sheet."),
    )));
    params.push(label(check("label_flip", lbl(tl!("Turn upside down (180°)")), d.label_flip)));

    params.push(poster(number("poster_scale", row_label(tl!("Tile scale:")), (10.0, 1000.0), d.poster_scale, 1.0, 0, UnitKind::Percent)));
    params.push(poster(number("overlap", row_label(tl!("Overlap:")), (0.0, 144.0), d.overlap, 1.0, 0, UnitKind::Points)));
    params.push(poster(check("cut_marks", lbl(tl!("Cut marks")), d.cut_marks)));

    let mut per_sheet: Vec<(String, Label)> = PER_SHEET.iter().map(|n| (n.to_string(), lbl(n.to_string()))).collect();
    per_sheet.push((CUSTOM_GRID.to_owned(), lbl(tl!("Custom"))));
    let per = if d.custom_grid { CUSTOM_GRID.to_owned() } else { d.per_sheet.to_string() };
    params.push(multiple(choice("per_sheet", row_label(tl!("Pages per sheet:")), per_sheet, &per)));
    let grid = (1.0, print::MAX_GRID as f64);
    params.push(multiple(number("cols", lbl(tl!("Columns")), grid, d.cols as f64, 1.0, 0, UnitKind::Columns)).visible_when("per_sheet", CUSTOM_GRID));
    params.push(multiple(number("rows", lbl(tl!("Rows")), grid, d.rows as f64, 1.0, 0, UnitKind::Columns)).visible_when("per_sheet", CUSTOM_GRID));
    let order = options(
        &ORDER,
        vec![
            (PageOrder::Horizontal, lbl(tl!("Horizontal"))),
            (PageOrder::HorizontalReversed, lbl(tl!("Horizontal reversed"))),
            (PageOrder::Vertical, lbl(tl!("Vertical"))),
            (PageOrder::VerticalReversed, lbl(tl!("Vertical reversed"))),
            (PageOrder::CutStack, lbl(tl!("Cut and stack"))),
        ],
    );
    params.push(multiple(choice("order", row_label(tl!("Page order:")), order, id_of(&ORDER, d.order))));
    params.push(
        multiple(aside(
            "note.cut_stack",
            tl!("Print single-sided. Keep the sheets in order, cut at the marks, then stack the piles left to right, top to bottom."),
        ))
        .visible_when("order", "cut_stack"),
    );
    params.push(multiple(check("border", lbl(tl!("Print page border")), d.border)));
    params.push(multiple(check("auto_rotate", lbl(tl!("Auto-rotate pages")), d.auto_rotate)));

    let subset = options(
        &BOOKLET,
        vec![
            (BookletSubset::BothSides, lbl(tl!("Both sides"))),
            (BookletSubset::FrontOnly, lbl(tl!("Front side only"))),
            (BookletSubset::BackOnly, lbl(tl!("Back side only"))),
        ],
    );
    params.push(booklet(radios("booklet_subset", row_label(tl!("Booklet subset:")), subset, id_of(&BOOKLET, d.booklet_subset)).options_in_row()));
    let binding = options(&BINDING, vec![(Binding::Left, lbl(tl!("Left"))), (Binding::Right, lbl(tl!("Right")))]);
    params.push(booklet(radios("binding", row_label(tl!("Binding:")), binding, id_of(&BINDING, d.binding)).options_in_row()));
    params.push(booklet(
        number("creep", row_label(tl!("Creep:")), (0.0, print::MAX_CREEP), d.creep, 0.05, 2, UnitKind::Points).tooltip(lbl(tl!(
            "Moves each sheet's pages toward the fold by this much more than the sheet outside it, so the margins match once the booklet is folded and trimmed."
        ))),
    ));
    params
}

/// Two-sided printing and colour. A booklet decides two-sided itself.
fn sides_params(d: &PrintDraft) -> Vec<Param> {
    let browser = d.printer.as_deref() == Some(crate::web_print::BROWSER_PRINTER);
    let mut params = Vec::new();
    if d.handling == Handling::Booklet {
        params.push(aside("note.booklet_sides", tl!("A booklet chooses the sides itself: see Scale & Layout.")));
    } else {
        let sides = radios("duplex_ui", lbl(tl!("Two-sided")), named(&DUPLEX, duplex_name), id_of(&DUPLEX, d.duplex));
        params.push(if browser { sides.disabled() } else { sides });
    }
    // Windows says which drivers can't print two-sided as they're asked; they keep their own setting.
    if d.printer_two_sided() == Some(false) {
        params.push(alert(
            "note.duplex",
            Tone::Warn,
            tl!("This printer's driver doesn't take two-sided settings from other programs, so its own setting applies. Change it in Properties…"),
        ));
    }
    let colours = [false, true].map(|grey| (colour_id(grey).to_owned(), lbl(colour_name(grey))));
    let colour = radios("color_mode", lbl(tl!("Colour")), colours.to_vec(), colour_id(d.grayscale)).options_in_row();
    params.push(if browser { colour.disabled() } else { colour });
    params
}

fn colour_id(grayscale: bool) -> &'static str {
    if grayscale { "grayscale" } else { "color" }
}

/// What of the pages prints, in which order, and as what.
fn more_params(d: &PrintDraft) -> Vec<Param> {
    let mut params = vec![
        radios("content", lbl(tl!("Comments & Forms")), named(&CONTENT, content_name), id_of(&CONTENT, d.content)),
        radios("subset", lbl(tl!("Subset")), named(&SUBSET, subset_name), id_of(&SUBSET, d.subset)).options_in_row(),
        check("reverse", lbl(tl!("Reverse pages")), d.reverse),
    ];
    let dpi: Vec<(String, Label)> = IMAGE_DPI.iter().map(|v| ((*v as u32).to_string(), lbl(format!("{} dpi", *v as u32)))).collect();
    params.push(check("as_image", lbl(tl!("Print as image")), d.as_image).tooltip(lbl(tl!(
        "Use it when a printer skips text, shading or transparency. The print is no longer searchable text; printed in grayscale, the pictures are grey."
    ))));
    params
        .push(radios("dpi", row_label(tl!("Resolution:")), dpi, &(d.dpi.round() as u32).to_string()).options_in_row().visible_when("as_image", true));
    params
}

/// The values of every row the draft decides.
pub(super) fn fields_from_draft(d: &PrintDraft) -> DialogFields {
    let mut f = job_fields(d);
    f.set("preset", preset_id(d));
    f.set("preset_name", d.preset_name.clone().unwrap_or_default());
    f
}

/// The values of the job's own rows: every row but those of the presets, which are told from these.
pub(super) fn job_fields(d: &PrintDraft) -> DialogFields {
    let mut f = DialogFields::new();
    f.set("color_mode", colour_id(d.grayscale));
    f.set("duplex_ui", id_of(&DUPLEX, d.duplex));
    f.set("which", id_of(&WHICH, d.which));
    f.set("first_page", d.first_page as f64);
    f.set("last_page", d.last_page as f64);
    f.set("range", d.range.clone());
    f.set("subset", id_of(&SUBSET, d.subset));
    f.set("reverse", d.reverse);
    f.set("handling", id_of(&HANDLING, d.handling));
    f.set("size", print::names::size_mode(d.size));
    f.set("custom_scale", d.custom_scale);
    f.set("per_sheet", if d.custom_grid { CUSTOM_GRID.to_owned() } else { d.per_sheet.to_string() });
    f.set("cols", d.cols as f64);
    f.set("rows", d.rows as f64);
    f.set("order", id_of(&ORDER, d.order));
    f.set("border", d.border);
    f.set("auto_rotate", d.auto_rotate);
    f.set("booklet_subset", id_of(&BOOKLET, d.booklet_subset));
    f.set("binding", id_of(&BINDING, d.binding));
    f.set("creep", d.creep);
    f.set("poster_scale", d.poster_scale);
    f.set("overlap", d.overlap);
    f.set("cut_marks", d.cut_marks);
    f.set("label_flip", d.label_flip);
    f.set("orientation", id_of(&ORIENTATION, d.orientation));
    f.set("content", id_of(&CONTENT, d.content));
    f.set("as_image", d.as_image);
    f.set("dpi", (d.dpi.round() as u32).to_string());
    f.set("paper", d.paper_name());
    f.set("custom_open", d.custom_new.is_some());
    if let Some((name, width, height)) = &d.custom_new {
        let typed = |s: &str| s.trim().parse::<f64>().unwrap_or(0.0);
        f.set("custom_name", name.clone());
        f.set("custom_width", typed(width));
        f.set("custom_height", typed(height));
    }
    if let Some((_, options)) = &d.driver_options {
        for o in options {
            f.set(driver_key(&o.key), d.driver_choices.get(&o.key).unwrap_or(&o.default).clone());
        }
    }
    f
}

/// Applies the rows the user edited to the draft. `edited` is the keys an edit changed since the last pass: a row nobody
/// touched leaves the draft alone, so what the app sets on the draft between passes is not overwritten by the fields'
/// older values.
#[allow(clippy::cognitive_complexity)]
pub(super) fn draft_from_fields(d: &mut PrintDraft, f: &DialogFields, edited: &[String]) {
    let on = |key: &str| edited.iter().any(|e| e == key);
    let text = |key: &str| f.text(key);
    let num = |key: &str| f.number(key).filter(|n| n.is_finite());
    if on("preset_name")
        && let (Some(name), Some(typed)) = (d.preset_name.as_mut(), text("preset_name"))
    {
        typed.clone_into(name);
    }
    if on("preset")
        && let Some(id) = text("preset")
    {
        match id {
            PRESET_DEFAULT => d.apply_default_setup(),
            PRESET_SAVE => d.preset_name = Some(String::new()),
            PRESET_DELETE => {
                if let Some(name) = d.matching_preset().map(|preset| preset.name.clone()) {
                    d.remove_preset(&name);
                }
            }
            other => {
                if let Some(name) = other.strip_prefix(PRESET) {
                    d.apply_preset(name);
                }
            }
        }
    }
    if on("color_mode")
        && let Some(mode) = text("color_mode")
    {
        d.grayscale = mode == "grayscale";
    }
    if on("duplex_ui")
        && let Some(v) = text("duplex_ui").and_then(|t| value_of(&DUPLEX, t))
    {
        d.duplex = v;
    }
    if on("which")
        && let Some(which) = text("which").and_then(|t| value_of(&WHICH, t))
    {
        // Leaving Label this way gives back the paper it replaced, as its tabs do.
        if which == Which::Area && d.which != Which::Area {
            d.set_handling(Handling::Size);
        }
        d.which = which;
    }
    if on("span") {
        // Beyond the document is refused by the draft, with the number; what no field takes stays inside a page number.
        let page = |key: &str| num(key).map(|v| v.round().clamp(1.0, f64::from(u32::MAX)) as usize);
        let (first, last) = (page("first_page").unwrap_or(d.first_page), page("last_page").unwrap_or(d.last_page));
        if (first, last) != (d.first_page, d.last_page) {
            (d.first_page, d.last_page) = (first, last);
            // Typing a page picks its choice.
            d.which = Which::Span;
        }
    }
    if on("range")
        && let Some(range) = text("range")
    {
        d.range = range.to_owned();
        // Typing in the range picks it.
        d.which = Which::Range;
    }
    if on("subset")
        && let Some(v) = text("subset").and_then(|t| value_of(&SUBSET, t))
    {
        d.subset = v;
    }
    if on("reverse")
        && let Some(v) = f.bool("reverse")
    {
        d.reverse = v;
    }
    if on("handling")
        && let Some(h) = text("handling").and_then(handling_from_id)
        && h != d.handling
    {
        d.set_handling(h);
    }
    if on("paper")
        && let Some(p) = text("paper").and_then(|t| d.paper_index(t))
        && p != d.paper
    {
        let before = d.paper;
        d.paper = p;
        d.paper_overridden = true;
        // Label stock gets the label layout (cut, turned upright, fitted).
        if p == print::LABEL_PAPER && d.which != Which::Area {
            d.paper_before_label = Some(before);
            d.handling = Handling::Label;
            d.sheet = 0;
        }
    }
    if on("custom_scale")
        && let Some(v) = num("custom_scale")
    {
        d.custom_scale = v;
    }
    if on("size")
        && let Some(mode) = text("size").and_then(|t| print::names::parse_size_mode(t, d.custom_scale))
    {
        d.size = mode;
    }
    if on("per_sheet")
        && let Some(t) = text("per_sheet")
    {
        if t == CUSTOM_GRID {
            d.custom_grid = true;
        } else if let Ok(n) = t.parse::<usize>() {
            d.custom_grid = false;
            d.per_sheet = n;
        }
    }
    let grid = |v: f64| (v.round().max(1.0) as usize).min(print::MAX_GRID);
    if on("cols")
        && let Some(v) = num("cols")
    {
        d.cols = grid(v);
    }
    if on("rows")
        && let Some(v) = num("rows")
    {
        d.rows = grid(v);
    }
    if on("order")
        && let Some(v) = text("order").and_then(|t| value_of(&ORDER, t))
    {
        d.order = v;
    }
    if on("border")
        && let Some(v) = f.bool("border")
    {
        d.border = v;
    }
    if on("auto_rotate")
        && let Some(v) = f.bool("auto_rotate")
    {
        d.auto_rotate = v;
    }
    if on("booklet_subset")
        && let Some(v) = text("booklet_subset").and_then(|t| value_of(&BOOKLET, t))
    {
        d.booklet_subset = v;
    }
    if on("binding")
        && let Some(v) = text("binding").and_then(|t| value_of(&BINDING, t))
    {
        d.binding = v;
    }
    if on("creep")
        && let Some(v) = num("creep")
    {
        d.creep = v.clamp(0.0, print::MAX_CREEP);
    }
    if on("poster_scale")
        && let Some(v) = num("poster_scale")
    {
        d.poster_scale = v;
    }
    if on("overlap")
        && let Some(v) = num("overlap")
    {
        d.overlap = v;
    }
    if on("cut_marks")
        && let Some(v) = f.bool("cut_marks")
    {
        d.cut_marks = v;
    }
    if on("label_flip")
        && let Some(v) = f.bool("label_flip")
    {
        d.label_flip = v;
    }
    if on("orientation")
        && let Some(v) = text("orientation").and_then(|t| value_of(&ORIENTATION, t))
    {
        d.orientation = v;
    }
    if on("content")
        && let Some(v) = text("content").and_then(|t| value_of(&CONTENT, t))
    {
        d.content = v;
    }
    if on("as_image")
        && let Some(v) = f.bool("as_image")
    {
        d.as_image = v;
    }
    if on("dpi")
        && let Some(v) = text("dpi").and_then(|t| t.parse::<f64>().ok()).filter(|v| IMAGE_DPI.contains(v))
    {
        d.dpi = v;
    }
    if let Some((name, width, height)) = d.custom_new.as_mut() {
        let typed = |n: f64| if n > 0.0 { n.to_string() } else { String::new() };
        if on("custom_name")
            && let Some(t) = text("custom_name")
        {
            *name = t.to_owned();
        }
        if on("custom_width")
            && let Some(v) = num("custom_width")
        {
            *width = typed(v);
        }
        if on("custom_height")
            && let Some(v) = num("custom_height")
        {
            *height = typed(v);
        }
    }
    // Only the choices away from the printer's defaults are kept, and sent with the job.
    if let Some((_, options)) = &d.driver_options {
        for o in options {
            let key = driver_key(&o.key);
            if !on(&key) {
                continue;
            }
            match text(&key) {
                Some(pick) if pick != o.default => {
                    d.driver_choices.insert(o.key.clone(), pick.to_owned());
                }
                Some(_) => {
                    d.driver_choices.remove(&o.key);
                }
                None => {}
            }
        }
    }
}
