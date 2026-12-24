//! `AlignBar`: the Align and Distribute controls of the Move tool's options bar. A pattern over `BarItems`: two
//! sections of four buttons ([`AlignAction::BAR`]), then the six edge and centre distribute commands, which sit in
//! the "More" menu only. The menu lists every item in item order with a rule between sections.

use crate::contract::Props as _;

/// The two sections of four align and distribute buttons, then the menu button, shown as children of a `Bar`. The
/// remaining six distribute commands are in the menu only. The buttons show their icons at the tool size
/// (`GlyphRole::Tool`).
#[derive(crate::contract::Pattern)]
pub struct AlignBar {}

impl AlignBar {
    /// The align bar.
    pub fn new() -> Self {
        AlignBar {}
    }
}

impl Default for AlignBar {
    fn default() -> Self {
        AlignBar::new()
    }
}
