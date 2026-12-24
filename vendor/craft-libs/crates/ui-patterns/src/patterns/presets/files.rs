//! Preset files: Load…, Replace… and Save… as data the host drives. The pattern says which file to open or save
//! ([`PresetFileRequest`]); the host runs its file dialog and answers with the result, which comes back as a
//! [`PresetFileEvent`].

/// What a Save… writes: the app's bytes and the suggested file name.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PresetExport {
    /// The suggested file name with its extension: "Contours.shc".
    pub file_name: String,
    /// The file's contents in the app's format; the library has no preset file format.
    pub bytes: Vec<u8>,
}

/// The app's Save… bytes for the selected key.
type Export<'a, K> = Box<dyn Fn(Option<&K>) -> Option<PresetExport> + 'a>;

/// Whether Save… is enabled for the selected key.
type CanExport<'a, K> = Box<dyn Fn(Option<&K>) -> bool + 'a>;

/// The file entries of a preset kind: which of Load…, Replace… and Save… the panel menu offers, and the dialog each
/// one asks the host for. The host shows the dialog, reads or writes the file and reports the result with
/// [`PresetFileRequest::loaded`], [`saved`](PresetFileRequest::saved) or [`failed`](PresetFileRequest::failed).
pub struct PresetFiles<'a, K> {
    purpose: String,
    name: String,
    extensions: Vec<String>,
    replace: bool,
    export: Option<Export<'a, K>>,
    can_export: Option<CanExport<'a, K>>,
}
