//! Modal Merge PDFs tool dialog: combine multiple external PDFs from disk and/or currently open
//! PDF tabs in a chosen order, write the combined PDF to a chosen output path, and optionally open
//! the result.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::Ui;
use halopdf_behavior::{DisplayOrder, IconId, ItemSource, Selection};
use halopdf_engine::{DocId, EditError, PagesMissing};
use halopdf_host::{PickRequest, Picked, WriteIntent};
use halopdf_theme::TypeRole;
use halopdf_theme::variant::Tone;
use halopdf_ui::buttons::{Button, IconButton};
use halopdf_ui::choice::Checkbox;
use halopdf_ui::contract::{
    Bind, CollectionEvent, Pad, Props as _, RowAlign, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing, clicked,
};
use halopdf_ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_card, dialog_id};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::form::Field;
use halopdf_ui::layout_components::{Row, Stack};
use halopdf_ui::list::{List, ListRow, RowEvent, TrailingFace, TrailingPart};
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::sections::{DialogRole, FooterButton};
use halopdf_ui::style::SurfaceKind;
use halopdf_ui::text::TextField;

use crate::HaloPdfApp;
use crate::dialogs::cards::{card, cards};
use crate::dialogs::missing_pages::Purpose;
use crate::i18n::fmt;
use crate::workflows::left_signatures;

/// The dialog's key on the dialog host.
const KEY: &str = "page.merge_tool";
/// Row trailing button id for quick removal.
const REMOVE_PART: TrailingPart = TrailingPart::new(0);

/// One PDF queued for merging inside [`MergeDialog`].
#[derive(Clone)]
pub(crate) struct MergeEntry {
    pub(crate) name: String,
    pub(crate) location: String,
    pub(crate) pages: usize,
    pub(crate) bytes: Arc<Vec<u8>>,
    /// Deduplication key (canonical path or `"open:<id>"`).
    pub(crate) source_key: Option<String>,
}

/// Action requested by buttons inside [`MergeDialog`] that need `&mut HaloPdfApp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MergeAction {
    AddFiles,
    AddOpenFiles,
    BrowseOutput,
}

/// Output returned when the user clicks Merge.
#[derive(Clone)]
pub(crate) struct MergeJob {
    pub(crate) entries: Vec<MergeEntry>,
    pub(crate) output_path: String,
    pub(crate) open_after: bool,
}

/// Collection adapter for [`List<usize>`].
struct EntrySource<'a>(&'a [MergeEntry]);

impl DisplayOrder<usize> for EntrySource<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|e| Cow::Borrowed(e.name.as_str()))
    }
}

impl ItemSource<usize> for EntrySource<'_> {}

/// Modal Merge PDFs dialog hosted by `DialogHost`.
pub(crate) struct MergeDialog {
    id: DialogId,
    pub(crate) entries: Vec<MergeEntry>,
    selection: Selection<usize>,
    pub(crate) output_path: String,
    open_after: bool,
    has_open_docs: bool,
    pub(crate) error: Option<String>,
    pending: Option<MergeAction>,
}

impl MergeDialog {
    fn new(has_open_docs: bool) -> Self {
        Self {
            id: dialog_id(KEY),
            entries: Vec::new(),
            selection: Selection::default(),
            output_path: String::new(),
            open_after: true,
            has_open_docs,
            error: None,
            pending: None,
        }
    }

    fn selected_index(&self) -> Option<usize> {
        self.selection.lead.or_else(|| self.selection.items.first().copied()).filter(|&i| i < self.entries.len())
    }

    fn select_index(&mut self, index: Option<usize>) {
        let valid = index.filter(|&i| i < self.entries.len());
        self.selection = match valid {
            Some(i) => Selection::new(vec![i], Some(i), Some(i)),
            None => Selection::default(),
        };
    }

    fn move_selected(&mut self, delta: isize) {
        let Some(idx) = self.selected_index() else { return };
        let Some(next) = idx.checked_add_signed(delta) else { return };
        if next < self.entries.len() {
            self.entries.swap(idx, next);
            self.select_index(Some(next));
        }
    }

    fn remove_at(&mut self, idx: usize) {
        if idx >= self.entries.len() {
            return;
        }
        self.entries.remove(idx);
        let next = if self.entries.is_empty() { None } else { Some(idx.min(self.entries.len() - 1)) };
        self.select_index(next);
    }

