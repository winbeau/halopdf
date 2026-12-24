//! `AltTextField`: an object's description for people who cannot see it, with a Mark as decorative check.

#[cfg(feature = "suite")]
pub(crate) mod stories;

use craft_behavior::Mixed;

craft_ui::words! {
    /// The words of the alt text field.
    pub struct AltTextWords {
        /// The box's placeholder.
        alt_text: "altText.altText" = "Alt text";
        decorative: "altText.decorative" = "Mark as decorative";
        /// Shown in place of the description while the selection's descriptions differ.
        mixed: "altText.mixed" = "Several descriptions";
    }
}

/// The alt text of one object or of a selection: its description and whether it is decorative (read by no one).
/// Each part is mixed on its own: a selection whose descriptions differ but whose objects are all decorative has a
/// mixed text and a shared flag. An edit's `Same` parts are the ones that change on every target; its `Mixed` parts
/// stay as each target has them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) struct AltText {
    /// The description; empty when none is set.
    pub(in crate) text: Mixed<String>,
    /// `true` when the object is decorative and needs no description.
    pub(in crate) decorative: Mixed<bool>,
}

impl Default for AltText {
    fn default() -> Self {
        AltText::new("")
    }
}

impl AltText {
    /// A description of `text`, not decorative.
    pub(in crate) fn new(text: impl Into<String>) -> Self {
        AltText { text: Mixed::Same(text.into()), decorative: Mixed::Same(false) }
    }

    /// The given parts, each shared or mixed.
    pub fn parts(text: Mixed<String>, decorative: Mixed<bool>) -> Self {
        AltText { text, decorative }
    }

    /// Whether the object is decorative.
    #[must_use]
    pub(in crate) fn decorative(mut self, decorative: bool) -> Self {
        self.decorative = Mixed::Same(decorative);
        self
    }

}

