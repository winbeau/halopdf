//! The page dialogs: Split, Extract, Rotate, Number pages and Replace, each a [`HostedParamDialog`] the dialog host
//! owns. The rows are the dialog's values; the footer button answers them and the pass applies the answer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::host::{PickRequest, Picked, WriteIntent};
use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::pages::{PageRange, PageScope, Subset};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::{Radio, RadioGroup};
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind, ParamResult};
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::memory::SaveKey;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::{NumberField, TextField};
use egui::Ui;
use halopdf_engine::{Edit, EditError, LabelStyle, PageOrientation, PageParity, PagesMissing, Session, SplitBy};

use super::cards::{card, cards, note};
use super::missing_pages::Purpose;
use crate::i18n::fmt;
use crate::workflows::files::{ExtractOptions, PickTarget, SplitPlan, pages_to_extract, strip_pdf};
use crate::{HaloPdfApp, dialogs};

const SPLIT: &str = "page.split";
const EXTRACT: &str = "page.extract";
const ROTATE: &str = "page.rotate_dialog";
const NUMBER: &str = "page.number";
const REPLACE: &str = "page.replace";

/// `(id, label)` options of a radio or choice row.
fn options(items: &[(&str, &str)]) -> Vec<(String, Label)> {
    items.iter().map(|(id, label)| (id.to_string(), Label::from(label.to_string()))).collect()
}

/// Which PDF [`SplitDialog`] will split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitSourceKind {
    Current,
    External,
}

/// How [`SplitDialog`] divides the chosen PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitMode {
    Pages,
    Ranges,
    Size,
    Bookmarks,
    Selection,
}

/// Action inside [`SplitDialog`] that needs `&mut HaloPdfApp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitAction {
    BrowseSource,
    BrowseOutput,
}

/// Metadata of an external PDF picked for splitting.
#[derive(Clone)]
pub(crate) struct ExternalSplitPdf {
    name: String,
    bytes: Arc<Vec<u8>>,
    count: usize,
    marks: Vec<usize>,
}

/// What Split reads of the active document.
#[derive(Clone)]
struct SplitFacts {
    name: String,
    count: usize,
    /// The selected pages other than the first: a part cannot start before page 1.
    cuts: Vec<usize>,
    /// The first page of each top-level bookmark.
    marks: Vec<usize>,
}

/// Parses comma-separated 1-based page groups (e.g. `"1-3, 4-6, 8"`) where each comma-separated
/// group becomes one split file. Returns 0-based page lists per output file.
fn parse_split_ranges(text: &str, count: usize) -> Result<Vec<Vec<usize>>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(tl!("Enter page ranges, e.g. 1-3, 4-6.").to_string());
    }
    let mut groups = Vec::new();
    for raw in trimmed.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let pages = halopdf_engine::print::select_pages(count, Some(token), &[], halopdf_engine::print::Subset::All, false)
            .map_err(|e| e.said(&crate::i18n::words))?;
        if pages.is_empty() {
            return Err(tl!("No pages selected").to_string());
        }
        groups.push(pages);
    }
    if groups.is_empty() {
        return Err(tl!("Enter page ranges, e.g. 1-3, 4-6.").to_string());
    }
    Ok(groups)
}

/// Completed Split request returned when the user clicks Split.
#[derive(Clone)]
pub(crate) enum SplitTarget {
    Current,
    External(ExternalSplitPdf),
}

#[derive(Clone)]
pub(crate) enum SplitJobPlan {
    Standard(SplitPlan),
    Ranges(Vec<Vec<usize>>),
}

#[derive(Clone)]
pub(crate) struct SplitJob {
    target: SplitTarget,
    plan: SplitJobPlan,
    output_dir: String,
}

type SplitOutputFiles = Vec<(String, Arc<Vec<u8>>)>;

/// Modal Split PDF dialog supporting both the active document and any external PDF on disk.
pub(crate) struct SplitDialog {
    id: DialogId,
    source: SplitSourceKind,
    current: Option<SplitFacts>,
    external: Option<ExternalSplitPdf>,
    external_path: String,
    external_error: Option<String>,
    mode: SplitMode,
    pages_per_file: Option<f64>,
    ranges_text: String,
    size_mb: Option<f64>,
    output_dir: String,
    pending: Option<SplitAction>,
}

impl SplitDialog {
    fn new(current: Option<SplitFacts>, before_selected: bool) -> Self {
        let source = if current.is_some() { SplitSourceKind::Current } else { SplitSourceKind::External };
        let mode = if before_selected && current.as_ref().is_some_and(|f| !f.cuts.is_empty()) { SplitMode::Selection } else { SplitMode::Pages };
        Self {
            id: dialog_id(SPLIT),
            source,
            current,
            external: None,
            external_path: String::new(),
            external_error: None,
            mode,
            pages_per_file: Some(1.0),
            ranges_text: String::new(),
            size_mb: Some(2.0),
            output_dir: String::new(),
            pending: None,
        }
    }

    fn active_counts(&self) -> Option<(usize, &[usize], &[usize])> {
        match self.source {
            SplitSourceKind::Current => self.current.as_ref().map(|f| (f.count, f.marks.as_slice(), f.cuts.as_slice())),
            SplitSourceKind::External => self.external.as_ref().map(|e| (e.count, e.marks.as_slice(), &[][..])),
        }
    }

