//! The canvas preset's slot keys and `CanvasPanel`, which lays out the canvas panel in the body of a document editor's
//! shell. The editor's slots are the canvas setters of `AppShell` (`title_bar_if`, `options_bar`, `status`).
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
