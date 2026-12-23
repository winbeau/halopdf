//! Format painter and Clear formatting: letters take the format of others, on another page too, and none of them goes missing;
//! without a format of their own they look as the rest of the paragraph does; what has the format already is left alone.

use halopdf_cos::{Document, Object};
use halopdf_edit::{
    Align, BlockStyle, FontSource, FormatNote, LetterFonts, Place, RangeStyle, TextFormat, TextPaint, clear_format, clears, paint_text, paints,
    rewrite_block, text_blocks, text_lines, text_paint,
};
use halopdf_testkit::{Pdf, letters_lost};

use super::clipped_rows::{Cjk, Drawn, MAKERS, all_text, made, open, saved};
use super::letters_stay::{CHILD, Page, ROWS, TURNED, WRITERS, with_installed};

const TITLE: &str = "年度报告说明";
const OTHER_PAGE: &str = "两位委员决定在星期一看报告";

/// Two pages, each with a font of its own: a red title in a wide setting on the first, over a paragraph whose rows are
/// `rows`, by where they start and what they say, `step` apart; and one row on the second. The font of the title has only
/// the letters `title_letters`.
fn two_pages(title_letters: &str, rows: &[(f64, &str)], step: f64) -> Document {
    let (song, hei) = (Cjk::of(&all_text()), Cjk::of(title_letters));
    let mut first = format!("BT 0.8 0 0 rg /F2 18 Tf 1 Tc 90 Tz 100 700 Td <{}> Tj ET\n", hei.codes(TITLE));
    for (i, (x, row)) in rows.iter().enumerate() {
        first += &format!("BT 0 g 0 Tc 100 Tz /F1 14 Tf {x} {} Td <{}> Tj ET\n", 640.0 - step * i as f64, song.codes(row));
    }
    let second = format!("BT 0 g /F1 14 Tf 100 700 Td <{}> Tj ET", song.codes(OTHER_PAGE));
    let page = |contents: usize, fonts: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {contents} 0 R /Resources << /Font << {fonts} >> >> >>")
    };
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>")
        .obj(page(5, "/F1 7 0 R /F2 12 0 R"))
        .obj(page(6, "/F1 17 0 R"))
        .stream("", first)
        .stream("", second)
        .objs(song.objects(7, "ABCDEF+TestSong"))
        .objs(hei.objects(12, "GHIJKL+TestHei"))
        .objs(song.objects(17, "MNOPQR+TestKai"));
    open(pdf.build())
}

fn plain_rows() -> Vec<(f64, &'static str)> {
    super::clipped_rows::ROWS.iter().map(|row| (100.0, *row)).collect()
}

/// Which paragraph of `page` has `word`, its text, and where the word is in it.
fn find(doc: &Document, page: usize, word: &str) -> (usize, String, std::ops::Range<usize>) {
    let blocks = text_blocks(doc, page).unwrap();
    let found = blocks.iter().enumerate().find_map(|(i, b)| Some((i, b.editor_text.clone(), b.editor_text.find(word)?)));
    let (index, text, at) = found.unwrap_or_else(|| panic!("no {word:?} in {:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>()));
    (index, text, at..at + word.len())
}

/// The format of `word` on `page`, to give to others; that of its whole paragraph with `whole`.
fn take(doc: &Document, page: usize, word: &str, whole: bool) -> TextPaint {
    let (block, draft, range) = find(doc, page, word);
    let range = if whole { 0..draft.len() } else { range };
    text_paint(doc, Place { page, block, draft: &draft, range: &range }).unwrap()
}

/// Gives `word` on `page` the format `paint`, its whole paragraph with `whole`: the document after saving and opening, and
/// what was left out.
fn paint(doc: &Document, page: usize, word: &str, whole: bool, paint: &TextPaint) -> (Document, Vec<FormatNote>) {
    let mut doc = doc.clone();
    let (block, draft, range) = find(&doc, page, word);
    let range = if whole { 0..draft.len() } else { range };
    let place = Place { page, block, draft: &draft, range: &range };
    assert!(paints(&doc, place, paint).unwrap().0, "{word:?}: there is something to change");
    let done = paint_text(&mut doc, place, paint, &BlockStyle::default()).unwrap();
    assert!(done.changed);
    (open(saved(&doc)), done.notes)
}

fn clear(doc: &Document, word: &str, whole: bool) -> (Document, Vec<FormatNote>, bool) {
    let mut doc = doc.clone();
    let (block, draft, range) = find(&doc, 0, word);
    let range = if whole { 0..draft.len() } else { range };
    let place = Place { page: 0, block, draft: &draft, range: &range };
    let expected = clears(&doc, place).unwrap();
    let done = clear_format(&mut doc, place).unwrap();
    assert!(expected || !done.changed);
    (open(saved(&doc)), done.notes, done.changed)
}

fn format(doc: &Document, page: usize, word: &str) -> TextFormat {
    let (block, text, range) = find(doc, page, word);
    text_blocks(doc, page).unwrap()[block].format_of(&text_lines(doc, page).unwrap(), &text, range)
}

/// `format` as it is told, without the name of the page's resource.
fn told(format: TextFormat) -> (Option<String>, TextFormat) {
    (format.font.clone().map(|(_, name)| name), TextFormat { font: None, ..format })
}

fn all_text_of(doc: &Document, page: usize) -> String {
    text_blocks(doc, page).unwrap().iter().map(|b| b.editor_text.replace('\n', "")).collect()
}

/// How many pixels are plainly other than they were.
fn far(a: &Drawn, b: &Drawn) -> usize {
    a.pixels.iter().zip(&b.pixels).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40)).count()
}

