//! Whether the font a document names is installed, for the note under the picker, and its words.

use halopdf_font_catalog::{Catalog, Match};

halopdf_ui::words! {
    /// The words, English by default.
    #[non_exhaustive]
    pub struct MissingFontsWords {
        title: "missingFonts.title" = "Missing Fonts";
        /// `{n}` the number of missing fonts.
        message: count "missingFonts.message" = "{n} font used in this document is not installed." | "{n} fonts used in this document are not installed.";
        font: "missingFonts.font" = "Font";
        replace_with: "missingFonts.replaceWith" = "Replace With";
        default_replacement: "missingFonts.default" = "Default font";
        replace: "missingFonts.replace" = "Replace Fonts";
        dont_replace: "missingFonts.dontReplace" = "Don't Replace";
        used_fonts: "missingFonts.usedFonts" = "Document Fonts";
        installed: "missingFonts.installed" = "Installed";
        missing: "missingFonts.missing" = "Missing";
        warning: template "missingFonts.warning" = "font '{family}' is not installed; text may render using a fallback face";
        /// The note for a shown font that is not installed, with `{family}` the missing family and `{face}` the face shown
        /// in its place.
        shown_as: template "missingFonts.shownAs" = "{family} isn't installed on this computer, so its text is shown in {face}. Line breaks and page count can differ from where the document was made.";
        /// The advice that follows the note when the host's list has a row that adds a font.
        add_font: "missingFonts.addFont" = "If you have the font file, add it with Add Font… at the end of this list.";
        missing_font: template "missingFonts.missingFont" = "{font} ({status})";
        installed_style: template "missingFonts.installedStyle" = "{status} ({style})";
        font_status: template "missingFonts.fontStatus" = "{font}: {status}";
    }
}

/// A font a document names: family and style as stored in the document.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DocumentFont {
    /// The family name as the document stores it.
    pub family: String,
    /// The style name as the document stores it.
    pub style: String,
    /// The PostScript name, when the document stores one (PDF, PSD).
    pub postscript_name: Option<String>,
}

impl DocumentFont {
    /// A font named `family` in `style`, with the PostScript name when the document stores one.
    pub fn new(family: &str, style: &str, postscript_name: Option<&str>) -> Self {
        DocumentFont { family: family.to_owned(), style: style.to_owned(), postscript_name: postscript_name.map(str::to_owned) }
    }
}

/// Whether a document font resolves on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontStatus {
    /// Installed as named.
    Installed,
    /// Another style of the family stands in (`Match::Style` in the catalog).
    OtherStyle(String),
    /// Nothing matches; text shapes with the default font until replaced.
    Missing,
}

/// A document font with its status.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DocumentFontRow {
    /// The font the document names.
    pub font: DocumentFont,
    /// Whether it resolves on this machine.
    pub status: FontStatus,
}

/// Resolve each of `fonts` against the installed catalog, document order kept, duplicates merged.
/// A font with an empty family is `Installed`; one whose PostScript name an installed face has is
/// `Installed` whatever its family says; otherwise family and style go through
/// [`Catalog::resolve`].
// pc: crates/engine/src/cmd/type_extra_cmds.rs:617 `missing_fonts` (PostScript name first, then
// family + style through `Catalog::resolve`).
pub fn document_fonts(catalog: &Catalog, fonts: &[DocumentFont]) -> Vec<DocumentFontRow> {
    let mut rows: Vec<DocumentFontRow> = Vec::new();
    for font in fonts {
        if rows.iter().any(|r| r.font == *font) {
            continue;
        }
        let status = if font.family.is_empty() || font.postscript_name.as_deref().is_some_and(|ps| catalog.by_postscript_name(ps).is_some()) {
            FontStatus::Installed
        } else {
            match catalog.resolve(&font.family, &font.style) {
                Some((_, Match::Exact)) => FontStatus::Installed,
                Some((face, Match::NearestStyle)) => FontStatus::OtherStyle(face.style),
                None => FontStatus::Missing,
            }
        };
        rows.push(DocumentFontRow { font: font.clone(), status });
    }
    rows
}
