//! Words that a row has no room for go on in the next one, as in a word processor, and the letters stay as they are: the page
//! is compared with the same paragraph printed with its rows broken where they are to be.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, text_blocks, text_lines};

use crate::letters_stay::{Page, Print, ROWS, SIZE, TURNED, UPRIGHT, WRITERS, Writer, advance, differ, edited};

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

/// TeX has all paragraphs of a column in one text object. Those after the changed one are placed anew, which may change the last
/// digits of where they are, and they are still no part of its draft.
#[test]
fn paragraphs_after_it_in_its_text_object_are_no_part_of_a_draft() {
    let content = "BT /F1 9.96264 Tf 72.1371234567 700.2912345678 Td [(The)-333(committee)-287(met)-301(on)-333(Monday)-333(and)-333(read)-333(the)]TJ\n\
        0 -11.9551681234 Td [(yearly)-333(report)-333(of)-333(its)-333(members.)]TJ\n\
        14.9439612345 -17.9327512345 Td [(In)-333(the)-333(next)-333(paragraph)-333(nothing)-333(is)-333(changed)]TJ\n\
        -14.9439612345 -11.9551681234 Td [(and)-333(it)-333(stays)-333(where)-333(it)-333(is.)]TJ ET\n";
    let chars = "The committee met on Monday and read the yearly report of its members. In next paragraph nothing is changed stays where Tues ";
    let bytes = Page::new(Writer::Latex).with_content(content, chars);
    let doc = Document::open(Arc::new(bytes)).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    let at = blocks.iter().position(|b| b.editor_text.starts_with("The committee")).unwrap();
    let next = blocks.iter().find(|b| b.editor_text.starts_with("In the next")).unwrap();
    for (from, to) in [("Monday", "Tuesday"), ("committee met", "committee has met"), ("members", "many members")] {
        let draft = blocks[at].editor_text.replacen(from, to, 1);
        let layout = halopdf_edit::text::text_edit_layout(&doc, 0, at, &draft, &BlockStyle::default()).unwrap();
        let rect = layout.draft_rect.unwrap();
        assert!(!layout.over_text && rect[1] > next.rect[3] - 3.0, "{to}: {layout:?}, next {:?}", next.rect);
        let rows = halopdf_edit::text::text_draft(&doc, 0, at, &draft, &BlockStyle::default()).unwrap().rows;
        assert_eq!(rows.len(), 2, "{to}: its own rows, each with its letters");
    }
}

/// macOS writes a character whose glyph would read as a radical in an operator of its own, in a sequence that says what it is.
/// Rows with such characters are changed like others: the letters stay, the last word goes on in the next row, and the sequence
/// of one that changes says what is there now.
#[test]
fn rows_whose_characters_are_said_beside_them_are_changed_in_place() {
    // Each glyph is as wide as the size, and "\u{2F06}" is a radical that looks like the character.
    let chars = "\u{672C}\u{62A5}\u{544A}\u{6C47}\u{603B}\u{2F06}\u{5E74}\u{5EA6}\u{3002}";
    let code = |c: char| format!("{:02X}", 1 + chars.chars().position(|own| own == c).unwrap());
    let shown = |x: f64, y: f64, text: &str| {
        let mut out = String::new();
        let mut pen = x;
        for part in text.split_inclusive('\u{4E8C}').flat_map(|part| part.strip_suffix('\u{4E8C}').map_or(vec![part], |rest| vec![rest, "\u{4E8C}"]))
        {
            let said = part == "\u{4E8C}";
            let codes: String = part.chars().map(|c| code(if said { '\u{2F06}' } else { c })).collect();
            let show = format!("BT /F1 10 Tf {pen} {y} Td <{codes}> Tj ET");
            out += &if said { format!("/Span << /ActualText <FEFF4E8C> >> BDC {show} EMC\n") } else { format!("{show}\n") };
            pen += 10.0 * part.chars().count() as f64;
        }
        out
    };
    let rows = |rows: &[&str]| rows.iter().enumerate().map(|(i, row)| shown(60.0, 700.0 - 14.0 * i as f64, row)).collect::<String>();
    let full = "\u{672C}\u{62A5}\u{544A}\u{6C47}\u{603B}\u{4E8C}\u{5E74}\u{5EA6}";
    let was = [full, full, "\u{4E8C}\u{62A5}\u{544A}\u{3002}"];
    let is = [
        "\u{672C}\u{672C}\u{62A5}\u{544A}\u{6C47}\u{603B}\u{4E8C}\u{5E74}",
        "\u{5EA6}\u{672C}\u{62A5}\u{544A}\u{6C47}\u{603B}\u{4E8C}\u{5E74}",
        "\u{5EA6}\u{4E8C}\u{62A5}\u{544A}\u{3002}",
    ];
    let mut doc = crate::title_edits::page(&rows(&was).replace("/F1", "/T0"), &[("AAAAAA+HalopdfTstSong", chars)]);
    let block = text_blocks(&doc, 0).unwrap()[0].clone();
    assert_eq!(block.editor_text, was.join("\n"));
    halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&format!("\u{672C}{}", block.editor_text)), &BlockStyle::default()).unwrap();
    let after = text_blocks(&doc, 0).unwrap();
    assert_eq!(after[0].editor_text, is.join("\n"), "the last character of a row goes on in the next");
    let printed = crate::title_edits::page(&rows(&is).replace("/F1", "/T0"), &[("AAAAAA+HalopdfTstSong", chars)]);
    let places = |doc: &Document| {
        text_lines(doc, 0).unwrap().iter().flat_map(|l| l.ink.clone()).fold(Vec::new(), |mut out: Vec<[f64; 4]>, ink| {
            match out.last_mut().filter(|last| (last[2] - ink[0]).abs() < 0.01 && (last[1] - ink[1]).abs() < 0.01) {
                Some(last) => last[2] = ink[2],
                None => out.push(ink),
            }
            out
        })
    };
    assert_eq!(places(&doc), places(&printed), "as if it had been printed so");
    // One that is said beside it goes, and nothing says any more that it is there.
    let draft = after[0].editor_text.replacen('\u{4E8C}', "", 1);
    halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(text_blocks(&doc, 0).unwrap()[0].editor_text.replace('\n', ""), draft.replace('\n', ""));

    // Pieces a little apart, as beside Latin letters, still are after a change behind them.
    let apart = rows(&was).replace(" 700 Td", " 700 Td 1.5 0 Td").replace("1.5 0 Td <06>", "0.7 0 Td <06>");
    let page = || crate::title_edits::page(&apart.replace("/F1", "/T0"), &[("AAAAAA+HalopdfTstSong", chars)]);
    let inks =
        |doc: &Document| -> Vec<[f64; 4]> { text_lines(doc, 0).unwrap().iter().filter(|l| l.rect[1] > 695.0).flat_map(|l| l.ink.clone()).collect() };
    let (before, mut doc) = (inks(&page()), page());
    let own = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
    let shorter = own.replacen("\u{5E74}\u{5EA6}\n", "\u{5E74}\n", 1);
    assert_ne!(own, shorter);
    halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&shorter), &BlockStyle::default()).unwrap();
    let after = inks(&doc);
    let kept =
        before.iter().take(before.len() - 1).filter(|ink| !after.iter().any(|now| now.iter().zip(*ink).all(|(a, b)| (a - b).abs() < 0.01))).count();
    assert_eq!(kept, 0, "{before:?} {after:?}");
}

