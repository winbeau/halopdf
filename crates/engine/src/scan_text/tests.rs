//! A page is printed in the bundled Inter, blurred, and scanned at 150 dpi with an OCR layer; an
//! edit is compared with the page as it would have been had the new text been printed on it.

use halopdf_ocr::PlacedWord;
use halopdf_render::{PageRenderer, RenderRequest, Tile};

use super::faces::{Em, stamp, thickened};
use crate::tests::page_texts;
use crate::{DocId, Edit, Session, export};

const PAPER: [f32; 3] = [0.95, 0.93, 0.88];
const INK: [f32; 3] = [0.1, 0.2, 0.5];
const SIZE: (usize, usize) = (900, 220);
const EM: f64 = 34.0;
const SCALE: f64 = 150.0 / 72.0;
/// Two lines set close, so that OCR boxes reach into the line above.
const BASES: [f64; 2] = [80.0, 118.0];

fn glyph(c: char) -> halopdf_fonts::GlyphOutline {
    if let Ok(glyph) = halopdf_fonts::glyph_at(halopdf_fonts::INTER_REGULAR, 0, &[], c) {
        return glyph;
    }
    let chinese = halopdf_fonts::CRAFT_FONTS.iter().find(|f| f.family == "LXGW WenKai Lite").expect("the build embeds craft-fonts (CRAFT_FONTS_DIR)");
    halopdf_fonts::glyph_at(chinese.bytes, 0, &[], c).unwrap()
}

/// How a page is printed and read.
#[derive(Clone, Copy)]
struct Press {
    /// How far the ink spreads past the letters' outlines (ems).
    spread: f64,
    /// How much of the ink is gone at the right edge.
    faded: f32,
    /// How tall OCR's boxes are (ems).
    boxes: f64,
    /// Whether a rule runs close over the second line, instead of the first line's text.
    ruled: bool,
    /// Where a rule runs down beside the lines, as between two cells of a table (pixels).
    beside: Option<usize>,
    /// How far red is shown to the left and blue to the right (pixels), as screens draw text.
    fringe: f64,
    /// A word OCR takes for another.
    misread: Option<(&'static str, &'static str)>,
    /// How much further apart the letters are set (ems).
    tracking: f64,
    /// How much a face nobody has differs from the one at hand: its letters bulge in the middle.
    foreign: f64,
    /// The same for the first line, when it is in another face.
    above: Option<f64>,
    /// How much further down the second line is, away from the first, and how much further right it starts (pixels).
    gap: f64,
    indent: f64,
    /// How much narrower than the face's the spaces are, and how far inside a word's ends OCR's box of
    /// it ends (ems).
    tight: f64,
    trim: f64,
}

const PLAIN: Press = Press {
    spread: 0.0,
    faded: 0.0,
    boxes: 0.95,
    ruled: false,
    beside: None,
    fringe: 0.0,
    misread: None,
    tracking: 0.0,
    foreign: 0.0,
    above: None,
    gap: 0.0,
    indent: 0.0,
    tight: 0.0,
    trim: 0.0,
};

/// The page with `lines` on it, and its words as OCR finds them.
fn printed(lines: [&str; 2]) -> (Vec<u8>, Vec<PlacedWord>) {
    printed_by(PLAIN, lines)
}

