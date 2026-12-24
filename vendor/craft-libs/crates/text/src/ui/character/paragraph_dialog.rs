//! The spacing of the lines of a paragraph.

/// Line spacing.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum LineSpacing {
    /// The font's own line height; it replaces the `Multiple(0.0)` sentinel.
    Auto,
    /// A multiple of single spacing: Single is 1, 1.5 lines 1.5, Double 2, Multiple any other.
    Multiple(f32),
    /// A fixed distance, points.
    Exactly(f32),
    /// At least this distance, points (Word's At least).
    AtLeast(f32),
}

impl Default for LineSpacing {
    fn default() -> Self {
        LineSpacing::Multiple(1.0)
    }
}

/// Serde form of a row that is hidden (outer `None`), shown empty (`Some(None)`) or shown with a value: a hidden row has
/// no key and an empty one is `null`, so a round trip through JSON keeps the two apart.
mod shown_or_hidden {}
