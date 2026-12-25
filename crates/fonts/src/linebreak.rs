//! Where a line of Chinese or Japanese may end: between two characters when either is written without
//! spaces between words (ideographs and kana), following the simple cases of Unicode line breaking (UAX
//! #14, class ID). The next line must not then begin with a character that closes or follows (closing
//! brackets and quotes, commas and full stops, small kana, the prolonged sound mark, iteration marks), nor
//! this one end with a character that opens (opening brackets and quotes, currency signs before an
//! amount): the line-start and line-end prohibitions of JIS X 4051 ("kinsoku"), which UAX #14 gives as
//! classes CL, CP, EX, IS, NS and OP, PR. Korean is written with spaces between words and breaks only there.

/// Writing with no spaces between words, where a row may end between two characters (UAX #14 ID).
pub fn ideographic(c: char) -> bool {
    matches!(c,
        '\u{2e80}'..='\u{2fdf}' // CJK radicals, Kangxi radicals
        | '\u{3000}'..='\u{303f}' // CJK symbols and punctuation
        | '\u{3040}'..='\u{30ff}' // hiragana, katakana
        | '\u{3190}'..='\u{31ff}' // kanbun, CJK strokes, katakana phonetic extensions
        | '\u{3400}'..='\u{4dbf}' // CJK extension A
        | '\u{4e00}'..='\u{9fff}' // CJK unified ideographs
        | '\u{f900}'..='\u{faff}' // CJK compatibility ideographs
        | '\u{fe30}'..='\u{fe4f}' // CJK compatibility forms
        | '\u{ff00}'..='\u{ffef}' // half-width and full-width forms
        | '\u{20000}'..='\u{3fffd}' // supplementary ideographic planes
    )
}

/// Characters that must not begin a row: closing brackets and quotes, and the punctuation, small
/// kana and marks that belong to the character before them (UAX #14 CL, CP, EX, IS, NS). The
/// ideographic space breaks after itself, not before (BA): it is Japanese spacing and indentation.
pub fn no_start(c: char) -> bool {
    matches!(c,
        ')' | ']' | '}' | '»' | '’' | '”' | '!' | '?' | ',' | '.' | ':' | ';' | '%' | '‰' | '°' | '℃'
        | '‐' | '–' | '…' | '〜' | '‼' | '⁇' | '⁈' | '⁉' | '・' | '\u{3000}'
        | '、' | '。' | '〃' | '〆' | '々' | '〻' | '〕' | '〉' | '》' | '」' | '』' | '】' | '〙' | '〗' | '〟' | '〞'
        | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' | 'ゕ' | 'ゖ'
        | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' | 'ヵ' | 'ヶ'
        | '゛' | '゜' | 'ゝ' | 'ゞ' | '゠' | 'ー' | 'ヽ' | 'ヾ'
        | '\u{31f0}'..='\u{31ff}' // small katakana for Ainu
        | '！' | '％' | '）' | '，' | '．' | '：' | '；' | '？' | '］' | '｝' | '｠' | '～'
        | '｡' | '｣' | '､' | '･' | 'ｰ' | 'ﾞ' | 'ﾟ'
        | '\u{ff67}'..='\u{ff6f}' // small half-width katakana
    )
}

/// Characters that must not end a row: opening brackets and quotes, and currency signs written
/// before an amount (UAX #14 OP, PR).
pub fn no_end(c: char) -> bool {
    matches!(
        c,
        '(' | '['
            | '{'
            | '«'
            | '‘'
            | '“'
            | '$'
            | '£'
            | '¥'
            | '€'
            | '〈'
            | '《'
            | '「'
            | '『'
            | '【'
            | '〔'
            | '〖'
            | '〘'
            | '〝'
            | '（'
            | '［'
            | '｛'
            | '｟'
            | '｢'
            | '＄'
            | '￡'
            | '￥'
    )
}

/// Whether a line may end between `before` and `after`, neither of them a space.
pub fn between(before: char, after: char) -> bool {
    (ideographic(before) || ideographic(after)) && !no_start(after) && !no_end(before)
}

/// `word` (text without spaces) cut where a line may end inside it; the pieces join with nothing. A word without any
/// Chinese or Japanese, and an empty one, is one piece.
pub fn pieces(word: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(word);
    std::iter::from_fn(move || {
        let word = rest?;
        let mut chars = word.char_indices();
        let mut before = chars.next().map(|(_, c)| c);
        let cut = chars.find_map(|(at, c)| before.replace(c).is_some_and(|b| between(b, c)).then_some(at));
        let (piece, more) = match cut.and_then(|at| word.split_at_checked(at)) {
            Some((piece, more)) => (piece, Some(more)),
            None => (word, None),
        };
        rest = more;
        Some(piece)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_is_cut_between_characters_and_punctuation_stays_with_its_word() {
        let cut = |word| pieces(word).collect::<Vec<_>>();
        assert_eq!(cut("合同编号：甲方（张三），完。"), ["合", "同", "编", "号：", "甲", "方", "（张", "三），", "完。"]);
        assert_eq!(cut("用PDF填表"), ["用", "PDF", "填", "表"]);
        assert_eq!(cut("wrapping,"), ["wrapping,"]);
        assert_eq!(cut("한국어"), ["한국어"]);
        assert_eq!(cut("“引号”《书名》"), ["“引", "号”", "《书", "名》"]);
        assert_eq!(cut(""), [""]);
    }
}