    fn push_entry(&mut self, entry: MergeEntry) {
        if let Some(key) = &entry.source_key
            && self.entries.iter().any(|existing| existing.source_key.as_deref() == Some(key.as_str()))
        {
            return;
        }
        self.entries.push(entry);
        self.error = None;
    }
}

impl StackDialog for MergeDialog {
    type Result = MergeJob;

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some(KEY)
    }

    fn show(&mut self, ui: &mut Ui, _stack: &DialogStack) -> Option<DialogResult<MergeJob>> {
        let can_merge = self.entries.len() >= 2;
        let selected = self.selected_index();
        let can_up = selected.is_some_and(|i| i > 0);
        let can_down = selected.is_some_and(|i| i + 1 < self.entries.len());
        let has_entries = !self.entries.is_empty();
        let total_pages: usize = self.entries.iter().map(|e| e.pages).sum();

        let mut move_up = false;
        let mut move_down = false;
        let mut remove_sel = false;
        let mut clear_all = false;
        let mut remove_row: Option<usize> = None;

        let accept = FooterButton::new(tl!("Merge"), DialogRole::Accept).enabled(can_merge);
        let accept = if can_merge { accept } else { accept.disabled_reason(tl!("Add at least two PDF files to merge.")) };
        let buttons = [FooterButton::new(tl!("Cancel"), DialogRole::Cancel), accept];

        let shown = Dialog::new(tl!("Combine files")).buttons(buttons).show(ui, |ui, _| {
            cards(ui, tl!("Combine files"), |ui| {
                dialog_card(ui, |ui, _| {
                    Text::new(tl!("Combine PDFs from disk or open documents in the order shown below."))
                        .role(TypeRole::Caption)
                        .shade(Shade::Muted)
                        .show(ui);

                    // The files in order, on a well of their own, which says what to do while it is empty.
                    Stack::new().fill_width().surface(SurfaceKind::Well).pad(Pad::Tight).show(ui, |ui, _| {
                        if self.entries.is_empty() {
                            Stack::new().fill_width().pad(Pad::Roomy).show(ui, |ui, _| {
                                Row::new().fill_width().align(RowAlign::Center).show(ui, |ui, _| {
                                    Text::new(tl!("Add at least two PDF files to merge.")).shade(Shade::Muted).show(ui);
                                });
                            });
                            return;
                        }
                        let entries_snapshot = &self.entries;
                        let out = List::<usize>::new(tl!("Files"))
                            .select(SelectMode::Single)
                            .selection(Bind::bound(&mut self.selection))
                            .sizing(Sizing::FillWidth)
                            .max_rows(7)
                            .show_items(ui, &EntrySource(entries_snapshot), &mut |key, _| {
                                let Some(entry) = entries_snapshot.get(*key) else {
                                    return ListRow::new("");
                                };
                                let page_str = if entry.pages == 1 {
                                    tl!("1 page").to_string()
                                } else {
                                    fmt(tl!("{n} pages"), &[("n", &entry.pages.to_string())])
                                };
                                let detail = if entry.location.is_empty() { page_str } else { format!("{page_str}  ·  {}", entry.location) };
                                ListRow::new(format!("{}. {}", key + 1, entry.name))
                                    .icon(IconSpec::svg(IconId::new("file-text")))
                                    .detail(detail)
                                    .trailing_part(REMOVE_PART, TrailingFace::Icon(IconSpec::svg(IconId::new("trash-2"))), tl!("Remove").to_string())
                            });
                        for event in &out.events {
                            if let CollectionEvent::Item(idx, RowEvent::Trailing { part, .. }) = event
                                && *part == REMOVE_PART
                            {
                                remove_row = Some(*idx);
                            }
                        }
                    });

                    // What adds files at the start, what orders the chosen one at the end.
                    Row::new().fill_width().align(RowAlign::SpaceBetween).show(ui, |ui, _| {
                        Row::new().id_salt("add").show(ui, |ui, _| {
                            if Button::new(tl!("Add files…")).show(ui).clicked() {
                                self.pending = Some(MergeAction::AddFiles);
                            }
                            if Button::new(tl!("Add open files")).enabled(self.has_open_docs).show(ui).clicked() {
                                self.pending = Some(MergeAction::AddOpenFiles);
                            }
                        });
                        Row::new().id_salt("order").show(ui, |ui, _| {
                            if clicked(&IconButton::new(IconId::new("chevrons-up")).label(tl!("Move up")).enabled(can_up).show(ui)) {
                                move_up = true;
                            }
                            if clicked(&IconButton::new(IconId::new("chevrons-down")).label(tl!("Move down")).enabled(can_down).show(ui)) {
                                move_down = true;
                            }
                            if clicked(&IconButton::new(IconId::new("trash-2")).label(tl!("Remove")).enabled(selected.is_some()).show(ui)) {
                                remove_sel = true;
                            }
                            if Button::new(tl!("Clear")).enabled(has_entries).show(ui).clicked() {
                                clear_all = true;
                            }
                        });
                    });
                });

                card(ui, tl!("Output"), |ui| {
                    Field::new(tl!("Output")).show(ui, |ui, _| {
                        Row::new().show(ui, |ui, _| {
                            TextField::new(tl!("Output"), Bind::bound(&mut self.output_path))
                                .placeholder(tl!("Choose when merging…"))
                                .limit(None)
                                .show(ui);
                            if Button::new(tl!("Browse…")).show(ui).clicked() {
                                self.pending = Some(MergeAction::BrowseOutput);
                            }
                        });
                    });
                    Checkbox::new(Bind::bound(&mut self.open_after)).label(tl!("Open after saving")).show(ui);
                });
            });

            // What went wrong, else how much there is to merge.
            if let Some(err) = &self.error {
                Text::new(err.clone()).role(TypeRole::Caption).tone(Tone::Bad).show(ui);
            } else {
                let counted = |n: usize, one: &str, many: &str| if n == 1 { one.to_owned() } else { fmt(many, &[("n", &n.to_string())]) };
                let files = counted(self.entries.len(), tl!("1 file"), tl!("{n} files"));
                let summary = format!("{files} · {}", counted(total_pages, tl!("1 page"), tl!("{n} pages")));
                Text::new(summary).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
            }
        });

        if move_up {
            self.move_selected(-1);
        } else if move_down {
            self.move_selected(1);
        } else if let Some(idx) = remove_row {
            self.remove_at(idx);
        } else if remove_sel && let Some(idx) = self.selected_index() {
            self.remove_at(idx);
        } else if clear_all {
            self.entries.clear();
            self.selection = Selection::default();
            self.error = None;
        }

        shown.output.result(|| MergeJob {
            entries: std::mem::take(&mut self.entries),
            output_path: std::mem::take(&mut self.output_path),
            open_after: self.open_after,
        })
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file.pdf".to_string())
}

