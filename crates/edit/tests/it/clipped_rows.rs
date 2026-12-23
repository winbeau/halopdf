//! A page can draw its rows inside clips that only just hold them, as LibreOffice does. Whatever a change of the text or of
//! its format does to the rows, all letters show afterwards, where the page says they are, and nothing else on the page
//! changes. Pages are built the way LibreOffice, Quartz, Chrome and LaTeX write Chinese text, and looked at as drawn.

use std::collections::BTreeMap;
use std::sync::Arc;

use halopdf_cos::{Document, SaveOptions, write_full};
use halopdf_edit::{Align, BlockStyle, ObjectKind, ObjectTarget, RangeStyle, move_objects, replace_line, rewrite_block, text_blocks};
use halopdf_render::{PageRenderer, RenderRequest, RequestKind};
use halopdf_testkit::{Ink, Pdf, letters_ink, letters_lost};

use super::letters_stay::{glyph_number, subset};
use super::lines_along_text::content;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Maker {
    /// Rows in clips of their own, in turn or a few at a time, each row in a tag.
    LibreOffice,
    /// Every piece of text at the size of its matrix.
    Quartz,
    /// The page upside down inside a clip, and scaled back.
    Chrome,
    /// The whole page one text object.
    Latex,
}

pub(super) const MAKERS: [Maker; 4] = [Maker::LibreOffice, Maker::Quartz, Maker::Chrome, Maker::Latex];

const HEADING: &str = "年度报告说明";
pub(super) const ROWS: [&str; 3] = ["委员会在星期一开会，读完了年度报告的全部", "内容。两位委员希望再有一些时间，把数字看", "清楚，然后才决定。"];
const BELOW: &str = "这一段不改";

const SIZE: f64 = 14.0;
const LEFT: f64 = 100.0;
const TOP: f64 = 640.0;
const LEADING: f64 = 20.0;

/// A font whose glyphs are the letters and digits of a Latin one, each standing for a character of `text`. What a page
/// says its text is and how it draws it are apart, so this is as good as a Chinese font.
pub(super) struct Cjk {
    chars: Vec<char>,
}

const SHAPES: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

impl Cjk {
    pub(super) fn of(text: &str) -> Cjk {
        let mut chars: Vec<char> = text.chars().filter(|c| !matches!(c, '，' | '。')).collect();
        chars.sort_unstable();
        chars.dedup();
        assert!(chars.len() <= SHAPES.len(), "{}", chars.len());
        Cjk { chars }
    }

    fn shape(&self, c: char) -> char {
        match c {
            '，' => ',',
            '。' => '.',
            c => SHAPES.chars().nth(self.chars.binary_search(&c).unwrap()).unwrap(),
        }
    }

    pub(super) fn codes(&self, text: &str) -> String {
        text.chars().map(|c| format!("{:04X}", glyph_number(self.shape(c)))).collect()
    }

    /// The objects of the font, the first of which gets the number `first`; `name` is what it is called.
    pub(super) fn objects(&self, first: usize, name: &str) -> Vec<Vec<u8>> {
        let all: Vec<char> = self.chars.iter().copied().chain(['，', '。']).collect();
        let shapes: String = all.iter().map(|c| self.shape(*c)).collect();
        let unicode: String = all.iter().map(|c| format!("<{:04X}> <{:04X}>\n", glyph_number(self.shape(*c)), u32::from(*c))).collect();
        let cmap = format!(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n{unicode}endbfchar\nendcmap\nend\nend",
            all.len()
        );
        vec![
            format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>", first + 1, first + 4).into_bytes(),
            format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /CIDToGIDMap /Identity /DW 1000 /FontDescriptor {} 0 R >>", first + 2).into_bytes(),
            format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [-200 -300 1200 1000] /ItalicAngle 0 /Ascent 900 /Descent -300 /CapHeight 727 /StemV 80 /FontFile2 {} 0 R >>", first + 3).into_bytes(),
            halopdf_testkit::stream_obj("", subset(&shapes)),
            halopdf_testkit::stream_obj("", cmap),
        ]
    }
}

pub(super) fn all_text() -> String {
    [HEADING, BELOW].into_iter().chain(ROWS).collect()
}

