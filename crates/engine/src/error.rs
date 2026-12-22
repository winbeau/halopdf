//! The errors editing and combining report.

use crate::measure;

/// Why a file can't be a source for Combine Files (or Insert / Replace pages).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SourceProblem {
    #[error("it is password-protected")]
    Password,
    #[error("the password is wrong")]
    WrongPassword,
    #[error("its security settings don't allow copying pages")]
    NotPermitted,
    #[error("{0}")]
    Unreadable(String),
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum EditError {
    #[error("no such document")]
    NoDocument,
    #[error("this document can't be edited: {0}")]
    ReadOnly(String),
    #[error("the document's security settings don't allow {0}; open it with the owner password to make this change")]
    NotPermitted(&'static str),
    #[error("{0}")]
    Organize(#[from] halopdf_organize::OrganizeError),
    #[error("{0}")]
    Bookmark(#[from] halopdf_organize::OutlineError),
    #[error("{0}")]
    Comment(#[from] halopdf_annot::AnnotError),
    #[error(transparent)]
    Measure(#[from] measure::MeasureError),
    #[error("{0}")]
    Protection(String),
    #[error("the password is incorrect")]
    WrongPassword,
    #[error("{0}")]
    Form(#[from] halopdf_forms::FormError),
    #[error(transparent)]
    Redact(#[from] halopdf_redact::RedactError),
    #[error("{0}")]
    Print(String),
    #[error("{0}")]
    Accessibility(String),
    #[error(transparent)]
    Data(#[from] halopdf_xfdf::DataError),
    #[error("{0}")]
    Edit(#[from] halopdf_edit::EditError),
    #[error("{0}")]
    Create(#[from] halopdf_create::CreateError),
    #[error("the edited document could not be written: {0}")]
    Write(String),
    #[error("the edited document could not be reopened: {0}")]
    Reopen(String),
    #[error("couldn't use {0}")]
    Source(String),
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("{0}")]
    Sign(String),
    #[error("{0}")]
    Optimize(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0} isn't possible in a signed document: it would rewrite the file and invalidate the signatures")]
    SignedRewrite(String),
    #[error("this document is signed: rewriting it would invalidate its signatures (save it incrementally instead)")]
    Signed,
    #[error("this is a dynamic XFA form, which HaloPDF can't fill in or change")]
    UnsupportedForm,
    /// Pages are missing from the document and would be from the file: the user is to be asked
    /// ([`crate::Session::accept_missing_pages`]).
    #[error("{0}")]
    MissingPages(crate::PagesMissing),
    #[error("{0}")]
    Invalid(String),
}

impl From<halopdf_sign::SignError> for EditError {
    fn from(e: halopdf_sign::SignError) -> Self {
        EditError::Sign(e.to_string())
    }
}

impl EditError {
    /// A field's validate action refused the value it was given (ISO 32000-2 Table 199 `/V`).
    /// The document is unchanged and the field keeps its value; an interface drops the typing
    /// rather than holding the user in the field.
    pub fn is_rejected_value(&self) -> bool {
        matches!(self, EditError::Form(halopdf_forms::FormError::Rejected(_)))
    }
}