fn parent_display(path: &Path) -> String {
    path.parent().map(|p| p.display().to_string()).unwrap_or_default()
}

fn default_merge_name() -> String {
    "Merged.pdf".to_string()
}

impl HaloPdfApp {
    /// Opens the modal Merge PDFs tool dialog (Pages Ribbon ▸ Tools ▸ Merge).
    pub fn open_merge_dialog(&mut self) {
        let has_open_docs = !self.views.is_empty();
        crate::dialogs::host::open(self, MergeDialog::new(has_open_docs));
    }

    /// Processes pending actions and completion of [`MergeDialog`]; called each pass by `dialogs::host`.
    pub(crate) fn merge_dialog_pass(&mut self, _ctx: &egui::Context) {
        let has_open_docs = !self.views.is_empty();
        if let Some(dialog) = self.dialogs.get_mut::<MergeDialog>() {
            dialog.has_open_docs = has_open_docs;
            if let Some(action) = dialog.pending.take() {
                match action {
                    MergeAction::AddFiles => self.merge_dialog_pick_files(),
                    MergeAction::AddOpenFiles => self.merge_dialog_add_open_files(),
                    MergeAction::BrowseOutput => self.merge_dialog_browse_output(),
                }
            }
        }

        let Some(result) = self.dialogs.take::<MergeDialog>() else { return };
        let DialogResult::Ok(job) = result else { return };
        self.run_merge_job(job);
    }