/// The object a page's font resource of the name `base` is.
fn font_object(doc: &Document, page: usize, base: &str) -> Object {
    let page = doc.dict(&Object::Ref(halopdf_model::pages(doc)[page].obj)).unwrap();
    let fonts = doc.dict(doc.dict(page.get(b"Resources").unwrap()).unwrap().get(b"Font").unwrap()).unwrap();
    let named = |font: &Object| doc.dict(font).unwrap().name(b"BaseFont").is_some_and(|name| name.ends_with(base.as_bytes()));
    fonts.iter().find(|(_, font)| named(font)).unwrap_or_else(|| panic!("page has no {base}")).1.clone()
}

#[test]
fn letters_of_another_page_take_the_format_and_the_very_font() {
    let doc = two_pages(&all_text(), &plain_rows(), 20.0);
    let red = take(&doc, 0, "度报", false);
    assert_eq!(red.paragraph, None, "a part of a paragraph says nothing of the rest");
    let (is, notes) = paint(&doc, 1, "星期一", false, &red);
    assert_eq!(notes, []);
    let expected = told(format(&doc, 0, "度报"));
    assert_eq!(
        (expected.0.as_deref(), expected.1.size, expected.1.char_spacing, expected.1.scale),
        (Some("TestHei"), Some(18.0), Some(1.0), Some(90.0))
    );
    assert_eq!(told(format(&is, 1, "星期一")), expected);
    for word in ["决定在", "看报告"] {
        assert_eq!(told(format(&is, 1, word)), told(format(&doc, 1, word)), "{word}: beside them");
    }
    assert_eq!(all_text_of(&is, 1), OTHER_PAGE);
    // In the process the two pages name one object, so nothing of the font is there twice.
    let mut same = doc.clone();
    let (block, draft, range) = find(&same, 1, "星期一");
    paint_text(&mut same, Place { page: 1, block, draft: &draft, range: &range }, &red, &BlockStyle::default()).unwrap();
    assert_eq!(font_object(&same, 1, "TestHei"), font_object(&same, 0, "TestHei"));
    let (was, now) = (Drawn::of_page(saved(&doc), 1), Drawn::of_page(saved(&is), 1));
    now.save("painted-on-another-page");
    assert_eq!(letters_lost(&was.ink, &now.ink), "");
}

