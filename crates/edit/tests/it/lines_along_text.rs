//! Underlines and strikethroughs: drawn along letters that stay as they are, told again after saving and opening, taken
//! along by changes of the text, and taken off without a trace. Both lines do all of it alike.

use std::ops::Range;
use std::sync::Arc;

use halopdf_cos::{Document, Object, SaveOptions, write_full};
use halopdf_edit::{Align, BlockStyle, Decor, ObjectKind, ObjectTarget, RangeStyle, move_objects, rewrite_block, text_blocks, text_lines};

use super::letters_stay::{LEADING, Page, Print, ROWS, SIZE, TURNED, UPRIGHT, WRITERS, Writer, advance, differ};

const UNDERLINE: Decor = Decor { underline: true, strike: false };
const STRIKE: Decor = Decor { underline: false, strike: true };
const BOTH: Decor = Decor { underline: true, strike: true };

fn open(bytes: Vec<u8>) -> Document {
    Document::open(Arc::new(bytes)).unwrap()
}

fn saved(doc: &Document) -> Vec<u8> {
    write_full(doc, &SaveOptions::default()).unwrap()
}

/// What `kind` asks of `range`: its lines on, or off.
fn ruled(range: Range<usize>, kind: Decor, on: bool) -> BlockStyle {
    let ask = |has: bool| has.then_some(on);
    BlockStyle {
        ranges: vec![RangeStyle { range, underline: ask(kind.underline), strike: ask(kind.strike), ..Default::default() }],
        ..Default::default()
    }
}

/// Where `word` is in the first paragraph's text.
fn find(doc: &Document, word: &str) -> Range<usize> {
    let text = text_blocks(doc, 0).unwrap()[0].editor_text.clone();
    let at = text.find(word).unwrap_or_else(|| panic!("{word:?} in {text:?}"));
    at..at + word.len()
}

/// Draws the lines of `kind` along `word`, or takes them off.
fn rule(doc: &mut Document, word: &str, kind: Decor, on: bool) {
    let range = find(doc, word);
    rewrite_block(doc, 0, 0, None, &ruled(range, kind, on)).unwrap();
}

/// The stretches of the first paragraph that have lines, as text.
fn told(doc: &Document) -> Vec<(String, Decor)> {
    let block = text_blocks(doc, 0).unwrap().remove(0);
    block.decor.iter().map(|(range, decor)| (block.editor_text[range.clone()].to_owned(), *decor)).collect()
}

/// The page's operators as text.
pub(super) fn content(doc: &Document) -> Vec<String> {
    let page = halopdf_model::pages(doc).remove(0);
    let entry = page.dict.get(b"Contents").unwrap().clone();
    let entries = match &*doc.resolve(&entry) {
        Object::Array(a) => a.clone(),
        _ => vec![entry.clone()],
    };
    let mut bytes = Vec::new();
    for entry in entries {
        let Object::Stream(stream) = &*doc.resolve(&entry) else { panic!("no stream") };
        bytes.extend(stream.decoded().unwrap());
        bytes.push(b'\n');
    }
    halopdf_content::parse(&bytes)
        .ops
        .iter()
        .map(|op| String::from_utf8_lossy(&halopdf_content::serialize_ops(std::slice::from_ref(op))).trim().to_owned())
        .collect()
}

fn count(doc: &Document, op: &str) -> usize {
    content(doc).iter().filter(|o| *o == op || o.ends_with(&format!(" {op}"))).count()
}

/// The operators that show text or say how.
fn text_ops(doc: &Document) -> Vec<String> {
    let kinds = ["BT", "ET", "Tj", "TJ", "Tm", "Td", "Tf", "Tc", "Tw", "Tz"];
    content(doc).into_iter().filter(|op| kinds.iter().any(|kind| op == kind || op.ends_with(&format!(" {kind}")))).collect()
}

