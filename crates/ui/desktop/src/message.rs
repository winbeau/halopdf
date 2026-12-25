//! [`PlatformText`]: a user-visible message of a platform service, with its catalog id and
//! English text. halopdf-desktop has no catalog; the app looks the id up in its own.

/// A message with `{name}`-style placeholders the app fills after looking `id` up (the
/// English is the fallback). The open, clipboard, watch, default-app and temp services and
/// halopdf-dialogs' save flow word their messages with these, so every app shows the same text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlatformText {
    /// The catalog id.
    pub id: &'static str,
    /// The English text, used when the catalog has no entry.
    pub english: &'static str,
}

impl PlatformText {
    /// What a catalog lookup uses: the id.
    pub const fn key(&self) -> &'static str {
        self.id
    }
}