/// A page with `content`, whose fonts F1 and F2 have the letters used here.
pub(super) fn page(content: &str) -> Vec<u8> {
    let font = Cjk::of(&all_text());
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 6 0 R /F2 11 0 R >> /ExtGState << /G3 5 0 R >> >> >>")
        .stream("", content)
        .obj("<< /Type /ExtGState /ca 1 /BM /Normal >>")
        .objs(font.objects(6, "ABCDEF+TestSong"))
        .objs(font.objects(11, "GHIJKL+TestHei"))
        .build()
}

/// The heading, the paragraph and the row below it, as `maker` writes them.
pub(super) fn made(maker: Maker) -> Vec<u8> {
    let font = Cjk::of(&all_text());
    let rows: Vec<(f64, f64, &str)> = std::iter::once((TOP + 60.0, 18.0, HEADING))
        .chain(ROWS.into_iter().enumerate().map(|(i, row)| (TOP - LEADING * i as f64, SIZE, row)))
        .chain([(TOP - 300.0, SIZE, BELOW)])
        .collect();
    let mut out = String::new();
    match maker {
        Maker::LibreOffice => {
            // The clip of the page, but for the last two rows of the paragraph, which are in one of their own.
            out += "0.1 w\n/Artifact BMC\nq 0 0.028 611.972 791.972 re\nW* n\nEMC\n";
            for (i, (y, size, row)) in rows.iter().enumerate() {
                let clip = match i {
                    2 => format!("Q q 0 {} 611.95 40 re\nW* n\n", y - LEADING - 4.0),
                    4 => "Q q 0 0.028 611.972 791.972 re\nW* n\n".to_owned(),
                    _ => String::new(),
                };
                out += &format!("/Span<</MCID {i}>>BDC\n{clip}q 0 0 0 rg\nBT\n{LEFT} {y} Td /F1 {size} Tf<{}>Tj\nET\nQ\nEMC\n", font.codes(row));
            }
            out += "Q\n";
        }
        Maker::Quartz => {
            out += "q Q q 0 0 612 792 re W n /DeviceGray cs 0 sc\n";
            for (y, size, row) in &rows {
                // A piece of the row on its own, as those with an /ActualText are.
                let at = row.char_indices().nth(3).unwrap().0;
                let (first, rest) = row.split_at(at);
                for (x, piece) in [(0.0, first), (3.0, rest)] {
                    out += &format!("BT {size} 0 0 {size} {} {y} Tm /F1 1 Tf <{}> Tj ET\n", LEFT + x * size, font.codes(piece));
                }
            }
            out += "Q\n";
        }
        Maker::Chrome => {
            out += ".23999999 0 0 -.23999999 0 792 cm\nq\n115.625 115.625 2316.6992 3066.6992 re\nW* n\nq\n3.125 0 0 3.125 115.625 115.625 cm\n0 0 0 RG 0 0 0 rg\n/G3 gs\n";
            for (i, (y, size, row)) in rows.iter().enumerate() {
                let (x, y) = ((LEFT - 27.75) / 0.75, (792.0 - 27.75 - y) / 0.75);
                out += &format!(
                    "/NonStruct <</MCID {i} >>BDC\nBT\n/F1 {} Tf\n1 0 0 -1 {x:.4} {y:.4} Tm\n<{}> Tj\nET\nEMC\n",
                    size / 0.75,
                    font.codes(row)
                );
            }
            out += "Q\nQ\n";
        }
        Maker::Latex => {
            out += "q 1 0 0 1 72 769.89 cm 0 G 0 g BT";
            let (mut x0, mut y0) = (72.0, 769.89);
            for (y, size, row) in &rows {
                out += &format!(" /F1 {size} Tf {} {:.4} Td[<{}>]TJ", LEFT - x0, y - y0, font.codes(row));
                (x0, y0) = (LEFT, *y);
            }
            out += " ET Q\n";
        }
    }
    page(&out)
}

/// A page as it is drawn, and how much ink its letters have.
pub(super) struct Drawn {
    pub(super) width: usize,
    pub(super) pixels: Vec<[u8; 4]>,
    pub(super) ink: Ink,
    /// Each letter and its box (points, y down).
    pub(super) letters: Vec<(String, [f64; 4])>,
}

