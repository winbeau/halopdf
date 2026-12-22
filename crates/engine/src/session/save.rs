use std::collections::HashSet;

use halopdf_cos::{Object, XrefEntry};

use super::{
    Arc, DocId, Document, EditError, Keys, OpenError, RecoverySnapshot, RenderPool, SaveOptions, Session, SignOptions, StatusCaptions, TrustStore,
    display_bytes, display_config, editor_signatures, guard, render_threads, writable, write_full, write_incremental,
};

/// Whether [`write_incremental`] would write `doc` out in full: it has no cross-reference chain to
/// append to, or its old bytes may not stay in the file.
fn rewritten_in_full(doc: &halopdf_cos::Document) -> bool {
    doc.reconstructed() || doc.encryption_changed() || doc.full_save_required()
}

/// [`Session::check_page_content`] for an update of `doc`, when it would be a full rewrite.
fn check_update(doc: &halopdf_cos::Document) -> Result<(), EditError> {
    if rewritten_in_full(doc) { Session::check_page_content(doc, None) } else { Ok(()) }
}

/// [`write_incremental`] after [`check_update`].
fn update(doc: &halopdf_cos::Document, opts: &SaveOptions) -> Result<Vec<u8>, EditError> {
    check_update(doc)?;
    write_incremental(doc, opts).map_err(|e| EditError::Write(e.to_string()))
}

impl Session {
    /// Refuses to write `doc` out in full, or to copy `pages` of it (0-based; `None` for all) into
    /// a new file, when one of those pages has content that can't be read. What can't be read is
    /// left out of a file written anew, so a page that shows text would be saved blank without a
    /// word. An incremental update keeps the file's own bytes and needs no check.
    ///
    /// Pages are checked for content kept in an object stream: a `/Contents`, or a piece of it,
    /// that is a member which can't be read. The page view may still draw such a page, because it
    /// reads on into the next member. Other damaged content is not refused yet.
    pub(crate) fn check_page_content(doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> Result<(), EditError> {
        let unreadable = |o: &Object| {
            let mut next = o.as_ref();
            for _ in 0..32 {
                let Some(r) = next else { return false };
                match doc.try_get(r.num) {
                    Ok(held) => next = Object::as_ref(&held),
                    // Members have generation 0: any other reference names no object at all.
                    Err(_) => return r.generation == 0 && matches!(doc.xref_entry(r.num), Some(XrefEntry::InStream { .. })),
                }
            }
            false
        };
        let chosen: Option<HashSet<usize>> = pages.map(|p| p.iter().copied().collect());
        // Without a page tree there is no page to lose.
        let all = halopdf_organize::pages(doc).unwrap_or_default();
        let lost = all.iter().enumerate().filter(|(i, _)| chosen.as_ref().is_none_or(|c| c.contains(i))).find(|(_, page)| {
            let page = doc.get_without_piece_info(page.obj);
            let Some(contents) = page.as_dict().and_then(|d| d.get(b"Contents")) else { return false };
            unreadable(contents) || doc.resolve(contents).as_array().is_some_and(|pieces| pieces.iter().any(unreadable))
        });
        let Some((index, _)) = lost else { return Ok(()) };
        let way_out = if rewritten_in_full(doc) {
            "Saving this document now always rewrites the whole file: delete the page, or undo the change that requires this."
        } else {
            "An ordinary save over the original file still works and keeps it."
        };
        Err(EditError::Invalid(format!("Page {} has content that can't be read. A newly written file would lose it. {way_out}", index + 1)))
    }

    /// The bytes to write for Save: an incremental update of the file as opened/last saved,
    /// with `/ModDate` stamped. Call `mark_saved` after writing them successfully.
    ///
    /// A file whose cross-reference data had to be rebuilt is written in full even when nothing
    /// was edited: its bytes as opened are the damaged file, and this save is how the repair the
    /// user was told about reaches the disk (#1937). Not a signed one: a full rewrite would
    /// break its signatures, so with no edits it keeps its bytes, damage and all.
    ///
    /// A save that has to write the file in full is refused when a page would lose content that
    /// can't be read ([`Self::check_page_content`]).
    pub fn save_bytes(&self, id: DocId) -> Result<Arc<Vec<u8>>, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let Some(editor) = doc.editor.as_ref() else { return Ok(doc.bytes.clone()) };
        let on_saved = Arc::ptr_eq(editor.cos.bytes(), &editor.saved);
        if !editor.cos.is_modified() && on_saved && (!editor.cos.reconstructed() || doc.is_signed()) {
            return Ok(editor.saved.clone());
        }
        // What the user removed again before saving (a cleared redaction mark) stays out of the file.
        let opts = SaveOptions { mod_date: self.now().map(halopdf_cos::pdf_date), drop_unlinked: true, ..SaveOptions::default() };
        // A restored snapshot can be based on an earlier revision. Append to the last saved
        // file so that revision stays in the chain. A full rewrite (redaction, new encryption,
        // a reconstructed file) still writes the current graph on its own.
        let rewrite = editor.cos.full_save_required() || editor.cos.encryption_changed() || editor.cos.revisions().is_empty();
        let cos = writable(&editor.cos)?;
        guard(|| {
            if on_saved || rewrite {
                update(&cos, &opts)
            } else {
                let base = halopdf_cos::Document::open_with_password(editor.saved.clone(), editor.saved_keys.reopen.as_deref())
                    .and_then(|mut base| base.overlay_changes_from(&cos).map(|()| base))
                    .map_err(|e| EditError::Write(e.to_string()))?;
                update(&base, &opts)
            }
        })
        .map_err(EditError::Write)?
        .map(Arc::new)
    }