fn printed_by(press: Press, lines: [&str; 2]) -> (Vec<u8>, Vec<PlacedWord>) {
    let mut px = vec![PAPER; SIZE.0 * SIZE.1];
    let mut words = Vec::new();
    let height = SIZE.1 as f64;
    if press.ruled {
        let top = (BASES[1] - 0.9 * EM) as usize;
        for y in top..top + 2 {
            px[y * SIZE.0 + 30..y * SIZE.0 + 700].fill(INK);
        }
    }
    if let Some(x) = press.beside {
        (20..SIZE.1 - 20).for_each(|y| px[y * SIZE.0 + x..y * SIZE.0 + x + 2].fill(INK));
    }
    let places = [(BASES[0], press.above.unwrap_or(press.foreign), 0.0), (BASES[1] + press.gap, press.foreign, press.indent)];
    for (line, (base, foreign, indent)) in lines.iter().zip(places).skip(usize::from(press.ruled)) {
        let mut pen = 40.0 + indent;
        for word in line.split(' ') {
            let start = pen;
            for c in word.chars() {
                let mut g = glyph(c);
                for [x, y] in g.contours.iter_mut().flatten() {
                    *x += foreign * (6.0 * *y).sin();
                    *y *= 1.0 + 0.5 * foreign;
                }
                for (c, side) in [-1.0, 0.0, 1.0].into_iter().enumerate() {
                    let at = [pen + side * press.fringe, base];
                    let s = stamp(&thickened(&g, [press.spread; 2]), Em { across: EM, down: EM }, at, [0.9; 2]);
                    for (i, v) in s.ink.v.iter().enumerate() {
                        let (x, y) = (s.x as usize + i % s.ink.w, s.y as usize + i / s.ink.w);
                        let ink = v * (1.0 - press.faded * x as f32 / SIZE.0 as f32);
                        px[y * SIZE.0 + x][c] -= ink * (PAPER[c] - INK[c]);
                    }
                }
                pen += (g.width + press.tracking) * EM;
            }
            words.push(PlacedWord {
                text: press.misread.filter(|(right, _)| *right == word).map_or(word, |(_, wrong)| wrong).into(),
                origin: [(start + press.trim * EM) / SCALE, (height - base - 0.21 * EM) / SCALE],
                across: [(pen - start - 2.0 * press.trim * EM) / SCALE, 0.0],
                up: [0.0, press.boxes * EM / SCALE],
                confidence: None,
                source: "ocrs".into(),
            });
            pen += (glyph(' ').width - press.tight) * EM;
        }
    }
    (px.iter().flat_map(|c| [c[0], c[1], c[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect(), words)
}

fn scan(lines: [&str; 2]) -> (Session, DocId, Vec<u8>) {
    scan_by(PLAIN, lines)
}

fn scan_by(press: Press, lines: [&str; 2]) -> (Session, DocId, Vec<u8>) {
    let (rgba, words) = printed_by(press, lines);
    let (s, id) = opened(&rgba, words);
    (s, id, rgba)
}

/// The picture `rgba` as a page, with `words` its recognized text.
fn opened(rgba: &[u8], words: Vec<PlacedWord>) -> (Session, DocId) {
    let png = export::encode_png(SIZE.0 as u32, SIZE.1 as u32, rgba).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images(&[("scan.png".into(), png)]).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    // The page is the picture at one point to the pixel, whatever the picture's resolution.
    let points = f64::from(s.get(id).unwrap().info.pages[0].width) / SIZE.0 as f64 * SCALE;
    let words = words
        .into_iter()
        .map(|w| PlacedWord { origin: w.origin.map(|v| v * points), across: w.across.map(|v| v * points), up: w.up.map(|v| v * points), ..w })
        .collect();
    s.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
    (s, id)
}

/// The page of [`scan`] with its sheet fed in sideways: the picture lies on its side and the page is turned to be read.
fn sideways(lines: [&str; 2]) -> (Session, DocId) {
    let (rgba, words) = printed(lines);
    let (w, h) = SIZE;
    let mut lying = Vec::with_capacity(rgba.len());
    for y in 0..w {
        for x in 0..h {
            let at = (x * w + w - 1 - y) * 4;
            lying.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    let png = export::encode_png(h as u32, w as u32, &lying).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images(&[("scan.png".into(), png)]).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    let across = f64::from(s.get(id).unwrap().info.pages[0].width);
    let points = across / h as f64 * SCALE;
    let turned = |[x, y]: [f64; 2]| [-y * points, x * points];
    let placed = |w: PlacedWord| {
        let [x, y] = turned(w.origin);
        PlacedWord { origin: [across + x, y], across: turned(w.across), up: turned(w.up), ..w }
    };
    s.apply(id, Edit::AddOcrText { page: 0, words: words.into_iter().map(placed).collect() }).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    (s, id)
}

fn shown(s: &Session, id: DocId) -> Vec<u8> {
    let doc = s.get(id).unwrap();
    let scale = SIZE.0 as f32 / doc.info.pages[0].width;
    let out = PageRenderer::new(doc.bytes.clone(), Default::default()).render(RenderRequest { page: 0, scale, ..Default::default() });
    assert_eq!((out.error, out.width as usize, out.height as usize), (None, SIZE.0, SIZE.1));
    out.rgba.to_vec()
}

fn retype(s: &mut Session, id: DocId, from: &str, to: &str) {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let block = blocks.iter().position(|b| b.text.contains(from)).unwrap_or_else(|| panic!("{from:?} in {blocks:?}"));
    let text = blocks[block].editor_text.replace(from, to);
    s.apply(id, Edit::EditTextBlock { page: 0, block, text, style: Default::default() }).unwrap();
}

/// How far two pictures are apart, on average, over the rows `y`.
fn apart(a: &[u8], b: &[u8], y: std::ops::Range<usize>) -> f64 {
    let rows = y.start * SIZE.0 * 4..y.end * SIZE.0 * 4;
    let sum: u64 = a[rows.clone()].iter().zip(&b[rows.clone()]).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    sum as f64 / rows.len() as f64
}

const BEFORE: [&str; 2] = ["Regional programming", "group meeting notes"];

#[test]
fn an_edit_of_a_scanned_line_looks_printed_and_scanned_like_the_rest() {
    let (mut s, id, before) = scan(BEFORE);
    // Letters the line has, letters it lacks, and words after the change that move along.
    retype(&mut s, id, "meeting", "budget meeting");
    let (after, wanted) = (shown(&s, id), printed([BEFORE[0], "group budget meeting notes"]).0);
    let all = 0..SIZE.1;
    let (left, change) = (apart(&after, &wanted, all.clone()), apart(&before, &wanted, all));
    assert!(left * 8.0 < change, "{left} from the page printed so, where the edit changed {change}");
    // The line above, descenders and all, is as it was.
    let above = 0..BASES[0] as usize;
    assert_eq!(apart(&after, &before, above), 0.0);
}

/// Adds a word whose letters the line lacks to a page printed by `press`. Gives how far the page is
/// from one printed so, as a share of the change, and the ink of the new word next to what it should be.
fn added(press: Press) -> (f64, f64) {
    let (mut s, id, before) = scan_by(press, BEFORE);
    retype(&mut s, id, "notes", "notes budjak");
    let (after, wanted) = (shown(&s, id), printed_by(press, [BEFORE[0], "group meeting notes budjak"]).0);
    let above = 0..BASES[0] as usize;
    assert_eq!(apart(&after, &before, above), 0.0, "the line above is as it was");
    let all = 0..SIZE.1;
    let ink = apart(&after, &before, all.clone()) / apart(&wanted, &before, all.clone());
    (apart(&after, &wanted, all.clone()) / apart(&before, &wanted, all), ink)
}

#[test]
fn new_letters_are_as_heavy_as_the_print() {
    let (off, ink) = added(Press { spread: 0.012, ..PLAIN });
    assert!(off < 0.15 && (ink - 1.0).abs() < 0.05, "{off} off, {ink} of the ink");
}

#[test]
fn new_letters_take_the_colour_of_those_beside_them() {
    let (off, ink) = added(Press { faded: 0.3, ..PLAIN });
    assert!(off < 0.15 && (ink - 1.0).abs() < 0.08, "{off} off, {ink} of the ink");
}

#[test]
fn new_letters_have_the_fringes_of_the_print() {
    let (off, _) = added(Press { fringe: 0.5, ..PLAIN });
    assert!(off < 0.15, "{off} off");
}

#[test]
fn a_misread_word_does_not_spoil_the_size_of_new_letters() {
    let (off, _) = added(Press { misread: Some(("meeting", "meefiiing")), ..PLAIN });
    assert!(off < 0.15, "{off} off");
}

#[test]
fn new_letters_are_spaced_like_the_print() {
    let (off, _) = added(Press { tracking: 0.08, ..PLAIN });
    assert!(off < 0.15, "{off} off");
}

#[test]
fn letters_of_a_face_like_the_prints_are_as_large_and_dark_as_the_print() {
    let press = Press { spread: 0.012, foreign: 0.03, ..PLAIN };
    let (mut s, id, before) = scan_by(press, BEFORE);
    retype(&mut s, id, "notes", "notes budjak");
    let (after, wanted) = (shown(&s, id), printed_by(press, [BEFORE[0], "group meeting notes budjak"]).0);
    // The columns the new word covers, and its ink.
    let word = |page: &[u8]| {
        let new = |x: &usize| (0..SIZE.1).any(|y| page[(y * SIZE.0 + x) * 4].abs_diff(before[(y * SIZE.0 + x) * 4]) > 40);
        let (first, last) = ((0..SIZE.0).find(new).unwrap(), (0..SIZE.0).rev().find(new).unwrap());
        ((last - first) as f64, apart(page, &before, 0..SIZE.1))
    };
    let ((wide, ink), (wide_wanted, ink_wanted)) = (word(&after), word(&wanted));
    let (wide, ink) = (wide / wide_wanted, ink / ink_wanted);
    assert!((wide - 1.0).abs() < 0.06 && (ink - 1.0).abs() < 0.1, "{wide} as wide, {ink} of the ink");
}

#[test]
fn copied_letters_of_a_face_nobody_has_are_spaced_like_the_print() {
    let press = Press { foreign: 0.05, ..PLAIN };
    let (mut s, id, before) = scan_by(press, BEFORE);
    retype(&mut s, id, "notes", "monuments supreme");
    let (after, wanted) = (shown(&s, id), printed_by(press, [BEFORE[0], "group meeting monuments supreme"]).0);
    let off = apart(&after, &wanted, 0..SIZE.1) / apart(&before, &wanted, 0..SIZE.1);
    assert!(off < 0.35, "{off} off");
}

/// The second line of a page in a face nobody has, its last word changed to one whose "a" and "l"
/// only the first line has, `title` in the face `above`; and how far it is from one printed so, as a
/// share of the change.
fn borrowing(title: &str, above: f64) -> (Vec<u8>, f64) {
    let press = Press { foreign: 0.05, above: Some(above), gap: 60.0, ..PLAIN };
    let (mut s, id, before) = scan_by(press, [title, BEFORE[1]]);
    retype(&mut s, id, "notes", "alarm");
    let (after, wanted) = (shown(&s, id), printed_by(press, [title, "group meeting alarm"]).0);
    let below = BASES[1] as usize + 15..SIZE.1;
    let off = apart(&after, &wanted, below.clone()) / apart(&before, &wanted, below.clone());
    (after[below.start * SIZE.0 * 4..].to_vec(), off)
}

#[test]
fn a_line_borrows_letters_of_its_own_type_from_the_page() {
    let (lent, drawn) = (borrowing("Regional programming", 0.05).1, borrowing("Requiring opponent", 0.05).1);
    assert!(lent * 2.0 < drawn, "{lent} off with letters lent, {drawn} without");
}

#[test]
fn a_line_borrows_no_letters_of_another_type() {
    assert!(borrowing("Regional programming", -0.05).0 == borrowing("Requiring opponent", -0.05).0);
}

#[test]
fn a_box_far_taller_than_its_line_takes_no_other_lines_ink() {
    let (off, _) = added(Press { boxes: 1.5, ..PLAIN });
    assert!(off < 0.15, "{off} off");
}

#[test]
fn a_rule_over_a_line_is_not_its_ink() {
    let (off, _) = added(Press { ruled: true, ..PLAIN });
    assert!(off < 0.15, "{off} off");
}

#[test]
fn an_edited_scan_stays_text_over_a_scan() {
    let (mut s, id, before) = scan(BEFORE);
    let pictures = |s: &Session| s.get(id).unwrap().editable_objects(0).unwrap().iter().filter(|o| o.content_type == "image").count();
    let count = pictures(&s);
    retype(&mut s, id, "notes", "minutes");
    let blocks = s.get(id).unwrap().text_blocks(0);
    assert!(blocks.iter().all(|b| b.invisible), "{blocks:?}");
    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join(" "), "Regional programming group meeting minutes");
    assert_eq!(pictures(&s), count, "the changed piece isn't a picture of its own");
    // Changing it back shows what was there, near enough.
    let changed = apart(&shown(&s, id), &before, 0..SIZE.1);
    retype(&mut s, id, "minutes", "notes");
    assert!(apart(&shown(&s, id), &before, 0..SIZE.1) * 6.0 < changed);
    s.undo(id).unwrap();
    s.undo(id).unwrap();
    assert_eq!(shown(&s, id), before);
}

/// What a user does with a scanned certificate: change a word, save, open the file again, change it
/// once more and take that back.
#[test]
fn a_chinese_scan_is_edited_saved_and_edited_again() {
    let (heading, line) = ("全国程序设计大赛获奖名单", "程序设计竞赛参赛证书");
    let (mut s, id, before) = scan([heading, line]);
    let says = |s: &Session, id: DocId, line: &str| {
        let blocks: Vec<String> = s.get(id).unwrap().text_blocks(0).into_iter().map(|b| b.text).collect();
        assert_eq!(blocks.concat(), format!("{heading}{line}"));
        assert_eq!(page_texts(s, id)[0].split_whitespace().collect::<String>(), format!("{heading}{line}"));
    };
    says(&s, id, line);
    retype(&mut s, id, "参赛", "获奖");
    let (after, wanted) = (shown(&s, id), printed([heading, "程序设计竞赛获奖证书"]).0);
    let off = apart(&after, &wanted, 0..SIZE.1) / apart(&before, &wanted, 0..SIZE.1);
    assert!(off < 0.15, "{off} off");
    says(&s, id, "程序设计竞赛获奖证书");

    let mut again = Session::new();
    let id = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    assert_eq!(shown(&again, id), after);
    says(&again, id, "程序设计竞赛获奖证书");
    retype(&mut again, id, "获奖证书", "参赛证书");
    says(&again, id, line);
    let (left, change) = (apart(&shown(&again, id), &before, 0..SIZE.1), apart(&after, &before, 0..SIZE.1));
    assert!(left * 5.0 < change, "{left} from the first page, where the edit changed {change}");
    again.undo(id).unwrap();
    assert_eq!(shown(&again, id), after);
    says(&again, id, "程序设计竞赛获奖证书");
}

/// What is shown while a draft is typed is what the page shows once it is applied, to the pixel, at any zoom and on a
/// page whose sheet was scanned sideways.
#[test]
fn a_draft_is_drawn_as_the_page_shows_it_once_applied() {
    let (s, id, _) = scan(BEFORE);
    let (lying, lying_id) = sideways(BEFORE);
    for (how, mut s, id) in [("upright", s, id), ("sideways", lying, lying_id)] {
        let (block, draft, scan) = {
            let doc = s.get(id).unwrap();
            let blocks = doc.text_blocks(0);
            let block = blocks.iter().position(|b| b.text.contains("notes")).unwrap();
            let scan = doc.scan_text_job(0, block).unwrap()(&mut |_| ());
            (block, blocks[block].editor_text.replace("notes", "minutes"), scan)
        };
        let set = scan.and_then(|scan| scan.compose(&draft)).unwrap_or_else(|| panic!("scanned {how}, the line is redrawn"));
        let mut drawn = Vec::new();
        for scale in [0.7, 1.0, 1.27, 2.54, 5.3] {
            let doc = s.get(id).unwrap();
            let (whole, picture) = doc.draw_scan_draft(0, &set, scale, None).unwrap();
            // The left half of it and some of the page round that.
            let half = Tile { x: whole.x.saturating_sub(5), y: whole.y.saturating_sub(5), w: whole.w / 2, h: whole.h + 10 };
            let part = doc.draw_scan_draft(0, &set, scale, Some(half)).unwrap();
            assert_eq!((part.0.x, part.0.y, part.0.h), (whole.x, whole.y, whole.h));
            assert_eq!(part.0.x + part.0.w, half.x + half.w);
            assert!(doc.draw_scan_draft(0, &set, scale, Some(Tile { x: whole.x + whole.w, ..whole })).is_none(), "none of it is there");
            drawn.extend([(scale, (whole, picture)), (scale, part)]);
        }
        s.apply(id, Edit::EditTextBlock { page: 0, block, text: draft, style: Default::default() }).unwrap();
        let bytes = s.get(id).unwrap().bytes.clone();
        for (scale, (tile, picture)) in drawn {
            let mut page = PageRenderer::new(bytes.clone(), Default::default());
            let there = page.render(RenderRequest { page: 0, tile: Some(tile), scale, ..Default::default() });
            assert_eq!((picture.width, picture.height), (there.width, there.height));
            let apart = picture.rgba.iter().zip(there.rgba.iter()).map(|(a, b)| a.abs_diff(*b)).max();
            assert_eq!(apart, Some(0), "scanned {how}, at {scale} pixels per point");
        }
    }
}

/// A page scanned askew: its words are boxed level, as the recognizer does. A line is changed along its slant, and
/// everything but the changed word keeps the pixels it had.
#[test]
fn a_line_scanned_askew_is_changed_along_its_slant() {
    let (w, h) = SIZE;
    let turned = |rgba: &[u8], slant: f64| {
        let scan =
            super::pixels::Picture { w, h, px: rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.0)).collect() };
        let turned = super::slant::Turn::new(-slant, [0.5 * w as f64, 0.5 * h as f64]).levelled(&scan);
        turned.px.iter().flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| (v * 255.0).round() as u8)).collect::<Vec<u8>>()
    };
    let lines = ["Regional programming", "group meeting minutes"];
    for slant in [0.0, 0.012, 0.02, 0.035, -0.052, 0.07, -0.1] {
        let (rgba, words) = printed(BEFORE);
        let (scanned, wanted) = (turned(&rgba, slant), turned(&printed(lines).0, slant));
        // Boxed as high as a letter, and as high as all the line reaches.
        for reach in [0.0, 0.5 * f64::abs(slant) * 330.0] {
            let words = words.iter().cloned().map(|word| {
                // The lines reach from 40 to about 370: where their middle went, the page's corner being at the bottom.
                let down = slant * (205.0 - 0.5 * w as f64) / SCALE;
                PlacedWord { origin: [word.origin[0], word.origin[1] - down - reach / SCALE], up: [0.0, word.up[1] + 2.0 * reach / SCALE], ..word }
            });
            let (mut s, id) = opened(&scanned, words.collect());
            let before = shown(&s, id);
            let case = format!("slanted by {slant}, boxed {reach} higher");
            let says = |s: &Session| s.get(id).unwrap().text_blocks(0).iter().map(|b| (b.invisible, b.text.clone())).collect::<Vec<_>>();
            let text: Vec<_> = says(&s).into_iter().map(|(hidden, text)| (hidden, text.replace("notes", "minutes"))).collect();
            let doc = s.get(id).unwrap();
            let block = doc.text_blocks(0).iter().position(|b| b.text.contains("notes")).unwrap();
            let set = doc.scan_text_job(0, block).unwrap()(&mut |_| ()).unwrap().compose(&doc.text_blocks(0)[block].editor_text).unwrap();
            for c in &set.chars {
                let [top, bottom, _] = set.rows[c.row];
                assert!(top <= c.rect[1] + 0.01 && c.rect[3] <= bottom + 0.01, "{case}: {c:?} is in its row {:?}", set.rows[c.row]);
            }
            assert!(most_apart(&foretold(&s, id, "notes", "notes"), &before) <= 1, "{case}: a draft that changes nothing shows the page as it is");
            // The last letter is as much lower than the first as the line falls.
            let row = set.chars.last().unwrap().row;
            let mut ends = set.chars.iter().filter(|c| c.row == row);
            let (first, last) = (ends.next().unwrap().rect, ends.next_back().unwrap().rect);
            let falls = if slant.abs() > 0.015 { slant } else { 0.0 };
            assert!((last[1] - first[1] - falls * (last[0] - first[0])).abs() < 1.0, "{case}: from {first:?} to {last:?}");
            let expected = foretold(&s, id, "notes", "minutes");
            retype(&mut s, id, "notes", "minutes");
            let after = shown(&s, id);
            assert!(most_apart(&after, &expected) <= 1, "{case}: the page shows what was foretold");
            let left = apart(&after, &wanted, 0..h) / apart(&before, &wanted, 0..h);
            assert!(left < 0.2, "{case}: {left} left");
            assert_eq!(says(&s), text, "{case}");
        }
    }
}