/// A line along a word is all that changes on the page, wherever its fonts come from and however it is turned; taking it
/// off leaves the page as it was, pixel for pixel.
#[test]
fn a_line_is_drawn_and_taken_off_without_touching_a_letter() {
    for writer in WRITERS {
        for turned in [UPRIGHT, TURNED] {
            for kind in [UNDERLINE, STRIKE, BOTH] {
                let case = format!("{writer:?} {turned} {kind:?}");
                let page = Page { turned, ..Page::new(writer) }.show(&ROWS);
                let (was, letters) = (Print::of(page.clone()), text_ops(&open(page.clone())));
                let mut doc = open(page);
                let word = find(&doc, "Monday");
                rewrite_block(&mut doc, 0, 0, None, &ruled(word.clone(), kind, true)).unwrap();
                let bytes = saved(&doc);
                let mut doc = open(bytes.clone());
                assert_eq!(told(&doc), [("Monday".to_owned(), kind)], "{case}: told again after saving");
                assert_eq!(text_ops(&doc), letters, "{case}: the letters are shown by the same operators");

                let is = Print::of(bytes);
                let (from, to) = (60.0 + advance("The committee met on ", 0.0), 60.0 + advance("The committee met on Monday", 0.0));
                for part in [(0.0, from - 1.0, 0.0), (to + 1.0, 590.0, 0.0), (0.0, 590.0, 1.0), (0.0, 590.0, 2.0)] {
                    assert_eq!(differ(&was.part(part, turned), &is.part(part, turned), 0), 0, "{case}: {part:?} is as it was");
                }
                // The line is as thick as six hundredths of the size, and as long as the word.
                let lines = if kind == BOTH { 2.0 } else { 1.0 };
                let word_part = (from, to, 0.0);
                let changed = differ(&was.part(word_part, turned), &is.part(word_part, turned), 40) as f64 / 4.0;
                let area = lines * (to - from) * SIZE * 0.06;
                assert!(changed > area * 0.4 && changed < area * 2.2, "{case}: {changed} square points of {area} changed");

                rewrite_block(&mut doc, 0, 0, None, &ruled(word, kind, false)).unwrap();
                assert_eq!(told(&doc), [], "{case}: taken off");
                assert_eq!(count(&doc, "S"), 0, "{case}: nothing is left of it");
                let back = Print::of(saved(&doc));
                let all = |p: &Print| [0.0, 1.0, 2.0].map(|row| p.part((0.0, 590.0, row), turned)).concat();
                assert_eq!(differ(&all(&was), &all(&back), 0), 0, "{case}: the page is as it was");
            }
        }
    }
}

/// Lines can start and end inside a word, lie over each other and go over rows; a part can be taken off again.
#[test]
fn lines_are_told_apart_letter_by_letter() {
    for writer in WRITERS {
        let mut doc = open(Page::new(writer).show(&ROWS));
        let from = find(&doc, "day and will read").start;
        let to = find(&doc, "the yearly").end;
        rewrite_block(&mut doc, 0, 0, None, &ruled(from..to, UNDERLINE, true)).unwrap();
        rule(&mut doc, "will", STRIKE, true);
        rule(&mut doc, "read", UNDERLINE, false);
        let doc = open(saved(&doc));
        let expected = [("day and ", UNDERLINE), ("will", BOTH), (" ", UNDERLINE), ("the yearly", UNDERLINE)];
        assert_eq!(told(&doc), expected.map(|(text, decor)| (text.to_owned(), decor)), "{writer:?}");
        assert_eq!(count(&doc, "S"), 3, "{writer:?}: one line for each stretch of a row");
    }
}

/// A word typed into underlined text is underlined with it, whatever it takes to make room; the line of the old word
/// isn't left behind. A word typed beside it isn't.
#[test]
fn a_change_of_the_text_takes_its_line_along() {
    for writer in WRITERS {
        for kind in [UNDERLINE, STRIKE] {
            for new in ["Mondays", "May", "Tara", "Monday, on Tara or on Wyatt"] {
                let case = format!("{writer:?} {kind:?} {new}");
                let mut doc = open(Page::new(writer).show(&ROWS));
                rule(&mut doc, "Monday", kind, true);
                let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("Monday", new);
                rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
                let doc = open(saved(&doc));
                let lines = told(&doc);
                let text: Vec<&str> = lines.iter().map(|(text, _)| text.trim()).collect();
                assert_eq!(text.join(" "), new, "{case}");
                assert!(lines.iter().all(|(_, decor)| *decor == kind), "{case}: {lines:?}");
                assert_eq!(count(&doc, "S"), lines.len(), "{case}: no line is left of the old word");

                // Another word of the row changes, and the line stays with its own.
                let mut doc = open(Page::new(writer).show(&ROWS));
                rule(&mut doc, "Monday", kind, true);
                let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("The committee", "We");
                rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
                assert_eq!(told(&open(saved(&doc))), [("Monday".to_owned(), kind)], "{case}");
            }
        }
    }
}

