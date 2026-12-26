#[cfg(test)]
use super::check_refresh_panic;
use super::{
    Arc, DocId, Document, Edit, EditCtx, EditError, Label, MAX_UNDO, ObjectKind, OnceLock, RenderPool, SaveOptions, Scope, Session,
    carry_verdict_marks, check_permission, comment_list, display_bytes, display_config, editor_signatures, guard, info_fields, inspect, keys_after,
    render_threads, run_edit, scan_colours, scope_of, shown_under_redactions, undrawn_notices, write_full,
};
use crate::page_damage::{rewritten_in_full, working_file};
use crate::{EditNotice, MarkKind, print_preview_layers, scan_cover, scan_text};

/// Add scan cover and ink to edits of invisible OCR text, returning no edit for an unchanged draft. Text of a scan that runs
/// along a slant or turned, or that other ink crosses, is changed as the scan shows it or not at all: a cover with new letters
/// would spoil it, and what crosses it.
fn prepare_ocr_text_edit(
    editor: &mut crate::history::Editor,
    info: &halopdf_render::DocInfo,
    (scans, generation): (&scan_text::Cache, u64),
    edit: Edit,
) -> Result<Option<Edit>, EditError> {
    // Rewriting an OCR word (invisible text over a scan) also hides the scanned word: cover it
    // in the paper's colour and draw the new text in the ink's.
    Ok(Some(match edit {
        Edit::EditTextBlock { page, block, text, mut style } => {
            let plain = style == halopdf_edit::BlockStyle::default();
            // Only invisible text is sampled; the blocks are usually cached from opening it.
            if style.cover.is_none()
                && let Some(info) = info.pages.get(page)
                && let Some(b) = editor.text_blocks(page).ok().and_then(|b| b.get(block).filter(|b| b.invisible).cloned())
            {
                // Nothing to redraw: leave undo history and the dirty flag alone.
                if plain && b.same_words(&text) {
                    return Ok(None);
                }
                // With the text alone changed, the scan's own letters say it.
                if plain {
                    let scan = scan_text::job(scans.clone(), generation, editor.cos.clone(), info.clone(), page, block)(&mut |_| ());
                    if let Some(set) = scan.as_ref().and_then(|scan| scan.compose(&text)) {
                        return Ok(Some(Edit::RedrawScannedText { page, block, words: set.words, patch: set.patch }));
                    }
                    let refused = match &scan {
                        Some(scan) => (!scan.is_plain()).then_some(scan_text::Unread::NoLetter),
                        None => scan_text::refusal(&scans.lock().unwrap_or_else(|e| e.into_inner()), generation, page, block),
                    };
                    let hides = || !scan_cover::may_be_covered(editor, info, page, block);
                    let reason = if scan.is_some() { scan_text::Unread::NoLetter } else { scan_text::Unread::Unclear };
                    if let Some(why) = refused.or_else(|| hides().then_some(reason)) {
                        return Err(EditError::Invalid(why.message().into()));
                    }
                } else if !scan_cover::may_be_covered(editor, info, page, block) {
                    return Err(EditError::Invalid(scan_cover::SCAN_FORMAT_STAYS.into()));
                }
                if let Some((paper, ink)) = guard(|| scan_colours::sample(&editor.cos, info, page, &b)).ok().flatten() {
                    style.cover = Some(paper);
                    style.color = style.color.or(Some(ink));
                    // A text edit alone leaves the words it doesn't change as the scan shows them.
                    style.changed_words_only = plain;
                }
            }
            Edit::EditTextBlock { page, block, text, style }
        }
        other => other,
    }))
}

/// Whether a change of format changes the page, and what it leaves out. `true` for any other edit.
fn format_changes(editor: &crate::history::Editor, edit: &Edit) -> Result<(bool, Vec<halopdf_edit::FormatNote>), EditError> {
    Ok(match edit {
        Edit::PaintText { place, paint } => {
            editor.look(place.page, place.block, |doc, block| halopdf_edit::paints(doc, halopdf_edit::Place { block, ..place.as_edit() }, paint))?
        }
        Edit::ClearTextFormat { place } => {
            let clears = |doc: &halopdf_cos::Document, block| halopdf_edit::clears(doc, halopdf_edit::Place { block, ..place.as_edit() });
            (editor.look(place.page, place.block, clears)?, Vec::new())
        }
        _ => (true, Vec::new()),
    })
}

/// What covers the scan under the paragraph that `edit` gives a format, when it has one.
fn cover_of(editor: &mut crate::history::Editor, info: &halopdf_render::DocInfo, edit: &Edit) -> halopdf_edit::BlockStyle {
    let sampled = match edit {
        Edit::PaintText { place, .. } => info.pages.get(place.page).and_then(|size| {
            let blocks = editor.text_blocks(place.page).ok()?;
            let block = blocks.get(place.block).filter(|b| b.invisible).cloned()?;
            guard(|| scan_colours::sample(&editor.cos, size, place.page, &block)).ok().flatten()
        }),
        _ => None,
    };
    let cover = |(paper, ink)| halopdf_edit::BlockStyle { cover: Some(paper), color: Some(ink), ..Default::default() };
    sampled.map(cover).unwrap_or_default()
}

/// Whether the edit, or any edit inside a batch, deletes pages.
fn deletes_pages(edit: &Edit) -> bool {
    match edit {
        Edit::DeletePages { .. } => true,
        Edit::Batch { edits, .. } => edits.iter().any(deletes_pages),
        _ => false,
    }
}

