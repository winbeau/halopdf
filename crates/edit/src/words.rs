//! Which word of a text a click is on, where writing puts no spaces between words. Chinese and Japanese are parted by ICU4X's
//! dictionary ([UAX #29](https://unicode.org/reports/tr29/) with dictionary breaking); a stretch it knows no word in is parted
//! into its characters. Every other script writes spaces, and a word there is what stands between them.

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
    let mut from = 0;
    for to in SEGMENTER.segment_str(run) {
        if start + to > at {
            return Some(start + from..start + to);
        }
        from = to;
    }
    Some(start..end)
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
        for (letter, own) in [("数", "数据"), ("据", "数据"), ("信", "信息"), ("中", "中心"), ("统", "统一")]
        {
            assert_eq!(word(text, letter), Some(own), "{letter}");
        }
        assert_eq!(word("東京都に住んでいます", "東"), Some("東京都"));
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