    fn merge_dialog_pick_files(&mut self) {
        let all: Vec<&str> = std::iter::once("pdf").chain(halopdf_engine::CONVERTIBLE).collect();
        let request =
            PickRequest::open_many("page.merge_tool.add").title(tl!("Add files…")).filter("PDF", &["pdf"]).filter(tl!("PDF, images and text"), &all);
        self.pick_file(request, None, move |app, _, picked| {
            let items: Vec<(String, String, Option<String>, Vec<u8>)> = match picked {
                Picked::Paths(paths) => {
                    let mut out = Vec::new();
                    for path in paths {
                        let name = file_name_of(&path);
                        match app.host.files().read(&path) {
                            Ok(bytes) => {
                                let key = path.to_string_lossy().into_owned();
                                out.push((name, parent_display(&path), Some(key), bytes));
                            }
                            Err(e) => {
                                if let Some(d) = app.dialogs.get_mut::<MergeDialog>() {
                                    d.error = Some(fmt(tl!("Couldn't read {name}: {e}"), &[("name", &name), ("e", &e.to_string())]));
                                }
                            }
                        }
                    }
                    out
                }
                Picked::Contents(files) => files.into_iter().map(|(name, bytes)| (name, String::new(), None, bytes)).collect(),
                _ => return,
            };

            let mut prepared = Vec::new();
            let mut last_error = None;
            for (name, location, source_key, raw) in items {
                match app.prepare_merge_entry(name, location, source_key, raw) {
                    Ok(entry) => prepared.push(entry),
                    Err(err) => last_error = Some(err),
                }
            }

            if let Some(dialog) = app.dialogs.get_mut::<MergeDialog>() {
                for entry in prepared {
                    dialog.push_entry(entry);
                }
                if let Some(err) = last_error {
                    dialog.error = Some(err);
                }
            }
        });
    }

    fn prepare_merge_entry(&self, name: String, location: String, source_key: Option<String>, raw: Vec<u8>) -> Result<MergeEntry, String> {
        let arc = Arc::new(raw);
        let pdf_bytes = if halopdf_engine::source_kind(&name, &arc).is_some_and(|k| !matches!(k, halopdf_engine::SourceKind::Pdf)) {
            self.session
                .convert_to_pdf(&name, &arc)
                .map(|(_, bytes)| bytes)
                .map_err(|e| fmt(tl!("Couldn't convert {name}: {e}"), &[("name", &name), ("e", &e.to_string())]))?
        } else {
            arc
        };
        let pages = self
            .session
            .page_count_of(&name, &pdf_bytes)
            .map_err(|e| fmt(tl!("Couldn't read {name}: {e}"), &[("name", &name), ("e", &e.to_string())]))?;
        Ok(MergeEntry { name, location, pages, bytes: pdf_bytes, source_key })
    }

    fn merge_dialog_add_open_files(&mut self) {
        self.merge_dialog_add_open(Vec::new());
    }

    /// Adds the open documents but `left_out`: those the user would not combine without the pages that can't be read.
    fn merge_dialog_add_open(&mut self, mut left_out: Vec<DocId>) {
        let mut to_add = Vec::new();
        let mut last_error = None;
        for view in &self.views {
            let id = view.id;
            let Some(doc) = self.session.get(id).filter(|_| !left_out.contains(&id)) else { continue };
            let name = doc.name.clone();
            let location = doc.path.as_deref().map(|p| parent_display(Path::new(p))).unwrap_or_else(|| tl!("Current document").to_string());
            let pages = doc.info.pages.len();
            let bytes = match self.session.save_full_bytes(id) {
                Ok(b) => b,
                // Asked before anything is added, so that the files keep the order of the tabs.
                Err(EditError::MissingPages(missing)) => {
                    let missing = PagesMissing { source: Some(name), ..missing };
                    self.ask_missing_pages(&missing, Purpose::Combine, move |app, _, yes| {
                        if yes {
                            app.session.accept_missing_pages(id);
                        } else {
                            left_out.push(id);
                        }
                        app.merge_dialog_add_open(left_out);
                    });
                    return;
                }
                Err(e) => {
                    last_error = Some(fmt(tl!("Couldn't read {name}: {e}"), &[("name", &name), ("e", &e.to_string())]));
                    continue;
                }
            };
            let source_key = Some(format!("open:{}", id.0));
            to_add.push(MergeEntry { name, location, pages, bytes, source_key });
        }
        if let Some(dialog) = self.dialogs.get_mut::<MergeDialog>() {
            for entry in to_add {
                dialog.push_entry(entry);
            }
            if let Some(err) = last_error {
                dialog.error = Some(err);
            }
        }
    }

    fn merge_dialog_browse_output(&mut self) {
        let request = PickRequest::save("page.merge_tool.save").title(tl!("Save as…")).filter("PDF", &["pdf"]).file_name(default_merge_name());
        self.pick_first(request, None, |app, _, path| {
            if let Some(dialog) = app.dialogs.get_mut::<MergeDialog>() {
                dialog.output_path = path.to_string_lossy().into_owned();
            }
        });
    }

