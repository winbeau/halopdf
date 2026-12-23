//! The Print dialog's rows: the app's sections for `HostedPrint`, and the conversion between the
//! draft and the dialog's field values.
//!
//! The draft is the model; the fields are what the rows edit. Printer, copies and collate live in
//! `HostedPrint`'s `PrintPanel`, while color/grayscale and two-sided stay two-way synced with
//! `State::settings` so the core human-first print choices sit together in clean grouped cards.

use craft::behavior::IconId;
use craft::print::ui::{PrintSection, PrintWords};
use craft::theme::variant::Tone;
use craft_ui::buttons::Button;
use craft_ui::choice::Segmented;
use craft_ui::contract::{Bind, Entry, FieldLayout, Politeness, Props as _, Show as _, ShowContainer as _, clicked};
use craft_ui::display::{Icon, Shade, Text};
use craft_ui::form::Field;
use craft_ui::layout::RowAlign;
use craft_ui::layout_components::Row;
use craft_ui::notices::Notice;
use craft_ui::patterns::form_dialogs::{DialogFields, Param, ParamKind};
use craft_ui::primitives::IconSpec;
use craft_ui::runtime::env::{Env, Label, UnitKind};
use craft_ui::sections::{HeaderStrength, Section};
use halopdf_engine::print::{self, Binding, BookletSubset, Content, Orientation, PageOrder, Subset, spool};

use super::draft::{CUSTOM_SCALE, Handling, IMAGE_DPI, PrintDraft, Which};
use crate::print_paper::CustomPaper;
use crate::units::Unit;

const WHICH: [(Which, &str); 5] =
    [(Which::All, "all"), (Which::Current, "current"), (Which::Range, "range"), (Which::Area, "area"), (Which::Selected, "selected")];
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
const PER_SHEET: [usize; 5] = [2, 4, 6, 9, 16];
/// The id of the typed columns by rows grid among the pages-per-sheet choices.
const CUSTOM_GRID: &str = "custom";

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

fn choice(key: &str, label: Label, options: Vec<(String, Label)>, current: &str) -> Param {
    Param::new(key, label, ParamKind::choice(options, Some(current.to_owned())))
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

/// A muted line across the form, at the captions' edge: a fact about the rows above it, not a field.
fn aside(key: &str, text: impl AsRef<str>) -> Param {
    let text = lbl(text);
    Param::custom(key, "", move |ui, _, _| Text::new(text.clone()).shade(Shade::Muted).show(ui)).full_width()
}

fn unit_kind(unit: Unit) -> UnitKind {
    match unit {
        Unit::Inches => UnitKind::Inches,
        Unit::Millimetres => UnitKind::Millimetres,
        Unit::Centimetres => UnitKind::Centimetres,
        Unit::Points => UnitKind::Points,
    }
}

/// A row of push buttons; a press files its id as the dialog's action. Each button is the id, its caption, whether it is
/// enabled and its tooltip.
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
    .full_width()
}

/// A single-line field hosting a `Segmented` control beside its label.
fn segmented_field(key: &'static str, label: Label, default: &'static str, enabled: bool, entries: Vec<(String, Label, bool)>) -> Param {
    let field_label = label.clone();
    Param::custom(key, label, move |ui, fields, _| {
        let now = fields.text(key).unwrap_or(default).to_owned();
        let items: Vec<Entry<String>> = entries.iter().map(|(id, text, on)| Entry::new(id.clone(), text.clone()).enabled(*on)).collect();
        let mut picked_out = None;
        let shown = Field::new(field_label.clone()).id_salt(key).layout(FieldLayout::Beside).enabled(enabled).show(ui, |ui, _| {
            let seg = Segmented::new(field_label.clone(), Bind::given(now.clone()), &items).enabled(enabled).show(ui);
            if let Some(picked) = seg.value().cloned()
                && picked != now
            {
                picked_out = Some(picked);
            }
        });
        if let Some(picked) = picked_out {
            fields.set(key, picked);
        }
        shown.output
    })
    .full_width()
}