    fn current_plan(&self, cuts: &[usize]) -> Result<(SplitJobPlan, Option<usize>), String> {
        let count = self.active_counts().map_or(0, |(c, _, _)| c);
        match self.mode {
            SplitMode::Pages => {
                let n = (self.pages_per_file.unwrap_or(1.0).round() as i64).max(1) as usize;
                let by = SplitBy::PageCount(n);
                let files = halopdf_engine::split_ranges(count, &by).len();
                Ok((SplitJobPlan::Standard(SplitPlan::By(by)), Some(files)))
            }
            SplitMode::Ranges => {
                let groups = parse_split_ranges(&self.ranges_text, count)?;
                let files = groups.len();
                Ok((SplitJobPlan::Ranges(groups), Some(files)))
            }
            SplitMode::Size => {
                let bytes = (self.size_mb.unwrap_or(2.0).max(0.05) * 1_048_576.0) as usize;
                Ok((SplitJobPlan::Standard(SplitPlan::Size(bytes)), None))
            }
            SplitMode::Bookmarks => {
                let marks = self.active_counts().map_or(&[][..], |(_, m, _)| m);
                let files = halopdf_engine::split_ranges(count, &SplitBy::Before(marks.to_vec())).len();
                Ok((SplitJobPlan::Standard(SplitPlan::Bookmarks), Some(files)))
            }
            SplitMode::Selection => {
                let by = SplitBy::Before(cuts.to_vec());
                let files = halopdf_engine::split_ranges(count, &by).len();
                Ok((SplitJobPlan::Standard(SplitPlan::By(by)), Some(files)))
            }
        }
    }
}

