//! Bold and italic keep the font. The page's own bold of the family is taken when it has one, then an installed one; else the
//! letters are drawn heavier or leaning from the font they are in, as wide as they were. The page says so again after saving
//! and opening, and taking it off leaves the page as it was.

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, RangeStyle, TextFormat, rewrite_block, text_blocks, text_lines};
use halopdf_testkit::{Pdf, letters_lost};

use super::clipped_rows::{Cjk, Drawn, MAKERS, all_text, made, open, page, saved};
use super::letters_stay::{CHILD, Page, ROWS, TURNED, WRITERS, with_installed};

/// The paragraph of the most rows, and where `word` is in it.
fn find(doc: &Document, word: &str) -> (usize, String, std::ops::Range<usize>) {
    let blocks = text_blocks(doc, 0).unwrap();
    let (index, block) = blocks.iter().enumerate().max_by_key(|(_, b)| b.rows.len()).unwrap();
    let at = block.editor_text.find(word).unwrap_or_else(|| panic!("{word:?} in {:?}", block.editor_text));
    (index, block.editor_text.clone(), at..at + word.len())
}

/// Makes `word` bold and italic, or not, and gives the page as it is after saving and opening, and what the change says.
fn set(doc: &Document, word: &str, bold: Option<bool>, italic: Option<bool>) -> (Document, Option<String>) {
    let mut doc = doc.clone();
    let (index, text, range) = find(&doc, word);
    let style = BlockStyle { ranges: vec![RangeStyle { range, bold, italic, ..Default::default() }], ..Default::default() };
    let told = rewrite_block(&mut doc, 0, index, Some(&text), &style).unwrap().substituted;
    (open(saved(&doc)), told)
}

/// How `word` is set, as the buttons show it.
fn format(doc: &Document, word: &str) -> TextFormat {
    let (index, text, range) = find(doc, word);
    text_blocks(doc, 0).unwrap()[index].format_of(&text_lines(doc, 0).unwrap(), &text, range)
}

fn styled(doc: &Document, word: &str) -> (Option<bool>, Option<bool>) {
    let format = format(doc, word);
    (format.bold, format.italic)
}

/// The rows' texts and boxes, to a hundredth of a point.
fn places(doc: &Document) -> Vec<(String, [i64; 4])> {
    let lines = text_lines(doc, 0).unwrap();
    let round = |r: [f64; 4]| r.map(|v| (v * 20.0).round() as i64);
    let rows = text_blocks(doc, 0).unwrap().into_iter().flat_map(|b| {
        let texts: Vec<String> = b.editor_text.split('\n').map(str::to_owned).collect();
        texts.into_iter().zip(b.rows)
    });
    let row = |(text, row): (String, Vec<usize>)| {
        let union = |a: [f64; 4], b: [f64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        (text, round(row.iter().map(|i| lines[*i].rect).reduce(union).unwrap()))
    };
    rows.map(row).collect()
}

/// The ink on the page, in pixels that are half dark.
fn ink(drawn: &Drawn) -> f64 {
    drawn.pixels.iter().map(|p| f64::from(255 - p[0]) / 255.0).sum()
}

fn far(a: &Drawn, b: &Drawn) -> usize {
    a.pixels.iter().zip(&b.pixels).filter(|(a, b)| a[0].abs_diff(b[0]) > 40).count()
}

const WORD: &str = "两位委员";

#[test]
fn a_font_without_a_bold_draws_its_letters_heavier_and_back() {
    for maker in MAKERS {
        let doc = open(made(maker));
        let was = Drawn::of(saved(&doc));
        let fonts = |doc: &Document| text_lines(doc, 0).unwrap().iter().map(|l| l.base_font.clone()).collect::<std::collections::BTreeSet<_>>();
        let (bold, told) = set(&doc, WORD, Some(true), None);
        assert_eq!((styled(&bold, WORD), told), ((Some(true), Some(false)), None), "{maker:?}");
        assert_eq!(styled(&bold, "希望"), (Some(false), Some(false)), "{maker:?}: the letters beside them aren't");
        assert_eq!((places(&bold), fonts(&bold)), (places(&doc), fonts(&doc)), "{maker:?}: the letters are as wide, in the font they were in");
        let is = Drawn::of(saved(&bold));
        is.save(&format!("bold-{maker:?}"));
        assert_eq!(letters_lost(&was.ink, &is.ink), "", "{maker:?}");
        // Four of the letters have their edges moved out by a sixtieth of an em: more ink, all around what there was.
        let gone = was.pixels.iter().zip(&is.pixels).filter(|(a, b)| a[0] < 60 && b[0] > 120).count();
        let more = ink(&is) - ink(&was);
        assert!(gone == 0 && more > 40.0 && more < 400.0, "{maker:?}: {gone} pixels gone, {more} more ink");

        let (back, _) = set(&bold, WORD, Some(false), None);
        assert_eq!((styled(&back, WORD), places(&back)), ((Some(false), Some(false)), places(&doc)), "{maker:?}");
        assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "{maker:?}: the page is as it was");
    }
}

