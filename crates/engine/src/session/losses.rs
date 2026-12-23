//! What applying the redaction marks takes away whole, told before it is done.

use super::{DocId, Edit, EditError, Session, check_permission, guard};

/// What applying every redaction mark ([`Edit::ApplyRedactions`]) would remove whole although a
/// mark only touches it, beside the text, pictures and drawings under the marks. The user hears of
/// it before confirming.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RedactionLosses {
    /// Comments a mark touches, and the replies to them wherever they are.
    pub comments: usize,
    /// Links a mark touches: what they lie over stays, without the link.
    pub links: usize,
    /// The names of the form fields a mark touches, in the form's order. A field goes with its
    /// value and all its boxes, those on other pages too.
    pub fields: Vec<String>,
    /// Pictures partly under a mark that can't be cleared in part.
    pub pictures: usize,
    /// Drawings partly under a mark that lose something they show beside it.
    pub drawings: usize,
}

impl RedactionLosses {
    /// Whether nothing goes beyond what the marks cover.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The work of [`Session::redaction_losses`] on a copy of the document as it was when this was taken
/// ([`Session::redaction_losses_job`]), to run away from the interface.
pub struct RedactionLossesJob {
    cos: halopdf_cos::Document,
}

impl RedactionLossesJob {
    /// Try the marks. `progress(done, total)` is called between pages, `total` being twice the pages
    /// that have marks; returning `false` stops with [`EditError::Cancelled`]. A panic is returned as an
    /// error, so a worker thread always reports back.
    ///
    /// # Errors
    ///
    /// Where applying the marks would fail for what the document holds.
    pub fn run(self, mut progress: impl FnMut(usize, usize) -> bool) -> Result<RedactionLosses, EditError> {
        guard(move || {
            let mut copy = self.cos.clone();
            let report = match halopdf_redact::apply_watched(&mut copy, None, &mut progress) {
                Err(halopdf_redact::RedactError::Stopped) => return Err(EditError::Cancelled),
                other => other?,
            };
            let fields = if report.fields == 0 {
                Vec::new()
            } else {
                let left: std::collections::HashSet<_> = halopdf_forms::fields(&copy).into_iter().map(|f| f.obj).collect();
                halopdf_forms::fields(&self.cos).into_iter().filter(|f| !left.contains(&f.obj)).map(|f| f.name).collect()
            };
            Ok(RedactionLosses { comments: report.comments, links: report.links, fields, pictures: report.images_lost, drawings: report.paths_lost })
        })
        .unwrap_or_else(|m| Err(EditError::Invalid(format!("the redaction marks could not be tried ({m}); the document was not changed"))))
    }
}

impl Session {
    /// What applying the redaction marks of document `id` would remove beyond what they cover. The
    /// marks are applied to a copy, so this takes about as long as applying them; the document, its
    /// undo steps and its notices stay as they are.
    ///
    /// # Errors
    ///
    /// Where applying them would fail for what the document holds, or isn't permitted.
    pub fn redaction_losses(&self, id: DocId) -> Result<RedactionLosses, EditError> {
        self.redaction_losses_job(id)?.run(|_, _| true)
    }

    /// [`Self::redaction_losses`] as a job for a worker thread: with thousands of pages it takes
    /// seconds. What it finds holds while the document's
    /// [`edit_generation`](crate::Document::edit_generation) stays what it was.
    ///
    /// # Errors
    ///
    /// When there is no such document, or applying redactions to it isn't permitted.
    pub fn redaction_losses_job(&self, id: DocId) -> Result<RedactionLossesJob, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let editor = doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        if let Some(p) = editor.cos.permissions() {
            check_permission(&Edit::ApplyRedactions { pages: None }, &p)?;
        }
        Ok(RedactionLossesJob { cos: editor.cos.clone() })
    }
}