    /// A compact, garbage-collected rewrite (Save As ▸ "Optimized" / Reduce File Size groundwork).
    /// Refused when a page would lose content that can't be read ([`Self::check_page_content`]).
    pub fn save_full_bytes(&self, id: DocId) -> Result<Arc<Vec<u8>>, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if doc.is_signed() {
            return Err(EditError::Signed);
        }
        let editor = doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        let opts = SaveOptions { mod_date: self.now().map(halopdf_cos::pdf_date), ..SaveOptions::default() };
        let cos = writable(&editor.cos)?;
        Self::check_page_content(&cos, None)?;
        guard(|| write_full(&cos, &opts)).map_err(EditError::Write)?.map(Arc::new).map_err(|e| EditError::Write(e.to_string()))
    }

    /// Check that `bytes`, from [`Self::save_bytes`] or [`Self::save_full_bytes`], reopen as this
    /// document before they are written (#1698): [`Self::mark_saved`] only finds out after the
    /// file has been replaced. Same error as `mark_saved`.
    pub fn check_save(&self, id: DocId, bytes: &Arc<Vec<u8>>) -> Result<(), EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let Some(editor) = doc.editor.as_ref() else { return Ok(()) };
        halopdf_cos::Document::open_with_password(bytes.clone(), editor.keys.reopen.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))?;
        halopdf_render::check_pages(bytes.clone(), doc.password.as_deref(), doc.info.pages.len()).map_err(|e| EditError::Reopen(e.to_string()))
    }

    /// Record a successful save of `bytes` (to `path`, if any): rebase editing on the saved file
    /// so the next save appends only newer edits. Undo history is kept.
    pub fn mark_saved(&mut self, id: DocId, bytes: Arc<Vec<u8>>, path: Option<String>) -> Result<(), EditError> {
        let doc = self.doc_mut(id)?;
        let mut renumbered = false;
        if let Some(editor) = doc.editor.as_mut() {
            // An encrypted file needs the password it is protected with now (the owner
            // password when known, so saving never downgrades this session's rights).
            let keys = editor.keys.clone();
            // The saved file carries no Password-field values (#3943, #3944); the open document keeps them.
            let typed = halopdf_forms::password_values(&editor.cos);
            // An incremental save keeps the old byte prefix and its object identities. A
            // rewrite can reuse the same numbers for unrelated fields and icons.
            let preserves_objects = bytes.starts_with(editor.saved.as_slice()) || bytes.starts_with(editor.cos.bytes().as_slice());
            let reopened =
                halopdf_cos::Document::open_with_password(bytes.clone(), keys.reopen.as_deref()).map_err(|e| EditError::Reopen(e.to_string()))?;
            if !preserves_objects {
                renumbered = true;
            }
            editor.cos = reopened;
            halopdf_forms::restore_password_values(&mut editor.cos, &typed).map_err(|e| EditError::Reopen(e.to_string()))?;
            editor.saved = bytes;
            editor.saved_keys = keys;
            editor.unsaved_file = false;
        }
        if let Some(p) = path {
            doc.name = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
            doc.path = Some(p);
        }
        doc.dirty = false;
        doc.generation += 1;
        let refreshed = if renumbered { Self::refresh_renumbered(doc) } else { Self::refresh(doc) };
        refreshed.inspect_err(|_| Self::show_released(doc))
    }

    /// Enter the permissions (owner) password of a document opened with its user password,
    /// lifting its restrictions for this session (Acrobat asks for it before changing security).
    /// Not an edit: nothing is marked unsaved and there is no undo step. Undo and redo states
    /// are unlocked as well, and saving keeps the rights. Unencrypted documents and documents
    /// opened by the owner need nothing.
    pub fn unlock(&mut self, id: DocId, password: &str) -> Result<(), EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        if editor.cos.permissions().is_none_or(|p| p.owner) {
            return Ok(());
        }
        editor.cos.unlock(password).map_err(|e| match e {
            halopdf_cos::CosError::WrongPassword => EditError::WrongPassword,
            other => EditError::Protection(other.to_string()),
        })?;
        // Saving a state that keeps the security it was opened with reopens it with the same
        // passwords, so it reopens as owner.
        let reopen_as_owner = |cos: &halopdf_cos::Document, keys: &mut Keys| {
            if !cos.encryption_changed() {
                keys.reopen = Some(password.to_owned());
            }
        };
        reopen_as_owner(&editor.cos, &mut editor.keys);
        // Other states with the same restricted access are unlocked too; states opened with
        // other passwords (protection changed and saved since) stay as they are.
        for (_, cos, keys, _) in editor.undo.iter_mut().chain(editor.redo.iter_mut()) {
            if cos.permissions().is_some_and(|p| !p.owner) && cos.unlock(password).is_ok() {
                reopen_as_owner(cos, keys);
            }
        }
        Ok(())
    }

    /// File ▸ Revert: back to the last saved version (or the file as opened). Undo history is
    /// cleared, as in Acrobat.
    pub fn revert(&mut self, id: DocId) -> Result<(), EditError> {
        let doc = self.doc_mut(id)?;
        let editor = doc.editor.as_mut().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        let base = editor.saved.clone();
        // The saved file opens with the passwords it was saved with. The current snapshot may
        // be an older revision (undo past that save), so its own base is not the saved file.
        let mut candidates = vec![editor.saved_keys.clone(), editor.keys.clone()];
        candidates.extend(editor.undo.iter().rev().map(|s| s.2.clone()));
        candidates.push(Keys::default());
        let (cos, keys) = candidates
            .into_iter()
            .find_map(|k| halopdf_cos::Document::open_with_password(base.clone(), k.reopen.as_deref()).ok().map(|c| (c, k)))
            .ok_or_else(|| EditError::Reopen("the saved file can't be opened".into()))?;
        editor.cos = cos;
        editor.keys = keys;
        editor.undo.clear();
        editor.redo.clear();
        Self::adopt_keys(doc);
        Self::sync_dirty(doc);
        doc.generation += 1;
        Self::refresh(doc).inspect_err(|_| Self::show_released(doc))
    }

    /// The document's file changed on disk (a LaTeX or Typst build rewrote it, #431): open
    /// `bytes`, the file as it is now, in its place. Everything opening does runs again
    /// (signatures, repairs), but the document keeps its id, name and path,
    /// so its tab and view stay with it. Undo history goes, as with Revert. The password it was
    /// opened with is tried; on any failure the document is left as it was.
    pub fn reload(&mut self, id: DocId, bytes: Arc<Vec<u8>>) -> Result<(), OpenError> {
        let old = self.docs.iter().position(|d| d.id == id).ok_or_else(|| OpenError::Invalid("the document is not open".into()))?;
        let doc = &self.docs[old];
        let (name, path, generation) = (doc.name.clone(), doc.path.clone(), doc.generation);
        let password = doc.editor.as_ref().and_then(|e| e.keys.reopen.clone()).or_else(|| doc.password.clone());
        let new_id = self.open(name, path, bytes, password.as_deref())?;
        let at = self.docs.iter().position(|d| d.id == new_id).ok_or_else(|| OpenError::Invalid("the new version was not kept".into()))?;
        let mut doc = self.docs.remove(at);
        doc.id = id;
        // How the document is shown is the reader's, not the file's: reading colours and hidden
        // comments stay as they were (#3443). `open` built the renderer with the defaults.
        if let Some(old) = self.docs.get(old)
            && (doc.config.reading_colors != old.config.reading_colors || doc.config.hide_comments != old.config.hide_comments)
        {
            doc.config.reading_colors = old.config.reading_colors;
            doc.config.hide_comments = old.config.hide_comments;
            doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
        }
        // Caches keyed by the edit generation (edit lines, images, measurements) must see a new one.
        doc.generation = generation + 1;
        // `open` pushed the new version last, so the old one is still at `old`.
        *self.docs.get_mut(old).ok_or_else(|| OpenError::Invalid("the document is not open".into()))? = doc;
        Ok(())
    }

    /// Every open document with its edit generation and whether it has unsaved changes: what the
    /// autosave timer decides from. The timer, not the session, tracks what was already written.
    pub fn autosave_docs(&self) -> impl Iterator<Item = (DocId, u64, bool)> + '_ {
        self.docs.iter().map(|d| (d.id, d.generation, d.dirty))
    }

    /// The recovery snapshot of document `id`: its current working file, encrypted documents
    /// staying encrypted. `None` for a clean or unknown document. Nothing is marked as written.
    pub fn recovery_snapshot(&self, id: DocId) -> Option<RecoverySnapshot> {
        let d = self.get(id).filter(|d| d.dirty)?;
        // The working bytes hold typed Password-field values (#3926, #3944): a recovery file
        // is written from a copy without them, and none is written if that copy fails.
        let bytes = match d.editor.as_ref().map(|e| writable(&e.cos)) {
            None | Some(Ok(std::borrow::Cow::Borrowed(_))) => d.bytes.clone(),
            Some(Ok(std::borrow::Cow::Owned(cos))) => Arc::new(write_incremental(&cos, &SaveOptions::default()).ok()?),
            Some(Err(_)) => return None,
        };
        Some(RecoverySnapshot {
            doc: d.id,
            name: d.name.clone(),
            path: d.path.clone(),
            bytes,
            encrypted: d.info.encrypted || d.editor.as_ref().is_some_and(|e| e.cos.security().is_some()),
        })
    }

    /// Mark a document opened from a recovery file: it has unsaved changes and belongs at
    /// `path` (where Save writes), as when the session ended.
    pub fn mark_recovered(&mut self, id: DocId, path: Option<String>) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.id == id) {
            d.path = path;
            d.dirty = true;
            if let Some(e) = d.editor.as_mut() {
                e.unsaved_file = true;
            }
            d.generation += 1;
        }
    }

    /// The certificates trusted for signing.
    pub fn trusted_certificates(&self) -> &[halopdf_sign::Certificate] {
        &self.trust.certs
    }

    /// Change the trust store, revalidate every open document's signatures, and rebuild its
    /// display copy and renderer to match (working file untouched, generation/dirty unchanged:
    /// trust alone is not an edit). This happens once, however many changes `change` makes:
    /// revalidating runs chain building and signature verification for every signature, against
    /// every certificate of every trust list.
    pub fn update_trust(&mut self, change: impl FnOnce(&mut TrustStore)) {
        let mut trust = (*self.trust).clone();
        change(&mut trust);
        self.trust = Arc::new(trust);
        self.revalidate_signatures();
    }

    /// Replace the trusted certificates (see [`Session::update_trust`]).
    pub fn set_trusted_certificates(&mut self, certs: Vec<halopdf_sign::Certificate>) {
        self.update_trust(|trust| trust.certs = certs);
    }

    /// The trust lists the user loaded (e.g. the EU Trusted Lists' qualified CAs), none by default.
    /// They are not part of [`Session::trusted_certificates`].
    pub fn trust_lists(&self) -> &[halopdf_sign::trust::TrustList] {
        &self.trust.lists
    }

    /// Load `list` (replacing a list of the same name) and revalidate every open document.
    pub fn add_trust_list(&mut self, list: halopdf_sign::trust::TrustList) {
        self.update_trust(|trust| trust.add_list(list));
    }

    /// Remove the trust list called `name` and revalidate every open document.
    pub fn remove_trust_list(&mut self, name: &str) {
        self.update_trust(|trust| trust.remove_list(name));
    }

    fn revalidate_signatures(&mut self) {
        #[cfg(test)]
        {
            self.revalidations += 1;
        }
        for doc in &mut self.docs {
            Self::revalidate(doc, self.trust.clone());
        }
    }

    /// Validate `doc`'s signatures against `trust`, and rebuild its display copy and renderer
    /// with them: the verdicts choose what the copy draws. An unsigned document has nothing to
    /// validate and keeps both. Viewer caches are invalidated by the UI trust path.
    pub(crate) fn revalidate(doc: &mut Document, trust: Arc<TrustStore>) {
        doc.trust = trust;
        if doc.signatures.is_empty() {
            return;
        }
        let Some(editor) = doc.editor.as_mut() else { return };
        let mut signatures = editor_signatures(editor, &doc.bytes, &doc.trust, &doc.sig_cache);
        doc.display = display_bytes(Some(editor), &doc.bytes, &mut signatures, &doc.captions);
        doc.signatures = Arc::new(signatures);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
    }

    /// The words the caption of a named-layer signature appearance is drawn with
    /// ([`halopdf_sign::show_status_layers`]), in the interface language. When they change, every
    /// open document's display copy and renderer are rebuilt; like trust, this is not an edit.
    /// Returns whether they changed.
    pub fn set_signature_captions(&mut self, captions: StatusCaptions) -> bool {
        if *self.captions == captions {
            return false;
        }
        self.captions = Arc::new(captions);
        for doc in &mut self.docs {
            Self::draw_captions(doc, self.captions.clone());
        }
        true
    }

    /// Draw `doc`'s signature status layers with `captions`: the display copy and renderer are
    /// rebuilt when it draws a signature's state (working file, generation and dirty unchanged).
    /// Whether a state is drawn does not depend on the words: a caption that can't be drawn in
    /// them is drawn in English.
    pub(crate) fn draw_captions(doc: &mut Document, captions: Arc<StatusCaptions>) {
        doc.captions = captions;
        if !doc.signatures.iter().any(|s| s.verdict_shown) {
            return;
        }
        let Some(editor) = doc.editor.as_mut() else { return };
        let signatures = Arc::make_mut(&mut doc.signatures);
        doc.display = display_bytes(Some(editor), &doc.bytes, signatures, &doc.captions);
        doc.renderer = RenderPool::new(doc.display.clone(), render_threads(), display_config(&doc.config));
    }

    /// The signing time as a PDF date in local time with its offset (`D:…+02'00'`).
    pub fn signing_date(&self) -> String {
        let offset = self.local_offset();
        let local = halopdf_cos::pdf_date(self.now().unwrap_or(0) + offset);
        let stamp = local.trim_end_matches('Z');
        if offset == 0 {
            return format!("{stamp}Z");
        }
        let (sign, m) = if offset < 0 { ('-', -offset / 60) } else { ('+', offset / 60) };
        format!("{stamp}{sign}{:02}'{:02}'", m / 60, m % 60)
    }

    /// Sign the document's current state with `id` (Use a certificate ▸ Digitally sign). Returns
    /// the signed file; the caller saves it and then calls [`Session::mark_signed`]. An empty
    /// `opts.date` takes the session clock.
    pub fn sign(&self, doc: DocId, id: &halopdf_sign::DigitalId, mut opts: SignOptions) -> Result<Arc<Vec<u8>>, EditError> {
        let d = self.get(doc).ok_or(EditError::NoDocument)?;
        // Encrypted documents are signed under their permissions (the signer checks them).
        let editor = d.editor.as_ref().ok_or_else(|| EditError::ReadOnly(d.read_only_reason.clone().unwrap_or_default()))?;
        if opts.date.is_empty() {
            opts.date = self.signing_date();
        }
        // A typed Password-field value is not signed into the file (#3926), as it isn't saved.
        let cos = drawn_for_first_signature(writable(&editor.cos)?);
        check_update(&cos)?;
        Ok(Arc::new(halopdf_sign::sign(&cos, id, &opts)?))
    }

    /// [`Session::sign`], embedding an RFC 3161 signature timestamp (PAdES B-T) produced by
    /// `tsa`. The transport lives with the caller; the engine never opens a socket.
    pub fn sign_with_timestamp(
        &self,
        doc: DocId,
        id: &halopdf_sign::DigitalId,
        mut opts: SignOptions,
        tsa: &dyn halopdf_sign::TimestampAuthority,
    ) -> Result<Arc<Vec<u8>>, EditError> {
        let d = self.get(doc).ok_or(EditError::NoDocument)?;
        let editor = d.editor.as_ref().ok_or_else(|| EditError::ReadOnly(d.read_only_reason.clone().unwrap_or_default()))?;
        if opts.date.is_empty() {
            opts.date = self.signing_date();
        }
        let cos = drawn_for_first_signature(writable(&editor.cos)?);
        check_update(&cos)?;
        let signed = Arc::new(halopdf_sign::sign_with_timestamp(&cos, id, &opts, tsa)?);
        // Checked like a save before anyone writes it (#2166).
        self.check_save(doc, &signed)?;
        Ok(signed)
    }

    /// Append a standalone document timestamp (RFC 3161, `/ETSI.RFC3161`) covering the file's
    /// current state. An empty `date` takes the session clock; the transport is the caller's.
    pub fn timestamp_document(&self, doc: DocId, tsa: &dyn halopdf_sign::TimestampAuthority, date: String) -> Result<Arc<Vec<u8>>, EditError> {
        let d = self.get(doc).ok_or(EditError::NoDocument)?;
        let editor = d.editor.as_ref().ok_or_else(|| EditError::ReadOnly(d.read_only_reason.clone().unwrap_or_default()))?;
        let date = if date.is_empty() { self.signing_date() } else { date };
        let cos = writable(&editor.cos)?;
        check_update(&cos)?;
        let stamped = Arc::new(halopdf_sign::timestamp_document(&cos, tsa, &date)?);
        self.check_save(doc, &stamped)?;
        Ok(stamped)
    }

    /// Embed revocation evidence into the catalog's `/DSS` with `/VRI` entries per signature
    /// (PAdES B-LT): an incremental update that never rewrites signed bytes.
    pub fn embed_ltv(&self, doc: DocId, evidence: &halopdf_sign::dss::Evidence) -> Result<Arc<Vec<u8>>, EditError> {
        let d = self.get(doc).ok_or(EditError::NoDocument)?;
        let editor = d.editor.as_ref().ok_or_else(|| EditError::ReadOnly(d.read_only_reason.clone().unwrap_or_default()))?;
        let cos = writable(&editor.cos)?;
        check_update(&cos)?;
        let embedded = Arc::new(halopdf_sign::dss::embed(&cos, evidence)?);
        self.check_save(doc, &embedded)?;
        Ok(embedded)
    }

    /// Record that the signed file `bytes` was saved (to `path`): like [`Session::mark_saved`],
    /// and the edit history before signing is dropped (signing can't be undone).
    pub fn mark_signed(&mut self, id: DocId, bytes: Arc<Vec<u8>>, path: Option<String>) -> Result<(), EditError> {
        self.mark_saved(id, bytes, path)?;
        let doc = self.doc_mut(id)?;
        if let Some(e) = doc.editor.as_mut() {
            e.undo.clear();
            e.redo.clear();
        }
        Ok(())
    }
}