#[test]
fn deleting_a_scanned_line_leaves_paper() {
    let (mut s, id, _) = scan(BEFORE);
    let blocks = s.get(id).unwrap().text_blocks(0);
    let block = blocks.iter().position(|b| b.text.contains("group")).unwrap();
    let left = blocks[block].editor_text.lines().filter(|l| !l.contains("group")).collect::<Vec<_>>().join("\n");
    s.apply(id, Edit::EditTextBlock { page: 0, block, text: left, style: Default::default() }).unwrap();
    let paper = PAPER.map(|v| (v * 255.0).round() as u8);
    let below = BASES[0] as usize + 12;
    let after = shown(&s, id);
    let stained = after[below * SIZE.0 * 4..].chunks(4).filter(|p| p.iter().zip(paper).any(|(a, b)| a.abs_diff(b) > 6)).count();
    assert_eq!(stained, 0);
}

/// Words set so close that only OCR's narrow boxes tell them apart still have the space between them
/// after an edit: search and copy go by it.
#[test]
fn a_narrow_space_stays_a_space() {
    for (tight, trim) in [(0.0, 0.0), (0.12, 0.05), (0.24, 0.12)] {
        let press = Press { tight, trim, ..PLAIN };
        let (mut s, id, _) = scan_by(press, BEFORE);
        let says = |s: &Session, line: &str| {
            let blocks: Vec<String> = s.get(id).unwrap().text_blocks(0).into_iter().map(|b| b.text).collect();
            assert!(blocks.iter().any(|b| b == line), "{tight} {trim}: {blocks:?}");
            let text = page_texts(s, id).remove(0);
            assert!(text.contains(line), "{tight} {trim}: {text:?}");
        };
        says(&s, "group meeting notes");
        retype(&mut s, id, "notes", "minutes");
        says(&s, "group meeting minutes");
    }
}