#[test]
fn a_font_without_an_italic_draws_its_letters_leaning_and_back() {
    for maker in MAKERS {
        let doc = open(made(maker));
        let was = Drawn::of(saved(&doc));
        let (italic, told) = set(&doc, WORD, None, Some(true));
        assert_eq!((styled(&italic, WORD), told), ((Some(false), Some(true)), None), "{maker:?}");
        assert_eq!(places(&italic), places(&doc), "{maker:?}: one paragraph of the same rows");
        let is = Drawn::of(saved(&italic));
        is.save(&format!("italic-{maker:?}"));
        assert!(far(&is, &was) > 100 && (ink(&is) - ink(&was)).abs() < 40.0, "{maker:?}: other shapes with as much ink");
        // Both at once, one after the other, and each taken off alone.
        let (both, _) = set(&italic, WORD, Some(true), None);
        assert_eq!((styled(&both, WORD), places(&both)), ((Some(true), Some(true)), places(&doc)), "{maker:?}");
        let (bold, _) = set(&both, WORD, None, Some(false));
        assert_eq!(styled(&bold, WORD), (Some(true), Some(false)), "{maker:?}");
        assert_eq!(far(&Drawn::of(saved(&bold)), &Drawn::of(saved(&set(&doc, WORD, Some(true), None).0))), 0, "{maker:?}");
        let (back, _) = set(&bold, WORD, Some(false), None);
        assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "{maker:?}: the page is as it was");
    }
}

/// All of a paragraph, a part that starts and ends inside rows, and other changes afterwards: bold letters stay bold, in the
/// colour and the size they get.
#[test]
fn bold_letters_stay_bold_through_other_changes() {
    for maker in MAKERS {
        let doc = open(made(maker));
        let (index, text, _) = find(&doc, WORD);
        let mut all = doc.clone();
        rewrite_block(&mut all, 0, index, Some(&text), &BlockStyle { bold: Some(true), ..Default::default() }).unwrap();
        assert_eq!((styled(&all, &text), places(&all)), ((Some(true), Some(false)), places(&doc)), "{maker:?}");

        let (bold, _) = set(&doc, "全部\n内容。两位", Some(true), None);
        let (_, text, range) = find(&bold, WORD);
        let red = RangeStyle { range: range.clone(), color: Some([0.8, 0.0, 0.0]), ..Default::default() };
        let larger = RangeStyle { range, size: Some(21.0), ..Default::default() };
        for (case, style) in [("colour", red), ("size", larger)] {
            let mut doc = bold.clone();
            rewrite_block(&mut doc, 0, index, Some(&text), &BlockStyle { ranges: vec![style], ..Default::default() }).unwrap();
            let doc = open(saved(&doc));
            assert_eq!((styled(&doc, "两位").0, styled(&doc, "委员希").0), (Some(true), Some(false)), "{maker:?} {case}");
            let drawn = Drawn::of(saved(&doc));
            drawn.save(&format!("bold-{maker:?}-{case}"));
            if case == "colour" {
                let red = drawn.pixels.iter().filter(|p| p[0] > 150 && p[1] < 60 && p[2] < 60).count();
                assert!(red > 100, "{maker:?}: {red}");
                // The outline is red too: no pixel is dark beside the red ones of the word.
                let (_, r) = drawn.letters.iter().find(|(text, _)| text == "两").unwrap();
                let own = |x: usize, y: usize| drawn.pixels[y * drawn.width + x];
                let dark =
                    ((r[1] * 2.0) as usize..(r[3] * 2.0) as usize).flat_map(|y| ((r[0] * 2.0) as usize..(r[2] * 2.0) as usize).map(move |x| (x, y)));
                assert_eq!(dark.filter(|(x, y)| own(*x, *y)[0] < 120).count(), 0, "{maker:?}");
            }
        }
        // Letters typed among them are bold with them.
        let mut doc = bold.clone();
        let draft = text.replacen("两位", "两年度位", 1);
        rewrite_block(&mut doc, 0, index, Some(&draft), &BlockStyle::default()).unwrap();
        assert_eq!(styled(&doc, "两年度位").0, Some(true), "{maker:?}");
    }
}

