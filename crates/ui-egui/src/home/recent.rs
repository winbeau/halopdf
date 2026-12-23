//! The recent files as data: how long they are kept, what clearing leaves, how they are ordered and filtered, and
//! how their times and folders are written.

use std::cmp::Ordering;
use std::path::Path;

use craft::i18n::{Collator, DateTime, TimeZone};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::RecentFile;

/// The order of the recent files and favourites. Saved as `"opened"` or `"name"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecentSort {
    /// Most recently opened first. Settings of an earlier release could also say `"created"`.
    #[default]
    #[serde(alias = "created")]
    Opened,
    /// By file name, runs of digits by value.
    Name,
}

/// Seconds since 1970 now.
pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Listed as a favourite only: marked in a pinned folder, never opened.
pub(crate) fn never_opened(file: &RecentFile) -> bool {
    file.opened.is_none() && file.pages == 0
}

/// Keeps the favourites and the first `limit` of the other files, in their order.
pub(crate) fn trim(files: &mut Vec<RecentFile>, limit: usize) {
    let mut others = 0;
    files.retain(|file| {
        if file.favorite {
            return true;
        }
        others += 1;
        others <= limit
    });
}

/// Puts `file` at the head of the list as just opened, keeping the favourite mark it had.
pub(crate) fn remember(files: &mut Vec<RecentFile>, mut file: RecentFile, limit: usize) {
    file.favorite |= files.iter().any(|f| f.path == file.path && f.favorite);
    files.retain(|f| f.path != file.path);
    files.insert(0, file);
    trim(files, limit);
}

/// What the list becomes when a cleared list is brought back: what was opened since the clear stays at the head, and
/// the entries of `before` follow in their order, each file once.
pub(crate) fn restore(files: &mut Vec<RecentFile>, before: Vec<RecentFile>, limit: usize) {
    let newer: Vec<RecentFile> = files.iter().filter(|f| !before.iter().any(|b| b.path == f.path)).cloned().collect();
    let kept: Vec<RecentFile> =
        before.into_iter().map(|b| files.iter().find(|f| f.path == b.path).cloned().unwrap_or(b)).collect();
    *files = newer.into_iter().chain(kept).collect();
    trim(files, limit);
}

/// The order of two entries under `sort`. A file whose time is unknown follows the dated ones, in list order.
pub(crate) fn compare(a: &RecentFile, b: &RecentFile, sort: RecentSort, collator: &Collator) -> Ordering {
    match sort {
        RecentSort::Opened => match (a.opened, b.opened) {
            (Some(a), Some(b)) => b.cmp(&a),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
        RecentSort::Name => collator.compare(&a.name, &b.name).then_with(|| a.path.cmp(&b.path)),
    }
}

/// Whether the file of `name` in `folder` is found by what was typed: every word of it, in the name or the folder,
/// whatever the case.
pub(crate) fn matches(filter: &str, name: &str, folder: &str) -> bool {
    let haystack = format!("{name}\n{folder}").to_lowercase();
    filter.to_lowercase().split_whitespace().all(|word| haystack.contains(word))
}

/// The folder `path` is in, with the user's own folder written `~`.
pub(crate) fn folder_shown(path: &str, home: Option<&Path>) -> String {
    let Some(parent) = Path::new(path).parent() else { return String::new() };
    match home.and_then(|home| parent.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => parent.display().to_string(),
    }
}

/// The user's own folder.
pub(crate) fn user_home() -> Option<std::path::PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|home| !home.is_empty()).map(Into::into)
}

/// Seconds from `now` within which an opening reads "Just now", either way (a clock can be set back a little).
const JUST_NOW: i64 = 60;

/// When a file was opened, as Word says it: "Just now", "Today 14:05", "Yesterday", the weekday within a week, the
/// month and day within the year, else the whole date.
pub fn when_text(opened: i64, now: i64, zone: TimeZone) -> String {
    if now.saturating_sub(opened).saturating_abs() < JUST_NOW {
        return tl!("Just now").to_owned();
    }
    let (then, now) = (DateTime::from_unix(opened, zone), DateTime::from_unix(now, zone));
    let days = now.date.days().saturating_sub(then.date.days());
    match days {
        0 => {
            let time = format!("{:02}:{:02}", then.hour, then.minute);
            crate::i18n::fmt(tl!("Today {time}"), &[("time", &time)])
        }
        1 => tl!("Yesterday").to_owned(),
        2..=6 => weekday(then.date.weekday()).to_owned(),
        _ => {
            let (month, number, day, year) =
                (month(then.date.month), then.date.month.to_string(), then.date.day.to_string(), then.date.year.to_string());
            let values = [("mon", month), ("m", number.as_str()), ("day", day.as_str()), ("year", year.as_str())];
            if then.date.year == now.date.year {
                crate::i18n::fmt(tl!("{mon} {day}"), &values)
            } else {
                crate::i18n::fmt(tl!("{mon} {day}, {year}"), &values)
            }
        }
    }
}

