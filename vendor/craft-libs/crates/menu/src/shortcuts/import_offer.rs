//! The first-launch offer to bring in another editor's shortcut set (Photoshop's live set on a machine that has
//! Photoshop): asked once, never applied unasked.
//!
//! The app finds the file (it knows where its sibling editor keeps it), reads it with
//! `craft_keymap::import::kys::read`, and hands the set to [`ImportOffer::prepare`] with what its preferences
//! remember. The offer is made only when the user has no shortcut overrides of their own and the set changes at
//! least one shortcut; every outcome is remembered so a later launch never asks again.


craft_ui::words! {
    /// The offer's texts. `{set}` is the set's name, `{n}` the number of shortcuts that change, `{app}` the app's
    /// name, `{error}` why the import failed. The last three rows are the notice after an import and the status
    /// line after a failed one; the app writes them with `fill`.
    pub struct ImportOfferWords {
        title: "importOffer.title" = "Import keyboard shortcuts?";
        found: template "importOffer.found" = "{app} found your keyboard shortcut set {set} from another image editor on this computer: {n} of its shortcuts differ from {app}'s. Import it?";
        undo: "importOffer.undo" = "Edit › Keyboard Shortcuts › Reset All to Defaults undoes an import.";
        import: "importOffer.import" = "Import";
        dont_import: "importOffer.dontImport" = "Don't Import";
        imported_title: "importOffer.importedTitle" = "Keyboard shortcuts imported";
        imported: template "importOffer.imported" = "Your keyboard shortcut set {set} is in use here: {n} shortcuts differ from the defaults. Edit › Keyboard Shortcuts shows them; Reset All to Defaults undoes this.";
        not_imported: template "importOffer.notImported" = "The keyboard shortcut set was not imported: {error}";
    }
}
