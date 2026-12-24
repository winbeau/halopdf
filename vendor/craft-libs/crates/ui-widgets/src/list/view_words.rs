//! Built-in words of `FindingsList`, `EventList` and `UndoList`.

craft_ui::words! {
    /// The words of the findings summary.
    pub struct FindingsWords {
        no_errors: "findings.noErrors" = "No errors";
        info: "findings.info" = "Info";
        warning: "findings.warning" = "Warning";
        error: "findings.error" = "Error";
        counts: template "findings.counts" = "{errors}, {warnings}";
        errors: count "findings.errors" = "{n} error" | "{n} errors";
        warnings: count "findings.warnings" = "{n} warning" | "{n} warnings";
    }
}