/// A page with its paragraph in the font F1, and more fonts, of these names, with the same letters.
fn with_fonts(names: &[&str]) -> Document {
    let font = Cjk::of(&all_text());
    let resources: String = (0..names.len()).map(|i| format!("/F{} {} 0 R ", i + 1, 5 + 5 * i)).collect();
    let mut content = String::new();
    for (i, row) in super::clipped_rows::ROWS.iter().enumerate() {
        content += &format!("BT /F1 14 Tf 100 {} Td <{}> Tj ET\n", 640 - 20 * i, font.codes(row));
    }
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << {resources} >> >> >>"))
        .stream("", content);
    for (i, name) in names.iter().enumerate() {
        pdf = pdf.objs(font.objects(5 + 5 * i, name));
    }
    open(pdf.build())
}

#[test]
fn the_bold_of_the_family_on_the_page_comes_first() {
    let doc = with_fonts(&["ABCDEF+TestSong-SC-Regular", "ABCDEF+OtherSong-Bold", "GHIJKL+TestSong-SC-Bold", "GHIJKL+TestSong-SC-Italic"]);
    let was = Drawn::of(saved(&doc));
    let font = |doc: &Document| format(doc, WORD).font.unwrap().0;
    let (bold, told) = set(&doc, WORD, Some(true), None);
    assert_eq!((font(&bold), told, styled(&bold, WORD)), ("F3".into(), None, (Some(true), Some(false))));
    // Its italic too, but it has none that is both: the bold one leans.
    let (both, _) = set(&bold, WORD, None, Some(true));
    assert_eq!((font(&both), styled(&both, WORD)), ("F3".into(), (Some(true), Some(true))));
    let (italic, _) = set(&both, WORD, Some(false), None);
    assert_eq!((font(&italic), styled(&italic, WORD)), ("F4".into(), (Some(false), Some(true))));
    let (back, _) = set(&italic, WORD, None, Some(false));
    assert_eq!((font(&back), styled(&back, WORD)), ("F1".into(), (Some(false), Some(false))));
    assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "the page is as it was");
}

/// Latin letters keep their font as well. Only the standard fonts, which every viewer has in bold, are changed for their bold.
#[test]
fn latin_letters_keep_their_font_unless_it_is_a_standard_one() {
    for writer in WRITERS {
        let doc = open(Page::new(writer).show(&ROWS));
        let was = Drawn::of(saved(&doc));
        let (bold, told) = set(&doc, "Monday", Some(true), None);
        assert_eq!((styled(&bold, "Monday"), told), ((Some(true), Some(false)), None), "{writer:?}");
        assert!(text_lines(&bold, 0).unwrap().iter().all(|l| l.font == "F1"), "{writer:?}");
        let (back, _) = set(&bold, "Monday", Some(false), None);
        assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "{writer:?}: the page is as it was");
    }
    let standard = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", "BT /F1 14 Tf 100 700 Td (Some words in a standard font) Tj ET")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
        .build();
    let (bold, _) = set(&open(standard), "words", Some(true), None);
    let lines = text_lines(&bold, 0).unwrap();
    assert_eq!(lines.iter().find(|l| l.text.trim() == "words").unwrap().base_font, "Times-Bold");
}