/// The font of the title has the title's letters only. The others come as they do when typed there, and all of them show.
#[test]
fn letters_the_font_has_no_glyph_for_show_all_the_same() {
    let doc = two_pages(TITLE, &plain_rows(), 20.0);
    let red = take(&doc, 0, TITLE, false);
    let (is, _) = paint(&doc, 1, OTHER_PAGE, false, &red);
    assert_eq!(all_text_of(&is, 1), OTHER_PAGE);
    let now = format(&is, 1, OTHER_PAGE);
    assert_eq!((now.size, now.color.map(|c| c.map(|v| (v * 10.0).round())), now.char_spacing), (Some(18.0), Some([8.0, 0.0, 0.0]), Some(1.0)));
    let drawn = Drawn::of_page(saved(&is), 1);
    drawn.save("painted-without-glyphs");
    for c in OTHER_PAGE.chars() {
        // A missing glyph has no ink, or a box's: these have a letter's.
        assert!(drawn.ink.get(&c).is_some_and(|all| all.iter().all(|ink| *ink > 0.0)), "{c} shows: {:?}", drawn.ink.get(&c));
    }
}

/// All of a paragraph gives its alignment and line spacing with its letters, to a paragraph that is painted as a whole.
#[test]
fn a_whole_paragraph_gives_its_alignment_and_line_spacing() {
    let widths = [(176.0, "委员会在星期一开会，读完了"), (190.0, "年度报告的全部内容。两"), (232.0, "位委员希望")];
    let source = two_pages(&all_text(), &widths, 28.0);
    let centred = take(&source, 0, "委员会", true);
    let set = centred.paragraph.unwrap();
    assert_eq!(set.align, Some(Align::Center));
    assert!((set.line_spacing.unwrap() - 2.0).abs() < 0.01, "{set:?}");
    assert_eq!(take(&source, 0, "委员会在", false).paragraph, None);

    let doc = two_pages(&all_text(), &plain_rows(), 20.0);
    let rows = |doc: &Document| {
        let block = text_blocks(doc, 0).unwrap().into_iter().find(|b| b.text.contains("委员会")).unwrap();
        let lines = text_lines(doc, 0).unwrap();
        let row = |row: &Vec<usize>| {
            let (left, right) = row.iter().map(|i| lines[*i].rect).fold((f64::MAX, f64::MIN), |(l, r), rect| (l.min(rect[0]), r.max(rect[2])));
            ((left + right) / 2.0, lines[row[0]].baseline()[1])
        };
        block.rows.iter().map(row).collect::<Vec<_>>()
    };
    let only_paragraph = TextPaint { paragraph: centred.paragraph, ..TextPaint::default() };
    let (is, notes) = paint(&doc, 0, "委员会", true, &only_paragraph);
    assert_eq!(notes, []);
    let now = rows(&is);
    assert!(now.windows(2).all(|r| (r[0].0 - r[1].0).abs() < 1.0 && (r[0].1 - r[1].1 - 28.0).abs() < 0.2), "{now:?}");
    let (was, drawn) = (Drawn::of(saved(&doc)), Drawn::of(saved(&is)));
    drawn.save("painted-paragraph");
    assert_eq!(letters_lost(&was.ink, &drawn.ink), "");
    // A part of the paragraph takes the letters' format only.
    let (block, draft, range) = find(&doc, 0, "星期一");
    assert!(!paints(&doc, Place { page: 0, block, draft: &draft, range: &range }, &only_paragraph).unwrap().0);
}

#[test]
fn what_has_the_format_already_is_not_touched() {
    let doc = two_pages(&all_text(), &plain_rows(), 20.0);
    let own = take(&doc, 0, "委员会", true);
    let (block, draft, _) = find(&doc, 0, "星期一");
    for range in [0..draft.len(), 3..12] {
        assert_eq!(paints(&doc, Place { page: 0, block, draft: &draft, range: &range }, &own).unwrap(), (false, vec![]));
        assert!(!clears(&doc, Place { page: 0, block, draft: &draft, range: &range }).unwrap(), "nor is there anything to clear");
    }
}

