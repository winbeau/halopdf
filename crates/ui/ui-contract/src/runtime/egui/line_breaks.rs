//! Where a line of interface text may end.

use egui::Context;
use egui::epaint::text::{LineBreak, LineBreaker};
use std::sync::Arc;

/// Marks that never start a line: closing brackets and quotes, full stops, commas and the like.
const NOT_FIRST: &str = "!)]}｝〕〉》」』】〙〗〟'\"｠»ヽヾーァィゥェォッャュョヮヵヶぁぃぅぇぉっゃゅょゎゕゖㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ々〻‐゠–〜?‼⁇⁈⁉・、:;,。.！％），．：；？］”’…—·～";
/// Marks that never end a line: opening brackets and quotes.
const NOT_LAST: &str = "([{（［｛〈《「『【〔〖〘〚｟“‘«￥¥$";

/// Whether text of this script breaks between its characters: Chinese and Japanese, with their punctuation.
fn wide(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff9f}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether a line may end between `a` and `b`, which follows it, and how little it is wanted there.
fn between(a: char, b: char) -> Option<u8> {
    if a.is_whitespace() {
        return (a != '\u{a0}').then_some(0);
    }
    if b.is_whitespace() {
        return None;
    }
    if (wide(a) || wide(b)) && !NOT_LAST.contains(a) && !NOT_FIRST.contains(b) {
        return Some(0);
    }
    match a {
        '-' => Some(1),
        _ if a.is_ascii_punctuation() && !NOT_LAST.contains(a) && !NOT_FIRST.contains(b) => Some(2),
        _ => None,
    }
}

/// Breaks between words, and between the characters of Chinese and Japanese text but not before a closing mark or after an
/// opening one. In a word too long for the line it breaks after a hyphen, and else after other ASCII punctuation, as in
/// addresses.
struct Breaker;

impl LineBreaker for Breaker {
    fn line_breaks(&self, text: &str, _language: Option<&str>, out: &mut Vec<LineBreak>) {
        for ((_, a), (at, b)) in text.char_indices().zip(text.char_indices().skip(1)) {
            if let Some(penalty) = between(a, b) {
                out.push(LineBreak::soft_with_penalty(at, penalty));
            }
        }
    }
}

pub(crate) fn install(ctx: &Context) {
    ctx.set_line_breaker(Arc::new(Breaker));
}

/// The parts of `text` that stay on one line, the widest among them: every word, but of the pieces of Chinese and Japanese only
/// the longest, as their characters are all as wide.
pub fn whole_parts(text: &str) -> Vec<&str> {
    let ends = text.char_indices().zip(text.char_indices().skip(1)).filter(|((_, a), (_, b))| between(*a, *b) == Some(0));
    let mut parts = Vec::new();
    let (mut longest, mut from) = ("", 0);
    for at in ends.map(|(_, (at, _))| at).chain([text.len()]) {
        let part = text.get(from..at).unwrap_or_default().trim();
        from = at;
        if !part.chars().any(wide) {
            parts.extend((!part.is_empty()).then_some(part));
        } else if part.chars().count() > longest.chars().count() {
            longest = part;
        }
    }
    parts.extend((!longest.is_empty()).then_some(longest));
    parts
}

#[cfg(all(feature = "testing", any(test, feature = "suite")))]
pub(crate) mod tests {
    use super::{Breaker, LineBreaker as _, whole_parts};
    use crate::testing::trial;

    #[trial]
    fn chinese_breaks_between_characters_but_not_beside_its_marks() {
        let mut breaks = Vec::new();
        Breaker.line_breaks("请先（在“属性”里）设置，再试 PDF 一次。", None, &mut breaks);
        let text = "请先（在“属性”里）设置，再试 PDF 一次。";
        let lines: Option<Vec<&str>> = {
            let mut from = 0;
            breaks.iter().map(|b| b.offset).chain([text.len()]).map(|at| text.get(std::mem::replace(&mut from, at)..at)).collect()
        };
        assert_eq!(lines, Some(vec!["请", "先", "（在", "“属", "性”", "里）", "设", "置，", "再", "试 ", "PDF ", "一", "次。"]));
    }

    #[trial]
    fn the_widest_part_is_a_word_or_a_few_characters() {
        assert_eq!(whole_parts("a longer word"), ["a", "longer", "word"]);
        assert_eq!(whole_parts("此表单（空）里没有字段"), ["（空）"]);
        assert_eq!(whole_parts("打开 example.pdf 文件"), ["example.pdf", "打"]);
        assert!(whole_parts("  ").is_empty());
    }
}