/// A change of the format, for the document as it is.
type Restyle<'a> = dyn Fn(&Document) -> BlockStyle + 'a;

/// Every other change of the format keeps the lines: those that lay the row out again, and those that lay out the whole
/// paragraph.
#[test]
fn a_change_of_the_format_keeps_the_lines() {
    let word =
        |doc: &Document, range: RangeStyle| BlockStyle { ranges: vec![RangeStyle { range: find(doc, "Monday and"), ..range }], ..Default::default() };
    for kind in [UNDERLINE, STRIKE, BOTH] {
        let lines = if kind == BOTH { 2 } else { 1 };
        let styles: [(&str, &Restyle); 7] = [
            ("bold", &|doc| word(doc, RangeStyle { bold: Some(true), ..Default::default() })),
            ("size", &|doc| word(doc, RangeStyle { size: Some(14.0), ..Default::default() })),
            ("colour", &|doc| word(doc, RangeStyle { color: Some([1.0, 0.0, 0.0]), ..Default::default() })),
            ("all bold", &|_| BlockStyle { bold: Some(true), ..Default::default() }),
            ("all larger", &|_| BlockStyle { size: Some(24.0), ..Default::default() }),
            ("narrower", &|_| BlockStyle { width: Some(400.0), ..Default::default() }),
            ("justified", &|_| BlockStyle { align: Some(Align::Justify), ..Default::default() }),
        ];
        for (name, style) in styles {
            let mut doc = open(Page::new(Writer::Word).show(&ROWS));
            rule(&mut doc, "Monday", kind, true);
            let style = style(&doc);
            rewrite_block(&mut doc, 0, 0, None, &style).unwrap();
            let doc = open(saved(&doc));
            assert_eq!(told(&doc), [("Monday".to_owned(), kind)], "{name} {kind:?}");
            assert_eq!(count(&doc, "S"), lines, "{name} {kind:?}: drawn once");
        }
    }
}

/// A paragraph that is moved or deleted takes its lines with it.
#[test]
fn a_moved_or_deleted_paragraph_takes_its_lines_along() {
    for kind in [UNDERLINE, STRIKE] {
        let page = Page::new(Writer::Chrome).show(&ROWS);
        let mut doc = open(page);
        rule(&mut doc, "Monday", kind, true);
        let was = Print::of(saved(&doc));
        let mut moved = open(saved(&doc));
        move_objects(&mut moved, 0, &[ObjectTarget { kind: ObjectKind::Text, index: 0 }], [0.0, -2.0 * LEADING]).unwrap();
        assert_eq!(told(&moved), [("Monday".to_owned(), kind)]);
        let is = Print::of(saved(&moved));
        assert_eq!(
            differ(&was.part((0.0, 590.0, 0.0), UPRIGHT), &is.part((0.0, 590.0, 2.0), UPRIGHT), 8),
            0,
            "{kind:?}: the row and its line, two rows down"
        );

        rewrite_block(&mut doc, 0, 0, Some(""), &BlockStyle::default()).unwrap();
        assert!(text_blocks(&doc, 0).unwrap().is_empty());
        assert_eq!(count(&doc, "S"), 0, "{kind:?}: no line is left of a deleted paragraph");
    }
}

/// A page of `body`, with Helvetica as `F1`.
fn helvetica(body: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let offsets: Vec<usize> = objects
        .iter()
        .enumerate()
        .map(|(i, object)| {
            let at = bytes.len();
            bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
            at
        })
        .collect();
    let xref = bytes.len();
    bytes.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    offsets.iter().for_each(|at| bytes.extend(format!("{at:010} 00000 n \n").bytes()));
    bytes.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    bytes
}

/// "Some words here" at 20 points from (72, 700): "Some" ends at 124.2, "words" goes from 129.8 to 183.1, and all of it
/// ends at 226.5.
const WORDS: &str = "BT /F1 20 Tf 72 700 Td (Some words here) Tj ET";