/// The invisible text numbers its characters from 1, so with enough of them one is 32, which in
/// other fonts is the space.
#[test]
fn a_word_whose_letter_is_numbered_like_a_space_keeps_its_box() {
    let word = |text: &str, x: f64| PlacedWord {
        text: text.into(),
        origin: [x, 40.0],
        across: [60.0, 0.0],
        up: [0.0, 12.0],
        confidence: None,
        source: "ocrs".into(),
    };
    let (mut s, id, _) = scan(BEFORE);
    let first: String = ('0'..='9').chain('A'..='U').collect();
    s.apply(id, Edit::AddOcrText { page: 0, words: vec![word(&first, 20.0), word("oz", 90.0), word("\u{4e2d}", 160.0)] }).unwrap();
    let cos = halopdf_cos::Document::open(s.get(id).unwrap().bytes.clone()).unwrap();
    let blocks = s.get(id).unwrap().text_blocks(0);
    let found =
        (0..blocks.len()).filter_map(|b| halopdf_edit::text::ocr_words(&cos, 0, b).unwrap()).flatten().flatten().find(|w| w.text == "oz").unwrap();
    assert!((found.rect[0] - 90.0).abs() < 1.0 && (found.rect[2] - 150.0).abs() < 1.0, "{found:?}");
}