/// Browsers show a row in one text object, where each operator goes on from the one before. Characters that are said beside them stand
/// in it like others after a change before them, and the rows below, which only move down, as well.
#[test]
fn characters_said_within_a_row_stay_in_it() {
    let chars = "\u{672C}\u{62A5}\u{544A}\u{6C47}\u{603B}\u{2F06}\u{5E74}\u{5EA6}\u{3002}";
    let row = |y: f64, text: &str| {
        let shown = |c: char| {
            let code = 1 + chars.chars().position(|own| own == if c == '\u{4E8C}' { '\u{2F06}' } else { c }).unwrap();
            let show = format!("<{code:02X}> Tj");
            if c == '\u{4E8C}' { format!("/Span << /ActualText <FEFF4E8C> >> BDC {show} EMC\n") } else { format!("{show}\n") }
        };
        format!("BT /T0 10 Tf 60 {y} Td {} ET\n", text.chars().map(shown).collect::<String>())
    };
    let page = |rows: &[&str]| {
        let content: String = rows.iter().enumerate().map(|(i, text)| row(700.0 - 14.0 * i as f64, text)).collect();
        crate::title_edits::page(&content, &[("AAAAAA+HalopdfTstSong", chars)])
    };
    let full = "\u{672C}\u{62A5}\u{4E8C}\u{6C47}\u{603B}\u{4E8C}\u{5E74}\u{5EA6}";
    let (own, last) = ([full, full, full, "\u{4E8C}\u{62A5}\u{544A}\u{3002}"], "\u{4E8C}\u{62A5}\u{544A}\u{3002}");
    let inks = |doc: &Document| -> Vec<[i64; 2]> {
        text_lines(doc, 0).unwrap().iter().map(|l| [l.rect[0], l.rect[2]].map(|x| (x * 100.0).round() as i64)).collect()
    };
    for (at, new) in [(0, "\u{672C}"), (8, "\u{5E74}\u{4E8C}")] {
        let mut doc = page(&own);
        let mut draft: Vec<char> = text_blocks(&doc, 0).unwrap()[0].editor_text.chars().collect();
        assert_eq!(draft.iter().collect::<String>(), own.join("\n"));
        draft.splice(at..at, new.chars());
        let draft: String = draft.into_iter().collect();
        halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
        let blocks = text_blocks(&doc, 0).unwrap();
        assert_eq!(blocks.len(), 1, "{new}: {:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>());
        assert_eq!(blocks[0].editor_text.replace('\n', ""), draft.replace('\n', ""), "{new}");
        let rows: Vec<&str> = blocks[0].editor_text.split('\n').collect();
        assert!(rows.last().unwrap().ends_with(last.trim_start_matches('\u{4E8C}')), "{rows:?}");
        // Every row spans what its letters take, and no more.
        let wide = |doc: &Document| inks(doc).iter().map(|x| x[1] - x[0]).sum::<i64>();
        assert_eq!(wide(&doc), wide(&page(&rows)), "{new}: {rows:?}");
    }
}

/// The operators of a row whose last character is said beside it stay when a row is put in below it.
#[test]
fn a_row_goes_below_one_that_ends_in_a_said_character() {
    let content = "BT /T0 10 Tf 60 700 Td [<01> 20 <02> -35 <03>] TJ /Span << /ActualText <FEFF4E8C> >> BDC <04> Tj EMC ET";
    let mut doc = crate::title_edits::page(content, &[("AAAAAA+HalopdfTstSong", "\u{672C}\u{62A5}\u{544A}\u{2F06}")]);
    let own = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
    assert_eq!(own, "\u{672C}\u{62A5}\u{544A}\u{4E8C}");
    let draft = format!("{own}\n\u{672C}\u{62A5}");
    halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(text_blocks(&doc, 0).unwrap().iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), [draft.as_str()]);
    let ops = super::lines_along_text::content(&doc);
    assert!(
        ops.iter().any(|op| op.contains("20 <02> -35") || op.contains("20 (") && op.contains("-35 (")),
        "its letters are set as they were: {ops:?}"
    );
}