impl StackDialog for SplitDialog {
    type Result = SplitJob;

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some(SPLIT)
    }

    fn show(&mut self, ui: &mut Ui, _stack: &DialogStack) -> Option<DialogResult<SplitJob>> {
        if self.source == SplitSourceKind::Current && self.current.is_none() {
            self.source = SplitSourceKind::External;
        }
        let (count, marks_len, cuts_vec) = match self.active_counts() {
            Some((c, m, cuts)) => (c, m.len(), cuts.to_vec()),
            None => (0, 0, Vec::new()),
        };
        if (self.mode == SplitMode::Selection && cuts_vec.is_empty()) || (self.mode == SplitMode::Bookmarks && marks_len == 0) {
            self.mode = SplitMode::Pages;
        }

        let plan_eval = if count > 0 { Some(self.current_plan(&cuts_vec)) } else { None };
        let ok_enabled = match &plan_eval {
            Some(Ok((SplitJobPlan::Ranges(groups), _))) => !groups.is_empty(),
            Some(Ok((_, files))) => files.is_none_or(|f| f > 1),
            _ => false,
        };

        // Why Split can't be pressed: what is wrong with the ranges, a file still to be chosen, or a split into one file.
        let refusal = match &plan_eval {
            None => Some(tl!("Choose a PDF file…").trim_end_matches('…').to_owned()),
            Some(Err(why)) => Some(why.clone()),
            Some(Ok(_)) if !ok_enabled => Some(tl!("All the pages would go into one file.").to_owned()),
            Some(Ok(_)) => None,
        };
        let accept = FooterButton::new(tl!("Split"), DialogRole::Accept).enabled(ok_enabled);
        let accept = match &refusal {
            Some(why) => accept.disabled_reason(why.clone()),
            None => accept,
        };
        let buttons = [FooterButton::new(tl!("Cancel"), DialogRole::Cancel), accept];

        let has_current = self.current.is_some();
        let current_summary = self.current.as_ref().map(|f| {
            let pages = if f.count == 1 { tl!("1 page").to_string() } else { fmt(tl!("{n} pages"), &[("n", &f.count.to_string())]) };
            format!("{} ({pages})", f.name)
        });
        let ext_summary = self.external.as_ref().map(|e| {
            let pages = if e.count == 1 { tl!("1 page").to_string() } else { fmt(tl!("{n} pages"), &[("n", &e.count.to_string())]) };
            format!("{} — {pages}", e.name)
        });
        let bookmarks_label = fmt(tl!("Top-level bookmarks ({n})"), &[("n", &marks_len.to_string())]);
        let max_pages = count.max(1) as f64;

        // What Split will make, or why it can't: always one line, so the buttons stay where they are.
        let told = match (&refusal, &plan_eval) {
            (Some(why), _) => why.clone(),
            (None, Some(Ok((_, files)))) => {
                let n_str = count.to_string();
                match files {
                    Some(1) => fmt(tl!("Creates 1 file from {n} pages."), &[("n", &n_str)]),
                    Some(f) => fmt(tl!("Creates {f} files from {n} pages."), &[("f", &f.to_string()), ("n", &n_str)]),
                    None => fmt(tl!("Each file holds as many of the {n} pages as fit."), &[("n", &n_str)]),
                }
            }
            _ => String::new(),
        };

        let shown = Dialog::new(tl!("Split document")).buttons(buttons).show(ui, |ui, _| {
            cards(ui, tl!("Split document"), |ui| {
                card(ui, tl!("Source"), |ui| {
                    Field::new(tl!("Source")).show(ui, |ui, _| {
                        RadioGroup::new(tl!("Source"), Bind::bound(&mut self.source)).show(ui, |ui, _| {
                            Row::new().gap(Gap::CardColumn).show(ui, |ui, _| {
                                Radio::new(SplitSourceKind::Current).label(tl!("Current document")).enabled(has_current).show(ui);
                                Radio::new(SplitSourceKind::External).label(tl!("File")).show(ui);
                            });
                        });
                    });
                    if self.source == SplitSourceKind::Current {
                        if let Some(summary) = &current_summary {
                            note(ui, summary.clone());
                        }
                        return;
                    }
                    Field::new(tl!("File")).show(ui, |ui, _| {
                        Row::new().show(ui, |ui, _| {
                            TextField::new(tl!("File"), Bind::bound(&mut self.external_path))
                                .placeholder(tl!("Choose a PDF file…"))
                                .enabled(false)
                                .limit(None)
                                .show(ui);
                            if Button::new(tl!("Browse…")).show(ui).clicked() {
                                self.pending = Some(SplitAction::BrowseSource);
                            }
                        });
                    });
                    if let Some(err) = &self.external_error {
                        Field::new(Label::Empty).id_salt("source-error").show(ui, |ui, _| {
                            Text::new(err.clone()).role(TypeRole::Caption).tone(Tone::Bad).show(ui);
                        });
                    } else {
                        note(ui, ext_summary.clone().unwrap_or_else(|| tl!("Choose any PDF file on disk to split.").to_owned()));
                    }
                });

                card(ui, tl!("Split by"), |ui| {
                    // The number or the ranges of a way stand on its line, and take input while it is chosen.
                    let (mode, from_current) = (self.mode, self.source == SplitSourceKind::Current);
                    let Self { mode: chosen, pages_per_file, ranges_text, size_mb, .. } = &mut *self;
                    Field::new(tl!("Split by")).show(ui, |ui, _| {
                        RadioGroup::new(tl!("Split by"), Bind::bound(&mut *chosen)).show(ui, |ui, _| {
                            Stack::new().show(ui, |ui, _| {
                                Row::new().id_salt("pages").show(ui, |ui, _| {
                                    Radio::new(SplitMode::Pages).label(tl!("Number of pages")).show(ui);
                                    NumberField::new(tl!("Pages per file"), Bind::bound(&mut *pages_per_file))
                                        .range(1.0..=max_pages.max(100.0))
                                        .step(1.0)
                                        .sizing(Sizing::Content)
                                        .enabled(mode == SplitMode::Pages)
                                        .show(ui);
                                    Text::new(tl!("Pages per file")).shade(Shade::Muted).show(ui);
                                });
                                Row::new().id_salt("ranges").show(ui, |ui, _| {
                                    Radio::new(SplitMode::Ranges).label(tl!("Page ranges")).show(ui);
                                    TextField::new(tl!("Page ranges"), Bind::bound(&mut *ranges_text))
                                        .placeholder("1-3, 4-6, 7-10")
                                        .width_chars(18)
                                        .enabled(mode == SplitMode::Ranges)
                                        .show(ui);
                                });
                                Row::new().id_salt("size").show(ui, |ui, _| {
                                    Radio::new(SplitMode::Size).label(tl!("File size")).show(ui);
                                    Text::new(tl!("At most (MB)")).shade(Shade::Muted).show(ui);
                                    NumberField::new(tl!("At most (MB)"), Bind::bound(&mut *size_mb))
                                        .range(0.05..=2000.0)
                                        .step(0.1)
                                        .sizing(Sizing::Content)
                                        .enabled(mode == SplitMode::Size)
                                        .show(ui);
                                });
                                Radio::new(SplitMode::Bookmarks).label(bookmarks_label.clone()).enabled(marks_len > 0).show(ui);
                                Radio::new(SplitMode::Selection)
                                    .label(tl!("Before each selected page (select pages in Organize)"))
                                    .enabled(from_current && !cuts_vec.is_empty())
                                    .show(ui);
                            });
                        });
                    });
                });

                card(ui, tl!("Output folder"), |ui| {
                    Field::new(tl!("Output folder")).show(ui, |ui, _| {
                        Row::new().show(ui, |ui, _| {
                            TextField::new(tl!("Output folder"), Bind::bound(&mut self.output_dir))
                                .placeholder(tl!("Choose when splitting…"))
                                .limit(None)
                                .show(ui);
                            if Button::new(tl!("Browse…")).show(ui).clicked() {
                                self.pending = Some(SplitAction::BrowseOutput);
                            }
                        });
                    });
                });
            });
            Text::new(told.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        });

        let target = match self.source {
            SplitSourceKind::Current => Some(SplitTarget::Current),
            SplitSourceKind::External => self.external.clone().map(SplitTarget::External),
        };
        let output_dir = self.output_dir.clone();
        shown.output.result(|| {
            let plan = match self.current_plan(&cuts_vec) {
                Ok((p, _)) => p,
                Err(_) => SplitJobPlan::Standard(SplitPlan::By(SplitBy::PageCount(1))),
            };
            SplitJob { target: target.unwrap_or(SplitTarget::Current), plan, output_dir }
        })
    }
}

/// What Extract reads of the active document.
#[derive(Clone)]
struct ExtractFacts {
    selected: Vec<usize>,
    count: usize,
}

