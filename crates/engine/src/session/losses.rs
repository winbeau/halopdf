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

impl Session {
    /// What applying the redaction marks of document `id` would remove beyond what they cover. The
    /// marks are applied to a copy, so this takes about as long as applying them; the document, its
    /// undo steps and its notices stay as they are.
    ///
    /// # Errors
    ///
    /// Where applying them would fail for what the document holds, or isn't permitted.
    pub fn redaction_losses(&self, id: DocId) -> Result<RedactionLosses, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let editor = doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?;
        if let Some(p) = editor.cos.permissions() {
            check_permission(&Edit::ApplyRedactions { pages: None }, &p)?;
        }
        guard(|| {
            let mut copy = editor.cos.clone();
            let report = halopdf_redact::apply(&mut copy, None)?;
            let fields = if report.fields == 0 {
                Vec::new()
            } else {
                let left: std::collections::HashSet<_> = halopdf_forms::fields(&copy).into_iter().map(|f| f.obj).collect();
                halopdf_forms::fields(&editor.cos).into_iter().filter(|f| !left.contains(&f.obj)).map(|f| f.name).collect()
            };
            Ok(RedactionLosses { comments: report.comments, links: report.links, fields, pictures: report.images_lost, drawings: report.paths_lost })
        })
        .unwrap_or_else(|m| Err(EditError::Invalid(format!("the redaction marks could not be tried ({m}); the document was not changed"))))
    }
}