/// The pictures laid over the scan, and the streams the page is made of.
fn patches(s: &Session, id: DocId) -> (usize, usize) {
    let doc = halopdf_cos::Document::open(s.save_bytes(id).unwrap()).unwrap();
    let page = halopdf_model::pages(&doc).swap_remove(0);
    let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap();
    let images = resources.get(b"XObject").and_then(|x| doc.dict(x)).unwrap();
    let streams = page.dict.get(b"Contents").map(|c| doc.resolve(c).as_array().map_or(1, Vec::len)).unwrap();
    (images.iter().filter(|(name, _)| name.starts_with(b"PCScan")).count(), streams)
}

/// What the page has to show after `text` with `from` changed `to`: as it is now, but for the picture
/// that is laid over it.
fn foretold(s: &Session, id: DocId, from: &str, to: &str) -> Vec<u8> {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let block = blocks.iter().position(|b| b.text.contains(from)).unwrap();
    let read = s.get(id).unwrap().scan_text_job(0, block).unwrap()(&mut |_| {}).unwrap();
    let patch = read.compose(&blocks[block].editor_text.replace(from, to)).unwrap().patch;
    let scale = SIZE.0 as f64 / f64::from(s.get(id).unwrap().info.pages[0].width);
    let [x, y] = [patch.matrix[4] * scale, SIZE.1 as f64 - (patch.matrix[5] + patch.matrix[3]) * scale].map(|v| v.round() as usize);
    let mut page = shown(s, id);
    for (row, pixels) in patch.rgb.chunks_exact(patch.width as usize * 3).enumerate() {
        for (column, rgb) in pixels.as_chunks::<3>().0.iter().enumerate() {
            let at = ((y + row) * SIZE.0 + x + column) * 4;
            page[at..at + 3].copy_from_slice(rgb);
        }
    }
    page
}