/// The underlines and strikethroughs of other programs, and of this one before it named them, are known by where they are.
/// They are taken off without a trace, and a line of ours beside them stays.
#[test]
fn a_line_of_another_program_is_known_and_taken_off() {
    let cases = [
        ("a stroke", "0 0 0 RG 1.2 w 129.8 697.6 m 183.1 697.6 l S", UNDERLINE),
        ("a bar, as Word and Chrome write it", "0 g 129.8 696.9 53.3 1 re f*", UNDERLINE),
        ("a bar of four corners", "0 g 129.8 696.9 m 183.1 696.9 l 183.1 697.9 l 129.8 697.9 l h f", UNDERLINE),
        ("in a space of its own", "q 1 0 0 1 129.8 697 cm [] 0 d 0 J 0.8 w 0 0 m 53.3 0 l S Q", UNDERLINE),
        ("tagged", "/Artifact BMC 129.8 696.9 53.3 1 re f EMC", UNDERLINE),
        ("with a space of its own at the end", "BT /F1 20 Tf 183.1 700 Td ( ) Tj ET 129.8 697 m 188.6 697 l S", UNDERLINE),
        ("before the text", "0 G 1 w 129.8 706 m 183.1 706 l S", STRIKE),
        ("a high bar", "0 g 129.8 705 53.3 1 re f", STRIKE),
    ];
    for (name, line, kind) in cases {
        let bytes = helvetica(&if name == "before the text" { format!("{line} {WORDS}") } else { format!("{WORDS} {line}") });
        let was = Print::of(helvetica(WORDS));
        let mut doc = open(bytes);
        assert_eq!(told(&doc).iter().map(|(text, kind)| (text.trim(), *kind)).collect::<Vec<_>>(), [("words", kind)], "{name}");
        rule(&mut doc, "here", UNDERLINE, true);
        rule(&mut doc, "words", kind, false);
        assert_eq!(told(&doc).iter().map(|(text, kind)| (text.trim(), *kind)).collect::<Vec<_>>(), [("here", UNDERLINE)], "{name}: the other stays");
        rule(&mut doc, "here", UNDERLINE, false);
        rule(&mut doc, "words here", kind, false);
        assert_eq!((told(&doc), count(&doc, "S"), count(&doc, "re"), count(&doc, "l")), (vec![], 0, 0, 0), "{name}: nothing is left");
        assert!(!content(&doc).iter().any(|op| op == "f" || op == "f*"), "{name}: nor what painted it");
        let doc = open(saved(&doc));
        let all = |p: &Print| p.part((0.0, 590.0, 0.0), UPRIGHT);
        assert_eq!(differ(&all(&was), &all(&Print::of(saved(&doc))), 0), 0, "{name}: the page is as it is without the line");
    }
}

/// The rows of a paragraph with one path of lines, as HaloPDF drew them before it named them: a row's line goes alone, and
/// goes along with a change and a move.
#[test]
fn the_lines_of_a_paragraph_in_one_path_go_one_by_one() {
    // "Some words here" ends at 226.5, "and some more" at 209.
    let page = "BT /F1 20 Tf 24 TL 72 700 Td (Some words here) Tj T* (and some more) Tj ET \
                q 0 0 0 RG 1.2 w 72 697.6 m 226.5 697.6 l 72 673.6 m 208.7 673.6 l S Q";
    let whole = |doc: &Document| told(doc).iter().map(|(text, _)| text.clone()).collect::<Vec<_>>().join("|").replace('\n', "|");
    let mut doc = open(helvetica(page));
    assert_eq!(whole(&doc), "Some words here|and some more");
    rule(&mut doc, "and some more", UNDERLINE, false);
    assert_eq!(whole(&doc).trim_end_matches('|'), "Some words here");
    rule(&mut doc, "Some words here", UNDERLINE, false);
    assert_eq!((whole(&doc), count(&doc, "S"), count(&doc, "l")), (String::new(), 0, 0));

    let mut doc = open(helvetica(page));
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("words", "good words");
    rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(whole(&open(saved(&doc))).replace('|', " "), "Some good words here and some more");

    let mut doc = open(helvetica(page));
    move_objects(&mut doc, 0, &[ObjectTarget { kind: ObjectKind::Text, index: 0 }], [10.0, -100.0]).unwrap();
    let doc = open(saved(&doc));
    assert_eq!(whole(&doc), "Some words here|and some more", "moved with its text");
    assert!(content(&doc).iter().any(|op| op == "82 597.6 m"), "{:?}", content(&doc));
}

