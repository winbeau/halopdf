//! How a stretch of a paragraph's text is set: what the controls that change it show, and what can be given to other
//! text.

use std::ops::Range;

use super::row_style::family_key;
use super::{Decor, TextBlock, TextLine, decor, strip_subset_tag};

/// How letters are set. A value that differs among them is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    /// The page's font resource, of the first letter, and the name of the font: subsets of one font are the same font, and
    /// so are its weights and slants, which then go by the name they share.
    pub font: Option<(String, String)>,
    /// In points.
    pub size: Option<f64>,
    /// The fill colour (RGB 0–1).
    pub color: Option<[f64; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// Underlined and struck through, by lines this app drew ([`Decor`]).
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// The space between characters, in points.
    pub char_spacing: Option<f64>,
    /// The horizontal scaling, in percent.
    pub scale: Option<f64>,
}

/// The value `all` have, when `same` says it is one.
fn common<T: Clone>(all: impl Iterator<Item = T>, same: impl Fn(&T, &T) -> bool) -> Option<T> {
    let mut all = all.peekable();
    let first = all.peek()?.clone();
    all.all(|value| same(&first, &value)).then_some(first)
}

/// The font the runs of `all` are set in, when it is one: its weights and slants are told by [`TextFormat::bold`] and
/// [`TextFormat::italic`].
fn common_font(all: &[&TextLine]) -> Option<(String, String)> {
    let name = |line: &TextLine| strip_subset_tag(&line.base_font).to_owned();
    let (first, rest) = all.split_first()?;
    let mut shared = name(first);
    for line in rest.iter().map(|line| name(line)).filter(|other| *other != name(first)) {
        if family_key(&line) != family_key(&shared) {
            return None;
        }
        let same = shared.char_indices().zip(line.chars()).find(|((_, a), b)| a != b).map_or(shared.len().min(line.len()), |((at, _), _)| at);
        shared.truncate(same);
        shared.truncate(shared.trim_end_matches(['-', ',', ' ']).len());
    }
    Some((first.font.clone(), shared))
}

impl TextBlock {
    /// How bytes `range` of `draft`, which the paragraph's text became, are set. At a caret (an empty range) it is what a
    /// letter typed there gets: the format of the one before it in its row, or else of the one after. Spaces count only
    /// where there is nothing else, since a page can set those between two words in another font. `lines` are the page's
    /// ([`super::text_lines`]).
    pub fn format_of(&self, lines: &[TextLine], draft: &str, range: Range<usize>) -> TextFormat {
        let sources = self.edited_spans(draft);
        let decor = decor::kept(self, draft);
        let letters: Vec<(usize, char, Decor)> = draft.char_indices().zip(decor).map(|((at, c), decor)| (at, c, decor)).collect();
        let stretch = |range: &Range<usize>| {
            let from = letters.partition_point(|(at, ..)| *at < range.start);
            let to = letters.partition_point(|(at, ..)| *at < range.end);
            letters.get(from..to).unwrap_or_default()
        };
        let chosen: Vec<(usize, char, Decor)> = if range.is_empty() {
            let next = letters.partition_point(|(at, ..)| *at < range.start);
            let before = next.checked_sub(1).and_then(|i| letters.get(i)).filter(|(_, c, _)| *c != '\n');
            before.or(letters.get(next)).copied().into_iter().collect()
        } else {
            let all = stretch(&range);
            let words: Vec<_> = all.iter().filter(|(_, c, _)| !c.is_whitespace()).copied().collect();
            if words.is_empty() { all.iter().filter(|(_, c, _)| *c != '\n').copied().collect() } else { words }
        };
        let source = |at: usize| {
            let i = sources.partition_point(|(range, _)| range.end <= at);
            sources.get(i).or(sources.last()).and_then(|(_, line)| lines.get(*line))
        };
        let mut runs: Vec<&TextLine> = chosen.iter().filter_map(|(at, ..)| source(*at)).collect();
        runs.dedup_by(|a, b| std::ptr::eq(*a, *b));
        let phrase = self.phrase_size();
        let near = |a: &f64, b: &f64| (a - b).abs() < 0.05;
        let flags = || chosen.iter().map(|(.., decor)| *decor);
        let round = |v: f64, by: f64| (v * by).round() / by;
        TextFormat {
            font: common_font(&runs),
            size: common(runs.iter().map(|l| round(phrase.unwrap_or(l.size), 10.0)), near),
            color: common(runs.iter().map(|l| l.color), PartialEq::eq),
            bold: common(runs.iter().map(|l| l.bold), PartialEq::eq),
            italic: common(runs.iter().map(|l| l.italic), PartialEq::eq),
            underline: common(flags().map(|d| d.underline), PartialEq::eq),
            strike: common(flags().map(|d| d.strike), PartialEq::eq),
            char_spacing: common(runs.iter().map(|l| round(l.origin.state.char_spacing * l.origin.k, 100.0)), near),
            // A paragraph laid out again scales each run by the little its font's widths are off.
            scale: common(runs.iter().map(|l| round(l.origin.state.scale * 100.0, 1.0)), |a, b| (a - b).abs() <= 1.0),
        }
    }
}