impl ExtractFacts {
    fn dialog<'b>(&self, fields: &'b mut DialogFields) -> ParamDialog<'b> {
        let typed = fields.text("pages").unwrap_or_default().to_string();
        // The hint is the selection as a range, which an empty field takes.
        let hint = match crate::combine_ui::range_of(&self.selected, self.count) {
            all if all.is_empty() && self.count > 1 => format!("1-{}", self.count),
            all if all.is_empty() => "1".to_string(),
            some => some,
        };
        let chosen = pages_to_extract(&typed, self.selected.clone(), self.count);
        let message = match &chosen {
            Ok(pages) if pages.len() == 1 => tl!("1 page selected.").to_string(),
            Ok(pages) => fmt(tl!("{n} pages selected."), &[("n", &pages.len().to_string())]),
            Err(e) => e.clone(),
        };
        let bad = chosen.is_err();
        let params = vec![
            Param::new("pages", tl!("Pages"), ParamKind::text("")).hint(hint),
            if bad { Param::alert("pages-message", Tone::Bad, message) } else { Param::note("pages-message", message) },
            Param::new("name", tl!("File name"), ParamKind::text("")),
            Param::new("delete", tl!("Delete pages after extracting"), ParamKind::bool(false)),
            Param::new("separate", tl!("Extract pages as separate files"), ParamKind::bool(false)),
        ];
        let dialog = ParamDialog::new(EXTRACT, tl!("Extract pages"), params).ok_label(tl!("Extract").into()).values(Bind::bound(fields));
        dialog.ok_enabled(chosen.is_ok())
    }
}

/// The rotation a Direction choice names.
fn degrees_of(fields: &DialogFields) -> i64 {
    match fields.text("direction") {
        Some("270") => 270,
        Some("180") => 180,
        _ => 90,
    }
}

fn orientation_of(fields: &DialogFields) -> PageOrientation {
    match fields.text("orientation") {
        Some("landscape") => PageOrientation::Landscape,
        Some("portrait") => PageOrientation::Portrait,
        _ => PageOrientation::Both,
    }
}

fn parity_of(subset: Subset) -> PageParity {
    match subset {
        Subset::All => PageParity::Both,
        Subset::Even => PageParity::Even,
        Subset::Odd => PageParity::Odd,
    }
}

fn rotate_dialog<'b>(fields: &'b mut DialogFields, count: usize, current: usize) -> ParamDialog<'b> {
    let valid = PageRangeOptions::value(fields, "pages").is_some();
    let params = vec![
        Param::new(
            "direction",
            tl!("Direction:"),
            ParamKind::radio(
                options(&[("90", tl!("Clockwise 90 degrees")), ("270", tl!("Counterclockwise 90 degrees")), ("180", tl!("180 degrees"))]),
                Some("90".into()),
            ),
        ),
        PageRangeOptions::param("pages", tl!("Pages:"), count, current, PageRangeChoices::SelectedFromTo),
        // Of the pages, only the even or odd ones and those that stand or lie: one caption over two lists.
        Param::custom("orientation", tl!("Rotate:"), |ui, fields, _| {
            let shown = Stack::new().show(ui, |ui, _| {
                PageRangeOptions::subset_select(ui, fields, "pages");
                let entries = [
                    Entry::new("both".to_string(), tl!("Landscape and Portrait Pages")),
                    Entry::new("landscape".to_string(), tl!("Landscape Pages")),
                    Entry::new("portrait".to_string(), tl!("Portrait Pages")),
                ];
                let now = fields.text("orientation").unwrap_or("both").to_string();
                let picked = Select::new(tl!("Rotate:"), Bind::given(now), &entries).show(ui);
                if let Some(chosen) = picked.value().cloned() {
                    fields.set("orientation".to_string(), FieldValue::Text(chosen));
                }
            });
            shown.output
        })
        .opens_with(FieldValue::Text("both".into())),
    ];
    ParamDialog::new(ROTATE, tl!("Rotate Pages"), params)
        .ok_label(tl!("Rotate").into())
        .ok_enabled(valid)
        .ok_reason(tl!("No pages selected").into())
        .remember(SaveKey::new("halopdf.page_rotate"))
        .values(Bind::bound(fields))
}

/// The label styles Number pages offers.
const STYLES: [(&str, LabelStyle, &str); 6] = [
    ("decimal", LabelStyle::Decimal, "1, 2, 3"),
    ("lower_roman", LabelStyle::LowerRoman, "i, ii, iii"),
    ("upper_roman", LabelStyle::UpperRoman, "I, II, III"),
    ("lower_alpha", LabelStyle::LowerAlpha, "a, b, c"),
    ("upper_alpha", LabelStyle::UpperAlpha, "A, B, C"),
    ("none", LabelStyle::None, "None (prefix only)"),
];

fn style_of(fields: &DialogFields) -> LabelStyle {
    let id = fields.text("style").unwrap_or("decimal");
    STYLES.iter().find(|(s, ..)| *s == id).map_or(LabelStyle::Decimal, |(_, style, _)| *style)
}

/// The 1-based `from` and `to` of a Number pages or Replace dialog, as the rows hold them.
fn span(fields: &DialogFields) -> (usize, usize) {
    let page = |key| fields.int(key).map_or(1, |n| n.max(1) as usize);
    (page("from"), page("to"))
}

