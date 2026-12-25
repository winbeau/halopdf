//! A paragraph's alignment, direction and values, and a change of one of them.

/// Paragraph alignment, in Photoshop's button order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextAlign {
    /// Left.
    #[default]
    Left,
    /// Center.
    Center,
    /// Right.
    Right,
    /// Justify left.
    JustifyLeft,
    /// Justify center.
    JustifyCenter,
    /// Justify right.
    JustifyRight,
    /// Justify all.
    JustifyAll,
}

/// A paragraph's direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum ParagraphDirection {
    /// From the paragraph's first strong character.
    #[default]
    Automatic,
    /// Left to right.
    LeftToRight,
    /// Right to left.
    RightToLeft,
}

/// The paragraph attributes at the type target; `None` where the selected paragraphs differ.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ParagraphValues {
    /// The align.
    pub align: Option<TextAlign>,
    /// The direction.
    pub direction: Option<ParagraphDirection>,
    /// Indent at the start edge in points (the left in left-to-right text).
    pub start_indent: Option<f32>,
    /// Indent at the end edge in points (the right in left-to-right text).
    pub end_indent: Option<f32>,
    /// First-line indent in points.
    pub first_line_indent: Option<f32>,
    /// Space before the paragraph in points.
    pub space_before: Option<f32>,
    /// Space after the paragraph in points.
    pub space_after: Option<f32>,
    /// The hyphenate.
    pub hyphenate: Option<bool>,
}

/// One change from the Paragraph controls.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum ParagraphChange {
    /// Align.
    Align(TextAlign),
    /// Direction.
    Direction(ParagraphDirection),
    /// Indent at the start edge in points.
    StartIndent(f32),
    /// Indent at the end edge in points.
    EndIndent(f32),
    /// First-line indent in points.
    FirstLineIndent(f32),
    /// Space before the paragraph in points.
    SpaceBefore(f32),
    /// Space after the paragraph in points.
    SpaceAfter(f32),
    /// Hyphenate.
    Hyphenate(bool),
}