/// Chinese letters and the others each take the font that goes with their script.
#[test]
fn each_script_takes_its_own_font() {
    let song = Cjk::of("年度报告");
    let row = |y: i32, latin: &str, chinese: &str, size: i32| {
        format!(
            "BT /{chinese} {size} Tf 100 {y} Td <{}> Tj /{latin} {size} Tf (Word) Tj /{chinese} {size} Tf <{}> Tj ET\n",
            song.codes("年度"),
            song.codes("报告")
        )
    };
    let doc = open(
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /L1 5 0 R /L2 6 0 R /C1 7 0 R /C2 12 0 R >> >> >>")
            .stream("", row(700, "L1", "C1", 20) + &row(500, "L2", "C2", 14))
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>")
            .objs(song.objects(7, "ABCDEF+TestSong"))
            .objs(song.objects(12, "GHIJKL+TestHei"))
            .build(),
    );
    let fonts = |doc: &Document, block: usize| {
        let (blocks, lines) = (text_blocks(doc, 0).unwrap(), text_lines(doc, 0).unwrap());
        let of = |i: &usize| (lines[*i].text.trim().to_owned(), halopdf_edit::text::strip_subset_tag(&lines[*i].base_font).to_owned());
        blocks[block].lines.iter().map(of).collect::<Vec<_>>()
    };
    assert_eq!(fonts(&doc, 1).iter().map(|(_, font)| font.as_str()).collect::<Vec<_>>(), ["TestHei", "Courier", "TestHei"]);
    // Taken from the Chinese letters alone, the font of the others is that beside them.
    let block = &text_blocks(&doc, 0).unwrap()[0];
    let range = 0..block.editor_text.find("Word").unwrap();
    let taken = text_paint(&doc, Place { page: 0, block: 0, draft: &block.editor_text, range: &range }).unwrap();
    let text = text_blocks(&doc, 0).unwrap()[1].editor_text.clone();
    let mut is = doc.clone();
    paint_text(&mut is, Place { page: 0, block: 1, draft: &text, range: &(0..text.len()) }, &taken, &BlockStyle::default()).unwrap();
    let is = open(saved(&is));
    assert_eq!(fonts(&is, 1), fonts(&doc, 0));
}

/// A font file has letters of its own to give; those it hasn't got stay as they are.
#[test]
fn a_font_file_takes_the_letters_it_has() {
    static INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
    let song = Cjk::of("年度报告");
    let doc = open(
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /L1 5 0 R /C1 6 0 R >> >> >>")
            .stream(
                "",
                format!("BT /C1 20 Tf 100 700 Td <{}> Tj /L1 20 Tf (Word 2026) Tj /C1 20 Tf <{}> Tj ET", song.codes("年度"), song.codes("报告")),
            )
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
            .objs(song.objects(6, "ABCDEF+TestSong"))
            .build(),
    );
    let text = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
    let fonts = LetterFonts::all(FontSource::File(std::sync::Arc::new(INTER.to_vec())));
    let mut is = doc.clone();
    rewrite_block(
        &mut is,
        0,
        0,
        Some(&text),
        &BlockStyle { ranges: vec![RangeStyle { range: 0..text.len(), fonts, ..Default::default() }], ..Default::default() },
    )
    .unwrap();
    let is = open(saved(&is));
    assert_eq!(all_text_of(&is, 0), text);
    assert_eq!(format(&is, 0, "Word 2026").font.unwrap().1, "Inter-Regular");
    assert_eq!((format(&is, 0, "年度").font.unwrap().1, format(&is, 0, "报告").font.unwrap().1), ("TestSong".into(), "TestSong".into()));
    let (was, now) = (Drawn::of(saved(&doc)), Drawn::of(saved(&is)));
    assert!("年度报告Word".chars().all(|c| now.ink.contains_key(&c)), "{:?} {:?}", was.ink, now.ink);
}

/// A scale or a spacing for some letters of a row is the one they get, and it goes again.
#[test]
fn some_letters_take_the_scale_and_the_spacing_asked_for() {
    for maker in MAKERS {
        let doc = open(made(maker));
        let (block, text, range) = find(&doc, 0, "两位委员");
        let set = |doc: &Document, scale: Option<f64>, char_spacing: Option<f64>| {
            let mut is = doc.clone();
            let ranges = vec![RangeStyle { range: range.clone(), scale, char_spacing, ..Default::default() }];
            rewrite_block(&mut is, 0, block, Some(&text), &BlockStyle { ranges, ..Default::default() }).unwrap();
            let is = open(saved(&is));
            let now = format(&is, 0, "两位委员");
            (is, now.scale, now.char_spacing)
        };
        for scale in [80.0, 120.0, 180.0] {
            let (wide, is, _) = set(&doc, Some(scale), None);
            assert_eq!(is, Some(scale), "{maker:?}");
            assert_eq!(set(&wide, Some(100.0), None).1, Some(100.0), "{maker:?}, back from {scale}");
        }
        let (apart, scale, spacing) = set(&doc, None, Some(2.0));
        assert_eq!((scale, spacing), (Some(100.0), Some(2.0)), "{maker:?}");
        let (_, scale, spacing) = set(&apart, None, Some(0.0));
        assert_eq!((scale, spacing), (Some(100.0), Some(0.0)), "{maker:?}");
    }
}