fn number_dialog<'b>(fields: &'b mut DialogFields, count: usize) -> ParamDialog<'b> {
    let (from, to) = span(fields);
    let (style, prefix) = (style_of(fields), fields.text("prefix").unwrap_or_default().to_string());
    let start = fields.int("start").map_or(1, |n| n.max(1) as u32);
    let label = |k: u32| format!("{prefix}{}", style.format(k));
    // `to` can be below `from` while it is being typed.
    let preview = if to <= from {
        label(start)
    } else {
        let last = start.saturating_add(u32::try_from(to - from).unwrap_or(u32::MAX));
        format!("{}, {} … {}", label(start), label(start.saturating_add(1)), label(last))
    };
    let last = count.max(1) as i64;
    let params = vec![
        Param::new("from", tl!("Pages"), ParamKind::int(Some(1), Some(last), 1)),
        Param::new("to", fmt(tl!("to (of {n})"), &[("n", &count.to_string())]), ParamKind::int(Some(1), Some(last), last)).beside_previous(),
        Param::new(
            "style",
            tl!("Style"),
            ParamKind::choice(STYLES.iter().map(|(id, _, label)| (id.to_string(), Label::from(label.to_string()))).collect(), Some("decimal".into())),
        ),
        Param::new("prefix", tl!("Prefix"), ParamKind::text("")),
        Param::new("start", tl!("Start"), ParamKind::int(Some(1), Some(99_999), 1)),
    ];
    ParamDialog::new(NUMBER, tl!("Number pages"), params)
        .ok_label(tl_ctx!("button", "Number").into())
        .ok_enabled(from <= to)
        .ok_reason(tl!("The last page comes before the first.").into())
        .footer_note(fmt(tl!("Labels: {preview}. Later pages keep their labels."), &[("preview", &preview)]))
        .remember(SaveKey::new("halopdf.page_number"))
        .values(Bind::bound(fields))
}

/// The file and document a Replace dialog was opened for; the dialog's rows hold only the page numbers.
pub(crate) struct ReplaceSource {
    name: String,
    bytes: Arc<Vec<u8>>,
    src_pages: usize,
    count: usize,
    /// The selection when the dialog opened (0-based): an untouched range replaces these pages, so a gap between
    /// selected pages is left alone.
    pages: Vec<usize>,
    /// The range rows' opening values; rows that differ from them are an edit.
    opening: (usize, usize),
    /// The document whose pages are replaced, as it was when the dialog opened.
    target: Option<PickTarget>,
}

impl ReplaceSource {
    /// The pages to replace (0-based).
    fn pages(&self, fields: &DialogFields) -> Vec<usize> {
        let (from, to) = span(fields);
        if (from, to) == self.opening { self.pages.clone() } else { (from.saturating_sub(1)..to).collect() }
    }

    fn dialog<'b>(&self, fields: &'b mut DialogFields) -> ParamDialog<'b> {
        let n = self.pages(fields).len().max(1);
        let max_start = (self.src_pages.saturating_sub(n) + 1).max(1);
        let src_from = fields.int("src_from").map_or(1, |s| s.max(1) as usize).min(max_start);
        fields.set("src_from", src_from as i64);
        let (from, to) = span(fields);
        let fits = n <= self.src_pages && from <= to;
        let count = self.count.max(1) as i64;
        let params = vec![
            Param::new("from", tl!("Replace pages"), ParamKind::int(Some(1), Some(count), 1)),
            Param::new("to", tl!("to"), ParamKind::int(Some(1), Some(count), count)).beside_previous(),
            Param::read_only_text("replacement", tl!("Replacement"), self.name.clone()),
            Param::new("src_from", tl!("From page"), ParamKind::int(Some(1), Some(max_start as i64), 1)),
            Param::note(
                "totals",
                fmt(
                    tl!("Original: {n} pages. Replacement: pages {a} to {b} of {m}."),
                    &[
                        ("n", &count.to_string()),
                        ("a", &src_from.to_string()),
                        ("b", &(src_from + n.saturating_sub(1)).to_string()),
                        ("m", &self.src_pages.to_string()),
                    ],
                ),
            ),
        ];
        ParamDialog::new(REPLACE, tl!("Replace Pages"), params)
            .ok_label(tl!("Replace").into())
            .ok_enabled(fits)
            .ok_reason(tl!("The replacement file doesn't have that many pages.").into())
            .footer_note(tl!("Only the page content changes: links, comments, form fields and bookmarks on the original pages stay."))
            .values(Bind::bound(fields))
    }
}

impl HaloPdfApp {
    /// Opens the dialog `key`; `seeds` are this open's facts, which win over the values the dialog remembers.
    fn open_page_dialog(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        seeds: Vec<(&'static str, FieldValue)>,
        build: impl for<'b> Fn(&'b mut DialogFields) -> ParamDialog<'b> + Send + 'static,
    ) {
        let mut dialog = HostedParamDialog::new(ctx, key, DialogFields::new(), build);
        for (field, value) in seeds {
            dialog.set_field(field, value);
        }
        dialogs::host::open(self, dialog);
    }

    fn split_facts(&self) -> Option<SplitFacts> {
        let (i, id) = self.active_ids()?;
        let doc = self.session.get(id)?;
        let name = doc.name.clone();
        let count = doc.info.pages.len();
        let cuts = self.views[i].selected.items.iter().copied().filter(|p| *p > 0).collect();
        let marks = self.session.bookmark_splits(id).into_iter().map(|m| m.0).collect();
        Some(SplitFacts { name, count, cuts, marks })
    }

    /// Show Split; `before_selected` opens it on the cuts before the selected pages when there are any.
    /// Works both with an active document and (when invoked as a tool) on external PDF files.
    pub fn open_split(&mut self, _ctx: &egui::Context, before_selected: bool) {
        let facts = self.split_facts();
        dialogs::host::open(self, SplitDialog::new(facts, before_selected));
    }

