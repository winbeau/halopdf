//! `Span`: one styled stretch of a text run.

use craft_theme::variant::Tone;
use std::borrow::Cow;

/// One styled stretch of a run.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Span<'a> {
    /// The text.
    pub text: Cow<'a, str>,
    /// Italic.
    pub italic: bool,
    /// Tabular figures.
    pub tabular: bool,
    /// The monospace face.
    pub(in crate) mono: bool,
    /// The muted text colour.
    pub(in crate) muted: bool,
    /// A shortcut hint: muted.
    pub(in crate) shortcut: bool,
    /// A search match highlight.
    pub(in crate) highlight: bool,
    /// Underlined in the span's colour, `stroke.thin` wide, along the bottom of the line box.
    pub(in crate) underline: bool,
    /// Struck through in the span's colour, `stroke.thin` wide, as `underline` draws its line.
    pub(in crate) strikethrough: bool,
    /// The role's semibold face, at the role's size.
    pub(in crate) strong: bool,
    /// Underlined in the ink of this tone.
    pub(in crate) flag: Option<Tone>,
}

impl<'a> Span<'a> {
    /// A plain span.
    pub fn new(text: impl Into<Cow<'a, str>>) -> Self {
        Span {
            text: text.into(),
            italic: false,
            tabular: false,
            mono: false,
            muted: false,
            shortcut: false,
            highlight: false,
            underline: false,
            strikethrough: false,
            strong: false,
            flag: None,
        }
    }

    /// Underlines the span in the ink of `tone` (spelling `Bad`, grammar `Info`).
    pub(in crate) fn flag(mut self, tone: Tone) -> Self {
        self.flag = Some(tone);
        self
    }

    /// Italic.
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// Tabular figures.
    pub fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    /// The monospace face.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// The muted colour.
    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    /// A shortcut hint.
    pub(in crate) fn shortcut(mut self) -> Self {
        self.shortcut = true;
        self
    }

    /// A match highlight.
    pub(in crate) fn highlight(mut self) -> Self {
        self.highlight = true;
        self
    }

    /// Underlined: a link, or the mnemonic letter of a menu title.
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    /// Struck through: text that stands for something removed or done.
    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    /// The role's semibold face: a short mark that stands out among the row's other text, such as a layer's `fx`.
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
}