/// Run `edit` on the working copy `next`; a panic in it is an error like any other.
pub(crate) fn run_checked_edit(next: &mut halopdf_cos::Document, edit: &Edit, cx: &mut EditCtx) -> Result<(), EditError> {
    guard(|| run_edit(next, edit, cx))
        .unwrap_or_else(|m| Err(EditError::Invalid(format!("{} failed unexpectedly ({m}); the document was not changed", edit.label()))))
}

/// An edit between [`Session::begin_edit`] and [`Session::finish_edit`]: the copy of the
/// document it runs on (`next`) and its context.
pub(crate) struct BegunEdit {
    pub(crate) edit: Edit,
    pub(crate) next: halopdf_cos::Document,
    pub(crate) cx: EditCtx,
    scope: Scope,
    signed: bool,
}

impl Session {
    /// Apply an edit. On success the previous state is undoable and the view data is refreshed.
    pub fn apply(&mut self, id: DocId, edit: Edit) -> Result<(), EditError> {
        self.apply_reporting(id, edit).map(|_| ())
    }

    /// Edit a PDF ▸ Edit text: make the grouped text on `page` (0-based) editable, as one undoable
    /// [`Edit::PrepareText`], and say what it prepared, which fonts' maps it repaired and which
    /// groups it left as they were (and why). The counts are this edit's own, not a preview's.
    pub fn prepare_text(&mut self, id: DocId, page: usize) -> Result<halopdf_edit::text::forms::Preparation, EditError> {
        self.apply_reporting(id, Edit::PrepareText { page })?
            .ok_or_else(|| EditError::Invalid("preparing grouped text gave no result; the document was not changed".into()))
    }

    /// [`Session::apply`], giving back what an [`Edit::PrepareText`] did (`None` for other edits).
    fn apply_reporting(&mut self, id: DocId, edit: Edit) -> Result<Option<halopdf_edit::text::forms::Preparation>, EditError> {
        let Some(mut begun) = self.begin_edit(id, edit)? else { return Ok(None) };
        // `next` is a copy: if the edit fails or crashes, the document is unchanged.
        let checked = run_checked_edit(&mut begun.next, &begun.edit, &mut begun.cx);
        self.finish_edit(id, begun, checked)
    }

    /// The first part of [`Session::apply`]: check that `edit` may be made, and make the copy of
    /// the document it runs on, with its context. `None`: there is nothing to do.
    pub(crate) fn begin_edit(&mut self, id: DocId, edit: Edit) -> Result<Option<BegunEdit>, EditError> {
        let now = self.now();
        let today = self.today();
        let accepted_sources = self.accepted_sources.clone();
        let doc = self.doc_mut(id)?;
        doc.edit_notices.clear();
        let scope = scope_of(&edit);
        let mut cx = EditCtx::new(now, doc.generation ^ (id.0 << 48));
        cx.today = today;
        cx.accepted_sources = accepted_sources;
        let reason = doc.read_only_reason.clone().unwrap_or_default();
        let signed = doc.is_signed();
        let editor = doc.editor.as_mut().ok_or(EditError::ReadOnly(reason))?;
        if let Some(p) = editor.cos.permissions() {
            check_permission(&edit, &p)?;
        }
        let Some(edit) = prepare_ocr_text_edit(editor, &doc.info, (&doc.scan_texts, doc.generation), edit)? else {
            return Ok(None);
        };
        if let Edit::PaintText { place, .. } = &edit
            && let Some(info) = doc.info.pages.get(place.page)
            && !guard(|| scan_cover::may_be_covered(editor, info, place.page, place.block)).unwrap_or(false)
        {
            return Err(EditError::Invalid(scan_cover::SCAN_FORMAT_STAYS.into()));
        }
        // A format the text has already is no change.
        let (changes, notes) = guard(|| format_changes(editor, &edit)).unwrap_or_else(|m| Err(EditError::Invalid(m)))?;
        if !changes {
            doc.edit_notices = crate::text_format::notices(notes).collect();
            return Ok(None);
        }
        cx.over_scan = cover_of(editor, &doc.info, &edit);
        // Nothing to bake: leave undo history and the dirty flag alone.
        if matches!(&edit, Edit::FlattenFillSign) && !halopdf_annot::has_visible_fill_sign(&editor.cos) {
            return Ok(None);
        }
        let next = editor.cos.clone();
        cx.renamed_fields.clear();
        cx.redaction_overlays.clear();
        cx.redaction_marks.clear();
        Ok(Some(BegunEdit { edit, next, cx, scope, signed }))
    }