    fn split_dialog_browse_source(&mut self) {
        let request = PickRequest::open("page.split.source").title(tl!("Choose a PDF file…")).filter("PDF", &["pdf"]);
        self.pick_file(request, None, |app, _, picked| {
            let (path_display, name, bytes) = match picked {
                Picked::Paths(paths) => {
                    let Some(path) = paths.into_iter().next() else { return };
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file.pdf".to_string());
                    let display = path.display().to_string();
                    match app.host.files().read(&path) {
                        Ok(b) => (display, name, b),
                        Err(e) => {
                            if let Some(d) = app.dialogs.get_mut::<SplitDialog>() {
                                d.external_path = display;
                                d.external = None;
                                d.external_error = Some(fmt(tl!("Couldn't read {name}: {e}"), &[("name", &name), ("e", &e.to_string())]));
                            }
                            return;
                        }
                    }
                }
                Picked::Contents(files) => {
                    let Some((name, bytes)) = files.into_iter().next() else { return };
                    (name.clone(), name, bytes)
                }
                _ => return,
            };

            let arc = Arc::new(bytes);
            let mut probe = Session::new();
            match probe.open(name.clone(), None, arc.clone(), None) {
                Ok(id) => {
                    let count = probe.get(id).map_or(0, |d| d.info.pages.len());
                    let marks: Vec<usize> = probe.bookmark_splits(id).into_iter().map(|m| m.0).collect();
                    if let Some(d) = app.dialogs.get_mut::<SplitDialog>() {
                        d.external_path = path_display;
                        d.external_error = None;
                        d.external = Some(ExternalSplitPdf { name, bytes: arc, count, marks });
                    }
                }
                Err(e) => {
                    if let Some(d) = app.dialogs.get_mut::<SplitDialog>() {
                        d.external_path = path_display;
                        d.external = None;
                        d.external_error = Some(fmt(tl!("Couldn't open {name}: {e}"), &[("name", &name), ("e", &crate::i18n::open_error(&e))]));
                    }
                }
            }
        });
    }

    fn split_dialog_browse_output(&mut self) {
        let request = PickRequest::folder("page.split.output").title(tl!("Choose a folder for the split files"));
        self.pick_first(request, None, |app, _, dir| {
            if let Some(d) = app.dialogs.get_mut::<SplitDialog>() {
                d.output_dir = dir.to_string_lossy().into_owned();
            }
        });
    }

    fn run_split_job(&mut self, ctx: &egui::Context, job: SplitJob) {
        self.split_with(ctx, job, false);
    }

    /// [`Self::run_split_job`]. `agreed`: the user would split a file that isn't open without the pages that can't be read.
    fn split_with(&mut self, ctx: &egui::Context, job: SplitJob, agreed: bool) {
        let again = job.clone();
        let output_dir = {
            let trimmed = job.output_dir.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        };
        match (job.target, job.plan) {
            (SplitTarget::Current, SplitJobPlan::Standard(plan)) if output_dir.is_none() => {
                self.split_active(ctx, &plan);
            }
            (SplitTarget::Current, plan) => {
                if !self.commit_form_typing(ctx) {
                    return;
                }
                let Some((_, id)) = self.active_ids() else { return };
                let stem = self.session.get(id).map(|d| strip_pdf(&d.name).to_string()).unwrap_or_else(|| "document".into());
                let signed = splits_signatures(&self.session, id, &plan);
                let split = split_session_doc(&self.session, id, &stem, &plan);
                let Some(split) = self.unless_missing(id, split, move |app, ctx| app.split_with(ctx, again, agreed)) else { return };
                match split {
                    Ok(named) => self.write_split_outputs(&named, signed, output_dir.as_deref()),
                    Err(e) => self.notify_fmt("Couldn't split: {e}", &[("e", &e.to_string())]),
                }
            }
            (SplitTarget::External(ext), plan) => {
                let mut temp = Session::new();
                let id = match temp.open(ext.name.clone(), None, ext.bytes, None) {
                    Ok(id) => id,
                    Err(e) => {
                        self.notify_fmt("Couldn't open {name}: {e}", &[("name", &ext.name), ("e", &crate::i18n::open_error(&e))]);
                        return;
                    }
                };
                if agreed {
                    temp.accept_missing_pages(id);
                }
                let stem = strip_pdf(&ext.name).to_string();
                let signed = splits_signatures(&temp, id, &plan);
                match split_session_doc(&temp, id, &stem, &plan) {
                    Err(EditError::MissingPages(missing)) => {
                        let missing = PagesMissing { source: Some(ext.name), ..missing };
                        self.ask_missing_pages(&missing, Purpose::Copy, move |app, ctx, yes| {
                            if yes {
                                app.split_with(ctx, again, true);
                            }
                        });
                    }
                    Ok(named) => self.write_split_outputs(&named, signed, output_dir.as_deref()),
                    Err(e) => self.notify_fmt("Couldn't split: {e}", &[("e", &e.to_string())]),
                }
            }
        }
    }

    fn write_split_outputs(&mut self, named: &[(String, Arc<Vec<u8>>)], signed: bool, output_dir: Option<&Path>) {
        if let Some(dir) = output_dir {
            for (name, bytes) in named {
                if let Err(e) = self.host.files().write(&dir.join(name), bytes, WriteIntent::SaveAs) {
                    self.notify_fmt("Couldn't write {name}: {e}", &[("name", name), ("e", &e.to_string())]);
                    return;
                }
            }
            if named.len() == 1 {
                self.notify_fmt("Wrote 1 file to {dir}", &[("dir", &dir.display().to_string())]);
            } else {
                self.notify_fmt("Wrote {n} files to {dir}", &[("n", &named.len().to_string()), ("dir", &dir.display().to_string())]);
            }
            self.tell_signatures_left(signed);
        } else {
            self.write_split_files(named.to_vec(), signed);
        }
    }

