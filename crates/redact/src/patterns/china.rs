//! Numbers and dates as Chinese documents write them: mobile, landline and 400 numbers, dates with 年 and 月, and
//! resident identity numbers. A page's words and lines come joined by one space, so a number broken at the end of a
//! line reads as one with a space in it. Marking too much is better than missing one (the marks are looked over before
//! they are applied), but a longer number is never marked for what a part of it looks like.

use super::{digit, word};

/// The character `n` before `i`.
fn before(s: &[char], i: usize, n: usize) -> Option<&char> {
    i.checked_sub(n).and_then(|p| s.get(p))
}

fn is_digit_at(s: &[char], i: usize, digits: std::ops::RangeInclusive<char>) -> bool {
    s.get(i).is_some_and(|c| digits.contains(c))
}

/// Whether a number may start at `i`: not inside a word or a longer number, after its decimal point, or in a code such
/// as "2024-13812345678".
fn starts(s: &[char], i: usize) -> bool {
    !word(before(s, i, 1)) && !(matches!(before(s, i, 1), Some('.' | ',' | '-' | '/' | '_')) && digit(before(s, i, 2)))
}

/// Whether a number may end before `end`: not inside a word or a longer number, or before its decimals.
fn ends(s: &[char], end: usize) -> bool {
    !word(s.get(end)) && !(s.get(end) == Some(&'.') && digit(s.get(end + 1)))
}

/// Past up to two of `seps` at `i`: a hyphen that ends a line has a space after it.
fn past(s: &[char], i: usize, seps: &[char]) -> usize {
    i + s.iter().skip(i).take(2).take_while(|c| seps.contains(c)).count()
}

/// The end of digits in groups of `lens` from `i`, each perhaps parted from the next.
fn groups(s: &[char], i: usize, lens: &[usize]) -> Option<usize> {
    let mut at = i;
    for (k, len) in lens.iter().enumerate() {
        if k > 0 {
            at = past(s, at, &[' ', '-', '.']);
        }
        if !(at..at + len).all(|k| digit(s.get(k))) {
            return None;
        }
        at += len;
    }
    Some(at)
}

/// The `n` digits from `i` with one space among them, where a line ended inside the number, and no more digits on either
/// side.
fn broken(s: &[char], i: usize, n: usize) -> Option<usize> {
    let end = i + n + 1;
    let spaces = s.get(i..end)?.iter().filter(|c| **c == ' ').count();
    let digits = s.get(i..end)?.iter().filter(|c| c.is_ascii_digit()).count();
    let apart = |sep: Option<&char>, next: Option<&char>| !(matches!(sep, Some(' ' | '-')) && digit(next));
    (spaces == 1 && digits == n && digit(s.get(end - 1)) && apart(before(s, i, 1), before(s, i, 2)) && apart(s.get(end), s.get(end + 1)))
        .then_some(end)
}

/// 11 digits from 13 to 19, together or 3-4-4.
fn mobile(s: &[char], i: usize) -> Option<usize> {
    if s.get(i) != Some(&'1') || !is_digit_at(s, i + 1, '3'..='9') {
        return None;
    }
    groups(s, i, &[3, 4, 4]).filter(|end| ends(s, *end)).or_else(|| broken(s, i, 11).filter(|end| ends(s, *end)))
}

/// Area code and number: "010-12345678", "(0571) 8888 8888", "0571-88888888-801", and after a country code without the 0.
/// Together only where the number starts as one can (2 to 8), as other numbers start with a 0 too.
fn landline(s: &[char], i: usize, abroad: bool) -> Option<usize> {
    let open = s.get(i) == Some(&'(');
    let zero = i + usize::from(open);
    let area = match (abroad, s.get(zero)) {
        (_, Some('0')) => zero + 1,
        (true, _) => zero,
        _ => return None,
    };
    let code = match (s.get(area)?, s.get(area + 1)?, s.get(area + 2)?) {
        ('1', '0', _) => 2,
        ('2', b, _) if b.is_ascii_digit() => 2,
        ('3'..='9', b, c) if b.is_ascii_digit() && c.is_ascii_digit() => 3,
        _ => return None,
    };
    let after = area + code;
    let closed = after + usize::from(open);
    if open && s.get(after) != Some(&')') {
        return None;
    }
    let number = past(s, closed, &[' ', '-']);
    let first = if number > closed || open { '1'..='9' } else { '2'..='8' };
    if !is_digit_at(s, number, first) {
        return None;
    }
    let end = [&[4, 4][..], &[3, 4]].into_iter().find_map(|lens| groups(s, number, lens).filter(|end| ends(s, *end)))?;
    // Fours with fours on either side are a card or account number.
    let four = |at: usize| (at..at + 4).all(|k| digit(s.get(k))) && !digit(s.get(at + 4));
    let fours = code == 3 && !open && end - number == 9 && number > closed;
    let around = i.checked_sub(5).is_some_and(|at| four(at) && s.get(at + 4) == Some(&' ')) || s.get(end) == Some(&' ') && four(end + 1);
    (!(fours && around)).then(|| extension(s, end))
}

