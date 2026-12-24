//! The Language menu: the interface languages as radio rows, with Automatic (the system's
//! language) first.
//!
//! The Mac layout puts the submenu in the app menu after Settings ([`crate::ItemRole::Language`]);
//! Windows and Linux keep it where the app puts it (Edit › Preferences or View). Choosing a row
//! reports [`LANGUAGE_COMMAND`] with the language code; the app stores it in its preferences and
//! installs the catalog. No restart: craft-i18n switches at once.



craft_ui::words! {
    /// The Language menu's labels, English by default.
    #[non_exhaustive]
    pub struct LanguageLabels {
        language: "language.menu" = "Language";
        automatic: "language.automatic" = "Automatic";
    }
}