pub(super) const SCALE: f64 = 2.0;

impl Drawn {
    pub(super) fn of(bytes: Vec<u8>) -> Drawn {
        let mut renderer = PageRenderer::new(Arc::new(bytes), Default::default());
        let page = renderer.render(RenderRequest { page: 0, scale: SCALE as f32, ..Default::default() });
        let text = renderer.render(RenderRequest { page: 0, scale: 1.0, kind: RequestKind::Text, ..Default::default() }).text.unwrap();
        let letters: Vec<(String, [f64; 4])> = text.glyphs.iter().map(|g| (g.text.clone(), g.rect.map(f64::from))).collect();
        let ink = letters_ink(&page.rgba, page.width as usize, letters.iter().map(|(text, r)| (text.as_str(), r.map(|v| v * SCALE))));
        Drawn { width: page.width as usize, pixels: page.rgba.as_chunks::<4>().0.to_vec(), ink, letters }
    }

    /// How many pixels between the heights `from` and `to` (points from the bottom) are other than in `was`.
    pub(super) fn changed(&self, was: &Drawn, from: f64, to: f64) -> usize {
        let row = |y: f64| ((792.0 - y) * SCALE) as usize * self.width;
        let (a, b) = (&self.pixels[row(to)..row(from)], &was.pixels[row(to)..row(from)]);
        a.iter().zip(b).filter(|(a, b)| a != b).count()
    }

    pub(super) fn save(&self, name: &str) {
        // Looked at by hand when a test fails: `HALOPDF_TEST_PICTURES` names a folder.
        let Ok(folder) = std::env::var("HALOPDF_TEST_PICTURES") else { return };
        let mut out = format!("P6 {} {} 255\n", self.width, self.pixels.len() / self.width).into_bytes();
        out.extend(self.pixels.iter().flat_map(|p| [p[0], p[1], p[2]]));
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.ppm")), out).unwrap();
    }
}

pub(super) fn open(bytes: Vec<u8>) -> Document {
    Document::open(Arc::new(bytes)).unwrap()
}

pub(super) fn saved(doc: &Document) -> Vec<u8> {
    write_full(doc, &SaveOptions::default()).unwrap()
}

/// The letters of the page before that don't show after the change, and those typed that don't.
fn lost(was: &Drawn, is: &Drawn, typed: &str) -> Vec<String> {
    let mut want = was.ink.clone();
    for c in typed.chars().filter(|c| c.is_alphanumeric()) {
        let ink = want.get_mut(&c.to_string()).unwrap_or_else(|| panic!("{c} is on the page"));
        ink.push(ink[0]);
    }
    letters_lost(&want, &is.ink)
}

/// The tags of the page's marked content in order, and whether every `q` has its `Q`.
fn order(doc: &Document) -> Vec<String> {
    let (mut depth, mut out) = (0i32, Vec::new());
    for op in content(doc) {
        match op.as_str() {
            "q" => depth += 1,
            "Q" => depth -= 1,
            _ if op.contains("/MCID") => out.push(op.replace(' ', "")),
            _ => {}
        }
        assert!(depth >= 0, "a Q too many");
    }
    assert_eq!(depth, 0, "a q is left open");
    out
}

