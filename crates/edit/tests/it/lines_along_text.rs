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

/// A line some other program drew under a word is the page's: it is told as no underline, and stays where it is.
#[test]
fn a_line_of_the_page_itself_is_left_alone() {
    let rule = "0 0 0 RG 1.2 w 72 697.6 m 130 697.6 l S";
    let body = format!("BT /F1 20 Tf 72 700 Td (Some words here) Tj ET {rule}");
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

    let mut doc = open(bytes);
    assert_eq!(told(&doc), []);
    let words = find(&doc, "words");
    rewrite_block(&mut doc, 0, 0, None, &ruled(words.clone(), STRIKE, true)).unwrap();
    assert_eq!((told(&doc), count(&doc, "S")), (vec![("words".to_owned(), STRIKE)], 2));
    rewrite_block(&mut doc, 0, 0, None, &ruled(words, BOTH, false)).unwrap();
    assert_eq!((told(&doc), count(&doc, "S")), (vec![], 1), "only the one drawn here goes");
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