    /// The last part of [`Session::apply`]: keep the edit [`Session::begin_edit`] prepared once
    /// it ran (`checked`), as one undo step, unless it failed.
    pub(crate) fn finish_edit(
        &mut self,
        id: DocId,
        begun: BegunEdit,
        checked: Result<(), EditError>,
    ) -> Result<Option<halopdf_edit::text::forms::Preparation>, EditError> {
        let BegunEdit { edit, mut next, cx, mut scope, signed } = begun;
        let doc = self.doc_mut(id)?;
        let reason = doc.read_only_reason.clone().unwrap_or_default();
        let unsupported_form = doc.xfa_form() == Some(crate::XfaForm::Unsupported);
        let editor = doc.editor.as_mut().ok_or(EditError::ReadOnly(reason))?;
        checked?;
        if cx.nothing_changed {
            doc.edit_notices = crate::text_format::notices(cx.format_notes).collect();
            return Ok(None);
        }
        // Redaction removed what its own interpreter places under the marks. The marks were drawn
        // over the page as the renderer shows it, so the renderer has the last word: on every
        // apply the edit ran, a batch's included.
        if !cx.redaction_marks.is_empty() {
            // A batch that deletes a marked page and adds pages cannot be tied back to the marks:
            // a copy of a page may carry the text the redaction removed from the original only.
            // Fail closed.
            let before: std::collections::HashSet<_> = halopdf_model::pages(&editor.cos).iter().map(|p| p.obj).collect();
            let after: std::collections::HashSet<_> = halopdf_model::pages(&next).iter().map(|p| p.obj).collect();
            if cx.redaction_marks.iter().any(|(o, _)| !after.contains(o)) && after.iter().any(|o| !before.contains(o)) {
                return Err(EditError::Invalid(
                    "a batch that deletes a page with a redaction mark and adds pages can't be verified; the document was not changed".into(),
                ));
            }
            guard(|| shown_under_redactions(&next, &cx.redaction_marks, &cx.redaction_overlays, doc.password.as_deref()))
                .unwrap_or_else(|m| Err(EditError::Invalid(format!("{} failed unexpectedly ({m}); the document was not changed", edit.label()))))?;
        }
        // Renamed fields are said, not slipped in: a repair-log note (with the caveat that
        // scripts were left alone) and a count in the undo step's label.
        let renamed_note = |renamed: &[(String, String)]| {
            (!renamed.is_empty()).then(|| {
                let shown: Vec<String> = renamed.iter().take(5).map(|(old, new)| format!("{old} → {new}")).collect();
                let more = renamed.len().saturating_sub(shown.len());
                let more = if more > 0 { format!(", and {more} more") } else { String::new() };
                format!(
                    "inserted pages renamed {} form field{} to keep their names separate ({}{more}); scripts that refer to the old names were not rewritten",
                    renamed.len(),
                    if renamed.len() == 1 { "" } else { "s" },
                    shown.join(", ")
                )
            })
        };
        if let Some(note) = renamed_note(&cx.renamed_fields) {
            next.note_repair(note);
        }
        // Only Insert from File renames fields; its label says so in a wording the interface
        // translates (the count lives in the repair note).
        let label = match (&edit, cx.renamed_fields.len()) {
            (_, 0) => edit.label(),
            (Edit::InsertPagesFrom { name, .. }, n) => Label::with(
                if n == 1 { "Insert pages from {name} — 1 field renamed" } else { "Insert pages from {name} — fields renamed" },
                name.as_str(),
            ),
            _ => edit.label(),
        };
        // A form with an XFA part holds its values twice, and only its fields are filled in here.
        let xfa_removed = guard(|| settle_xfa(&editor.cos, &mut next, unsupported_form, signed)).unwrap_or_else(|m| {
            Err(EditError::Invalid(format!("removing the form's XFA failed unexpectedly ({m}); the document was not changed")))
        })?;
        if xfa_removed.is_some() {
            // The kind of form the document is changed with it, not only its fields' values.
            scope = Scope::Full;
        }
        // The comments, links and fields of a page go along when a header shrinks its content, and when that ends.
        if scope == Scope::Content && Self::content_refresh_lists(Some(&edit)).1 && halopdf_edit::annotations_moved(&editor.cos, &next) {
            scope = Scope::Full;
        }
        // Signed documents are only ever saved incrementally: an edit that needs a full rewrite
        // (applying redactions, changing security, sanitizing) would invalidate the signatures.
        // So does any edit to a file rebuilt from object headers: it has no chain to append to.
        // Deleted pages remain in earlier incremental revisions (#3407), so rewrite
        // unsigned files in full. Signed files must retain their signed bytes. The working file isn't
        // a file of the user's: it is appended to like any other, or each edit from now on would take
        // as long as writing and checking the whole document. That it can be written is seen once, here.
        let try_rewrite = !signed && deletes_pages(&edit) && !rewritten_in_full(&editor.cos);
        if !signed && deletes_pages(&edit) {
            next.require_full_save_of_files();
        }
        let rewrites = |c: &halopdf_cos::Document| c.full_save_required() || c.encryption_changed();
        if signed && ((rewrites(&next) && !rewrites(&editor.cos)) || (next.is_modified() && next.revisions().is_empty())) {
            return Err(EditError::SignedRewrite(edit.label().to_string()));
        }
        let mut notices = edit_notices(&edit, &editor.cos, &next);
        notices.extend(xfa_removed);
        notices.extend(crate::text_format::notices(cx.format_notes));
        // Places applied redactions left that still hold the removed text, and what became of
        // the PDF/A or PDF/UA identification in the XMP they removed: said, not silent.
        notices.extend(cx.redaction_elsewhere.filter(|e| e.total() > 0 || e.unsearched).map(EditNotice::RedactionElsewhere));
        if cx.redaction_identification != halopdf_redact::Identification::default() {
            notices.push(EditNotice::RedactionIdentification(cx.redaction_identification));
        }
        let previous = std::mem::replace(&mut editor.cos, next);
        let keys = keys_after(&edit).unwrap_or_else(|| editor.keys.clone());
        let previous_keys = std::mem::replace(&mut editor.keys, keys);
        editor.undo.push((label, previous, previous_keys, scope));
        if editor.undo.len() > MAX_UNDO {
            editor.undo.remove(0);
        }
        editor.redo.clear();
        if let Some((_, before, ..)) = editor.undo.last().filter(|_| scope == Scope::Comments) {
            doc.places_stale |= !follow_places(&mut doc.info, before, &editor.cos);
        }
        Self::adopt_keys(doc);
        let refreshed = guard(|| {
            let rewritten = if try_rewrite { Some(Self::try_rewrite(doc)?) } else { None };
            let refreshed = if scope == Scope::Content { Self::refresh_content(doc, Some(&edit)) } else { Self::refresh_scoped(doc, scope) };
            refreshed?;
            match rewritten.filter(|pages| *pages != doc.info.pages.len()) {
                Some(pages) => Err(EditError::Reopen(format!("written anew it would have {pages} pages instead of {}", doc.info.pages.len()))),
                None => Ok(()),
            }
        })
        .unwrap_or_else(|m| Err(EditError::Reopen(m)));
        if let Err(e) = refreshed {
            // Roll back: the edit produced something we cannot display.
            if let Some(ed) = doc.editor.as_mut()
                && let Some((_, prev, keys, _)) = ed.undo.pop()
            {
                ed.cos = prev;
                ed.keys = keys;
            }
            Self::adopt_keys(doc);
            if !matches!(guard(|| Self::refresh(doc)), Ok(Ok(()))) {
                Self::show_released(doc);
            }
            return Err(e);
        }
        doc.dirty = true;
        if let crate::Edit::RedrawScannedText { page, patch, .. } = &edit
            && let Some(info) = doc.info.pages.get(*page)
        {
            scan_text::carry_over(&doc.scan_texts, (doc.generation, doc.generation + 1), info, (*page, patch));
        }
        doc.generation += 1;
        doc.edit_notices = notices;
        Ok(cx.prepared)
    }