/// A row typed below a paragraph leaves all rows above it as they were, with their kerning and their gaps, and what comes after
/// it in the page where it is.
#[test]
fn a_row_put_in_below_leaves_the_rows_above_as_they_are() {
    for writer in WRITERS {
        let rows = [ROWS[0], ROWS[1], "to its end."];
        let bytes = Page::new(writer).show(&rows);
        let mut doc = Document::open(Arc::new(bytes.clone())).unwrap();
        let block = text_blocks(&doc, 0).unwrap()[0].clone();
        halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(&format!("{}\nand more.", block.editor_text)), &BlockStyle::default()).unwrap();
        let saved = halopdf_cos::write_full(&doc, &halopdf_cos::SaveOptions::default()).unwrap();
        let text =
            text_blocks(&Document::open(Arc::new(saved.clone())).unwrap(), 0).unwrap().iter().map(|b| b.editor_text.clone()).collect::<Vec<_>>();
        assert_eq!(text, [format!("{}\nand more.", block.editor_text)], "{writer:?}");
        let (was, is) = (Print::of(bytes), Print::of(saved));
        for row in 0..rows.len() {
            let whole = (0.0, 600.0, row as f64);
            assert_eq!(differ(&was.part(whole, UPRIGHT), &is.part(whole, UPRIGHT), 0), 0, "{writer:?}: pixels of row {row}");
        }
    }
}

/// macOS sets a list with tabs: a space whose sequence says that it is one. A row put in below a row of the list leaves its tabs
/// as they are, and the row can be parted, which was refused for a character the font has no glyph for.
#[test]
fn a_list_set_with_tabs_can_get_a_row() {
    let show = |x: f64, codes: &str| format!("BT /T0 12 Tf {x} 700 Td <{codes}> Tj ET");
    let tab = |x: f64| format!("/Span << /ActualText (\\011) >> BDC {} EMC", show(x, "01"));
    let content = [tab(60.0), show(72.0, "02"), tab(84.0), show(102.0, "03040506")].join("\n");
    let list = || crate::title_edits::page(&content, &[("AAAAAA+HalopdfTstSong", " \u{2022}\u{5B8C}\u{5584}\u{6807}\u{8BC6}")]);
    let own = text_blocks(&list(), 0).unwrap()[0].editor_text.clone();
    assert!(own.contains('\t') && own.ends_with("\u{5B8C}\u{5584}\u{6807}\u{8BC6}"), "{own:?}");
    let rows = |draft: &str| -> Vec<String> {
        let mut doc = list();
        halopdf_edit::rewrite_block(&mut doc, 0, 0, Some(draft), &BlockStyle::default()).unwrap();
        text_blocks(&doc, 0).unwrap().iter().flat_map(|b| b.editor_text.split('\n').map(str::to_owned).collect::<Vec<_>>()).collect()
    };
    assert_eq!(rows(&format!("{own}\n\u{5B8C}\u{5584}")), [own.clone(), "\u{5B8C}\u{5584}".to_owned()]);
    let parted = rows(&own.replace('\u{6807}', "\n\u{6807}"));
    assert_eq!(parted.len(), 2, "{parted:?}");
    assert!(parted[0].contains('\u{2022}') && parted[0].ends_with("\u{5B8C}\u{5584}") && parted[1] == "\u{6807}\u{8BC6}", "{parted:?}");
}
