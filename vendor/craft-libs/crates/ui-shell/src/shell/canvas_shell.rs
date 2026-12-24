//! The canvas preset's slot keys of a document editor's shell. The editor's slots are the canvas setters of `AppShell` (`options_bar`, `status`).
//!
//! ```text
//! +-----------------------------------------+
//! | title                                   |
//! | options                                 |
//! +-----------------------------------------+
//! |  body (dock with toolbar, canvas panel) |
//! +-----------------------------------------+
//! | status                                  |
//! +-----------------------------------------+
//!
//! canvas panel:  +----------------------+
//!                | document tabs        |
//!                +----------------------+
//!                | document             |
//!                +----------------------+
//! ```

/// The slot keys of the preset.
pub mod slots {
    use crate::runtime::env::SlotKey;

    /// The title bar: the menu bar and window controls.
    pub const TITLE: SlotKey = "title";
    /// The options bar, below the title.
    pub const OPTIONS: SlotKey = "options";
    /// The status bar, the lowest bottom bar.
    pub const STATUS: SlotKey = "status";
}