    /// Writes `doc` in full, as every save has to after an edit just made, and reads it back as [`Self::check_save`] does:
    /// how many pages it shows. That it can't be written must not come out only at the save, with other edits made since.
    fn try_rewrite(doc: &mut Document) -> Result<usize, EditError> {
        Self::release_working(doc);
        let Some(editor) = doc.editor.as_ref() else { return Ok(doc.info.pages.len()) };
        let bytes = Arc::new(write_full(&editor.cos, &SaveOptions::default()).map_err(|e| EditError::Write(e.to_string()))?);
        halopdf_cos::Document::open_with_password(bytes.clone(), editor.keys.reopen.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))?;
        halopdf_render::count_pages(bytes, doc.password.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))
    }

    /// Undo the last edit of document `id`, keeping it for [`Session::redo`]. Returns its label.
    pub fn undo(&mut self, id: DocId) -> Result<Label, EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or(EditError::NothingToUndo)?;
        let (label, prev, keys, scope) = editor.undo.pop().ok_or(EditError::NothingToUndo)?;
        let current = std::mem::replace(&mut editor.cos, prev);
        let current_keys = std::mem::replace(&mut editor.keys, keys);
        editor.redo.push((label.clone(), current, current_keys, scope));
        if let Some((_, before, ..)) = editor.redo.last().filter(|_| scope == Scope::Comments) {
            doc.places_stale |= !follow_places(&mut doc.info, before, &editor.cos);
        }
        Self::adopt_keys(doc);
        let refreshed = guard(|| Self::refresh_restored(doc, scope)).unwrap_or_else(|m| Err(EditError::Reopen(m)));
        if let Err(e) = refreshed {
            if let Some(ed) = doc.editor.as_mut()
                && let Some((label, current, current_keys, scope)) = ed.redo.pop()
            {
                let prev = std::mem::replace(&mut ed.cos, current);
                let keys = std::mem::replace(&mut ed.keys, current_keys);
                ed.undo.push((label, prev, keys, scope));
            }
            Self::adopt_keys(doc);
            if !matches!(guard(|| Self::refresh(doc)), Ok(Ok(()))) {
                Self::show_released(doc);
            }
            return Err(e);
        }
        doc.edit_notices.clear();
        Self::sync_dirty(doc);
        doc.generation += 1;
        Ok(label)
    }

    /// Redo the last edit of document `id` that [`Session::undo`] took back. Returns its label.
    pub fn redo(&mut self, id: DocId) -> Result<Label, EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or(EditError::NothingToRedo)?;
        let (label, next, keys, scope) = editor.redo.pop().ok_or(EditError::NothingToRedo)?;
        let current = std::mem::replace(&mut editor.cos, next);
        let current_keys = std::mem::replace(&mut editor.keys, keys);
        editor.undo.push((label.clone(), current, current_keys, scope));
        if let Some((_, before, ..)) = editor.undo.last().filter(|_| scope == Scope::Comments) {
            doc.places_stale |= !follow_places(&mut doc.info, before, &editor.cos);
        }
        Self::adopt_keys(doc);
        let refreshed = guard(|| Self::refresh_restored(doc, scope)).unwrap_or_else(|m| Err(EditError::Reopen(m)));
        if let Err(e) = refreshed {
            if let Some(ed) = doc.editor.as_mut()
                && let Some((label, current, current_keys, scope)) = ed.undo.pop()
            {
                let next = std::mem::replace(&mut ed.cos, current);
                let keys = std::mem::replace(&mut ed.keys, current_keys);
                ed.redo.push((label, next, keys, scope));
            }
            Self::adopt_keys(doc);
            if !matches!(guard(|| Self::refresh(doc)), Ok(Ok(()))) {
                Self::show_released(doc);
            }
            return Err(e);
        }
        doc.edit_notices.clear();
        Self::sync_dirty(doc);
        doc.generation += 1;
        Ok(label)
    }

    /// Unsaved when the working graph is not the last opened or saved file. Undo back to that
    /// file is clean; undo past a later save is not, because the restored snapshot's own base
    /// is an earlier revision.
    pub(super) fn sync_dirty(doc: &mut Document) {
        doc.dirty = doc.editor.as_ref().is_some_and(|e| e.unsaved_file || e.cos.is_modified() || !Arc::ptr_eq(e.cos.bytes(), &e.saved));
    }

    /// Use the current state's password for viewing (protection edits change it).
    pub(super) fn adopt_keys(doc: &mut Document) {
        if let Some(e) = doc.editor.as_ref() {
            doc.password = e.keys.render.clone();
            doc.config.password = e.keys.render.as_deref().map(Arc::from);
        }
    }

    /// [`Self::refresh_scoped`] for a graph undo or redo just brought back. The history survives a
    /// full save, which renumbers the objects, so the graph may name the layers by other numbers
    /// than the open document's: the user's layer choices then follow their layers by name, as
    /// after the save itself, and the layer list is read again whatever `scope` was.
    fn refresh_restored(doc: &mut Document, scope: Scope) -> Result<(), EditError> {
        let renumbered =
            !doc.info.layers.is_empty() && doc.editor.as_ref().is_some_and(|e| layer_ids(&e.cos).iter().ne(doc.info.layers.iter().map(|l| &l.id)));
        if renumbered { Self::refresh_renumbered(doc) } else { Self::refresh_scoped(doc, scope) }
    }

    /// Rebuild the working bytes and the view data that `scope` may have changed. Metadata edits
    /// keep the renderer; other scopes also replace it.
    /// Comment and form edits skip the full re-inspection (seconds on very large files): the
    /// comment list and field values are re-read from the object graph instead.
    fn refresh_scoped(doc: &mut Document, scope: Scope) -> Result<(), EditError> {
        if scope == Scope::Full || doc.info.encrypted != doc.editor.as_ref().is_some_and(|e| e.cos.output_handler().is_some()) {
            return Self::refresh(doc);
        }
        if scope == Scope::Content {
            return Self::refresh_content(doc, None);
        }
        if scope == Scope::Links {
            return Self::refresh_links(doc);
        }
        if scope == Scope::Rotation {
            return Self::refresh_rotation(doc);
        }
        // Where the links and attachments are now can't be told: naming the places from before would open or save others.
        if scope == Scope::Comments && doc.places_stale {
            return Self::refresh(doc);
        }
        // Metadata edits keep the renderer, which holds the working file anyway.
        if scope != Scope::Metadata {
            Self::release_working(doc);
        }
        let Some(editor) = doc.editor.as_mut() else { return Ok(()) };
        // Comment edits, and form edits (a script may change annotation properties), may change
        // annotation dictionaries, invalidating the appearances drawn from those.
        if matches!(scope, Scope::Comments | Scope::Form) {
            editor.appearances.keep_unchanged();
        }
        let bytes = if editor.cos.is_modified() { Arc::new(working_file(&editor.cos, &SaveOptions::default())?) } else { editor.cos.bytes().clone() };
        if scope == Scope::Metadata {
            for (field, value) in info_fields(&mut doc.info, &editor.cos) {
                *field = value;
            }
            doc.info.custom = halopdf_organize::custom_info(&editor.cos);
            doc.info.file_size = bytes.len();
            #[cfg(test)]
            check_refresh_panic();
            if !doc.signatures.is_empty() {
                let mut signatures = editor_signatures(editor, &bytes, &doc.trust, &doc.sig_cache);
                // The display copy is kept for a metadata edit, and so are its marks, unless the
                // edit changed a verdict (a certification can forbid it): the page then draws the
                // new one.
                if !carry_verdict_marks(&doc.signatures, &mut signatures) {
                    doc.display = display_bytes(Some(editor), &bytes, &mut signatures, &doc.captions);
                    doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
                }
                doc.signatures = Arc::new(signatures);
            }
            doc.bytes = bytes;
            return Ok(());
        }
        let form = halopdf_forms::form(&editor.cos);
        match scope {
            Scope::Metadata => return Ok(()),
            Scope::Comments => {
                doc.info.annotations = comment_list(&editor.cos).into();
                // Link indexes are positions in /Annots, so comment insertion/deletion can move them.
                doc.links = OnceLock::new();
            }
            Scope::Form => {
                // PERF: keystroke path, index once. A linear find per field is O(F^2);
                // forms reach 10k fields.
                let mut by_name = std::collections::HashMap::with_capacity(form.len());
                for x in form.iter() {
                    // First match wins (do not simplify to collect: it keeps the last).
                    by_name.entry(x.name.as_str()).or_insert(x);
                }
                for f in &mut doc.info.fields {
                    if let Some(ff) = by_name.get(f.name.as_str()) {
                        f.value = match ff.kind {
                            halopdf_forms::FieldKind::CheckBox | halopdf_forms::FieldKind::Radio => {
                                Some(ff.value.first().cloned().unwrap_or_else(|| "Off".into()))
                            }
                            _ if ff.value.is_empty() => None,
                            _ => Some(ff.value.join(", ")),
                        };
                    }
                }
            }
            Scope::Links => return Self::refresh_links(doc),
            Scope::Rotation => return Self::refresh_rotation(doc),
            // Handled above; kept as a full refresh so the match stays total.
            Scope::Full => return Self::refresh(doc),
            // Handled above (content-only refresh); the arm keeps the match total.
            Scope::Content => return Self::refresh_content(doc, None),
        }
        doc.info.file_size = bytes.len();
        doc.form = form;
        let mut signatures = if doc.signatures.is_empty() { Vec::new() } else { editor_signatures(editor, &bytes, &doc.trust, &doc.sig_cache) };
        doc.display = display_bytes(Some(editor), &bytes, &mut signatures, &doc.captions);
        doc.signatures = Arc::new(signatures);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
        doc.bytes = bytes;
        Ok(())
    }

    /// Which derived lists a content-only edit can change: added content (`None`, from
    /// undo/redo, re-reads both: always correct, rarely paid).
    pub(crate) fn content_refresh_lists(edit: Option<&Edit>) -> (bool, bool) {
        if let Some(Edit::Batch { edits, .. }) = edit {
            // A batch of content edits (from a script, say) changes what its parts change.
            return edits.iter().fold((false, false), |(added, marks), part| {
                let (a, m) = Self::content_refresh_lists(Some(part));
                (added || a, marks || m)
            });
        }
        let touches_added = edit.is_none_or(|e| {
            matches!(
                e,
                Edit::AddText { .. }
                    | Edit::AddImage { .. }
                    | Edit::UpdateContent { .. }
                    | Edit::DeleteContent { .. }
                    | Edit::ReplaceImage { .. }
                    | Edit::PasteContent { .. }
                    | Edit::EditPageImage { .. }
            ) || matches!(e, Edit::MoveObjects { objects, .. } | Edit::DeleteObjects { objects, .. } if objects.iter().any(|o| o.kind == ObjectKind::Added))
        });
        let touches_marks = edit.is_none_or(|e| {
            matches!(
                e,
                Edit::AddHeaderFooter { .. }
                    | Edit::UpdateHeaderFooter { .. }
                    | Edit::AddWatermark { .. }
                    | Edit::AddBackground { .. }
                    | Edit::AddPrinterMarks { .. }
                    | Edit::RemoveMarks { .. }
            )
        });
        (touches_added, touches_marks)
    }

    /// Rebuild working bytes, display bytes and renderer after a content-only edit: page
    /// content streams, resources and added content/marks. The page tree, annotations, form
    /// fields, links, outline and fonts are unchanged, so the full re-inspection (seconds on
    /// very large files) is skipped. `edit` selects which derived lists are re-read (`None`,
    /// from undo/redo, re-reads both: always correct, rarely paid). The cached display
    /// appearances are kept: content edits leave every annotation dictionary alone.
    fn refresh_content(doc: &mut Document, edit: Option<&Edit>) -> Result<(), EditError> {
        Self::release_working(doc);
        let Some(editor) = doc.editor.as_mut() else { return Ok(()) };
        let bytes = if editor.cos.is_modified() { Arc::new(working_file(&editor.cos, &SaveOptions::default())?) } else { editor.cos.bytes().clone() };
        // The edit must still leave a file the viewer can open; anything else rolls back above.
        halopdf_render::check_pages(bytes.clone(), doc.password.as_deref(), doc.info.pages.len()).map_err(|e| EditError::Reopen(e.to_string()))?;
        let (touches_added, touches_marks) = Self::content_refresh_lists(edit);
        if touches_added || touches_marks {
            doc.marker_scan = OnceLock::new();
        }
        doc.info.file_size = bytes.len();
        let mut signatures = if doc.signatures.is_empty() { Vec::new() } else { editor_signatures(editor, &bytes, &doc.trust, &doc.sig_cache) };
        doc.display = display_bytes(Some(editor), &bytes, &mut signatures, &doc.captions);
        doc.signatures = Arc::new(signatures);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
        doc.bytes = bytes;
        doc.fonts_stale = true;
        Ok(())
    }

    /// Rebuild working bytes, display bytes and renderer after pages were turned, and read again what that changes: the
    /// pages' geometry, from the file as written, and the form, whose widgets are listed by page. Page labels, comments,
    /// bookmarks, links and the rest of the inspection don't say which way up a page is.
    fn refresh_rotation(doc: &mut Document) -> Result<(), EditError> {
        if doc.places_stale {
            return Self::refresh(doc);
        }
        if let Some(editor) = doc.editor.as_mut() {
            editor.appearances.keep_unchanged();
        }
        Self::release_working(doc);
        let Some(editor) = doc.editor.as_mut() else { return Ok(()) };
        let bytes = if editor.cos.is_modified() { Arc::new(working_file(&editor.cos, &SaveOptions::default())?) } else { editor.cos.bytes().clone() };
        let pages = halopdf_render::page_geometry(bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))?;
        if pages.len() != doc.info.pages.len() {
            return Err(EditError::Reopen(format!("the edit changed the page count from {} to {}", doc.info.pages.len(), pages.len())));
        }
        for (shown, read) in doc.info.pages.iter_mut().zip(pages) {
            *shown = halopdf_render::PageInfo { label: std::mem::take(&mut shown.label), ..read };
        }
        doc.info.file_size = bytes.len();
        doc.form = halopdf_forms::form(&editor.cos);
        doc.marker_scan = OnceLock::new();
        doc.links = OnceLock::new();
        let mut signatures = if doc.signatures.is_empty() { Vec::new() } else { editor_signatures(editor, &bytes, &doc.trust, &doc.sig_cache) };
        doc.display = display_bytes(Some(editor), &bytes, &mut signatures, &doc.captions);
        doc.signatures = Arc::new(signatures);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
        doc.bytes = bytes;
        Ok(())
    }

    /// Let go of the working file before the next one is written (gap 13). The working file is
    /// the original plus one appended revision, so on a 1 GiB file keeping the old one (in the
    /// working bytes, the display bytes and the renderer) while writing the new one held three
    /// copies at once; this keeps two. Until the refresh finishes, the working and display bytes
    /// are the original's (already held by the editor, so free) and the renderer draws nothing.
    /// A failed edit rolls back and refreshes again, which replaces all three; where a refresh
    /// still fails, [`Self::show_released`] draws the original rather than nothing. Save writes
    /// from the editor, never from these.
    pub(crate) fn release_working(doc: &mut Document) {
        let Some(original) = doc.editor.as_ref().map(|e| e.cos.bytes().clone()) else { return };
        // Dropping the pool stops its workers; each lets go of the file when it exits.
        doc.renderer = RenderPool::new_inline(Arc::new(Vec::new()), doc.config.clone());
        doc.display = original.clone();
        doc.bytes = original;
        // The page shows the original's own artwork again, so nothing counts as drawn, even if
        // the refresh that follows fails.
        if doc.signatures.iter().any(|s| s.verdict_shown) {
            for sig in Arc::make_mut(&mut doc.signatures) {
                sig.verdict_shown = false;
            }
        }
        #[cfg(test)]
        check_refresh_panic();
    }

    /// After a refresh failed: draw the display bytes it left (the original, once released),
    /// so the page still shows a document.
    pub(super) fn show_released(doc: &mut Document) {
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
    }

    /// Rebuild working bytes, inspection and renderer from the current edit state.
    pub(crate) fn refresh(doc: &mut Document) -> Result<(), EditError> {
        Self::refresh_with_indexes(doc, true, true, false)
    }

    /// [`Self::refresh`] after a full rewrite renumbered the objects: the user's layer choices
    /// follow their layers to the new numbers instead of being looked up by the old ones.
    pub(super) fn refresh_renumbered(doc: &mut Document) -> Result<(), EditError> {
        Self::refresh_with_indexes(doc, true, true, true)
    }

    /// Reinspect a link edit while preserving the page-content marker scan cache.
    fn refresh_links(doc: &mut Document) -> Result<(), EditError> {
        Self::refresh_with_indexes(doc, false, true, false)
    }

    fn refresh_with_indexes(doc: &mut Document, invalidate_markers: bool, invalidate_links: bool, renumbered: bool) -> Result<(), EditError> {
        #[cfg(test)]
        crate::record_full_refresh();
        // A full refresh may follow structural or annotation changes: cached appearances
        // may be stale: those of annotations that aren't the same object any more, or that other
        // objects went into, are rebuilt below.
        if let Some(editor) = doc.editor.as_mut() {
            editor.appearances.keep_unchanged();
        }
        Self::release_working(doc);
        let Some(editor) = doc.editor.as_mut() else { return Ok(()) };
        let bytes = if editor.cos.is_modified() { Arc::new(working_file(&editor.cos, &SaveOptions::default())?) } else { editor.cos.bytes().clone() };
        let info = inspect(bytes.clone(), doc.password.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))?;
        // Keep the user's layer choices where the layers still exist.
        let mut info = info;
        if renumbered {
            carry_renumbered_layer_choices(&doc.info.layers, &mut info.layers);
            // The renderer's overrides name the layers by their numbers too.
            if !doc.config.layers.is_empty() || info.layers.iter().any(|l| l.visible != l.initial) {
                doc.config.layers = Arc::new(info.layers.iter().map(|l| (l.id.0 as i32, l.id.1 as i32, l.visible)).collect());
            }
        } else {
            for l in &mut info.layers {
                if let Some(old) = doc.info.layers.iter().find(|o| o.id == l.id) {
                    l.visible = old.visible;
                }
            }
        }
        // As in `build_document`: the inspection reads only `/Info`, so fields stated only in XMP
        // are filled in again after every full refresh.
        for (field, value) in info_fields(&mut info, &editor.cos) {
            if field.is_none() {
                *field = value;
            }
        }
        doc.info = info;
        doc.places_stale = false;
        doc.config.print_layers = print_preview_layers(Some(&editor.cos), &doc.info.layers);
        doc.fonts_stale = false;
        doc.form = halopdf_forms::form(&editor.cos);
        if invalidate_markers {
            doc.marker_scan = OnceLock::new();
        }
        if invalidate_links {
            doc.links = OnceLock::new();
        }
        let mut signatures = editor_signatures(editor, &bytes, &doc.trust, &doc.sig_cache);
        doc.display = display_bytes(Some(editor), &bytes, &mut signatures, &doc.captions);
        doc.signatures = Arc::new(signatures);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
        doc.bytes = bytes;
        Ok(())
    }
}

