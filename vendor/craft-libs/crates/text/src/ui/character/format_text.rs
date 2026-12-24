//! The controls of a font and paragraph editor, and the change one of them made.

use super::{CharacterChange, LineSpacing, ParagraphChange};

/// A font or paragraph control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FormatControl {
    /// The font family.
    Font,
    /// The font size.
    Size,
    /// The text colour.
    Color,
    /// The bulleted list button.
    BulletedList,
    /// The numbered list button.
    NumberedList,
    /// The alignment buttons.
    Align,
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Underline.
    Underline,
    /// Superscript.
    Superscript,
    /// Subscript.
    Subscript,
    /// The line spacing.
    LineSpacing,
    /// The space before and after a paragraph.
    ParagraphSpacing,
    /// The horizontal scale.
    HorizontalScale,
    /// The character spacing.
    CharSpacing,
}

/// A kind of list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ListKind {
    /// A bulleted list.
    Bulleted,
    /// A numbered list.
    Numbered,
}

/// One change from the Format Text panel.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FormatTextChange {
    /// A character change; a style row pick is `Character(Family(..))` then `Character(Style(..))`.
    Character(CharacterChange),
    /// The key of a host row picked in the font picker.
    HostFont(String),
    /// A paragraph change.
    Paragraph(ParagraphChange),
    /// A line spacing.
    LineSpacing(LineSpacing),
    /// A list button.
    List(ListKind),
}