/// The changes a paragraph goes through, by name: the draft and its style, and what is typed.
fn changes(text: &str, joined: &str, others: &str) -> Vec<(&'static str, String, BlockStyle, &'static str)> {
    let find = |word: &str| text.find(word).map(|at| at..at + word.len()).unwrap();
    // The end of the first row and the start of the second, which are drawn anew together.
    let two_rows = "全部\n内容";
    let range = |word: &str, style: RangeStyle| BlockStyle { ranges: vec![RangeStyle { range: find(word), ..style }], ..Default::default() };
    let whole = |style: BlockStyle| (text.to_owned(), style);
    let typed = "委员会在星期一开会读完了年度报告的全部内容";
    let ((larger, a), (all_larger, b), (font, c), (spacing, d)) = (
        whole(range("委员会", RangeStyle { size: Some(28.0), ..Default::default() })),
        whole(BlockStyle { size: Some(20.0), ..Default::default() }),
        whole(range(two_rows, RangeStyle { resource: Some(others.to_owned()), ..Default::default() })),
        whole(BlockStyle { line_spacing: Some(2.5), ..Default::default() }),
    );
    let ((aligned, e), (bold, f), (moved, g), (red, h)) = (
        whole(BlockStyle { align: Some(Align::Center), ..Default::default() }),
        whole(range(two_rows, RangeStyle { bold: Some(true), ..Default::default() })),
        whole(BlockStyle { offset: Some([10.0, -60.0]), ..Default::default() }),
        whole(range(two_rows, RangeStyle { color: Some([0.7, 0.0, 0.0]), ..Default::default() })),
    );
    vec![
        ("justified", text.to_owned(), BlockStyle { align: Some(Align::Justify), ..Default::default() }, ""),
        ("larger letters", larger, a, ""),
        ("all larger", all_larger, b, ""),
        ("typing past the edge", text.replacen("年度报告的", &format!("年度报告的{typed}"), 1), BlockStyle::default(), typed),
        ("another font", font, c, ""),
        ("line spacing", spacing, d, ""),
        ("alignment", aligned, e, ""),
        ("bold", bold, f, ""),
        ("moved", moved, g, ""),
        ("colour", red, h, ""),
        ("narrower", joined.to_owned(), BlockStyle { width: Some(150.0), ..Default::default() }, ""),
    ]
}