fn weekday(day: craft::i18n::Weekday) -> &'static str {
    use craft::i18n::Weekday;
    match day {
        Weekday::Monday => tl!("Monday"),
        Weekday::Tuesday => tl!("Tuesday"),
        Weekday::Wednesday => tl!("Wednesday"),
        Weekday::Thursday => tl!("Thursday"),
        Weekday::Friday => tl!("Friday"),
        Weekday::Saturday => tl!("Saturday"),
        Weekday::Sunday => tl!("Sunday"),
    }
}

fn month(month: u8) -> &'static str {
    match month {
        1 => tl!("Jan"),
        2 => tl!("Feb"),
        3 => tl!("Mar"),
        4 => tl!("Apr"),
        5 => tl!("May"),
        6 => tl!("Jun"),
        7 => tl!("Jul"),
        8 => tl!("Aug"),
        9 => tl!("Sep"),
        10 => tl!("Oct"),
        11 => tl!("Nov"),
        _ => tl!("Dec"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, opened: Option<i64>, favorite: bool) -> RecentFile {
        RecentFile { name: name.into(), path: format!("/docs/{name}"), opened, favorite, ..RecentFile::default() }
    }

    fn names(files: &[RecentFile]) -> Vec<&str> {
        files.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn times_are_written_from_a_given_now() {
        // Thursday 2026-12-03 14:05 UTC.
        let now = 1_796_306_700;
        let day = 86_400;
        let at = |ago: i64| when_text(now - ago, now, TimeZone::Utc);
        assert_eq!(at(0), "Just now");
        assert_eq!(at(59), "Just now");
        assert_eq!(at(-30), "Just now", "a clock set back a little");
        assert_eq!(at(60), "Today 14:04");
        assert_eq!(at(14 * 3600), "Today 00:05");
        assert_eq!(at(day), "Yesterday");
        assert_eq!(at(2 * day), "Tuesday");
        assert_eq!(at(6 * day), "Friday");
        assert_eq!(at(7 * day), "Nov 26");
        assert_eq!(at(365 * day), "Dec 3, 2025");
        assert_eq!(at(-2 * day), "Dec 5", "a time ahead of the clock is written as its date");
    }

    #[test]
    fn favourites_are_kept_past_the_limit_and_opening_keeps_the_mark() {
        let mut files = vec![file("a", None, false), file("b", None, true), file("c", None, false), file("d", None, true)];
        trim(&mut files, 1);
        assert_eq!(names(&files), ["a", "b", "d"]);
        remember(&mut files, file("d", Some(5), false), 1);
        assert_eq!(names(&files), ["d", "a", "b"]);
        assert!(files.iter().any(|f| f.name == "d" && f.favorite && f.opened == Some(5)));
        remember(&mut files, file("e", Some(6), false), 0);
        assert_eq!(names(&files), ["d", "b"], "at zero only favourites are kept");
    }

    #[test]
    fn a_restored_list_keeps_what_was_opened_since_at_its_head() {
        let before = vec![file("a", Some(3), false), file("b", Some(2), true), file("c", Some(1), false)];
        let mut files = vec![file("new", Some(9), false), file("b", Some(2), true)];
        restore(&mut files, before, 10);
        assert_eq!(names(&files), ["new", "a", "b", "c"]);
    }

    #[test]
    fn sorting_by_time_puts_unknown_times_last_and_by_name_reads_numbers() {
        let collator = Collator::new("en");
        let mut files = vec![file("10.pdf", None, false), file("9.pdf", Some(1), false), file("b.pdf", Some(2), false)];
        files.sort_by(|a, b| compare(a, b, RecentSort::Opened, &collator));
        assert_eq!(names(&files), ["b.pdf", "9.pdf", "10.pdf"]);
        files.sort_by(|a, b| compare(a, b, RecentSort::Name, &collator));
        assert_eq!(names(&files), ["9.pdf", "10.pdf", "b.pdf"]);
    }

    #[test]
    fn every_typed_word_must_be_found_in_the_name_or_the_folder() {
        assert!(matches("", "a.pdf", "~/x"));
        assert!(matches("REPORT work", "Report 3.pdf", "~/Work"));
        assert!(!matches("report home", "Report 3.pdf", "~/Work"));
    }

    #[cfg(unix)]
    #[test]
    fn the_users_folder_is_written_as_a_tilde() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(folder_shown("/Users/me/Documents/a.pdf", home), "~/Documents");
        assert_eq!(folder_shown("/Users/me/a.pdf", home), "~");
        assert_eq!(folder_shown("/Users/meg/a.pdf", home), "/Users/meg");
        assert_eq!(folder_shown("a.pdf", home), "");
    }
}