/// Past an extension at `end`: "-801", "转801".
fn extension(s: &[char], end: usize) -> usize {
    let turn = past(s, end, &[' ']);
    let from = match (s.get(end), s.get(turn)) {
        (Some('-'), _) => end + 1,
        (_, Some('转' | '轉')) => past(s, turn + 1, &[' ']),
        _ => return end,
    };
    let digits = s.iter().skip(from).take_while(|c| c.is_ascii_digit()).count();
    if (1..=6).contains(&digits) && ends(s, from + digits) { from + digits } else { end }
}

/// A Chinese phone number at `i`, with or without its country code.
pub(super) fn phone(s: &[char], i: usize) -> Option<usize> {
    if !starts(s, i) || before(s, i, 1) == Some(&'+') {
        return None;
    }
    let at = |k: usize, text: &str| text.chars().enumerate().all(|(n, c)| s.get(k + n) == Some(&c));
    let open = usize::from(s.get(i) == Some(&'('));
    let code = ["+86", "0086", "86"].into_iter().find(|code| at(i + open, code)).map(|code| i + open + code.len());
    // "(+86) 138…": the bracket closes after the code.
    let after = code.filter(|k| open == 0 || s.get(*k) == Some(&')')).map(|k| past(s, k + open, &[' ', '-']));
    // Without a plus or zeros, 86 is a country code only before a mobile number.
    let marked = matches!(s.get(i + open), Some('+' | '0'));
    let national = after.and_then(|k| mobile(s, k).or_else(|| if marked { landline(s, k, true) } else { None }));
    let hotline = || {
        let end = [[3, 3, 4], [3, 4, 3], [4, 3, 3]].iter().find_map(|lens| groups(s, i, lens).filter(|end| ends(s, *end)))?;
        at(i, "400").then_some(end)
    };
    national.or_else(|| mobile(s, i)).or_else(|| landline(s, i, false)).or_else(hotline).map(|end| end - i)
}

/// Words that say the number after them is a phone number, however it is written.
const PHONE_LABELS: [&str; 8] = ["电话", "手机", "传真", "座机", "固话", "热线", "电话号码", "联系方式"];

/// Whether the text that ends in `label` says that a phone number follows: "联系电话", "手机号", "电话号码为".
pub(super) fn phone_label(label: &str) -> bool {
    let label = label.trim_end_matches(['为', '是']);
    let label = label.strip_suffix("号码").or_else(|| label.strip_suffix('号')).unwrap_or(label);
    PHONE_LABELS.iter().any(|known| label.ends_with(known))
}

/// The value of a Chinese numeral's digit, plain or as cheques write it.
fn numeral(c: char) -> Option<u32> {
    Some(match c {
        '〇' | '零' | '○' | 'O' => 0,
        '一' | '壹' => 1,
        '二' | '贰' | '貳' => 2,
        '三' | '叁' | '參' => 3,
        '四' | '肆' => 4,
        '五' | '伍' => 5,
        '六' | '陆' | '陸' => 6,
        '七' | '柒' => 7,
        '八' | '捌' => 8,
        '九' | '玖' => 9,
        _ => return None,
    })
}

/// A month or day at `i`, in digits or in Chinese ("12", "十二", "二十四", "拾贰", "廿四"): its value, and where it ends.
fn count(s: &[char], i: usize) -> Option<(u32, usize)> {
    let digits = s.iter().skip(i).take(3).take_while(|c| c.is_ascii_digit()).count();
    if (1..=2).contains(&digits) {
        let value = s.get(i..i + digits)?.iter().filter_map(|c| c.to_digit(10)).fold(0, |n, d| n * 10 + d);
        return Some((value, i + digits));
    }
    let unit = |k: usize| s.get(k).copied().and_then(numeral);
    let ten = |k: usize| matches!(s.get(k), Some('十' | '拾'));
    let mut at = i;
    let tens = match s.get(i)? {
        '廿' => 2,
        '卅' => 3,
        '正' if s.get(i + 1) == Some(&'月') => return Some((1, i + 1)),
        _ if ten(i) => 1,
        // "零贰": a cheque writes the empty ten.
        '零' => 0,
        _ if ten(i + 1) => {
            at += 1;
            unit(i)?
        }
        _ => return unit(i).map(|value| (value, i + 1)),
    };
    at += 1;
    Some(unit(at).map_or((tens * 10, at), |value| (tens * 10 + value, at + 1)))
}