/// Lines that may be something else are the page's: they are told as neither, and stay as they are when a line is drawn
/// along the word and taken off again.
#[test]
fn a_line_that_may_be_a_tables_is_left_alone() {
    let under = "129.8 697 m 183.1 697 l S";
    let cases = [
        ("longer than the word it starts at", "60 697 m 183.1 697 l S".to_owned()),
        ("a short bar under part of the word", "135 697 m 160 697 l S".to_owned()),
        ("past the end of the text", "129.8 697 m 236 697 l S".to_owned()),
        ("as low as a table's rule", "129.8 692.5 m 183.1 692.5 l S".to_owned()),
        ("too thick", "3 w 129.8 697 m 183.1 697 l S".to_owned()),
        ("too close to nothing", "129.8 727 m 183.1 727 l S".to_owned()),
        ("of another colour", format!("0.8 0.1 0.1 RG {under}")),
        ("under a blank to fill in", "BT /F1 20 Tf 300 700 Td (          ) Tj ET 300 697 m 355 697 l S".to_owned()),
        ("dashed", format!("[2 2] 0 d {under}")),
        ("double", format!("{under} 129.8 695 m 183.1 695 l S")),
        ("the side of a box", "129.8 697 53.3 18 re S".to_owned()),
        ("with a side of a cell at its end", format!("{under} 183.1 690 m 183.1 720 l S")),
        ("with the thin bar of a cell at its end", format!("{under} 129.4 690 0.5 30 re f")),
        ("one of a row of rules", format!("{under} 260 697 m 330 697 l S")),
        ("a grid in one path", "129.8 697 m 183.1 697 l 129.8 660 m 183.1 660 l S".to_owned()),
        ("the bar of a fraction", format!("{under} BT /F1 20 Tf 145 680.5 Td (12) Tj ET")),
        ("curved", "129.8 697 m 140 696 170 698 183.1 697 c S".to_owned()),
        ("a clip", "129.8 696.5 53.3 1 re W n".to_owned()),
    ];
    for (name, line) in cases {
        let bytes = helvetica(&format!("{WORDS} q {line} Q"));
        let mut doc = open(bytes.clone());
        assert_eq!(told(&doc), [], "{name}");
        let was = content(&doc);
        rule(&mut doc, "words", BOTH, true);
        assert_eq!(told(&doc), [("words".to_owned(), BOTH)], "{name}");
        rule(&mut doc, "words", BOTH, false);
        assert_eq!((told(&doc), content(&doc)), (vec![], was), "{name}: it is where it was");
    }
}

/// What was asked for a mixed stretch changes that and nothing else: bold leaves italic letters italic.
#[test]
fn bold_changes_only_the_weight_of_a_mixed_stretch() {
    let mut doc = open(Page::new(Writer::Word).show(&ROWS));
    let italic = RangeStyle { range: find(&doc, "Monday"), italic: Some(true), ..Default::default() };
    rewrite_block(&mut doc, 0, 0, None, &BlockStyle { ranges: vec![italic], ..Default::default() }).unwrap();
    let all = find(&doc, "met on Monday and");
    let bold = RangeStyle { range: all, bold: Some(true), ..Default::default() };
    rewrite_block(&mut doc, 0, 0, None, &BlockStyle { ranges: vec![bold], ..Default::default() }).unwrap();
    let lines = text_lines(&doc, 0).unwrap();
    let of = |word: &str| lines.iter().find(|l| l.text.contains(word)).map(|l| (l.bold, l.italic)).unwrap();
    assert_eq!((of("Monday"), of("met"), of("committee")), ((true, true), (true, false), (false, false)));
}