/// Word writes bold this way itself for a font without one: it is told as bold, and can be taken off.
#[test]
fn bold_another_program_drew_with_an_outline_is_told_and_taken_off() {
    let font = Cjk::of(&all_text());
    let text = super::clipped_rows::ROWS[0];
    let shown = |state: &str| page(&format!("BT {state} /F1 14 Tf 100 640 Td <{}> Tj ET\n", font.codes(text)));
    let plain = Drawn::of(shown("0.2 0.2 0.6 rg"));
    for (state, bold) in [
        ("0.2 0.2 0.6 rg 0.2 0.2 0.6 RG 0.4 w 2 Tr", true),
        // Outlined letters in another colour, or with a thick line, are a look of their own.
        ("0.2 0.2 0.6 rg 1 0 0 RG 0.4 w 2 Tr", false),
        ("0.2 0.2 0.6 rg 0.2 0.2 0.6 RG 3 w 2 Tr", false),
        ("0.2 0.2 0.6 rg 0.2 0.2 0.6 RG 0.4 w 1 Tr", false),
    ] {
        let doc = open(shown(state));
        assert_eq!(styled(&doc, "星期一"), (Some(bold), Some(false)), "{state}");
        if bold {
            let (back, _) = set(&doc, text, Some(false), None);
            assert_eq!((styled(&back, text).0, far(&Drawn::of(saved(&back)), &plain)), (Some(false), 0), "{state}");
        }
    }
}

/// The letters of a Type 3 font take no outline from the page: they are drawn anew with one, and the font's own come back.
#[test]
fn a_type_3_font_gets_bold_letters_too() {
    let square = |x: i32| format!("1000 0 0 0 900 900 d1\n{x} 0 m 900 0 l 900 900 l h f");
    let doc = open(
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
            .stream("", "BT /F1 14 Tf 100 640 Td <0102020101020201> Tj ET")
            .obj("<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 1 /LastChar 2 /Widths [1000 1000] /Encoding << /Differences [1 /a /b] >> /CharProcs << /a 6 0 R /b 7 0 R >> /ToUnicode 8 0 R /FontDescriptor 9 0 R >>")
            .stream("", square(100))
            .stream("", square(600))
            .stream("", "1 begincodespacerange <01> <02> endcodespacerange 2 beginbfchar <01> <4E00> <02> <4E8C> endbfchar")
            .obj("<< /Type /FontDescriptor /FontName /TestSong-Regular /Flags 4 /ItalicAngle 0 >>")
            .build(),
    );
    let was = Drawn::of(saved(&doc));
    let word = "二二一";
    let (bold, told) = set(&doc, word, Some(true), None);
    let across = |doc: &Document| places(doc).into_iter().map(|(text, r)| (text, r[0], r[2])).collect::<Vec<_>>();
    assert_eq!((styled(&bold, word), told, across(&bold)), ((Some(true), Some(false)), None, across(&doc)));
    let is = Drawn::of(saved(&bold));
    assert!(ink(&is) > ink(&was) + 20.0, "{} {}", ink(&is), ink(&was));
    let (back, _) = set(&bold, word, Some(false), None);
    assert_eq!((styled(&back, word), far(&Drawn::of(saved(&back)), &was)), ((Some(false), Some(false)), 0));
    let (italic, _) = set(&doc, word, None, Some(true));
    assert_eq!(styled(&italic, word), (Some(false), Some(true)));
}