/// The Size, Poster, Multiple, Booklet and Label tabs. A press writes the `handling` field, which `draft_from_fields`
/// applies through the draft's `set_handling`; every tab but Size is off while an area is chosen.
fn handling_tabs(d: &PrintDraft) -> Param {
    let area = d.which == Which::Area;
    let tabs = vec![
        (id_of(&HANDLING, Handling::Size).to_owned(), lbl(tl!("Size")), true),
        (id_of(&HANDLING, Handling::Poster).to_owned(), lbl(tl!("Poster")), !area),
        (id_of(&HANDLING, Handling::Multiple).to_owned(), lbl(tl!("Multiple")), !area),
        (id_of(&HANDLING, Handling::Booklet).to_owned(), lbl(tl!("Booklet")), !area),
        (id_of(&HANDLING, Handling::Label).to_owned(), lbl(tl!("Label")), !area),
    ];
    segmented_field("handling", lbl(tl!("Layout")), "size", true, tabs)
}

/// What the dialog has to say above its rows, besides what the draft tells.
pub(super) struct Alerts {
    /// The spooler listed no printer.
    pub no_printers: bool,
    /// Some of the pages to print can't be read in full.
    pub damage: Option<String>,
}

/// The dialog's sections for this draft. `has_area` offers the selected area.
///
/// The open sections are untitled and carry no caption row: Printer, Copies, Size, Two-sided, Pages, Scale and
/// Orientation read as one aligned column, each row named by its own label. Collapsible secondary sections pass
/// uppercase labels so `TitleRow` measures the exact painted width.
pub(super) fn build(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit, has_area: bool, alerts: Alerts) -> Vec<PrintSection> {
    let mut sections = Vec::new();
    if let Some(notices) = notices_section(d, alerts) {
        sections.push(notices);
    }
    if d.show_driver_options
        && let Some(section) = driver_section(d)
    {
        sections.push(section);
    }
    sections.push(paper_section(d, sizes, units));
    sections.push(pages_section(d, sizes.len(), units, has_area));
    sections.push(scale_and_orientation_section(d));
    sections.push(more_options_section(d, sizes, units));
    sections
}

/// Top contextual alerts (damaged pages, missing printers or driver error), shown only when present.
fn notices_section(d: &PrintDraft, alerts: Alerts) -> Option<PrintSection> {
    let mut params = Vec::new();
    if let Some(e) = &d.driver_error {
        params.push(note("note.error", crate::i18n::fmt(tl!("Couldn't open the printer's preferences: {e}"), &[("e", e)])));
    }
    // The spooler answered with no printer at all (#160): say so, rather than leaving Save as PDF looking like the only
    // thing HaloPDF can do.
    if alerts.no_printers {
        params.push(note(
            "note.no_printers",
            tl!("No printers were found. Check that the printer is installed and the print spooler is running, then open Print again."),
        ));
    }
    // Printing changes no file, so it goes on; the page view may draw a page that prints blank, so it is said here.
    if let Some(damage) = alerts.damage {
        let said = lbl(damage);
        let shown = Param::custom("note.damaged_pages", "", move |ui, _, _| {
            Notice::new(Tone::Warn, said.clone()).announce(Politeness::Polite).show(ui).response
        });
        params.push(shown.full_width());
    }
    (!params.is_empty()).then(|| PrintSection::new(Label::default(), params).untitled())
}

