//! Words that a row has no room for go on in the next one, as in a word processor, and the letters stay as they are: the page
//! is compared with the same paragraph printed with its rows broken where they are to be.

use crate::letters_stay::{LEADING, Page, Print, ROWS, SIZE, TURNED, UPRIGHT, WRITERS, advance, apart, differ, edited};

/// Changes `old` to `new` in the paragraph `rows` and compares with one printed as `wanted`.
fn becomes(rows: &[&str], old: &str, new: &str, wanted: &[&str]) {
    let chars = [rows.concat(), new.to_owned()].concat();
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            let page = Page { turned, chars: &chars, ..Page::new(writer) };
            let (saved, told, text) = edited(page.show(rows), old, new);
            let case = format!("{writer:?} {turned}: {old:?} to {new:?}");
            assert_eq!((told, text.as_str()), (None, wanted.join(" ").as_str()), "{case}");
            let (is, printed) = (Print::of(saved), Print::of(page.show(wanted)));
            for row in 0..wanted.len().max(rows.len()) + 1 {
                let part = (0.0, 590.0, row as f64);
                // The renderer rounds a letter that moved by parts of a pixel a little differently.
                assert_eq!(differ(&is.part(part, turned), &printed.part(part, turned), 90), 0, "{case}: row {row}");
            }
        }
    }
}

#[test]
fn a_row_without_room_gives_its_last_words_to_the_next_one() {
    // The next one has room for them: nothing below moves.
    becomes(&ROWS, "will read", "will soon read", &["The committee met on Monday and will soon", "read the yearly report. Two of its members,", "Tara and Wyatt, had asked for more time."]);
    // As much as several rows.
    becomes(
        &ROWS,
        "Monday",
        "Monday, on Tuesday and also on Wednesday,",
        &[
            "The committee met on Monday, on Tuesday",
            "and also on Wednesday, and will read the",
            "yearly report. Two of its members, Tara and",
            "Wyatt, had asked for more time.",
        ],
    );
    // Only the last row has no room.
    becomes(&ROWS, "more time.", "more time to read it.", &[ROWS[0], ROWS[1], "and Wyatt, had asked for more time to read", "it."]);
}

#[test]
fn a_row_that_got_much_shorter_takes_words_of_the_next_ones() {
    becomes(&ROWS, " met on Monday", "", &["The committee and will read the yearly", "report. Two of its members, Tara and Wyatt,", "had asked for more time."]);
    // All of a row fits in the ones above.
    becomes(&ROWS, " met on Monday and will read", "", &["The committee the yearly report. Two of its", "members, Tara and Wyatt, had asked for more", "time."]);
    // A little shorter, it stays by itself.
    becomes(&ROWS, "Monday", "Sunday", &["The committee met on Sunday and will read", ROWS[1], ROWS[2]]);
}

/// A hyphen that only parted a word at the end of a row goes when the word is whole again, and one of the word stays.
#[test]
fn a_word_parted_at_the_end_of_a_row_is_joined() {
    let rows = ["The committee met again and read the re-", "port of the well-known members, those of", "last year as well."];
    becomes(&rows, "again", "once more", &["The committee met once more and read the", "report of the well-known members, those of", "last year as well."]);
    let rows = ["The well-known committee met and the well-", "known members of it, those of last year,", "read it as well."];
    becomes(&rows, "committee met", "committee met on Sunday", &["The well-known committee met on Sunday", "and the well-known members of it, those of", "last year, read it as well."]);
}

/// Rows of a justified paragraph that change are stretched to its edge again, but for the last one.
#[test]
fn rows_of_a_justified_paragraph_reach_its_edge_again() {
    let edge = advance(ROWS[1], 0.0) + 15.0;
    let spread = |row: &str| (edge - advance(row, 0.0)) / row.matches(' ').count() as f64 / SIZE * 1000.0;
    let wanted = ["The committee met on Monday and will", "soon read the yearly report. Two of its", "members, Tara and Wyatt, had asked for", "more time."];
    let chars = [ROWS.concat(), "soon".to_owned()].concat();
    for writer in WRITERS {
        let page = Page { chars: &chars, spread: [spread(ROWS[0]), spread(ROWS[1]), 0.0], ..Page::new(writer) };
        let (saved, told, text) = edited(page.show(&ROWS), "will read", "will soon read");
        assert_eq!((told, text), (None, ROWS.join(" ").replace("will read", "will soon read")), "{writer:?}");
        let lines = halopdf_edit::text_lines(&halopdf_cos::Document::open(std::sync::Arc::new(saved.clone())).unwrap(), 0).unwrap();
        let rows: Vec<&str> = lines.iter().map(|l| l.text.trim()).collect();
        let ends: Vec<f64> = lines.iter().filter_map(|l| l.ink.last()).map(|ink| ink[2]).collect();
        println!("{writer:?}: {rows:?} {ends:?}");
        let (last, full) = ends.split_last().unwrap();
        assert!(full.iter().all(|end| (end - 60.0 - edge).abs() < 0.6) && *last < 60.0 + edge - SIZE, "{writer:?}: {rows:?} end at {ends:?}");
        let printed = Print::of(Page { spread: [spread(wanted[0]), spread(wanted[1]), spread(wanted[2])], ..page }.show(&wanted));
        if rows == wanted {
            let is = Print::of(saved);
            for row in 0..3 {
                let part = (0.0, 590.0, f64::from(row));
                assert!(apart(&is.part(part, UPRIGHT), &printed.part(part, UPRIGHT)) < 0.3, "{writer:?}: row {row}");
            }
        }
    }
    let _ = LEADING;
}
