//! What a font or paragraph control shows ([`CharacterValues`], [`ParagraphValues`]) and reports ([`FormatTextChange`]).
//! Values are in points (sizes, leading, baseline shift, indents, spacing) and thousandths of an em (kerning, tracking).

use halopdf_theme::Rgba;

pub(crate) mod format_text;
pub(crate) mod paragraph;
pub(crate) mod paragraph_dialog;

pub use format_text::{FormatControl, FormatTextChange};
pub use paragraph::{ParagraphChange, ParagraphValues, TextAlign};
pub use paragraph_dialog::LineSpacing;

/// The key of the colour request the swatch makes.
pub const COLOR_KEY: &str = "character.color";

/// Leading: automatic (the font size × the paragraph's auto-leading, 120 % by default) or set.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Leading {
    /// Auto.
    Auto,
    /// The leading in document points, the representation of `CharacterValues::size`.
    Fixed(f32),
}

/// Kerning: from the font's pairs, from the glyph shapes, or a value in thousandths of an em
/// (0 is none). The field shows the number; the menu checks Metrics or Optical.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Kerning {
    /// Metrics.
    Metrics,
    /// Optical.
    Optical,
    /// A value in thousandths of an em; 0 is none.
    Manual(f32),
}

/// How letters are capitalized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Caps {
    /// Normal.
    #[default]
    Normal,
    /// All caps.
    AllCaps,
    /// Small caps.
    SmallCaps,
}

/// Where the text sits relative to the baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BaselinePosition {
    /// Normal.
    #[default]
    Normal,
    /// Superscript.
    Superscript,
    /// Subscript.
    Subscript,
}

/// The character attributes at the type target. `None` in a field: the selection mixes values,
/// and the field shows empty (Photoshop).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct CharacterValues {
    /// The family.
    pub family: Option<String>,
    /// The style.
    pub style: Option<String>,
    /// Size in points.
    pub size: Option<f32>,
    /// The leading.
    pub leading: Option<Leading>,
    /// The kerning.
    pub kerning: Option<Kerning>,
    /// Tracking in thousandths of an em.
    pub tracking: Option<f32>,
    /// Percent, 100 is unscaled.
    pub vertical_scale: Option<f32>,
    /// Percent, 100 is unscaled.
    pub horizontal_scale: Option<f32>,
    /// Baseline shift in points; positive raises the text.
    pub baseline_shift: Option<f32>,
    /// The swatch's colour.
    pub color: Option<Rgba>,
    /// The faux bold.
    pub faux_bold: Option<bool>,
    /// The faux italic.
    pub faux_italic: Option<bool>,
    /// The caps.
    pub caps: Option<Caps>,
    /// The position.
    pub position: Option<BaselinePosition>,
    /// The underline.
    pub underline: Option<bool>,
    /// The strikethrough.
    pub strikethrough: Option<bool>,
    /// The [`OPENTYPE_FEATURES`] that are on, by tag.
    pub opentype: Vec<&'static str>,
    /// BCP 47 tag of the text's language (hyphenation, spelling, smart quotes).
    pub language: Option<String>,
    /// The variable-font axis values of the selection, by axis tag; `None` while the selection mixes them or has none.
    pub axes: Option<Vec<([u8; 4], f32)>>,
    /// Extra space after each character, in points; `None` while the selection mixes it.
    pub char_spacing: Option<f32>,
}

/// One change from the Character controls.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum CharacterChange {
    /// Family.
    Family(String),
    /// A style of the current family; the app keeps the family.
    Style(String),
    /// Size in points.
    Size(f32),
    /// Leading.
    Leading(Leading),
    /// Kerning.
    Kerning(Kerning),
    /// Tracking in thousandths of an em.
    Tracking(f32),
    /// Percent, 100 is unscaled.
    VerticalScale(f32),
    /// Percent, 100 is unscaled.
    HorizontalScale(f32),
    /// Baseline shift in points.
    BaselineShift(f32),
    /// Faux bold.
    FauxBold(bool),
    /// Faux italic.
    FauxItalic(bool),
    /// All Caps and Small Caps are one choice: pressing the pressed one returns `Normal`.
    Caps(Caps),
    /// Superscript and Subscript, the same way.
    Position(BaselinePosition),
    /// Underline.
    Underline(bool),
    /// Strikethrough.
    Strikethrough(bool),
    /// An OpenType feature switched on or off.
    #[non_exhaustive]
    OpenType {
        /// The feature's four-letter tag, such as "liga".
        tag: &'static str,
        /// On.
        on: bool,
    },
    /// Language.
    Language(String),
    /// The variable-font axis values, by axis tag.
    Axes(Vec<([u8; 4], f32)>),
    /// Extra space after each character, in points.
    CharSpacing(f32),
}