/// The rows of a paragraph are one paragraph to the reader, whatever line breaks its text has for the editor; a break
/// that is typed ends it, as does a row that stops with room to spare.
#[test]
fn a_wrapped_paragraph_is_told_from_typed_breaks() {
    let doc = open(Page::new(Writer::Word).show(&ROWS));
    let block = text_blocks(&doc, 0).unwrap().remove(0);
    let text = block.editor_text.clone();
    assert_eq!(text.matches('\n').count(), 2, "a break after each row");
    for at in [0, text.len() / 2, text.len()] {
        assert_eq!(block.paragraph_in(&text, at), 0..text.len(), "at {at}");
    }
    let typed = text.replace("met on", "met\non");
    let cut = typed.find("\non").unwrap();
    assert_eq!(block.paragraph_in(&typed, 2), 0..cut);
    assert_eq!(block.paragraph_in(&typed, cut + 1), cut + 1..typed.len());

    let short = open(Page::new(Writer::Word).show(&[ROWS[0], "A short row.", ROWS[2]]));
    let blocks = text_blocks(&short, 0).unwrap();
    let block = &blocks[0];
    assert_eq!(block.rows.len(), 3, "{blocks:?}");
    let end = block.editor_text.find("row.").unwrap() + 4;
    assert_eq!(block.paragraph_in(&block.editor_text, 1), 0..end, "the row that ends early ends the paragraph");
}

/// A last row that is nearly full tells by the space below it that the paragraph ends. Three clicks took the next one as well.
#[test]
fn more_space_below_a_row_ends_the_paragraph() {
    for (down, whole) in [(20, false), (14, true)] {
        let doc = open(helvetica(&format!(
            "BT /F1 12 Tf 14 TL 72 700 Td (A first paragraph with two rows of which the last) Tj T* (is not much shorter than the other one.) Tj \
             0 -{down} Td (The second paragraph stands a little lower down,) Tj T* (which tells it from the first.) Tj ET"
        )));
        let blocks = text_blocks(&doc, 0).unwrap();
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        let text = &blocks[0].editor_text;
        let end = if whole { text.len() } else { text.find("other one.").unwrap() + 10 };
        assert_eq!(blocks[0].paragraph_in(text, 3), 0..end, "{down} points down: {text:?}");
        assert_eq!(blocks[0].paragraph_in(text, text.len()), if whole { 0 } else { end + 1 }..text.len());
    }
}

/// How a stretch of text is set, as the formatting controls show it: what its letters share, and at a caret what the
/// letter before it has.
#[test]
fn the_format_of_a_stretch_is_what_its_letters_share() {
    let mut doc = open(Page::new(Writer::Chrome).show(&ROWS));
    let red = RangeStyle { range: find(&doc, "Monday"), color: Some([1.0, 0.0, 0.0]), size: Some(14.0), strike: Some(true), ..Default::default() };
    rewrite_block(&mut doc, 0, 0, None, &BlockStyle { ranges: vec![red], ..Default::default() }).unwrap();
    let (block, lines) = (text_blocks(&doc, 0).unwrap().remove(0), text_lines(&doc, 0).unwrap());
    let text = block.editor_text.clone();
    let of = |range: Range<usize>| block.format_of(&lines, &text, range);

    let word = of(find(&doc, "Monday"));
    assert_eq!((word.size, word.color, word.strike, word.underline), (Some(14.0), Some([1.0, 0.0, 0.0]), Some(true), Some(false)));
    assert_eq!(word.font.as_ref().map(|(_, name)| name.as_str()), Some("HalopdfTst-Rg"));
    // The space after it isn't red, and doesn't count.
    let monday = find(&doc, "Monday");
    assert_eq!(of(monday.start..monday.end + 1), word);

    let mixed = of(find(&doc, "on Monday"));
    assert_eq!((mixed.size, mixed.color, mixed.strike), (None, None, None), "values that differ");
    assert_eq!((mixed.font, mixed.bold, mixed.underline), (word.font.clone(), Some(false), Some(false)), "and those that don't");

    assert_eq!(of(monday.end..monday.end), word, "a caret after the word");
    assert_eq!(of(monday.start..monday.start).size, Some(20.0), "a caret before it takes the letter before");
    let row = text.find('\n').unwrap() + 1;
    assert_eq!(of(row..row).size, Some(20.0), "a caret at the start of a row takes the letter after it");
    // A letter typed after the word is as the word is.
    let typed = text.replace("Monday", "Mondays");
    assert_eq!(block.format_of(&lines, &typed, monday.end..monday.end + 1), word);
}
