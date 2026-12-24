//! Words that a row has no room for go on in the next one, as in a word processor, and the letters stay as they are: the page
//! is compared with the same paragraph printed with its rows broken where they are to be.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{text_blocks, text_lines};

use crate::letters_stay::{Page, Print, ROWS, SIZE, TURNED, UPRIGHT, WRITERS, advance, differ, edited};

/// The words that aren't within `most` points of where the other page has them, along the baseline and across: where each is.
fn apart(is: &[u8], wanted: &[u8], most: f64) -> Vec<([f64; 2], [f64; 2])> {
    let places = |bytes: &[u8]| -> Vec<[f64; 2]> {
        let lines = text_lines(&Document::open(Arc::new(bytes.to_vec())).unwrap(), 0).unwrap();
        let mut out: Vec<[f64; 4]> = Vec::new();
        for ink in lines.iter().flat_map(|l| &l.ink) {
            match out.last_mut() {
                // The two parts of a word that was parted.
                Some(last) if (last[1] - ink[1]).abs() < 0.1 && (last[2] - ink[0]).abs() < 1.0 => last[2] = ink[2],
                _ => out.push(*ink),
            }
        }
        out.into_iter().map(|ink| [ink[0], ink[1]]).collect()
    };
    let (is, wanted) = (places(is), places(wanted));
    assert_eq!(is.len(), wanted.len(), "{is:?} {wanted:?}");
    is.into_iter().zip(wanted).filter(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > most).collect()
}

/// Changes `old` to `new` in the paragraph `rows` and compares with one printed as `wanted`.
fn becomes(rows: &[&str], old: &str, new: &str, wanted: &[&str]) {
    let chars = [rows.concat(), new.to_owned()].concat();
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            let page = Page { turned, chars: &chars, ..Page::new(writer) };
            let (saved, told, text) = edited(page.show(rows), old, new);
            let case = format!("{writer:?} {turned}: {old:?} to {new:?}");
            let blocks = text_blocks(&Document::open(Arc::new(saved.clone())).unwrap(), 0).unwrap();
            let broken: Vec<&str> = blocks.iter().flat_map(|b| b.editor_text.split('\n')).map(str::trim).collect();
            assert_eq!((told, broken.as_slice()), (None, wanted), "{case}: {text:?}");
            if turned == UPRIGHT {
                let far = apart(&saved, &page.show(wanted), 0.05);
                assert!(far.is_empty(), "{case}: {far:?}");
            }
            let (is, printed) = (Print::of(saved), Print::of(page.show(wanted)));
            for row in 0..wanted.len().max(rows.len()) + 1 {
                let part = (0.0, 590.0, row as f64);
                // The renderer rounds a letter that moved by parts of a pixel a little differently.
                let far = differ(&is.part(part, turned), &printed.part(part, turned), 90);
                assert!(far < 40, "{case}: {far} pixels of row {row}");
            }
        }
    }
}

#[test]
fn a_row_without_room_gives_its_last_words_to_the_next_one() {
    // The next one has room for it: nothing below moves.
    let rows = [ROWS[0], ROWS[1], "and Wyatt, asked for it."];
    becomes(&rows, "its members", "its many members", &[ROWS[0], "the yearly report. Two of its many members,", "Tara and Wyatt, asked for it."]);
    // It has none itself, nor has the last one.
    becomes(
        &ROWS,
        "will read",
        "will soon read",
        &["The committee met on Monday and will", "soon read the yearly report. Two of its", "members, Tara and Wyatt, had asked for", "more time."],
    );
    // As much as several rows.
    becomes(
        &ROWS,
        "Monday",
        "Monday and again in the middle of the month",
        &[
            "The committee met on Monday and again in",
            "the middle of the month and will read the",
            "yearly report. Two of its members, Tara and",
            "Wyatt, had asked for more time.",
        ],
    );
    // Only the last row has no room.
    becomes(&ROWS, "more time.", "more time to read all of it.", &[ROWS[0], ROWS[1], "and Wyatt, had asked for more time to read", "all of it."]);
}

#[test]
fn a_row_that_got_much_shorter_takes_words_of_the_next_ones() {
    becomes(
        &ROWS,
        " met on Monday",
        "",
        &["The committee and will read the yearly", "report. Two of its members, Tara and Wyatt,", "had asked for more time."],
    );
    // All of a row fits in the ones above.
    becomes(
        &ROWS,
        " met on Monday and will read",
        "",
        &["The committee the yearly report. Two of its", "members, Tara and Wyatt, had asked for", "more time."],
    );
    // A little shorter, it stays by itself.
    becomes(&ROWS, "Monday", "Sunday", &["The committee met on Sunday and will read", ROWS[1], ROWS[2]]);
}

/// A hyphen that only parted a word at the end of a row goes when the word is whole again, and one of the word stays.
#[test]
fn a_word_parted_at_the_end_of_a_row_is_joined() {
    let rows = ["The committee met again and read the re-", "port of its well-known members, those of", "last year as well."];
    becomes(
        &rows,
        "again",
        "once more",
        &["The committee met once more and read", "the report of its well-known members,", "those of last year as well."],
    );
    let rows = ["The well-known committee met and the well-", "known members of it, those of the last year,", "read it as well."];
    becomes(
        &rows,
        "committee met",
        "committee met on Sunday",
        &["The well-known committee met on Sunday", "and the well-known members of it, those of", "the last year, read it as well."],
    );
}

/// Rows of a justified paragraph that change are stretched to its edge again, but for the last one.
#[test]
fn rows_of_a_justified_paragraph_reach_its_edge_again() {
    let edge = advance(ROWS[1], 0.0) + 15.0;
    let spread = |row: &str| (edge - advance(row, 0.0)) / row.matches(' ').count() as f64 / SIZE * 1000.0;
    let wanted =
        ["The committee met on Monday and will", "soon read the yearly report. Two of its", "members, Tara and Wyatt, had asked for", "more time."];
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
        assert_eq!(rows, wanted, "{writer:?}");
        let printed = Page { spread: [spread(wanted[0]), spread(wanted[1]), spread(wanted[2])], ..page }.show(&wanted);
        let far = apart(&saved, &printed, 0.6);
        assert!(far.is_empty(), "{writer:?}: {far:?}");
    }
}

/// Each row of a centred title stays over the middle of it, and the words go on from one to the next there too.
#[test]
fn rows_of_a_centred_title_share_their_words_around_its_middle() {
    let (rows, wanted) = (
        ["The committee met on Monday and read the", "yearly report of its members"],
        ["The whole committee met on Monday and", "read the yearly report of its members"],
    );
    let chars = [rows.concat(), "whole".to_owned()].concat();
    for writer in WRITERS {
        let left = |row: &str| 300.0 - 0.5 * advance(row, 0.0);
        let bytes = Page { chars: &chars, ..Page::new(writer) }.show_at(&rows, &rows.map(left));
        let (saved, told, text) = edited(bytes, "The committee", "The whole committee");
        assert_eq!((told, text.as_str()), (None, wanted.join(" ").as_str()), "{writer:?}");
        let lines = text_lines(&Document::open(Arc::new(saved)).unwrap(), 0).unwrap();
        let is: Vec<(&str, f64)> = lines.iter().map(|l| (l.text.trim(), 0.5 * (l.ink[0][0] + l.ink.last().unwrap()[2]))).collect();
        assert_eq!(is.iter().map(|(text, _)| *text).collect::<Vec<_>>(), wanted, "{writer:?}");
        assert!(is.iter().all(|(_, middle)| (middle - 300.0).abs() < 0.3), "{writer:?}: {is:?}");
    }
}