/// Which paragraph of the page the rows are.
fn paragraph(doc: &Document) -> usize {
    let blocks = text_blocks(doc, 0).unwrap();
    blocks.iter().position(|b| b.rows.len() == 3).unwrap_or_else(|| panic!("{:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>()))
}

/// Every change, on `bytes`: the letters that no longer show, by the change's name. Nothing else on the page may change, and
/// its tags stay in order.
fn losses(case: &str, bytes: &[u8]) -> BTreeMap<&'static str, String> {
    let was = Drawn::of(bytes.to_vec());
    was.save(&format!("{case}-was"));
    let doc = open(bytes.to_vec());
    let index = paragraph(&doc);
    let block = text_blocks(&doc, 0).unwrap().swap_remove(index);
    let mut out = BTreeMap::new();
    for (name, draft, style, typed) in changes(&block.editor_text, &block.reflow_text.replace('\n', ""), "F2") {
        let mut doc = doc.clone();
        rewrite_block(&mut doc, 0, index, Some(&draft), &style).unwrap_or_else(|e| panic!("{case}, {name}: {e}"));
        assert_eq!(order(&doc), order(&open(bytes.to_vec())), "{case}, {name}: the tags");
        let is = Drawn::of(saved(&doc));
        is.save(&format!("{case}-{}", name.replace(' ', "-")));
        let lost = lost(&was, &is, typed);
        if !lost.is_empty() {
            out.insert(name, lost.concat());
        }
        assert_eq!(is.changed(&was, TOP + 50.0, 780.0), 0, "{case}, {name}: the heading");
        assert_eq!(is.changed(&was, 0.0, TOP - 280.0), 0, "{case}, {name}: the row below");
    }
    out
}

#[test]
fn every_change_leaves_all_letters_showing() {
    let all: Vec<_> = MAKERS.iter().map(|maker| (format!("{maker:?}"), losses(&format!("{maker:?}"), &made(*maker)))).collect();
    assert!(all.iter().all(|(_, lost)| lost.is_empty()), "{all:#?}");
}

/// The rows of the paragraph with operators around them: `clip` is what comes before row `i`, `end` after it.
fn rows_in(before: &str, clip: impl Fn(usize, f64) -> String, end: &str, after: &str) -> Vec<u8> {
    let font = Cjk::of(&all_text());
    let mut out = format!("q BT /F1 18 Tf {LEFT} {} Td <{}> Tj ET Q\n{before}", TOP + 60.0, font.codes(HEADING));
    for (i, row) in ROWS.iter().enumerate() {
        let y = TOP - LEADING * i as f64;
        out += &format!("{}BT /F1 {SIZE} Tf {LEFT} {y} Td <{}> Tj ET\n{end}", clip(i, y), font.codes(row));
    }
    out += after;
    out += &format!("q BT /F1 {SIZE} Tf {LEFT} {} Td <{}> Tj ET Q\n", TOP - 300.0, font.codes(BELOW));
    page(&out)
}

/// Each row in a clip of its own, one inside another, and a line drawn after the rows in the colours, the width and the clip
/// that were in force around them.
#[test]
fn rows_in_clips_of_their_own_leave_them_and_what_follows_does_not() {
    let own = |i: usize, y: f64| format!("/Span <</MCID {i}>> BDC q 0 {} 612 17 re W n\n", y - 4.0);
    let line = "200 500 m 500 340 l S\n";
    let state = "0.2 0.4 0.9 RG 3 w [6 3] 0 d 1 J 0.1 g /G3 gs ";
    let nested = |i: usize, y: f64| {
        let tight = format!("q 1 0 0 1 0 5 cm {state}0 {} 612 17 re W n\n", y - 4.0);
        if i == 0 { format!("q 0 330 612 400 re W* n\n{tight}") } else { tight }
    };
    // The last row's clip and state are left open for a line across it, which the clip lets show only there.
    let open_end = |i: usize, y: f64| {
        let close = if i == 0 { "" } else { "Q\n" };
        format!("{close}q 0 {} 612 17 re W n {state}2 Tc 0 Tc 90 Tz 100 Tz\n", y - 4.0)
    };
    // The rows, and those above and below them, one text object in one clip, whose rows start from one another.
    let font = Cjk::of(&all_text());
    let one = format!(
        "q 0 {} 612 {} re W n BT /F1 18 Tf {LEFT} {} Td <{}> Tj /F1 {SIZE} Tf 0 -60 Td <{}> Tj 0 -{LEADING} Td <{}> Tj 0 -{LEADING} Td <{}> Tj ET Q\nq BT /F1 {SIZE} Tf {LEFT} {} Td <{}> Tj ET Q\n",
        TOP - 2.0 * LEADING - 4.0,
        2.0 * LEADING + 100.0,
        TOP + 60.0,
        font.codes(HEADING),
        font.codes(ROWS[0]),
        font.codes(ROWS[1]),
        font.codes(ROWS[2]),
        TOP - 300.0,
        font.codes(BELOW)
    );
    for (case, bytes) in [
        ("one", page(&one)),
        ("own", rows_in("", own, "Q EMC\n", "")),
        ("nested", rows_in("", nested, "Q\n", &format!("{state}{line}Q\n"))),
        ("open", rows_in("", open_end, "", &format!("430 {} m 600 {} l S\nq 1 0 0 1 5 0 cm {line}Q\nQ\n", TOP - 30.0, TOP - 45.0))),
    ] {
        assert_eq!(losses(case, &bytes), BTreeMap::new(), "{case}");
    }
}

/// Rows that run up the page, each in a clip of its own, and changed as a paragraph.
#[test]
fn turned_rows_in_clips_leave_them_too() {
    let font = Cjk::of(&all_text());
    let mut out = "q 0 1 -1 0 612 0 cm\n".to_owned();
    for (i, row) in ROWS.iter().enumerate() {
        let y = 300.0 - LEADING * i as f64;
        out += &format!("q 0 {} 792 17 re W n BT /F1 {SIZE} Tf {LEFT} {y} Td <{}> Tj ET Q\n", y - 4.0, font.codes(row));
    }
    let bytes = page(&(out + "Q\n"));
    let (was, doc) = (Drawn::of(bytes.clone()), open(bytes));
    let index = paragraph(&doc);
    let text = text_blocks(&doc, 0).unwrap()[index].editor_text.clone();
    let typed = "委员会在星期一开会读完了年度报告的全部内容委员会在星期一开会读完了年度报告的全部内容";
    for (name, draft, style, typed) in [
        ("typed", text.replacen("部", &format!("部{typed}"), 1), BlockStyle::default(), typed),
        ("spacing", text.clone(), BlockStyle { line_spacing: Some(2.5), ..Default::default() }, ""),
        ("larger", text.clone(), BlockStyle { size: Some(20.0), ..Default::default() }, ""),
        ("moved", text.clone(), BlockStyle { offset: Some([40.0, 30.0]), ..Default::default() }, ""),
    ] {
        let mut doc = doc.clone();
        rewrite_block(&mut doc, 0, index, Some(&draft), &style).unwrap_or_else(|e| panic!("{name}: {e}"));
        let is = Drawn::of(saved(&doc));
        is.save(&format!("turned-{name}"));
        assert_eq!(lost(&was, &is, typed), Vec::<String>::new(), "{name}");
    }
}

/// What is drawn after the text inside the same clip, a line across it, a box and a word, stays as it is pixel for pixel: the
/// clip, the place, the colours and the rest of the state are as they were when it is drawn.
#[test]
fn what_is_drawn_after_the_text_is_as_it_was() {
    let font = Cjk::of(&all_text());
    let mut out = "0.6 0.1 0.1 rg\n".to_owned();
    for (i, row) in ROWS.iter().enumerate() {
        let (y, codes) = (TOP - LEADING * i as f64, font.codes(row));
        let shown = |y: f64| format!("q 0 {} 612 17 re W n\nBT /F1 {SIZE} Tf {LEFT} {y} Td <{codes}> Tj ET\n", y - 4.0);
        // The last one is drawn 5 points up from where it says, and has the state set around it and in it.
        out += &if i < 2 { shown(y) + "Q\n" } else { format!("0.2 0.4 0.9 RG 3 w q [6 3] 0 d 1 0 0 1 0 5 cm /G3 gs {}", shown(y - 5.0)) };
    }
    let y = TOP - LEADING * 2.0 - 5.0;
    out += &format!("450 {} m 600 {} l S 520 {} 40 30 re f\n", y + 30.0, y - 30.0, y - 10.0);
    out += &format!("BT /F1 {SIZE} Tf 1.5 Tc 1 0 0 1 450 {y} Tm <{}> Tj ET\nQ Q\n", font.codes("数字"));
    let bytes = page(&out);
    let was = Drawn::of(bytes.clone());
    let doc = open(bytes);
    let index = paragraph(&doc);
    let block = text_blocks(&doc, 0).unwrap().swap_remove(index);
    let right = |d: &Drawn| -> Vec<[u8; 4]> { d.pixels.chunks(d.width).flat_map(|row| row[(445.0 * SCALE) as usize..].to_vec()).collect() };
    for (name, draft, style, typed) in changes(&block.editor_text, &block.reflow_text.replace('\n', ""), "F2") {
        let mut doc = doc.clone();
        rewrite_block(&mut doc, 0, index, Some(&draft), &style).unwrap_or_else(|e| panic!("{name}: {e}"));
        let is = Drawn::of(saved(&doc));
        is.save(&format!("after-{}", name.replace(' ', "-")));
        assert_eq!(lost(&was, &is, typed), Vec::<String>::new(), "{name}");
        // This one is wider than the paragraph was, and reaches the other things.
        if name != "all larger" {
            let changed = right(&was).iter().zip(right(&is)).filter(|(a, b)| **a != *b).count();
            assert_eq!(changed, 0, "{name}: what is drawn after the paragraph");
        }
    }
}

/// The page `bytes` after `change`, or why it was refused; refused, the document is as it was.
fn tried(bytes: &[u8], change: impl Fn(&mut Document) -> Result<(), String>) -> Result<Drawn, String> {
    let mut doc = open(bytes.to_vec());
    let was = saved(&doc);
    match change(&mut doc) {
        Ok(()) => Ok(Drawn::of(saved(&doc))),
        Err(why) => {
            assert!(saved(&doc) == was, "a refused change leaves the document as it was");
            Err(why)
        }
    }
}

const NO_ROOM: &str = "this page shows this text only inside a fixed area, and after this change part of it would be hidden";

/// A clip that cuts the last row in half is there to hide the rest: it isn't left. A change that shows as much as there was is
/// made, one that needs more room is refused and says why.
#[test]
fn a_clip_that_cuts_letters_off_stays() {
    let half = |i: usize, y: f64| format!("q 0 {} 612 17 re W n\n", if i == 2 { y + 5.0 } else { y - 4.0 });
    let whole = |_: usize, _: f64| String::new();
    for (case, bytes, refused) in [
        // The clip cuts the last row: the others can't be drawn in it, and it can't be left.
        ("a row", rows_in("", half, "Q\n", ""), ["typing past the edge", "line spacing", "moved"].as_slice()),
        // One clip for the paragraph, which cuts its last row.
        (
            "all",
            rows_in(&format!("q 0 {} 612 60 re W n\n", TOP - 35.0), whole, "", "Q\n"),
            ["typing past the edge", "line spacing", "moved"].as_slice(),
        ),
    ] {
        let was = Drawn::of(bytes.clone());
        let doc = open(bytes.clone());
        let index = paragraph(&doc);
        let block = text_blocks(&doc, 0).unwrap().swap_remove(index);
        for (name, draft, style, _) in changes(&block.editor_text, &block.reflow_text, "F2") {
            if !refused.contains(&name) && name != "colour" {
                continue;
            }
            let out = tried(&bytes, |doc| rewrite_block(doc, 0, index, Some(&draft), &style).map(drop).map_err(|e| e.to_string()));
            match out {
                Err(why) => assert!(refused.contains(&name) && why == NO_ROOM, "{case}, {name}: {why}"),
                Ok(is) => {
                    assert!(!refused.contains(&name), "{case}, {name} is refused");
                    assert_eq!(lost(&was, &is, ""), Vec::<String>::new(), "{case}, {name}");
                }
            }
        }
    }
}

/// A clip the page itself begins with can't be left: a change that fits is made, another is refused.
#[test]
fn a_clip_of_the_whole_page_is_kept_to() {
    let bytes = rows_in(&format!("0 {} 612 90 re W n\n", TOP - 65.0), |_, _| String::new(), "", "");
    let was = Drawn::of(bytes.clone());
    let doc = open(bytes.clone());
    let index = paragraph(&doc);
    let block = text_blocks(&doc, 0).unwrap().swap_remove(index);
    let mut told = BTreeMap::new();
    for (name, draft, style, typed) in changes(&block.editor_text, &block.reflow_text.replace('\n', ""), "F2") {
        match tried(&bytes, |doc| rewrite_block(doc, 0, index, Some(&draft), &style).map(drop).map_err(|e| e.to_string())) {
            Ok(is) => assert_eq!(lost(&was, &is, typed), Vec::<String>::new(), "{name}"),
            Err(why) => {
                told.insert(name, why);
            }
        }
    }
    assert!(told.values().all(|why| why == NO_ROOM), "{told:?}");
    assert_eq!(told.keys().copied().collect::<Vec<_>>(), ["all larger", "line spacing", "moved", "narrower", "typing past the edge"]);
}

/// A row of its own that gets longer than its clip is wide, as in a table's cell, and paragraphs moved together.
#[test]
fn a_longer_line_and_paragraphs_moved_together_show_whole() {
    let cell = |_: usize, y: f64| format!("q {LEFT} {} {} 17 re W n\n", y - 4.0, SIZE * 20.0 + 2.0);
    let bytes = rows_in("", cell, "Q\n", "");
    let was = Drawn::of(bytes.clone());
    let lines = halopdf_edit::text_lines(&open(bytes.clone()), 0).unwrap();
    let last = lines.iter().position(|l| l.text.starts_with("清楚")).unwrap();
    let typed = "委员会在星期一开会读完了年度报告的全部内容";
    let is = tried(&bytes, |doc| replace_line(doc, 0, last, &format!("{}{typed}", ROWS[2])).map(drop).map_err(|e| e.to_string())).unwrap();
    is.save("line");
    assert_eq!(lost(&was, &is, typed), Vec::<String>::new());

    let doc = open(bytes.clone());
    let index = paragraph(&doc);
    let targets = [index, index + 1].map(|index| ObjectTarget { kind: ObjectKind::Text, index });
    let is = tried(&bytes, |doc| move_objects(doc, 0, &targets, [30.0, -45.0]).map(drop).map_err(|e| e.to_string())).unwrap();
    is.save("moved");
    assert_eq!(lost(&was, &is, ""), Vec::<String>::new());
    // Where the letters are is where they were, moved.
    let place = |d: &Drawn| d.letters.iter().find(|(text, _)| text == "清").unwrap().1;
    let (a, b) = (place(&was), place(&is));
    assert!((b[0] - a[0] - 30.0).abs() < 0.01 && (b[1] - a[1] - 45.0).abs() < 0.01, "{a:?} {b:?}");
}