/// A date with 年 and 月 at `i`: "2026年12月24日", "2026 年 12 月", "二〇二六年十二月二十四日", "12月24日".
pub(super) fn date(s: &[char], i: usize) -> Option<usize> {
    let part = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || numeral(*c).is_some() || matches!(c, '十' | '拾'));
    if part(before(s, i, 1)) {
        return None;
    }
    let gap = |k: usize| past(s, k, &[' ']);
    let is = |k: usize, c: char| s.get(k) == Some(&c);
    let run = s.iter().skip(i).take(5);
    let year = run.clone().take_while(|c| c.is_ascii_digit()).count().max(run.take_while(|c| numeral(**c).is_some()).count());
    let year = if matches!(year, 2 | 4) && is(gap(i + year), '年') { Some(gap(gap(i + year) + 1)) } else { None };
    let (month, end) = count(s, year.unwrap_or(i))?;
    let end = gap(end);
    if !(1..=12).contains(&month) || !is(end, '月') {
        return None;
    }
    let end = end + 1;
    // Its day, which a date without a year needs, with the sign after it.
    let day = count(s, gap(end)).filter(|(day, _)| (1..=31).contains(day));
    let signed = day.map(|(_, at)| gap(at)).filter(|at| matches!(s.get(*at), Some('日' | '号' | '號'))).map(|at| at + 1);
    let bare = day.map(|(_, at)| at).filter(|at| year.is_some() && !part(s.get(*at)));
    signed.or(bare).or(year.map(|_| end)).map(|end| end - i)
}

/// The province codes that identity numbers start with, after a 9 for foreign permanent residents.
const PROVINCES: [u32; 35] =
    [11, 12, 13, 14, 15, 21, 22, 23, 31, 32, 33, 34, 35, 36, 37, 41, 42, 43, 44, 45, 46, 50, 51, 52, 53, 54, 61, 62, 63, 64, 65, 71, 81, 82, 83];

fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

/// Whether these are an identity number of 18 digits (GB 11643: the last a check digit, X for ten) or an old one of 15.
/// Both hold a date of birth.
fn is_identity(number: &[u32]) -> bool {
    let part = |from: usize, len: usize| number.iter().skip(from).take(len).fold(0, |n, d| n * 10 + d);
    if !PROVINCES.contains(&part(usize::from(part(0, 1) == 9), 2)) {
        return false;
    }
    if number.len() == 15 {
        return day_exists(1900 + part(6, 2), part(8, 2), part(10, 2));
    }
    // Weighted by the powers of 2 modulo 11, the check digit included, the sum is 1.
    let sum = number.iter().rev().fold((0, 1), |(sum, weight), d| ((sum + d * weight) % 11, weight * 2 % 11)).0;
    (1800..2100).contains(&part(6, 4)) && day_exists(part(6, 4), part(10, 2), part(12, 2)) && sum == 1
}

/// An identity number at `i`, perhaps with spaces or hyphens in it, as a form with a box for each digit gives it.
pub(super) fn identity(s: &[char], i: usize) -> Option<usize> {
    if !starts(s, i) {
        return None;
    }
    let (mut number, mut at, mut parted) = (Vec::with_capacity(18), i, 0);
    while number.len() < 18 {
        match s.get(at)? {
            c if c.is_ascii_digit() => number.push(c.to_digit(10)?),
            'X' | 'x' if number.len() == 17 => number.push(10),
            ' ' | '-' if !number.is_empty() && digit(before(s, at, 1)) => parted += 1,
            _ => return None,
        }
        at += 1;
        // An old number ends where no digit follows.
        let old = number.len() == 15 && parted <= 2 && digit(before(s, at, 1));
        let goes_on = parted > 0 && matches!(s.get(at), Some(' ' | '-')) && digit(s.get(at + 1));
        if old && ends(s, at) && !goes_on && is_identity(&number) {
            return Some(at - i);
        }
    }
    (ends(s, at) && is_identity(&number)).then_some(at - i)
}

#[cfg(test)]
mod tests;