/// Everything at once on a few letters, and off again: the page is as it was.
#[test]
fn letters_lose_all_of_their_format_and_the_page_is_as_it_was() {
    for maker in MAKERS {
        let doc = open(made(maker));
        let was = Drawn::of(saved(&doc));
        let (block, text, range) = find(&doc, 0, "两位委员");
        let loud = RangeStyle {
            range,
            bold: Some(true),
            italic: Some(true),
            size: Some(21.0),
            color: Some([0.0, 0.3, 0.8]),
            underline: Some(true),
            strike: Some(true),
            char_spacing: Some(2.0),
            scale: Some(120.0),
            ..Default::default()
        };
        let mut styled = doc.clone();
        rewrite_block(&mut styled, 0, block, Some(&text), &BlockStyle { ranges: vec![loud], ..Default::default() }).unwrap();
        let styled = open(saved(&styled));
        assert_eq!(format(&styled, 0, "两位委员").size, Some(21.0), "{maker:?}");
        for whole in [false, true] {
            let (back, notes, changed) = clear(&styled, "两位委员", whole);
            let case = format!("{maker:?}, whole: {whole}");
            assert!(changed && notes.is_empty(), "{case}: {notes:?}");
            assert_eq!(told(format(&back, 0, "两位委员")), told(format(&doc, 0, "两位委员")), "{case}");
            assert_eq!(all_text_of(&back, 0), all_text_of(&doc, 0), "{case}");
            let now = Drawn::of(saved(&back));
            now.save(&format!("cleared-{maker:?}-{whole}"));
            assert_eq!(far(&now, &was), 0, "{case}: the page is as it was");
        }
        // Outside the selection the format stays: letters of both sizes have none in common.
        let (half, _, _) = clear(&styled, "两位", false);
        assert_eq!((format(&half, 0, "两位").size, format(&half, 0, "两位委").size), (Some(14.0), None), "{maker:?}");
    }
}

