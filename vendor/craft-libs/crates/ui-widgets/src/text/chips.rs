//! `ChipField`: a list of text chips in lines, each removable, with a draft text part after the last chip, "+N more"
//! where a line limit stops the list, and Clear All.

#[cfg(feature = "suite")]
pub(crate) mod stories;



craft_ui::words! {
    /// The words of the chip field.
    pub struct ChipWords {
        /// A chip's remove part: `{name}` the chip's text.
        remove: template "chipField.remove" = "Remove \u{201c}{name}\u{201d}";
        /// The button for the chips past the line limit: `{n}` how many.
        more: count "chipField.more" = "+{n} more" | "+{n} more";
        /// The button that removes every chip.
        clear_all: "chipField.clearAll" = "Clear All";
        /// A partial chip's accessible name (the asterisk is only drawn): `{name}` the chip's text.
        partial: template "chipField.partial" = "{name}, some of the selection";
        /// The name of the menu of the chips past the line limit.
        hidden: "chipField.hidden" = "More chips";
    }
}

