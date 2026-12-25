//! Smart quotes: straight quotes typed into text become the language's quotation marks
//! (Photoshop's Preferences › Type › Use Smart Quotes, on by default). The marks follow the
//! language of the text at the caret, as Photoshop's follow the Character panel's language.
//! Only typed text is converted; pasted text keeps its quotes (Photoshop).
//!
//! ```ignore
//! let style = QuoteStyle::for_language("de");
//! assert_eq!(smart_quotes("\"Ja\"", None, style), "„Ja“");
//! ```

/// A language's quotation marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuoteStyle {
    /// The opening and closing marks a typed `"` becomes.
    pub double: (char, char),
    /// The opening and closing marks of a quotation inside a quotation, which a typed `'` becomes
    /// where it opens one.
    pub single: (char, char),
    /// What a typed `'` after a letter becomes: the apostrophe (’ in every language here), which
    /// also closes an English single quotation.
    pub apostrophe: char,
}

/// `s` as typed after the character `prev` (the one before the caret, `None` at the start of the
/// text), with straight quotes replaced: a quote opens after whitespace, an opening bracket or a
/// dash (or at the start), and closes elsewhere; `'` after a letter is the apostrophe. Each
/// converted character becomes `prev` for the next.
// pc: crates/ui-egui/src/tools/type_tool/editing.rs:186 `smart_quotes` and :212 `opens_quote`.
pub fn smart_quotes(s: &str, mut prev: Option<char>, style: QuoteStyle) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            '"' if opens_quote(prev) => style.double.0,
            '"' => style.double.1,
            '\'' if opens_quote(prev) => style.single.0,
            '\'' if prev.is_some_and(char::is_alphanumeric) => style.apostrophe,
            '\'' => style.single.1,
            _ => c,
        };
        out.push(c);
        prev = Some(c);
    }
    out
}

fn opens_quote(prev: Option<char>) -> bool {
    prev.is_none_or(|p| p.is_whitespace() || matches!(p, '(' | '[' | '{' | '-' | '\u{2013}' | '\u{2014}'))
}
