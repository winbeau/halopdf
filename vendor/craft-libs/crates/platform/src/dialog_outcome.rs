//! Dialog results with evidence: an empty rfd answer does not establish user cancellation.
/// The layer that prevented a dialog request from completing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The host proved that no backend is available.
    Unavailable,
    /// Request transport or background execution failed.
    Worker,
    /// The picker backend reported or encountered a failure.
    Backend,
}
/// A classified dialog failure with a host-facing diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogError {
    /// The failing layer.
    pub kind: ErrorKind,
    /// Diagnostic text for the host to present or log.
    pub message: String,
}
impl std::fmt::Display for DialogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for DialogError {}
/// Selection, explicit cancellation, failure, or an answer whose cause is unknown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome<T> {
    /// A value returned by the picker.
    Selected(T),
    /// Explicit app/backend cancellation; never inferred from rfd's empty answer.
    Cancelled,
    /// A transport, capability or backend failure.
    Failed(DialogError),
    /// No selection; rfd cannot say whether the user cancelled or its backend failed.
    Indeterminate,
}
