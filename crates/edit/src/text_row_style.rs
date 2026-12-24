//! Row-level typography compatibility, independent of inline style boundaries.

use super::TextLine;

/// What names the family of a font called `base_font`, without its weight and slant.
pub(super) fn family_key(base_font: &str) -> String {
    const SUFFIXES: [&str; 16] = [
        "bolditalic",
        "boldoblique",
        "semibold",
        "demibold",
        "regular",
        "boldit",
        "italic",
        "oblique",
        "medium",
        "light",
        "bold",
        "roman",
        "psmt",
        "mt",
        "ps",
        "it",
    ];
    let mut key = halopdf_fonts::embedding::face_key(base_font);
    // Weight and style suffixes stack (TimesNewRomanPS-BoldMT), so strip until none is left.
    while let Some(base) = SUFFIXES.iter().find_map(|suffix| key.strip_suffix(suffix)).filter(|base| !base.is_empty()) {
        key = base.to_owned();
    }
    key
}

pub(super) fn compatible(previous: &[usize], next: &[usize], lines: &[TextLine]) -> bool {
    let representative =
        |row: &[usize]| row.iter().filter_map(|index| lines.get(*index)).max_by(|a, b| (a.rect[2] - a.rect[0]).total_cmp(&(b.rect[2] - b.rect[0])));
    match (representative(previous), representative(next)) {
        (Some(previous), Some(next)) => {
            // A heading isn't part of the paragraph under it: its letters are half as large again, or larger and bold.
            let share = previous.size.min(next.size) / previous.size.max(next.size).max(1e-6);
            let heading = share < 0.7 || share < 0.9 && previous.bold != next.bold;
            // A row in one of the generated fallback faces holds characters the paragraph's own
            // font lacks; the edit chose that face, so it is no change of family.
            !heading
                && (previous.face.is_some() || next.face.is_some() || family_key(&previous.base_font) == family_key(&next.base_font))
        }
        _ => false,
    }
}