    /// Show Extract pages, its file name the document's (#737) and no page ranges typed, so it takes the selected
    /// pages until some are (#3593).
    pub fn open_extract(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let name = self.session.get(id).map(|d| strip_pdf(&d.name).to_string()).unwrap_or_default();
        let facts = ExtractFacts { selected: self.views[i].target_pages(), count: self.views[i].page_count() };
        self.open_page_dialog(ctx, EXTRACT, vec![("name", FieldValue::from(name))], move |fields| facts.dialog(fields));
    }

    /// Show Rotate Pages, on the selected pages when there are any, else on all.
    pub fn open_rotate(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(1, |d| d.info.pages.len());
        let current = self.views[i].current();
        let scope = if self.views[i].selected.items.is_empty() { PageScope::All } else { PageScope::Selection };
        let range = PageRangeOptions::field_value(&PageRange { scope, ..PageRange::default() });
        self.open_page_dialog(ctx, ROTATE, vec![("pages", range)], move |fields| rotate_dialog(fields, count, current));
    }

    /// Show Number pages over the selected pages (or the current one).
    pub fn open_number_pages(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(1, |d| d.info.pages.len());
        let v = &self.views[i];
        let pages: Vec<usize> = if v.selected.items.is_empty() { vec![v.current()] } else { v.selected.items.clone() };
        let (lo, hi) = (pages.iter().min().copied().unwrap_or(0), pages.iter().max().copied().unwrap_or(0));
        let seeds = vec![("from", FieldValue::from((lo + 1) as i64)), ("to", FieldValue::from((hi + 1) as i64))];
        self.open_page_dialog(ctx, NUMBER, seeds, move |fields| number_dialog(fields, count));
    }

    /// Open the Replace Pages dialog for `bytes`, replacing the selection (or the current page).
    pub fn start_replace(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>) {
        let Some((i, id)) = self.active_ids() else { return };
        let bytes = Arc::new(bytes);
        let src_pages = match self.session.replace_source(id, &name, &bytes) {
            Ok(n) => n,
            Err(e) => {
                self.notify_fmt("Couldn't use {name}: {e}", &[("name", &name), ("e", &e.to_string())]);
                return;
            }
        };
        let count = self.session.get(id).map_or(1, |d| d.info.pages.len());
        let pages = self.views[i].target_pages();
        let opening = (pages.first().map_or(1, |p| p + 1), pages.last().map_or(1, |p| p + 1));
        let target = self.pick_target(Some(id));
        let source = Arc::new(ReplaceSource { name, bytes, src_pages, count, pages, opening, target });
        let seeds =
            vec![("from", FieldValue::from(opening.0 as i64)), ("to", FieldValue::from(opening.1 as i64)), ("src_from", FieldValue::from(1i64))];
        self.replace_source = Some(source.clone());
        self.open_page_dialog(ctx, REPLACE, seeds, move |fields| source.dialog(fields));
    }

    /// The answer of the dialog `key` once it finished with OK; Cancel and a dialog still open give `None`.
    fn answered(&mut self, ctx: &egui::Context, key: &str) -> Option<ParamResult> {
        match self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(key))? {
            DialogResult::Ok(result) => {
                result.remember(ctx);
                Some(result)
            }
            _ => None,
        }
    }

    /// Applies the page dialogs that finished this pass; called by the dialog host's pass.
    pub(crate) fn page_dialogs_pass(&mut self, ctx: &egui::Context) {
        if let Some(action) = self.dialogs.get_mut::<SplitDialog>().and_then(|d| d.pending.take()) {
            match action {
                SplitAction::BrowseSource => self.split_dialog_browse_source(),
                SplitAction::BrowseOutput => self.split_dialog_browse_output(),
            }
        }
        if let Some(DialogResult::Ok(job)) = self.dialogs.take::<SplitDialog>() {
            self.run_split_job(ctx, job);
        }
        if let Some(result) = self.answered(ctx, EXTRACT) {
            let f = &result.fields;
            self.extract_selection(
                ctx,
                ExtractOptions {
                    separate: f.bool("separate").unwrap_or(false),
                    delete: f.bool("delete").unwrap_or(false),
                    name: f.text("name").unwrap_or_default().to_string(),
                    pages: f.text("pages").unwrap_or_default().to_string(),
                },
            );
        }
        if let Some(result) = self.answered(ctx, ROTATE)
            && let Some(range) = PageRangeOptions::value(&result.fields, "pages")
            && let Some((i, id)) = self.active_ids()
        {
            let count = self.session.get(id).map_or(0, |d| d.info.pages.len());
            let base = range.pages(count, self.views[i].current(), &self.views[i].target_pages());

            self.rotate_pages(ctx, degrees_of(&result.fields), base, parity_of(range.subset), orientation_of(&result.fields));
        }
        if let Some(result) = self.answered(ctx, NUMBER) {
            let (from, to) = span(&result.fields);
            self.apply_edit(
                ctx,
                Edit::NumberPages {
                    from: from - 1,
                    to: to.max(from) - 1,
                    style: style_of(&result.fields),
                    prefix: result.fields.text("prefix").unwrap_or_default().to_string(),
                    first: result.fields.int("start").map_or(1, |n| n.max(1) as u32),
                },
            );
        }
        if let Some(done) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(REPLACE)) {
            let source = self.replace_source.take();
            if let (DialogResult::Ok(result), Some(source)) = (done, source)
                // The pages belong to the document the dialog was opened on (#167).
                && self.still_pick_target(source.target)
            {
                let pages = source.pages(&result.fields);
                let src_from = result.fields.int("src_from").map_or(1, |s| s.max(1) as usize);
                let n = pages.len();
                let src_pages: Vec<usize> = (src_from - 1..src_from - 1 + n).collect();
                if self.apply_edit(
                    ctx,
                    Edit::ReplacePages { pages, name: source.name.clone(), bytes: source.bytes.clone(), src_pages: src_pages.clone() },
                ) {
                    self.tell_signatures_left(crate::workflows::left_signatures::in_file(&source.bytes, None, |_| Some(src_pages)));
                }
            }
        }
    }
}