/// Gives the links and attachments of `info` the places their annotations have in `now`: comments added to `before`,
/// deleted from it or put in another order move what comes after them in their page's `/Annots`. `false` when that
/// can't be told, and `info` has to be read again to say it.
fn follow_places(info: &mut halopdf_render::DocInfo, before: &halopdf_cos::Document, now: &halopdf_cos::Document) -> bool {
    use halopdf_cos::{ObjRef, Object};
    use halopdf_render::AttachmentSource;
    let attached = |a: &halopdf_render::Attachment| matches!(a.source, AttachmentSource::Annotation { .. });
    if info.links.is_empty() && !info.attachments.iter().any(attached) {
        return true;
    }
    let Ok(pages) = halopdf_annot::page_refs(now) else { return false };
    if before.source_identity() != now.source_identity() {
        return false;
    }
    let listed = |doc: &halopdf_cos::Document, page: ObjRef| {
        doc.get_without_piece_info(page).as_dict().and_then(|d| d.get(b"Annots")).map(|list| doc.resolve(list))
    };
    // For each page asked about, where each entry of its list went, or `None` when the list is as it was.
    let mut went: std::collections::HashMap<usize, Option<Vec<Option<usize>>>> = std::collections::HashMap::new();
    let mut follow = |page: usize, index: &mut usize| -> bool {
        let Some(at) = pages.get(page) else { return false };
        let went = went.entry(page).or_insert_with(|| {
            let (old, new) = (listed(before, *at), listed(now, *at));
            if old == new {
                return None;
            }
            let entries = |list: &Option<Arc<Object>>| list.as_deref().and_then(Object::as_array).cloned().unwrap_or_default();
            let (old, new) = (entries(&old), entries(&new));
            // What comes before the first difference is where it was, also what is written in place in the list: that has no
            // number to be found by after it.
            let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let places: std::collections::HashMap<ObjRef, usize> =
                new.iter().enumerate().filter_map(|(i, entry)| Some((entry.as_ref()?, i))).collect();
            Some(old.iter().enumerate().map(|(i, entry)| if i < same { Some(i) } else { places.get(&entry.as_ref()?).copied() }).collect())
        });
        match went {
            None => true,
            Some(went) => went.get(*index).copied().flatten().map(|to| *index = to).is_some(),
        }
    };
    let mut told = true;
    for link in &mut info.links {
        told &= follow(link.page, &mut link.index);
    }
    for attachment in &mut info.attachments {
        if let AttachmentSource::Annotation { page, index } = &mut attachment.source {
            told &= follow(*page, index);
        }
    }
    // They are listed by place.
    let places =
        |a: &halopdf_render::Attachment| if let AttachmentSource::Annotation { page, index } = a.source { Some((page, index)) } else { None };
    told && info.links.is_sorted_by_key(|link| (link.page, link.index)) && info.attachments.iter().filter_map(places).is_sorted()
}