/// The paper rows: the Size list (standard, driver-detected and custom sizes), Two-sided and the PDF page's size. The
/// less common paper actions are under More options (`paper_actions`).
fn paper_section(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit) -> PrintSection {
    let browser = d.printer.as_deref() == Some(crate::web_print::BROWSER_PRINTER);
    let detecting = d.papers_loading();

    // No caption over the rows: Size and Two-sided name themselves, so the form reads as one aligned column.
    let mut params = Vec::new();

    // Colour is the printer rows' Print in grayscale check box, and the common papers are in the Size list: the card
    // repeats neither.
    // Full paper dropdown (standard + driver-detected + custom sizes).
    let mut papers: Vec<(String, Label)> = d.papers.iter().map(|(name, _)| (name.clone(), lbl(tl!(name)))).collect();
    let mut separator = papers.len();
    papers.extend(d.custom_papers.iter().map(|p| (p.name.clone(), lbl(format!("{} ({})", p.name, units.size(p.width, p.height))))));
    if detecting {
        papers.insert(0, ("detecting".to_owned(), lbl(tl!("Detecting paper…"))));
        separator += 1;
    }
    let mut paper = Param::new("paper", lbl(tl!("Size")), ParamKind::choice(papers, Some(d.paper_name())));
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

    // Two-sided selector paired directly in the Paper card (hidden for Booklet, which manages duplex itself).
    if d.handling != Handling::Booklet {
        let enabled = !browser;
        params.push(
            Param::custom("duplex_ui", row_label(tl!("Two-sided:")), move |ui, fields, _| {
                let env = Env::of(ui);
                let words = env.words::<PrintWords>();
                let now = fields.text("duplex_ui").unwrap_or("default").to_owned();
                let entries = [
                    Entry::new("default".to_owned(), lbl(tl!("Default"))),
                    Entry::new("off".to_owned(), lbl(tl!("Off"))),
                    Entry::new("long_edge".to_owned(), words.long_edge.clone()),
                    Entry::new("short_edge".to_owned(), words.short_edge.clone()),
                ];
                let mut picked_out = None;
                let shown = Field::new(words.duplex.clone()).id_salt("duplex_ui").layout(FieldLayout::Beside).enabled(enabled).show(ui, |ui, _| {
                    let seg = Segmented::new(words.duplex.clone(), Bind::given(now.clone()), &entries).enabled(enabled).show(ui);
                    if let Some(picked) = seg.value().cloned()
                        && picked != now
                    {
                        picked_out = Some(picked);
                    }
                });
                if let Some(picked) = picked_out {
                    fields.set("duplex_ui", picked);
                }
                shown.output
            })
            .full_width(),
        );
    }

    // Windows says which drivers can't print two-sided as they're asked; they keep their own setting.
    if d.printer_two_sided() == Some(false) {
        params.push(note(
            "note.duplex",
            tl!("This printer's driver doesn't take two-sided settings from other programs, so its own setting applies. Change it in Properties…"),
        ));
    }

    PrintSection::new(lbl(tl!("Paper")), params).untitled()
}