/// Whether `plan` puts pages with digital signatures into the files it makes.
fn splits_signatures(session: &Session, id: halopdf_engine::DocId, plan: &SplitJobPlan) -> bool {
    let pages = match plan {
        SplitJobPlan::Ranges(groups) => Some(groups.concat()),
        SplitJobPlan::Standard(_) => None,
    };
    session.get(id).is_some_and(|doc| crate::workflows::left_signatures::on_pages(doc, pages.as_deref()))
}

/// Splits document `id` in `session` according to `plan` and returns `(filename, bytes)` pairs
/// with sanitized, case-insensitively deduplicated names.
fn split_session_doc(session: &Session, id: halopdf_engine::DocId, stem: &str, plan: &SplitJobPlan) -> Result<SplitOutputFiles, EditError> {
    let safe = |t: &str| t.chars().map(|c| if c.is_alphanumeric() || " -_.,()".contains(c) { c } else { '_' }).collect::<String>();
    let mut used = std::collections::HashSet::new();
    let mut dedup = |name: String| -> String {
        let mut unique = name.clone();
        let mut n = 1;
        while !used.insert(unique.to_lowercase()) {
            n += 1;
            unique = format!("{} ({n}).pdf", name.trim_end_matches(".pdf"));
        }
        unique
    };

    match plan {
        SplitJobPlan::Ranges(groups) => {
            let mut out = Vec::with_capacity(groups.len());
            for (idx, pages) in groups.iter().enumerate() {
                let bytes = session.extract(id, pages)?;
                let contiguous = pages.windows(2).all(|w| w[1] == w[0] + 1);
                let name = match (pages.first(), pages.last()) {
                    (Some(&a), Some(&b)) if a == b => format!("{stem} (page {}).pdf", a + 1),
                    (Some(&a), Some(&b)) if contiguous => format!("{stem} (pages {}-{}).pdf", a + 1, b + 1),
                    _ => format!("{stem} (part {}).pdf", idx + 1),
                };
                out.push((dedup(name), bytes));
            }
            Ok(out)
        }
        SplitJobPlan::Standard(std_plan) => {
            let (parts, titles) = match std_plan {
                SplitPlan::By(by) => (session.split(id, by), Vec::new()),
                SplitPlan::Size(max) => (session.split_by_size(id, *max), Vec::new()),
                SplitPlan::Bookmarks => {
                    let marks = session.bookmark_splits(id);
                    let cuts: Vec<usize> = marks.iter().map(|m| m.0).collect();
                    (session.split(id, &SplitBy::Before(cuts)), marks)
                }
            };
            Ok(parts?
                .into_iter()
                .map(|(a, b, bytes)| {
                    let title = titles.iter().find(|(p, _)| *p + 1 == a).map(|(_, t)| safe(t));
                    let name = match title {
                        Some(t) => format!("{stem} - {t}.pdf"),
                        None if a == b => format!("{stem} (page {a}).pdf"),
                        None => format!("{stem} (pages {a}-{b}).pdf"),
                    };
                    (dedup(name), bytes)
                })
                .collect())
        }
    }
}

#[cfg(test)]
mod split_tool_tests {
    use super::*;

    fn sample_pdf(pages: usize) -> Arc<Vec<u8>> {
        let session = Session::new();
        session.create_blank(612.0, 792.0, pages).expect("blank pdf")
    }

    #[test]
    fn parse_split_ranges_splits_comma_groups() {
        let groups = parse_split_ranges("1-2, 3, 4-5", 5).expect("valid ranges");
        assert_eq!(groups, vec![vec![0, 1], vec![2], vec![3, 4]]);
        assert!(parse_split_ranges("", 5).is_err());
        assert!(parse_split_ranges("1-9", 5).is_err());
    }

    #[test]
    fn split_session_doc_splits_external_pdf_by_pages_and_ranges() {
        let bytes = sample_pdf(5);
        let mut session = Session::new();
        let id = session.open("external.pdf", None, bytes, None).expect("open external pdf");

        let by_two =
            split_session_doc(&session, id, "external", &SplitJobPlan::Standard(SplitPlan::By(SplitBy::PageCount(2)))).expect("split every 2 pages");
        assert_eq!(by_two.len(), 3);
        assert_eq!(by_two[0].0, "external (pages 1-2).pdf");
        assert_eq!(by_two[1].0, "external (pages 3-4).pdf");
        assert_eq!(by_two[2].0, "external (page 5).pdf");

        let groups = parse_split_ranges("1-2, 4-5", 5).expect("ranges");
        let by_ranges = split_session_doc(&session, id, "external", &SplitJobPlan::Ranges(groups)).expect("split by ranges");
        assert_eq!(by_ranges.len(), 2);
        assert_eq!(by_ranges[0].0, "external (pages 1-2).pdf");
        assert_eq!(by_ranges[1].0, "external (pages 4-5).pdf");
        assert_eq!(session.page_count_of(&by_ranges[0].0, &by_ranges[0].1).expect("part 1 valid"), 2);
        assert_eq!(session.page_count_of(&by_ranges[1].0, &by_ranges[1].1).expect("part 2 valid"), 2);
    }
}
