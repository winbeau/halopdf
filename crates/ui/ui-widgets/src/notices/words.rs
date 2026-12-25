//! Built-in words of the notices family.

halopdf_ui::words! {
    /// The words of the notices family; each id is prefixed by the type that shows it (`notice`, `settingsNotices`).
    /// The "Don't Show Again" action is `common.dontShowAgain`.
    pub struct NoticeWords {
        dismiss: "notice.dismiss" = "Dismiss";
        /// The line that stands for the bullet lines a notice leaves out: `{n}` is their number.
        more: template "notice.more" = "\u{2026}and {n} more";
        saved: "settingsNotices.saved" = "Preferences saved";
        save_failed: template "settingsNotices.saveFailed" = "Couldn't save preferences: {error}. Retrying…";
        moved_aside: template "settingsNotices.movedAside" = "Preferences were reset; the unreadable file was kept as {path}.";
        read_only: template "settingsNotices.readOnly" = "Preferences won't be saved: {reason}";
    }
}