/// A paragraph that runs up the page is bold or italic as a whole.
#[test]
fn turned_text_becomes_bold_and_italic_as_a_whole() {
    for writer in WRITERS {
        let doc = open(Page { turned: TURNED, ..Page::new(writer) }.show(&ROWS));
        let was = Drawn::of(saved(&doc));
        let text = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
        let whole = |doc: &Document, style: BlockStyle| {
            let mut doc = doc.clone();
            let text = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
            rewrite_block(&mut doc, 0, 0, Some(&text), &style).unwrap();
            open(saved(&doc))
        };
        let bold = whole(&doc, BlockStyle { bold: Some(true), italic: Some(true), ..Default::default() });
        assert_eq!(styled(&bold, "Monday"), (Some(true), Some(true)), "{writer:?}");
        assert!(text_lines(&bold, 0).unwrap().iter().all(|l| l.font == "F1"), "{writer:?}");
        let back = whole(&bold, BlockStyle { bold: Some(false), italic: Some(false), ..Default::default() });
        assert_eq!(styled(&back, "Monday"), (Some(false), Some(false)), "{writer:?}");
        assert_eq!(text_blocks(&back, 0).unwrap()[0].editor_text.replace('\n', " "), text.replace('\n', " "), "{writer:?}");
        let (a, b) = (ink(&Drawn::of(saved(&back))), ink(&was));
        assert!((a - b).abs() < 0.01 * b, "{writer:?}: {a} {b}");
    }
}

/// The installed bold of the family, where the page has none.
#[test]
fn an_installed_bold_of_the_family_comes_before_an_outline() {
    with_installed("HalopTst-Bold", "bold_and_italic::in_a_process_with_the_bold");
}

/// Bold and italic at once, of a family that is installed in italic only: that face, with an outline.
#[test]
fn an_installed_italic_of_the_family_is_made_bold() {
    with_installed("HaloTs-Italic", "bold_and_italic::in_a_process_with_the_italic");
}

/// The work of the test above; started by itself it has nothing to do.
#[test]
fn in_a_process_with_the_italic() {
    if std::env::var(CHILD).is_err() {
        return;
    }
    halopdf_fonts::installed::allow();
    for writer in WRITERS {
        let doc = open(Page { font: "ABCDEF+HaloTs-Regular", ..Page::new(writer) }.show(&ROWS));
        let was = Drawn::of(saved(&doc));
        let (italic, _) = set(&doc, "Monday and", None, Some(true));
        let (both, told) = set(&doc, "Monday and", Some(true), Some(true));
        assert_eq!((styled(&italic, "Monday and"), styled(&both, "Monday and")), ((Some(false), Some(true)), (Some(true), Some(true))), "{writer:?}");
        assert_eq!(told, None, "{writer:?}");
        let (plain, heavy) = (ink(&Drawn::of(saved(&italic))), ink(&Drawn::of(saved(&both))));
        assert!(heavy > 1.01 * plain, "{writer:?}: the letters are heavier: {plain} {heavy}");
        let (back, _) = set(&both, "Monday and", Some(false), Some(false));
        assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "{writer:?}: the page is as it was");
    }
}

/// The work of the test of the installed bold; started by itself it has nothing to do.
#[test]
fn in_a_process_with_the_bold() {
    if std::env::var(CHILD).is_err() {
        return;
    }
    halopdf_fonts::installed::allow();
    for writer in WRITERS {
        let doc = open(Page { font: "ABCDEF+HalopTst-Regular", ..Page::new(writer) }.show(&ROWS));
        let was = Drawn::of(saved(&doc));
        let (bold, told) = set(&doc, "Monday and", Some(true), None);
        assert_eq!((styled(&bold, "Monday and"), told), ((Some(true), Some(false)), None), "{writer:?}");
        let lines = text_lines(&bold, 0).unwrap();
        let line = lines.iter().find(|l| l.text.contains("Monday")).unwrap();
        assert_eq!(line.base_font, "HalopTst-Bold", "{writer:?}");
        assert_eq!(format(&bold, "The committee met on Monday").font.unwrap().1, "HalopTst", "{writer:?}: one family");
        let (back, _) = set(&bold, "Monday and", Some(false), None);
        assert!(text_lines(&back, 0).unwrap().iter().all(|l| l.font == "F1"), "{writer:?}");
        assert_eq!(far(&Drawn::of(saved(&back)), &was), 0, "{writer:?}: the page is as it was");
    }
}