/// A page whose paragraph is `parts`, each a text, its font and its size, in fonts of these names.
fn paragraph_of(fonts: &[&str], parts: &[(&str, usize, f64)]) -> Document {
    let song = Cjk::of(&all_text());
    let shown: String = parts.iter().map(|(text, font, size)| format!("/F{font} {size} Tf <{}> Tj ", song.codes(text))).collect();
    let resources: String = (0..fonts.len()).map(|i| format!("/F{} {} 0 R ", i + 1, 5 + 5 * i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << {resources} >> >> >>"))
        .stream("", format!("BT 100 700 Td {shown} ET"));
    for (i, name) in fonts.iter().enumerate() {
        pdf = pdf.objs(song.objects(5 + 5 * i, name));
    }
    open(pdf.build())
}

/// Letters in a bold font of the file lose it for the plain one of the family. Where there is none they stay in their own,
/// nothing is changed, and it says so.
#[test]
fn letters_in_a_bold_font_take_the_plain_one_of_the_family_or_stay() {
    let word = "两位委员";
    let doc = paragraph_of(&["ABCDEF+TestSong-SC-Regular", "GHIJKL+TestSong-SC-Bold"], &[("在星期一", 1, 14.0), (word, 2, 14.0)]);
    let (is, notes, _) = clear(&doc, word, false);
    let now = format(&is, 0, word);
    assert_eq!((now.font.unwrap().1.as_str(), now.bold, notes), ("TestSong-SC-Regular", Some(false), vec![]));

    let doc = paragraph_of(&["GHIJKL+TestHei-Bold"], &[("在星期一", 1, 14.0), (word, 1, 14.0)]);
    for whole in [false, true] {
        let (is, notes, changed) = clear(&doc, word, whole);
        assert_eq!((notes, changed), (vec![FormatNote::StyleKept], false), "whole: {whole}");
        assert_eq!(told(format(&is, 0, word)), told(format(&doc, 0, word)));
    }
    // Something else goes though.
    let doc = paragraph_of(&["GHIJKL+TestHei-Bold"], &[("在星期一开会", 1, 14.0), (word, 1, 20.0)]);
    let (is, notes, changed) = clear(&doc, word, false);
    let now = format(&is, 0, word);
    assert_eq!((notes, changed), (vec![FormatNote::StyleKept], true));
    assert_eq!((now.font.unwrap().1.as_str(), now.bold, now.size), ("TestHei-Bold", Some(true), Some(14.0)));
}

/// The font and the size most letters have, whichever comes first.
#[test]
fn the_font_and_the_size_become_those_of_most_letters() {
    let doc = paragraph_of(&["ABCDEF+TestSong", "GHIJKL+TestHei"], &[("年度", 2, 20.0), ("报告的全部内容", 1, 14.0), ("说明", 2, 11.0)]);
    let (is, notes, _) = clear(&doc, "年度", true);
    let now = format(&is, 0, "年度报告的全部内容说明");
    assert_eq!((now.font.unwrap().1.as_str(), now.size, notes), ("TestSong", Some(14.0), vec![]));
}

/// Raised and smaller letters come back to the row.
#[test]
fn raised_letters_come_back_to_the_row() {
    let song = Cjk::of(&all_text());
    let body = |state: &str, size: f64| {
        format!(
            "BT /F1 14 Tf 100 700 Td <{}> Tj {state} /F1 {size} Tf <{}> Tj 0 Ts /F1 14 Tf <{}> Tj ET",
            song.codes("委员会在"),
            song.codes("一"),
            song.codes("星期开会")
        )
    };
    let (raised, plain) = (super::clipped_rows::page(&body("5 Ts", 8.0)), super::clipped_rows::page(&body("0 Ts", 14.0)));
    let (is, _, changed) = clear(&open(raised), "一", false);
    assert!(changed);
    assert_eq!(far(&Drawn::of(saved(&is)), &Drawn::of(plain)), 0);
}

/// Turned text has one format for all of it, and keeps its font.
#[test]
fn turned_text_is_painted_and_cleared_as_a_whole() {
    for writer in WRITERS {
        let doc = open(Page { turned: TURNED, ..Page::new(writer) }.show(&ROWS));
        let blue = TextPaint { color: Some([0.0, 0.0, 0.8]), bold: Some(true), ..TextPaint::default() };
        let (is, notes) = paint(&doc, 0, "Monday", true, &blue);
        assert_eq!(notes, [], "{writer:?}");
        let now = format(&is, 0, "Monday");
        assert_eq!((now.bold, now.color.map(|c| c[2] > 0.7)), (Some(true), Some(true)), "{writer:?}");
        let (back, _, _) = clear(&is, "Monday", true);
        let now = format(&back, 0, "Monday");
        assert_eq!((now.bold, now.color), (Some(false), Some([0.0; 3])), "{writer:?}");
    }
}

#[test]
fn an_installed_plain_font_of_the_family_takes_the_place_of_a_bold_one() {
    with_installed("HaloT-Regular", "restyle::in_a_process_with_the_plain_font");
}

/// The work of the test above; started by itself it has nothing to do.
#[test]
fn in_a_process_with_the_plain_font() {
    if std::env::var(CHILD).is_err() {
        return;
    }
    halopdf_fonts::installed::allow();
    for writer in WRITERS {
        let doc = open(Page { font: "ABCDEF+HaloT-Bold", ..Page::new(writer) }.show(&ROWS));
        assert_eq!(format(&doc, 0, "Monday").bold, Some(true), "{writer:?}");
        let (is, notes, changed) = clear(&doc, "Monday and", false);
        assert_eq!((notes, changed), (vec![], true), "{writer:?}");
        assert_eq!((format(&is, 0, "Monday and").bold, format(&is, 0, "committee").bold), (Some(false), Some(true)), "{writer:?}");
        let (was, now) = (Drawn::of(saved(&doc)), Drawn::of(saved(&is)));
        assert_eq!(letters_lost(&was.ink, &now.ink), "", "{writer:?}");
    }
}