/// `cos` with its form fields drawn, when the signature about to be made is the document's first
/// and the form sets `/NeedAppearances` (#5939). That signature removes the flag, after which
/// viewers show each field's stored appearance; a filled field whose stored appearance draws no
/// text (an empty placeholder such as `/Tx BMC EMC`, or a stale look) would go blank. So every
/// text and choice field is drawn from its value first, as the document is displayed
/// ([`halopdf_forms::with_field_appearances`]), and the signature covers that look.
///
/// One exception: where HaloPDF's drawing would show a character as `?` (the field's font can't
/// hold it) and the field's own appearance draws text, the field keeps its own appearance, which
/// the program that filled it drew with a font that has the character. A field whose own
/// appearance draws no text gets HaloPDF's drawing, `?` and all. Later signatures change
/// nothing here: redrawing would count as a change to the earlier signatures.
fn drawn_for_first_signature(cos: std::borrow::Cow<'_, halopdf_cos::Document>) -> std::borrow::Cow<'_, halopdf_cos::Document> {
    use halopdf_forms::FieldKind;
    if !halopdf_forms::need_appearances(&cos) || halopdf_sign::has_signatures(&cos) {
        return cos;
    }
    let Some(mut drawn) = halopdf_forms::with_field_appearances(&cos) else { return cos };
    for f in halopdf_forms::fields(&cos) {
        if !matches!(f.kind, FieldKind::Text | FieldKind::Combo | FieldKind::List) {
            continue;
        }
        for w in &f.widgets {
            let own = cos.get(w.obj).as_dict().filter(|d| draws_text(&cos, d)).and_then(|d| d.get(b"AP").cloned());
            // `.1`: the first character the drawing showed as `?`.
            if let Some(ap) = own
                && halopdf_forms::appearance::field_appearance_drawn(&cos, &f, w, &f.value, true).1.is_some()
            {
                drawn.update_dict(w.obj, |d| d.set(b"AP".to_vec(), ap)).ok();
            }
        }
    }
    std::borrow::Cow::Owned(drawn)
}

/// Whether the widget's normal appearance stream (`/AP /N`) shows text, itself or through the
/// form XObjects it paints (a background-only one doesn't count).
fn draws_text(cos: &halopdf_cos::Document, widget: &halopdf_cos::Dict) -> bool {
    let ap = widget.get(b"AP").map(|ap| cos.resolve(ap));
    let normal = ap.as_deref().and_then(|ap| ap.as_dict()).and_then(|ap| ap.get(b"N")).map(|n| cos.resolve(n));
    let Some(halopdf_cos::Object::Stream(s)) = normal.as_deref() else { return false };
    stream_draws_text(cos, s, &mut 16)
}

/// Whether the form stream `s` shows text, following `Do` into its form XObjects. `budget` caps
/// the streams opened along the way; running out (deep nesting, a cycle, many XObjects) counts
/// as text, so the field keeps its own appearance as it would without the look inside.
fn stream_draws_text(cos: &halopdf_cos::Document, s: &halopdf_cos::Stream, budget: &mut u8) -> bool {
    let Ok(data) = s.decoded() else { return false };
    let resources = s.dict.get(b"Resources").map(|r| cos.resolve(r));
    let xobjects = resources.as_deref().and_then(|r| r.as_dict()).and_then(|r| r.get(b"XObject")).map(|x| cos.resolve(x));
    for op in halopdf_content::ops(&data) {
        match op.op.as_slice() {
            b"Tj" | b"TJ" | b"'" | b"\"" => return true,
            b"Do" => {
                let name = op.operands.first().and_then(|n| n.as_name());
                let x = name.and_then(|n| xobjects.as_deref().and_then(|x| x.as_dict()).and_then(|x| x.get(n))).map(|x| cos.resolve(x));
                let Some(halopdf_cos::Object::Stream(f)) = x.as_deref() else { continue };
                if f.dict.name(b"Subtype") != Some(b"Form") {
                    continue;
                }
                if *budget == 0 {
                    return true;
                }
                *budget -= 1;
                if stream_draws_text(cos, f, budget) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}
