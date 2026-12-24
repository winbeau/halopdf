//! Which word of a text a click is on, where writing puts no spaces between words. Chinese and Japanese are parted by ICU4X's
//! dictionary ([UAX #29](https://unicode.org/reports/tr29/) with dictionary breaking). It parts what it doesn't know into
//! characters, which are put together again as Chinese makes its words ([`joined`]). Every other script writes spaces, and a
//! word there is what stands between them.

use std::ops::Range;
use std::sync::LazyLock;

use icu_segmenter::options::WordBreakInvariantOptions;
use icu_segmenter::{WordSegmenter, WordSegmenterBorrowed};

/// The dictionary segmenter, built once: its data is compiled in, so building it cannot fail.
static SEGMENTER: LazyLock<WordSegmenterBorrowed<'static>> = LazyLock::new(|| WordSegmenter::new_dictionary(WordBreakInvariantOptions::default()));

/// The longest stretch around a click that is looked at, in characters: no word reaches farther.
const REACH: usize = 64;

/// Whether `c` is written without spaces between words: an ideograph or kana.
fn unspaced(c: char) -> bool {
    matches!(u32::from(c), 0x3005..=0x3007 | 0x303B | 0x3041..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0x20000..=0x3FFFD)
}

/// Characters that are words by themselves.
const ALONE: &str =
    "的了在是和与由按从为及并也就都而之其以有我你他她它这那等后前内中上下各每将被把对向于或不没很最更共已未需可应须则若如因但且又再还只";
/// Characters that end a longer word: 图书馆, 计算机, 管理员.
const ENDINGS: &str = "馆机员者性化率度部局处科室厅院所厂店站场区县市省国家学式型器费表法权额量值数期";

/// `words`, the pieces of `run` the dictionary made, with what it doesn't know put together: two characters beside each other
/// that aren't words by themselves are one, as most words are, and one that ends longer words belongs to the word before it.
fn joined(run: &str, words: impl Iterator<Item = usize>) -> Vec<Range<usize>> {
    let single = |word: &Range<usize>| run.get(word.clone()).and_then(|own| own.chars().next().filter(|c| c.len_utf8() == own.len()));
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    for to in words.filter(|to| *to > 0) {
        let word = from..to;
        from = to;
        let one = single(&word).filter(|c| !ALONE.contains(*c) && !('\u{3041}'..='\u{30ff}').contains(c));
        let joins = one.zip(out.last()).is_some_and(|(c, last)| match single(last) {
            Some(before) => !ALONE.contains(before),
            None => ENDINGS.contains(c),
        });
        match out.last_mut().filter(|_| joins) {
            Some(last) => last.end = to,
            None => out.push(word),
        }
    }
    out
}

/// The word that the letter of `text` at byte `at` is in, in writing without spaces between words; `None` for any other
/// character.
pub fn unspaced_word(text: &str, at: usize) -> Option<Range<usize>> {
    let (before, after) = text.split_at_checked(at)?;
    if !after.chars().next().is_some_and(unspaced) {
        return None;
    }
    let start = at - before.chars().rev().take(REACH).take_while(|c| unspaced(*c)).map(char::len_utf8).sum::<usize>();
    let end = at + after.chars().take(REACH).take_while(|c| unspaced(*c)).map(char::len_utf8).sum::<usize>();
    let run = text.get(start..end)?;
    let word = joined(run, SEGMENTER.segment_str(run)).into_iter().find(|word| start + word.end > at)?;
    Some(start + word.start..start + word.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word<'t>(text: &'t str, of: &str) -> Option<&'t str> {
        unspaced_word(text, text.find(of).unwrap()).map(|range| &text[range])
    }

    #[test]
    fn chinese_and_japanese_are_parted_at_their_words() {
        let text = "各馆按月报送数据，由信息中心统一汇总。";
        for (letter, own) in [("数", "数据"), ("据", "数据"), ("信", "信息"), ("中", "中心"), ("统", "统一")] {
            assert_eq!(word(text, letter), Some(own), "{letter}");
        }
        // Words the dictionary hasn't got.
        for (text, letter, own) in [("公共图书馆年度报告", "馆", "图书馆"), ("由总馆汇总后公布", "总后", "汇总"), ("合同甲方应当", "甲", "甲方")]
        {
            assert_eq!(word(text, letter), Some(own), "{text}");
        }
        assert_eq!(word("東京都に住んでいます", "東"), Some("東京"));
        let mixed = "用Word编辑文档，很快。";
        for (letter, own) in [("用", "用"), ("编", "编辑"), ("档", "文档"), ("快", "很快")] {
            assert_eq!(word(mixed, letter), Some(own), "{letter}");
        }
    }

    #[test]
    fn other_writing_is_left_to_its_spaces() {
        for (text, letter) in [("Plain words", "w"), ("文，字", "，"), ("한국어 단어", "단"), ("12,800.00", "8")] {
            assert_eq!(word(text, letter), None, "{text}");
        }
        assert_eq!(unspaced_word("文字", 6), None);
        assert_eq!(unspaced_word("文字", 1), None, "inside a character");
        // Far from the ends of a long stretch it is found just the same.
        let long = "数据".repeat(4000);
        assert_eq!(unspaced_word(&long, 12000).map(|range| range.len()), Some(6));
    }
}