/// The optional content groups `cos` lists as layers, in order (what the inspection reads: a group
/// listed twice is one layer, and one that is not a dictionary is none).
fn layer_ids(cos: &halopdf_cos::Document) -> Vec<(u32, u16)> {
    let props =
        cos.trailer().get(b"Root").map(|r| cos.resolve(r)).and_then(|r| r.as_dict().and_then(|r| r.get(b"OCProperties").map(|p| cos.resolve(p))));
    let groups = props.as_deref().and_then(|p| p.as_dict()).and_then(|p| p.get(b"OCGs").map(|g| cos.resolve(g)));
    let mut ids: Vec<(u32, u16)> = Vec::new();
    for group in groups.as_deref().and_then(|g| g.as_array()).into_iter().flatten() {
        let Some(id) = group.as_ref().map(|id| (id.num, id.generation)) else { continue };
        if cos.resolve(group).as_dict().is_some() && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Give `new`, the layers of a file whose objects were renumbered, the visibility the user chose on
/// `old`. The numbers say nothing across a rewrite (one may now belong to another layer), so each
/// layer is matched by name: the nth layer called so in `new` is the nth one called so in `old`
/// (the writer keeps the `/OCGs` order). A layer with no counterpart keeps the file's own default.
fn carry_renumbered_layer_choices(old: &[halopdf_render::Layer], new: &mut [halopdf_render::Layer]) {
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for layer in new {
        let nth = seen.entry(layer.name.as_str()).or_insert(0);
        let counterpart = old.iter().filter(|o| o.name == layer.name).nth(*nth);
        *nth += 1;
        layer.visible = counterpart.map_or(layer.initial, |o| o.visible);
    }
}

/// Take the XFA out of `next` when the edit from `prev` changed the form's fields: XFA data that no
/// longer agrees with the fields must not be saved beside them. An edit that leaves the fields as
/// they are (a comment, say) leaves the XFA too. In a dynamic form that shows only a placeholder
/// (`unsupported`) the XFA is the form itself, so an edit that would cost it is refused, unless it
/// is one that takes the XFA out on purpose. Returns what the user is to be told.
fn settle_xfa(
    prev: &halopdf_cos::Document,
    next: &mut halopdf_cos::Document,
    unsupported: bool,
    signed: bool,
) -> Result<Option<EditNotice>, EditError> {
    if !halopdf_forms::has_xfa(prev) {
        return Ok(None);
    }
    if halopdf_forms::has_xfa(next) {
        if halopdf_forms::form(prev) == halopdf_forms::form(next) {
            return Ok(None);
        }
        if unsupported {
            return Err(EditError::UnsupportedForm);
        }
        halopdf_forms::remove_xfa(next, signed)?;
    }
    Ok(Some(EditNotice::XfaRemoved { lost: halopdf_forms::xfa_only_values(prev) }))
}

/// What `edit`, taking `prev` to `next`, wants said: never silent (AGENTS.md rule 7).
fn edit_notices(edit: &Edit, prev: &halopdf_cos::Document, next: &halopdf_cos::Document) -> Vec<EditNotice> {
    // What it drew with `?` (a value or comment text its font can't draw, stored as typed).
    let mut notices: Vec<EditNotice> = if matches!(scope_of(edit), Scope::Form | Scope::Comments | Scope::Full) {
        guard(|| undrawn_notices(prev, next)).unwrap_or_default().into_iter().map(EditNotice::Undrawn).collect()
    } else {
        Vec::new()
    };
    // Pages whose own white backdrop Remove background couldn't turn back on.
    if matches!(edit, Edit::RemoveMarks { kind: MarkKind::Background }) {
        let pages = guard(|| halopdf_edit::backdrops_left_off(next)).unwrap_or_default();
        if !pages.is_empty() {
            notices.push(EditNotice::BackdropsLeftOff { pages });
        }
    }
    notices
}