    fn run_merge_job(&mut self, job: MergeJob) {
        if job.entries.len() < 2 {
            return;
        }
        let (count, again) = (job.entries.len(), job.clone());
        let sources: Vec<(String, Arc<Vec<u8>>)> = job.entries.into_iter().map(|e| (e.name, e.bytes)).collect();
        let merged = self.session.combine(&sources);
        let Some(merged) = self.unless_missing_in(&sources, merged, move |app, _| app.run_merge_job(again)) else { return };
        let merged = match merged {
            Ok(bytes) => bytes,
            Err(e) => {
                self.notify_fmt("Couldn't combine files: {e}", &[("e", &e.to_string())]);
                return;
            }
        };

        let signed = sources.iter().any(|(_, bytes)| left_signatures::in_file(bytes, None, |_| None));
        let trimmed = job.output_path.trim().to_string();
        if !trimmed.is_empty() {
            let mut target = PathBuf::from(&trimmed);
            if target.extension().is_none() {
                target.set_extension("pdf");
            }
            self.write_merged_output(target, merged, count, signed, job.open_after);
        } else {
            let request = PickRequest::save("page.merge_tool.save").title(tl!("Save as…")).filter("PDF", &["pdf"]).file_name(default_merge_name());
            let open_after = job.open_after;
            self.pick_first(request, None, move |app, _, path| {
                app.write_merged_output(path, merged, count, signed, open_after);
            });
        }
    }

    fn write_merged_output(&mut self, path: PathBuf, bytes: Arc<Vec<u8>>, count: usize, signed: bool, open_after: bool) {
        if let Err(e) = self.host.files().write(&path, &bytes, WriteIntent::SaveAs) {
            self.notify_fmt("Couldn't write {name}: {e}", &[("name", &path.display().to_string()), ("e", &e.to_string())]);
            return;
        }
        self.notify_fmt("Merged {n} files into {path}", &[("n", &count.to_string()), ("path", &path.display().to_string())]);
        self.tell_signatures_left(signed);
        if open_after {
            let name = file_name_of(&path);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let path_str = path.to_string_lossy().into_owned();
                if path.is_file() {
                    self.open_path_in_group(&path_str, None);
                    return;
                }
            }
            if let Err(e) = self.open_new_document(&name, bytes) {
                self.notify_fmt("Couldn't open the result: {e}", &[("e", &e)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf(pages: usize) -> Arc<Vec<u8>> {
        let session = halopdf_engine::Session::new();
        session.create_blank(612.0, 792.0, pages).expect("sample blank pdf")
    }

    fn entry(name: &str, pages: usize, key: Option<&str>) -> MergeEntry {
        MergeEntry { name: name.to_string(), location: "/tmp".to_string(), pages, bytes: sample_pdf(pages), source_key: key.map(str::to_string) }
    }

    #[test]
    fn merge_dialog_reorders_deduplicates_and_removes_entries() {
        let mut dialog = MergeDialog::new(false);
        dialog.push_entry(entry("a.pdf", 2, Some("/tmp/a.pdf")));
        dialog.push_entry(entry("a.pdf", 2, Some("/tmp/a.pdf"))); // duplicate ignored
        dialog.push_entry(entry("b.pdf", 3, Some("/tmp/b.pdf")));
        dialog.push_entry(entry("c.pdf", 1, Some("/tmp/c.pdf")));
        assert_eq!(dialog.entries.len(), 3);

        dialog.select_index(Some(2));
        dialog.move_selected(-1);
        assert_eq!(dialog.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["a.pdf", "c.pdf", "b.pdf"]);
        assert_eq!(dialog.selected_index(), Some(1));

        dialog.move_selected(1);
        assert_eq!(dialog.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["a.pdf", "b.pdf", "c.pdf"]);

        dialog.remove_at(1);
        assert_eq!(dialog.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["a.pdf", "c.pdf"]);
    }

    #[test]
    fn merge_combines_external_pdfs_in_order() {
        let session = halopdf_engine::Session::new();
        let sources = vec![("first.pdf".to_string(), sample_pdf(2)), ("second.pdf".to_string(), sample_pdf(3))];
        let combined = session.combine(&sources).expect("combine succeeds");
        assert_eq!(session.page_count_of("Merged.pdf", &combined).expect("valid pdf"), 5);
    }
}