/// The paper's less common actions, kept under More options so the Paper card stays one list and one choice: a paper
/// size of one's own (`Custom…` and its inline form), Remove for such a paper, the driver's Page Setup and Match page
/// at 100%.
fn paper_actions(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit) -> Vec<Param> {
    let browser = d.printer.as_deref() == Some(crate::web_print::BROWSER_PRINTER);
    let has_printer = d.printer.is_some() && !browser;
    let mut params = Vec::new();
    // Compact secondary paper actions: only show buttons that are relevant on this platform/document.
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

    // Inline custom paper form, shown only while `Custom…` is toggled open.
    let sides = (0.0, crate::print_paper::MAX_SIDE * units.per_point());
    let kind = unit_kind(units);
    let decimals = units.decimals() as u32;
    params.push(Param::new("custom_name", lbl(tl!("Name")), ParamKind::text(String::new())).visible_when("custom_open", true));
    params.push(number("custom_width", lbl(tl!("Width")), sides, 0.0, units.speed(), decimals, kind).visible_when("custom_open", true).beside_next());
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

/// Printer properties: the driver's options grouped as the driver groups them, as their own card while Properties…
/// is open. `None` while the driver's options have not been asked for.
fn driver_section(d: &PrintDraft) -> Option<PrintSection> {
    let title = lbl(tl!("Printer properties"));
    let loading = d.driver_options.is_none() && d.driver_options_loading.is_some();
    let can_reset = !d.driver_choices.is_empty();
    let header_title = title.clone();
    let header = Param::custom("driver_header", title.clone(), move |ui, _, cx| {
        let mut action = None;
        let shown = Section::fixed(header_title.clone())
            .strength(HeaderStrength::Section)
            .quiet_header()
            .id_salt("driver_header")
            .controls(|ui, _| {
                if clicked(&Button::new(lbl(tl!("Reset to printer defaults"))).enabled(can_reset).id_salt("driver.reset").show(ui)) {
                    action = Some("driver.reset");
                }
                if clicked(&Button::new(lbl(tl!("Done"))).id_salt("driver.done").show(ui)) {
                    action = Some("driver.done");
                }
            })
            .show(ui, |_, _| {});
        if let Some(id) = action {
            cx.request_action(id);
        }
        shown.output.response
    })
    .full_width();

    let mut params = vec![header];
    if loading {
        params.push(note("note.driver_loading", tl!("Reading the printer's settings…")));
        return Some(PrintSection::new(title, params).untitled());
    }
    let (_, driver) = d.driver_options.as_ref()?;
    if driver.is_empty() {
        params.push(note("note.driver_none", tl!("This printer offers no settings of its own.")));
        return Some(PrintSection::new(title, params).untitled());
    }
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
    Some(PrintSection::new(title, params).untitled())
}

/// The field key of a driver option.
fn driver_key(option: &str) -> String {
    format!("driver.{option}")
}

/// Pages card: prominent 3-way segmented control (`All | Current | Custom`), plus conditional
/// `Selected` / `Selected area` chips and an inline page-range input shown only when `Custom` is active.
fn pages_section(d: &PrintDraft, count: usize, units: Unit, has_area: bool) -> PrintSection {
    let mut entries = vec![
        (id_of(&WHICH, Which::All).to_owned(), lbl(tl!("All")), true),
        (id_of(&WHICH, Which::Current).to_owned(), lbl(tl!("Current")), true),
        (id_of(&WHICH, Which::Range).to_owned(), lbl(tl!("Custom")), true),
    ];
    // Offered only when pages were picked before the dialog opened.
    if !d.selected.is_empty() {
        entries.push((id_of(&WHICH, Which::Selected).to_owned(), lbl(format!("{} ({})", tl!("Selected pages"), d.selected.len())), true));
    }
    // Offered only when an area was chosen with Snapshot (its menu's Print area…).
    if let (true, Some((page, a))) = (has_area, d.area) {
        let text = crate::i18n::fmt(
            tl!("Selected area (page {page}, {size})"),
            &[("page", &(page + 1).to_string()), ("size", &units.size(a[2] - a[0], a[3] - a[1]))],
        );
        entries.push((id_of(&WHICH, Which::Area).to_owned(), lbl(text), true));
    }

    let params = vec![
        segmented_field("which", lbl(tl!("Pages")), "all", true, entries),
        // Shown only when `Custom` (`range`) is selected; reads page labels ("iii", "1-4").
        Param::new("range", row_label(tl!("Pages:")), ParamKind::text(d.range.clone()))
            .hint(lbl(format!("1-{count}")))
            .visible_when("which", "range"),
    ];
    PrintSection::new(lbl(tl!("Pages")), params).untitled()
}

/// Scale & Orientation card: everyday scaling (`Fit | 100% | Shrink | Custom` + conditional `%`)
/// and icon-led Orientation (`Auto | Portrait | Landscape`). When an alternate layout mode
/// (`Poster`, `Multiple`, `Booklet`, `Label`) is active, its mode switcher and options surface here.
fn scale_and_orientation_section(d: &PrintDraft) -> PrintSection {
    let on = |tab: &'static str| move |p: Param| p.visible_when("handling", tab);
    let (size, poster, multiple, booklet, label) = (on("size"), on("poster"), on("multiple"), on("booklet"), on("label"));

    let heading = if d.handling == Handling::Size {
        lbl(format!("{} / {}", tl!("Scale"), tl!("Orientation")))
    } else {
        lbl(format!("{} / {}", tl!("Layout"), tl!("Orientation")))
    };
    let mut params = Vec::new();

    if d.handling != Handling::Size {
        params.push(handling_tabs(d));
    }

    // Everyday scaling segmented control (`Fit | 100% | Shrink | Custom`) with a subtle info tooltip
    // carrying the driver-scaling disclaimer that used to clutter the preview pane.
    let scale_label = lbl(tl!("Scale"));
    let scale_tip = lbl(format!(
        "{}\n{}",
        tl!("Printer paper and scaling may differ. Check driver settings."),
        tl!("Drawing scale changes. Use Actual size for full-scale plans.")
    ));
    let scale_row = Param::custom("size", scale_label.clone(), move |ui, fields, _| {
        let now = fields.text("size").unwrap_or("fit").to_owned();
        let entries = [
            Entry::new("fit".to_owned(), lbl(tl!("Fit"))),
            Entry::new("actual".to_owned(), lbl("100%")),
            Entry::new("shrink".to_owned(), lbl(tl!("Shrink"))),
            Entry::new("custom".to_owned(), lbl(tl!("Custom"))),
        ];
        let mut picked_out = None;
        let shown = Field::new(scale_label.clone()).id_salt("size").layout(FieldLayout::Beside).show(ui, |ui, _| {
            Row::new().align(RowAlign::Center).show(ui, |ui, _| {
                let seg = Segmented::new(scale_label.clone(), Bind::given(now.clone()), &entries).show(ui);
                if let Some(picked) = seg.value().cloned()
                    && picked != now
                {
                    picked_out = Some(picked);
                }
                Icon::new(IconSpec::svg(IconId::new("info"))).tooltip(scale_tip.clone()).show(ui);
            });
        });
        if let Some(picked) = picked_out {
            fields.set("size", picked);
        }
        shown.output
    })
    .full_width();
    params.push(size(scale_row));

    let scale = (*CUSTOM_SCALE.start(), *CUSTOM_SCALE.end());
    params.push(
        size(number("custom_scale", lbl(tl!("Custom scale")), scale, d.custom_scale, 1.0, 0, UnitKind::Percent)).visible_when("size", "custom"),
    );

    // Label mode rows.
    params.push(label(note(
        "note.label",
        tl!("Cuts each page to its printed area, turns it upright and fits it to the sheet without stretching. One label per sheet."),
    )));
    params.push(label(check("label_flip", lbl(tl!("Turn upside down (180°)")), d.label_flip)));

    // Poster mode rows.
    params.push(poster(number("poster_scale", row_label(tl!("Tile scale:")), (10.0, 1000.0), d.poster_scale, 1.0, 0, UnitKind::Percent)));
    params.push(poster(number("overlap", row_label(tl!("Overlap:")), (0.0, 144.0), d.overlap, 1.0, 0, UnitKind::Points)));
    params.push(poster(check("cut_marks", lbl(tl!("Cut marks")), d.cut_marks)));

    // Multiple pages per sheet rows.
    let mut per_sheet: Vec<(String, Label)> = PER_SHEET.iter().map(|n| (n.to_string(), lbl(n.to_string()))).collect();
    per_sheet.push((CUSTOM_GRID.to_owned(), lbl(tl!("Custom"))));
    let per = if d.custom_grid { CUSTOM_GRID.to_owned() } else { d.per_sheet.to_string() };
    params.push(multiple(choice("per_sheet", row_label(tl!("Pages per sheet:")), per_sheet, &per)));
    let grid = (1.0, print::MAX_GRID as f64);
    params.push(
        multiple(number("cols", lbl(tl!("Columns")), grid, d.cols as f64, 1.0, 0, UnitKind::Columns))
            .visible_when("per_sheet", CUSTOM_GRID)
            .beside_next(),
    );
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
    params.push(multiple(check("border", lbl(tl!("Print page border")), d.border)).beside_next());
    params.push(multiple(check("auto_rotate", lbl(tl!("Auto-rotate pages")), d.auto_rotate)));
    params.push(
        multiple(note(
            "note.cut_stack",
            tl!("Print single-sided. Keep the sheets in order, cut at the marks, then stack the piles left to right, top to bottom."),
        ))
        .visible_when("order", "cut_stack"),
    );

    // Booklet mode rows.
    let subset = options(
        &BOOKLET,
        vec![
            (BookletSubset::BothSides, lbl(tl!("Both sides"))),
            (BookletSubset::FrontOnly, lbl(tl!("Front side only"))),
            (BookletSubset::BackOnly, lbl(tl!("Back side only"))),
        ],
    );
    params.push(booklet(choice("booklet_subset", row_label(tl!("Booklet subset:")), subset, id_of(&BOOKLET, d.booklet_subset))));
    let binding = options(&BINDING, vec![(Binding::Left, lbl(tl!("Left"))), (Binding::Right, lbl(tl!("Right")))]);
    params.push(booklet(choice("binding", row_label(tl!("Binding:")), binding, id_of(&BINDING, d.binding))));
    params.push(booklet(
        number("creep", row_label(tl!("Creep:")), (0.0, print::MAX_CREEP), d.creep, 0.05, 2, UnitKind::Points).tooltip(lbl(tl!(
            "Moves each sheet's pages toward the fold by this much more than the sheet outside it, so the margins match once the booklet is folded and trimmed."
        ))),
    ));

    // Orientation is a segmented choice like Scale and Pages above it, so the card speaks one control style.
    let orientations = vec![
        ("auto".to_owned(), lbl(tl!("Auto")), true),
        ("portrait".to_owned(), lbl(tl!("Portrait")), true),
        ("landscape".to_owned(), lbl(tl!("Landscape")), true),
    ];
    params.push(segmented_field("orientation", lbl(tl!("Orientation")), "auto", true, orientations));

    PrintSection::new(heading, params).untitled()
}

/// Collapsible `More options` disclosure: Layout mode (Poster / Multiple / Booklet / Label),
/// Odd/Even subset & Reverse pages, Comments & Forms, and Advanced (Print as image).
fn more_options_section(d: &PrintDraft, sizes: &[(f64, f64)], units: Unit) -> PrintSection {
    let mut params = paper_actions(d, sizes, units);
    // When `Size` is active, keep the alternate layout tabs tucked neatly here; when another mode
    // is active, `handling_tabs` is promoted into the Scale/Layout card above.
    if d.handling == Handling::Size {
        params.push(handling_tabs(d));
    }

    let subset = options(
        &SUBSET,
        vec![(Subset::All, lbl(tl!("All pages in range"))), (Subset::Odd, lbl(tl!("Odd pages only"))), (Subset::Even, lbl(tl!("Even pages only")))],
    );
    params.push(choice("subset", lbl(tl!("Subset")), subset, id_of(&SUBSET, d.subset)));
    params.push(check("reverse", lbl(tl!("Reverse pages")), d.reverse));

    let content_opts = options(
        &CONTENT,
        vec![
            (Content::Document, lbl(tl!("Document"))),
            (Content::DocumentAndMarkups, lbl(tl!("Document and markups"))),
            (Content::DocumentAndStamps, lbl(tl!("Document and stamps"))),
            (Content::FormFieldsOnly, lbl(tl!("Form fields only"))),
        ],
    );
    params.push(choice("content", lbl(tl!("Comments & Forms")), content_opts, id_of(&CONTENT, d.content)));

    let dpi: Vec<(String, Label)> = IMAGE_DPI.iter().map(|v| ((*v as u32).to_string(), lbl(format!("{} dpi", *v as u32)))).collect();
    params.push(check("as_image", lbl(tl!("Print as image")), d.as_image).tooltip(lbl(tl!(
        "Use it when a printer skips text, shading or transparency. The print is no longer searchable text; with Print in grayscale, the pictures are grey."
    ))));
    params.push(choice("dpi", row_label(tl!("Resolution:")), dpi, &(d.dpi.round() as u32).to_string()).visible_when("as_image", true));

    let open = d.subset != Subset::All || d.reverse || d.content != Content::DocumentAndMarkups || d.as_image || d.custom_new.is_some();
    // Uppercase so `TitleRow::measure` and `HeaderStrength::Overline`'s uppercase paint match exactly (zero clipping).
    PrintSection::new(lbl(tl!("More options").to_uppercase()), params).folded(open)
}

/// The values of every row the draft decides.
pub(super) fn fields_from_draft(d: &PrintDraft) -> DialogFields {
    let mut f = DialogFields::new();
    f.set("color_mode", if d.grayscale { "grayscale" } else { "color" });
    f.set("duplex_ui", id_of(&DUPLEX, d.duplex));
    f.set("which", id_of(&WHICH, d.which));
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