fn most_apart(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

/// Words of a scan changed again and again, longer and shorter: one picture lies over them, however
/// often, and what it isn't laid over stays as it was. Undo and redo go through every state.
#[test]
fn changing_scanned_words_again_replaces_the_picture_of_the_last_change() {
    let (mut s, id, before) = scan(BEFORE);
    let words = ["notes", "minutes", "a", "programming notes", "gypsum", "notes", "minutes of the group", "notes"];
    let (mut states, mut sizes) = (vec![before], Vec::new());
    let mut streams = 0;
    for pair in words.windows(2) {
        let expected = foretold(&s, id, pair[0], pair[1]);
        retype(&mut s, id, pair[0], pair[1]);
        let now = shown(&s, id);
        assert!(most_apart(&now, &expected) <= 1, "{pair:?}: {} off", most_apart(&now, &expected));
        let (pictures, all) = patches(&s, id);
        assert_eq!(pictures, 1, "{pair:?}");
        streams = if sizes.is_empty() { all } else { streams };
        assert_eq!(all, streams, "{pair:?}: no more streams than after the first change");
        sizes.push(s.save_bytes(id).unwrap().len());
        states.push(now);
    }
    assert!(sizes.iter().all(|size| *size < sizes[0] + sizes[0] / 2), "{sizes:?}");
    for state in states.iter().rev().skip(1) {
        s.undo(id).unwrap();
        assert!(shown(&s, id) == *state, "undone");
    }
    for state in &states[1..] {
        s.redo(id).unwrap();
        assert!(shown(&s, id) == *state, "done again");
    }

    // The same in a file that was saved and opened again.
    let mut again = Session::new();
    let id = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    let expected = foretold(&again, id, "notes", "minutes");
    retype(&mut again, id, "notes", "minutes");
    assert!(most_apart(&shown(&again, id), &expected) <= 1);
    assert_eq!(patches(&again, id).0, 1);
}

/// Something drawn over the page after a change isn't covered by the picture of that change when it is
/// changed again.
#[test]
fn what_is_drawn_over_a_changed_scan_stays_on_top() {
    let (mut s, id, _) = scan(BEFORE);
    retype(&mut s, id, "notes", "minutes of the group");
    let settings = halopdf_edit::Watermark { text: "DRAFT".into(), opacity: 1.0, behind: false, ..Default::default() };
    s.apply(id, Edit::AddWatermark { pages: vec![0], settings, replace: false, file: None }).unwrap();
    let expected = foretold(&s, id, "minutes of the group", "a");
    retype(&mut s, id, "minutes of the group", "a");
    assert!(most_apart(&shown(&s, id), &expected) <= 1, "{}", most_apart(&shown(&s, id), &expected));
}

/// Numbers of a table: the comma of one hangs lower than its digits do, and the rule beside it is near. The comma goes with
/// the digits, and the rule stays.
#[test]
fn the_comma_of_a_number_is_its_own_and_the_rule_beside_it_is_not() {
    // As wide as the number is, and a little.
    let wide = |text: &str| 40.0 + text.chars().map(|c| glyph(c).width).sum::<f64>() * EM;
    let rows = ["4,999.00", "1,280.00"];
    let press = Press { beside: Some((wide(rows[1]) + 0.3 * EM) as usize), gap: 30.0, ..PLAIN };
    for (from, to) in [("1,280.00", "8,820.00"), ("1,280.00", "80.00"), ("1,280.00", "2,1.80")] {
        let (mut s, id, before) = scan_by(press, rows);
        retype(&mut s, id, from, to);
        let (after, wanted) = (shown(&s, id), printed_by(press, [rows[0], to]).0);
        let off = apart(&after, &wanted, 0..SIZE.1) / apart(&before, &wanted, 0..SIZE.1);
        assert!(off < 0.2, "{to}: {off} off");
        // The rule, as it was scanned.
        let rule = press.beside.unwrap();
        let far =
            (0..SIZE.1).flat_map(|y| (rule..rule + 2).map(move |x| (y * SIZE.0 + x) * 4)).filter(|i| after[*i].abs_diff(before[*i]) > 1).count();
        assert_eq!(far, 0, "{to}: the rule is as it was");
    }
}

/// The numbers of a column end at one place: one that gets longer or shorter still does, and the digits it keeps at its end
/// stay the scan's own, where they were. A name still starts where it did.
#[test]
fn a_scanned_number_still_ends_where_its_column_does() {
    let wide = |text: &str| text.chars().map(|c| glyph(c).width).sum::<f64>() * EM;
    let press = Press { gap: 30.0, ..PLAIN };
    // Numbers of one width end at one place as much as they start at one: the first is longer.
    let rows = ["14,999.00", "1,280.00"];
    let column = |second: &str| Press { indent: wide(rows[0]) - wide(second), ..press };
    // In the last one a single digit changes, and that by less than a pixel in width: that the letters before it move by whole
    // pixels weighs more there.
    for (from, to, most) in [("1,280.00", "12,800.00", 0.25), ("1,280.00", "280.00", 0.25), ("1,280.00", "1,980.00", 0.4)] {
        let (mut s, id, before) = scan_by(column(rows[1]), rows);
        retype(&mut s, id, from, to);
        let (after, wanted) = (shown(&s, id), printed_by(column(to), [rows[0], to]).0);
        let off = apart(&after, &wanted, 0..SIZE.1) / apart(&before, &wanted, 0..SIZE.1);
        assert!(off < most, "{to}: {off} off");
        // What both end in.
        let cents = (40.0 + wide(rows[0]) - wide(".00") + 1.0) as usize;
        let far = (0..SIZE.1).flat_map(|y| (cents..SIZE.0).map(move |x| (y * SIZE.0 + x) * 4)).filter(|i| after[*i].abs_diff(before[*i]) > 1).count();
        assert_eq!(far, 0, "{to}: the cents are as they were");
    }
    let names = ["Filing cabinet", "Printer"];
    let (mut s, id, before) = scan_by(press, names);
    retype(&mut s, id, "Printer", "Printer paper");
    let wanted = printed_by(press, [names[0], "Printer paper"]).0;
    let off = apart(&shown(&s, id), &wanted, 0..SIZE.1) / apart(&before, &wanted, 0..SIZE.1);
    assert!(off < 0.2, "{off} off");
}
