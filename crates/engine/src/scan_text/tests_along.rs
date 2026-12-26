//! Pages with text in any direction, in layers of ink, and with every word where it is in the text layer: one word is
//! changed, and the page compared with the same page printed with the other word.

use halopdf_fonts::GlyphOutline;
use halopdf_ocr::PlacedWord;
use halopdf_render::{PageRenderer, RenderRequest};

use super::faces::{Em, stamp, thickened};
use crate::{DocId, Edit, Session, export};

const PAPER: [f32; 3] = [0.95, 0.94, 0.91];
const BLACK: [f32; 3] = [0.09, 0.09, 0.11];
const SIZE: (usize, usize) = (1000, 800);
/// Points to the pixel.
const POINT: f64 = 72.0 / 150.0;

/// How a layer of ink goes over what is under it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ink {
    /// It hides so much of it.
    Hides(f32),
    /// It is seen through, as a seal is.
    Through(f32),
}

/// A row of text on the page.
#[derive(Clone, Copy, Debug)]
struct Row {
    text: &'static str,
    /// Where its baseline starts (pixels), and how much it falls (degrees, clockwise).
    at: [f64; 2],
    falls: f64,
    em: f64,
    colour: [f32; 3],
    ink: Ink,
    /// How much thicker than its face it is printed (ems, on each side of a stroke).
    spread: f64,
    /// How far its letters are bent out of the shape of any typeface.
    bent: f64,
    /// Its ink is worn off in places, and dark in others.
    worn: bool,
}

const fn row(text: &'static str, at: [f64; 2], falls: f64) -> Row {
    Row { text, at, falls, em: 34.0, colour: BLACK, ink: Ink::Hides(1.0), spread: 0.01, bent: 0.0, worn: false }
}

/// A pale mark that says "internal use only" all over the page, and lines of text over it.
fn marked(colour: [f32; 3], ink: Ink) -> Vec<Row> {
    let mark = |at| Row { em: 44.0, colour, ink, spread: 0.03, ..row("仅供内部使用", at, -35.0) };
    let mut rows: Vec<Row> = (0..12).map(|k| mark([-60.0 + 250.0 * f64::from(k % 4), 420.0 + 170.0 * f64::from(k / 4)])).collect();
    let text = ["活动面向全体学员开放报名", "每位学员最多选择两门课程", "上课地点在东楼二层请准时", "课程结束后统一组织考核"];
    rows.extend(text.into_iter().zip(0..).map(|(text, k)| row(text, [120.0, 250.0 + 90.0 * f64::from(k)], 0.0)));
    rows
}

fn face(chinese: bool) -> &'static [u8] {
    if !chinese {
        return halopdf_fonts::INTER_REGULAR;
    }
    halopdf_fonts::CRAFT_FONTS.iter().find(|f| f.family == "LXGW WenKai Lite").expect("the build embeds craft-fonts (CRAFT_FONTS_DIR)").bytes
}

fn glyph(c: char) -> GlyphOutline {
    halopdf_fonts::glyph_at(face(false), 0, &[], c).or_else(|_| halopdf_fonts::glyph_at(face(true), 0, &[], c)).unwrap()
}

/// `glyph` turned by `falls` degrees, clockwise as it is seen.
fn turned(mut glyph: GlyphOutline, falls: f64) -> GlyphOutline {
    let (sin, cos) = falls.to_radians().sin_cos();
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in glyph.contours.iter_mut().flatten() {
        *p = [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin];
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    glyph.bbox = if glyph.contours.is_empty() { [0.0; 4] } else { b };
    glyph
}

/// How much of each pixel the ink of `row` covers.
fn cover(row: &Row) -> Vec<f32> {
    let mut cover = vec![0.0f32; SIZE.0 * SIZE.1];
    let (sin, cos) = row.falls.to_radians().sin_cos();
    let mut pen = 0.0;
    for c in row.text.chars() {
        let mut g = glyph(c);
        for [x, y] in g.contours.iter_mut().flatten() {
            *x += row.bent * (6.0 * *y).sin();
            *y *= 1.0 + 0.5 * row.bent;
        }
        let at = [row.at[0] + pen * cos, row.at[1] + pen * sin];
        pen += g.width * row.em;
        let s = stamp(&turned(thickened(&g, [row.spread; 2]), row.falls), Em { across: row.em, down: row.em }, at, [0.9; 2]);
        for (i, v) in s.ink.v.iter().enumerate() {
            let (x, y) = (s.x + (i % s.ink.w) as i64, s.y + (i / s.ink.w) as i64);
            if (0..SIZE.0 as i64).contains(&x) && (0..SIZE.1 as i64).contains(&y) {
                cover[y as usize * SIZE.0 + x as usize] += v;
            }
        }
    }
    let left = |i: usize| {
        let mut state = ((i % SIZE.0 / 4) as u64 * 0x9e37_79b9 + (i / SIZE.0 / 4) as u64 * 0x85eb_ca87 + 1).wrapping_mul(0x2545_f491_4f6c_dd1d);
        state ^= state >> 29;
        if row.worn { 0.25 + 0.75 * (state % 1000) as f32 / 1000.0 } else { 1.0 }
    };
    cover.iter().enumerate().map(|(i, v)| v.min(1.0) * left(i)).collect()
}

/// The page with `rows` on it, one over the other, on paper whose pixels are off by up to `grain`.
fn printed(rows: &[Row], grain: f32) -> Vec<u8> {
    let mut px = vec![PAPER; SIZE.0 * SIZE.1];
    for row in rows {
        for (p, v) in px.iter_mut().zip(cover(row)).filter(|(_, v)| *v > 0.0) {
            *p = [0, 1, 2].map(|c| match row.ink {
                Ink::Hides(much) => p[c] * (1.0 - v * much) + row.colour[c] * v * much,
                Ink::Through(much) => p[c] * (1.0 - v * much * (1.0 - row.colour[c])),
            });
        }
    }
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut speck = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        grain * ((state >> 40) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0)
    };
    px.iter()
        .flat_map(|c| {
            let off = speck();
            [c[0] + off, c[1] + off, c[2] + off, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect()
}

/// The words of `rows`, each in its own box, `off` degrees out.
fn words(rows: &[Row], off: f64) -> Vec<PlacedWord> {
    let mut out = Vec::new();
    for row in rows {
        let (sin, cos) = row.falls.to_radians().sin_cos();
        let mut pen = 0.0;
        for word in row.text.split(' ') {
            let start = pen;
            pen += word.chars().map(|c| glyph(c).width).sum::<f64>() * row.em;
            let place = |along: f64, up: f64| [row.at[0] + along * cos + up * sin, row.at[1] + along * sin - up * cos];
            let (high, low) = (0.8 * row.em, -0.2 * row.em);
            let middle = place(0.5 * (start + pen), 0.5 * (high + low));
            let (sin, cos) = (row.falls + off).to_radians().sin_cos();
            let across = [(pen - start) * cos * POINT, -(pen - start) * sin * POINT];
            let up = [(high - low) * sin * POINT, (high - low) * cos * POINT];
            let middle = [middle[0] * POINT, (SIZE.1 as f64 - middle[1]) * POINT];
            let origin = [0, 1].map(|k: usize| middle[k] - 0.5 * (across[k] + up[k]));
            out.push(PlacedWord { text: word.into(), origin, across, up, confidence: None, source: "ppocr".into() });
            pen += glyph(' ').width * row.em;
        }
    }
    out
}

fn opened(rows: &[Row], grain: f32, off: f64) -> (Session, DocId) {
    saying(rows, words(rows, off), grain)
}

/// The page with `rows` on it and `words` in its text layer.
fn saying(rows: &[Row], words: Vec<PlacedWord>, grain: f32) -> (Session, DocId) {
    let png = export::encode_png(SIZE.0 as u32, SIZE.1 as u32, &printed(rows, grain)).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images_with_resolution(&[("scan.png".into(), png)], crate::ImageResolution::Dpi(150.0)).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    s.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
    (s, id)
}

fn shown(s: &Session, id: DocId) -> Vec<u8> {
    let doc = s.get(id).unwrap();
    let scale = (SIZE.0 as f64 / f64::from(doc.info.pages[0].width)) as f32;
    let out = PageRenderer::new(doc.bytes.clone(), Default::default()).render(RenderRequest { page: 0, scale, ..Default::default() });
    assert_eq!((out.error, out.width as usize, out.height as usize), (None, SIZE.0, SIZE.1));
    out.rgba.to_vec()
}

/// The paragraph that says `says`; of several the one nearest to where `row` is.
fn block(s: &Session, id: DocId, says: &str, row: &Row) -> (usize, String) {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let at = [row.at[0] * POINT, (SIZE.1 as f64 - row.at[1]) * POINT];
    let off = |b: &halopdf_edit::TextBlock| (b.frame.origin[0] - at[0]).hypot(b.frame.origin[1] - at[1]);
    let found = (0..blocks.len()).filter(|i| blocks[*i].editor_text.contains(says)).min_by(|a, b| off(&blocks[*a]).total_cmp(&off(&blocks[*b])));
    let found = found.unwrap_or_else(|| panic!("{says:?} in {:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>()));
    (found, blocks[found].editor_text.clone())
}

fn retype(s: &mut Session, id: DocId, row: &Row, from: &str, to: &str) {
    let (block, text) = block(s, id, from, row);
    s.apply(id, Edit::EditTextBlock { page: 0, block, text: text.replacen(from, to, 1), style: Default::default() }).unwrap();
}

/// How far two pages are apart in all.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum()
}

/// Write pages under each other to the folder `HALOPDF_SCAN_OUT` names, for a look at them.
fn keep(name: &str, pages: &[&[u8]]) {
    let Some(dir) = std::env::var_os("HALOPDF_SCAN_OUT") else { return };
    let all = pages.concat();
    let png = export::encode_png(SIZE.0 as u32, (SIZE.1 * pages.len()) as u32, &all).unwrap();
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).unwrap();
}

/// How a change came out: how far the page is from one printed so, as a share of the change; and how much of the other ink the
/// changed letters covered is missing where they are gone, 0 none and 1 all of it.
#[derive(Clone, Copy, Debug)]
struct Outcome {
    error: f64,
    gap: f64,
}

/// Change `old` for `new` in row `index` of `rows`. Whatever is further from the row than its letters are high keeps its pixels,
/// and so do the letters before the change; the words lie as they did, and a file saved and opened again shows the same.
fn changed(name: &str, rows: &[Row], index: usize, old: &'static str, new: &str) -> Outcome {
    changed_on(0.0, name, rows, index, old, new)
}

fn changed_on(grain: f32, name: &str, rows: &[Row], index: usize, old: &'static str, new: &str) -> Outcome {
    let (mut s, id) = opened(rows, grain, 0.0);
    let before = shown(&s, id);
    let own = rows[index];
    let text: String = own.text.replacen(old, new, 1);
    let mut other = rows.to_vec();
    other[index].text = String::leak(text.clone());
    let wanted = printed(&other, grain);
    let hidden = |s: &Session| {
        let says = |b: &halopdf_edit::TextBlock| (b.editor_text.split_whitespace().collect::<String>(), b.invisible);
        s.get(id).unwrap().text_blocks(0).iter().map(says).collect::<Vec<_>>()
    };
    let mut texts = hidden(&s);
    let changes = block(&s, id, old, &own).0;
    texts[changes].0 = texts[changes].0.replacen(old, new, 1);
    retype(&mut s, id, &own, old, new);
    let after = shown(&s, id);
    keep(name, &[&before, &after, &wanted]);
    assert_eq!(hidden(&s), texts, "{name}");
    assert!(texts.iter().all(|(_, hidden)| *hidden), "{name}: nothing is typed over the scan");
    let (found, _) = block(&s, id, &text, &own);
    let frame = s.get(id).unwrap().text_blocks(0)[found].frame;
    let falls = -frame.along[1].atan2(frame.along[0]).to_degrees();
    assert!(((falls - own.falls + 540.0).rem_euclid(360.0) - 180.0).abs() < 0.3, "{name}: the words fall by {falls}, the row by {}", own.falls);
    let (sin, cos) = own.falls.to_radians().sin_cos();
    let kept: f64 = own.text[..own.text.find(old).unwrap()].chars().map(|c| glyph(c).width).sum::<f64>() * own.em;
    for i in 0..SIZE.0 * SIZE.1 {
        let p = [(i % SIZE.0) as f64 + 0.5 - own.at[0], (i / SIZE.0) as f64 + 0.5 - own.at[1]];
        let (along, down) = (p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin);
        if down.abs() > 1.4 * own.em || along < kept - 0.3 * own.em {
            assert_eq!(before[i * 4..i * 4 + 3], after[i * 4..i * 4 + 3], "{name}: {} {}", i % SIZE.0, i / SIZE.0);
        }
    }
    let mut again = Session::new();
    let saved = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    assert_eq!(apart(&shown(&again, saved), &after), 0.0, "{name}: opened again");
    s.undo(id).unwrap();
    assert_eq!(apart(&shown(&s, id), &before), 0.0, "{name}: undone");
    // Where the letters are gone from other ink.
    let (was, is) = (cover(&own), cover(&other[index]));
    let others: Vec<Vec<f32>> = rows.iter().enumerate().filter(|(i, r)| *i != index && r.colour != own.colour).map(|(_, r)| cover(r)).collect();
    let gone: Vec<usize> = (0..was.len()).filter(|i| was[*i] > 0.5 && is[*i] < 0.02 && others.iter().any(|o| o[*i] > 0.6)).collect();
    let bare = printed(&[other[index]], grain);
    let there = |a: &[u8], b: &[u8]| gone.iter().map(|i| apart(&a[i * 4..i * 4 + 3], &b[i * 4..i * 4 + 3])).sum::<f64>();
    let gap = if gone.len() < 12 { 0.0 } else { there(&after, &wanted) / there(&bare, &wanted) };
    let out = Outcome { error: apart(&after, &wanted) / apart(&before, &wanted), gap };
    println!("{name}: error {:.3}, gap {:.3} of {} pixels", out.error, out.gap, gone.len());
    out
}

#[test]
fn a_line_that_runs_any_way_is_changed_along_it() {
    let cases = [
        ("falls 15", row("group meeting notes", [120.0, 200.0], 15.0), "notes", "minutes"),
        ("climbs 35", row("group meeting notes", [150.0, 600.0], -35.0), "meeting", "budget"),
        ("down", row("group meeting notes", [500.0, 100.0], 90.0), "notes", "minutes"),
        ("up", row("group meeting notes", [500.0, 700.0], -90.0), "notes", "minutes"),
        ("over head", row("group meeting notes", [800.0, 400.0], 180.0), "meeting", "budget"),
        ("falls 120", row("group meeting notes", [600.0, 150.0], 120.0), "notes", "minutes"),
        ("Chinese climbs 20", row("程序设计竞赛参赛证书", [150.0, 500.0], -20.0), "参赛", "获奖"),
    ];
    for (name, row, old, new) in cases {
        let Outcome { error, .. } = changed(name, &[row], 0, old, new);
        assert!(error < 0.2, "{name}: {error} off");
    }
}

/// Text with a mark under it, over it, nearly as dark as it and in another colour: a word of the text is changed, then one of the mark.
#[test]
fn text_and_the_mark_that_crosses_it_are_changed_one_without_the_other() {
    let cases = [
        ("pale", marked([0.72, 0.72, 0.74], Ink::Hides(1.0)), false),
        ("half as dark", marked([0.5, 0.5, 0.52], Ink::Hides(1.0)), false),
        ("red over the text", marked([0.86, 0.14, 0.14], Ink::Hides(0.34)), true),
    ];
    for (name, mut rows, over) in cases {
        if over {
            rows.rotate_left(12);
        }
        let (text, mark) = if over { (1, 4 + 5) } else { (12 + 1, 5) };
        let body = changed(&format!("{name}, text"), &rows, text, "选择", "报读");
        let own = changed(&format!("{name}, mark"), &rows, mark, "内部", "外部");
        assert!(body.error < 0.2 && body.gap <= 0.15, "{name}: {body:?}");
        assert!(own.error < 0.35 && own.gap <= 0.15, "{name}: {own:?}");
    }
}

#[test]
fn text_under_a_seal_is_changed_and_the_seal_stays() {
    let seal = Row { em: 60.0, colour: [0.82, 0.16, 0.16], ink: Ink::Through(0.95), spread: 0.03, ..row("专用章", [330.0, 330.0], 0.0) };
    let rows = [row("单位名称示例贸易公司", [200.0, 310.0], 0.0), row("签署日期另行通知", [200.0, 420.0], 0.0), seal];
    let out = changed("seal", &rows, 0, "贸易", "建筑");
    assert!(out.error < 0.2 && out.gap <= 0.15, "{out:?}");
}

/// Paper has a grain, and what is put where a word was has one too; the letters that stay keep the one they have.
#[test]
fn letters_that_stay_keep_every_pixel_on_grainy_paper() {
    for (name, falls) in [("grain", 0.0), ("grain, climbs 35", -35.0)] {
        let out = changed_on(0.02, name, &[row("group meeting notes", [150.0, 600.0], falls)], 0, "notes", "minutes");
        assert!(out.error < 0.3, "{name}: {out:?}");
    }
}

/// How many pictures lie over the scan.
fn pictures(s: &Session, id: DocId) -> usize {
    let doc = halopdf_cos::Document::open(s.save_bytes(id).unwrap()).unwrap();
    let page = halopdf_model::pages(&doc).swap_remove(0);
    let images = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"XObject")?)).unwrap();
    images.iter().filter(|(name, _)| name.starts_with(b"PCScan")).count()
}

/// Changed three times, a slanted line has one picture over it; changed back it looks as it did; and each change is undone to
/// the pixel. A row in the box around it keeps what it was changed to.
#[test]
fn a_slanted_line_is_changed_again_and_again() {
    let rows = [row("group meeting notes", [180.0, 560.0], -35.0), row("Regional", [120.0, 420.0], 0.0)];
    let (mut s, id) = opened(&rows, 0.0, 0.0);
    let mut states = vec![shown(&s, id)];
    retype(&mut s, id, &rows[1], "Regional", "National");
    states.push(shown(&s, id));
    let words = ["notes", "minutes", "agenda", "notes"];
    for pair in words.windows(2) {
        retype(&mut s, id, &rows[0], pair[0], pair[1]);
        states.push(shown(&s, id));
        assert!(pictures(&s, id) <= 2, "{pair:?}: {} pictures", pictures(&s, id));
    }
    let changed = apart(&states[2], &states[1]);
    keep("again", &states.iter().map(|s| &s[..]).collect::<Vec<_>>());
    let left = apart(&states[4], &states[1]) / changed;
    assert_eq!(left, 0.0, "changed back, the line is the scan's own again");
    let mut wanted = rows.to_vec();
    wanted[1].text = "National";
    let left = apart(&states[4], &printed(&wanted, 0.0)) / changed;
    assert!(left < 0.3, "the other row says what it was changed to: {left}");
    for state in states.iter().rev().skip(1) {
        s.undo(id).unwrap();
        assert!(shown(&s, id) == *state, "undone");
    }
}

/// What is shown while a slanted draft is typed is what the page shows once it is applied; where the draft leaves the page alone
/// nothing is drawn. The characters lie in a frame that runs as the row does.
#[test]
fn a_slanted_draft_is_drawn_as_the_page_shows_it_once_applied() {
    for falls in [15.0, -35.0, 90.0] {
        let own = row("group meeting notes", [480.0, 300.0], falls);
        let (mut s, id) = opened(&[own], 0.0, 0.0);
        let (at, text) = block(&s, id, "notes", &own);
        let doc = s.get(id).unwrap();
        let read = doc.scan_text_job(0, at).unwrap()(&mut |_| ()).unwrap();
        let set = read.compose(&text.replace("notes", "minutes")).unwrap();
        // The first letter's origin and the last one's end, from the frame.
        let (first, last, line) = (set.chars.first().unwrap().rect, set.chars.last().unwrap().rect, set.rows[0]);
        let start = set.frame.point([first[0], line[0] + 0.93 / 1.17 * (line[1] - line[0])]);
        let wide: f64 = "group meeting minutes".chars().map(|c| glyph(c).width).sum::<f64>() * own.em * POINT;
        assert!((start[0] - own.at[0] * POINT).hypot(start[1] - own.at[1] * POINT) < 0.5, "{falls}: {start:?} for {:?}", own.at.map(|v| v * POINT));
        assert!((last[2] - first[0] - wide).abs() < 1.0, "{falls}: {} long for {wide}", last[2] - first[0]);
        let degrees = set.frame.along[1].atan2(set.frame.along[0]).to_degrees();
        assert!((degrees - falls).abs() < 0.2, "{degrees} for {falls}");
        let drawn: Vec<_> = [1.0f32, 1.6, 2.083_333_3, 4.0].map(|scale| (scale, doc.draw_scan_draft(0, &set, scale, None).unwrap())).into();
        s.apply(id, Edit::EditTextBlock { page: 0, block: at, text: text.replace("notes", "minutes"), style: Default::default() }).unwrap();
        let mut page = PageRenderer::new(s.get(id).unwrap().bytes.clone(), Default::default());
        for (scale, (tile, picture)) in drawn {
            let there = page.render(RenderRequest { page: 0, tile: Some(tile), scale, ..Default::default() });
            let pixels = picture.rgba.as_chunks::<4>().0.iter().zip(there.rgba.as_chunks::<4>().0);
            let (shown, clear): (Vec<_>, Vec<_>) = pixels.partition(|(p, _)| p[3] == 255);
            assert!(clear.iter().all(|(p, _)| **p == [0; 4]), "all or nothing of a pixel is the draft's");
            let most = shown.iter().flat_map(|(a, b)| a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b))).max();
            assert!(most.is_some_and(|most| most <= 1), "{falls}, at {scale}: {most:?} off");
            assert!(falls != -35.0 || clear.len() * 2 > shown.len(), "{falls}: much of the box around a slanted row isn't the draft's");
        }
    }
}

/// Letters round a curve, and a slanted word that isn't there, are told apart, and neither is covered with level letters.
#[test]
fn slanted_text_that_cannot_be_made_out_is_left_alone_and_says_why() {
    let own = row("group meeting notes", [150.0, 600.0], -35.0);
    let png = export::encode_png(SIZE.0 as u32, SIZE.1 as u32, &printed(&[own], 0.0)).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images_with_resolution(&[("scan.png".into(), png)], crate::ImageResolution::Dpi(150.0)).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    // The text layer has the words where there is only paper.
    let mut lost = words(&[own], 0.0);
    lost.iter_mut().for_each(|w| w.origin[1] -= 90.0);
    s.apply(id, Edit::AddOcrText { page: 0, words: lost }).unwrap();
    let before = shown(&s, id);
    let blocks = s.get(id).unwrap().text_blocks(0);
    let text = blocks[0].editor_text.replace("notes", "minutes");
    assert!(s.get(id).unwrap().scan_text_job(0, 0).unwrap()(&mut |_| ()).is_none());
    assert_eq!(s.get(id).unwrap().scan_text_refusal(0, 0), Some(super::Unread::Unclear));
    let refused = s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text, style: Default::default() });
    assert_eq!(refused.unwrap_err().to_string(), super::Unread::Unclear.message());
    assert!(shown(&s, id) == before, "the page is as it was");
}

/// Letters that stand one under the other are changed in their column, which stays one in the text layer.
#[test]
fn a_column_of_upright_letters_is_changed_in_place() {
    let letters = |text: &str| -> Vec<Row> {
        let mut out = Vec::new();
        for (k, c) in text.chars().enumerate() {
            out.push(row(String::leak(c.to_string()), [300.0, 150.0 + 40.0 * k as f64], 0.0));
            out[k].em = 40.0;
        }
        out
    };
    let (was, want) = (printed(&letters("从上到下竖排的字"), 0.0), printed(&letters("从上到下直排的字"), 0.0));
    let png = export::encode_png(SIZE.0 as u32, SIZE.1 as u32, &was).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images_with_resolution(&[("scan.png".into(), png)], crate::ImageResolution::Dpi(150.0)).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    // As the recognizer has it: a level word in a high box.
    let column = PlacedWord {
        text: "从上到下竖排的字".into(),
        origin: [300.0 * POINT, (SIZE.1 as f64 - 150.0 - 7.2 * 40.0) * POINT],
        across: [40.0 * POINT, 0.0],
        up: [0.0, 8.0 * 40.0 * POINT],
        confidence: None,
        source: "ppocr".into(),
    };
    s.apply(id, Edit::AddOcrText { page: 0, words: vec![column] }).unwrap();
    let before = shown(&s, id);
    let change = |s: &mut Session, from: &str, to: &str| {
        let text = s.get(id).unwrap().text_blocks(0)[0].editor_text.replace(from, to);
        s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text, style: Default::default() }).unwrap();
        let blocks = s.get(id).unwrap().text_blocks(0);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].invisible && blocks[0].rect[3] - blocks[0].rect[1] > 5.0 * (blocks[0].rect[2] - blocks[0].rect[0]), "{blocks:?}");
        shown(s, id)
    };
    let after = change(&mut s, "竖", "直");
    keep("column", &[&before, &after, &want]);
    let off = apart(&after, &want) / apart(&before, &want);
    assert!(off < 0.2, "{off} off");
    let back = change(&mut s, "直", "竖");
    let left = apart(&back, &before) / apart(&after, &before);
    assert!(left < 0.25, "{left} left when it is changed back");
}

/// However often a line is changed, saved and opened between, it comes out as if it was changed once: each change starts from the
/// scan. What another line was changed to stays.
#[test]
fn a_line_changed_five_times_is_as_good_as_one_changed_once() {
    let mut crossed = marked([0.72, 0.72, 0.74], Ink::Hides(1.0));
    crossed.truncate(14);
    let cases = [
        (
            "level",
            vec![row("group meeting notes", [150.0, 300.0], 0.0), row("Regional", [150.0, 400.0], 0.0)],
            0,
            ["notes", "minutes", "agenda"],
            "plans",
        ),
        (
            "climbs 35",
            vec![row("group meeting notes", [150.0, 600.0], -35.0), row("Regional", [600.0, 700.0], 0.0)],
            0,
            ["notes", "minutes", "agenda"],
            "plans",
        ),
        ("under a mark", crossed.clone(), 13, ["选择", "报读", "参加"], "旁听"),
        ("a mark", crossed, 5, ["内部", "外部", "测试"], "会议"),
    ];
    for (name, rows, index, words, last) in cases {
        let own = rows[index];
        let (mut once, once_id) = opened(&rows, 0.01, 0.0);
        retype(&mut once, once_id, &own, words[0], last);
        let wanted = shown(&once, once_id);
        let (mut s, mut id) = opened(&rows, 0.01, 0.0);
        let before = shown(&s, id);
        for (k, (from, to)) in
            [(words[0], words[1]), (words[1], words[2]), (words[2], words[0]), (words[0], words[1]), (words[1], last)].into_iter().enumerate()
        {
            retype(&mut s, id, &own, from, to);
            if k == 1 {
                // Taken back, and done again.
                let now = shown(&s, id);
                s.undo(id).unwrap();
                s.redo(id).unwrap();
                assert!(shown(&s, id) == now, "{name}: done again");
            }
            if k == 2 {
                assert!(shown(&s, id) == before, "{name}: changed back it is the scan's own");
                let mut again = Session::new();
                id = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
                s = again;
            }
        }
        let now = shown(&s, id);
        keep(&format!("five times, {name}"), &[&before, &now, &wanted]);
        let off = now.iter().zip(&wanted).filter(|(a, b)| a.abs_diff(**b) > 1).count();
        assert_eq!(off, 0, "{name}: {} at most", now.iter().zip(&wanted).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
    }
}

/// What a changed line said before is kept with the page for that, and goes when something is redacted.
#[test]
fn what_a_line_said_before_goes_with_a_redaction() {
    let own = row("group meeting notes", [150.0, 300.0], 0.0);
    let (mut s, id) = opened(&[own], 0.0, 0.0);
    retype(&mut s, id, &own, "notes", "minutes");
    let kept = |s: &Session| {
        let doc = halopdf_cos::Document::open(s.save_bytes(id).unwrap()).unwrap();
        halopdf_edit::text::scan_origins(&doc, 0)
    };
    let lines = kept(&s);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].was.concat().iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["group", "meeting", "notes"]);
    assert_eq!(lines[0].now.concat().last().unwrap().text, "minutes");
    let quads = vec![[10.0, 60.0, 60.0, 60.0, 10.0, 10.0, 60.0, 10.0]];
    let shape = halopdf_annot::Shape::Redact { quads, overlay: String::new(), look: Default::default() };
    let style = halopdf_annot::Style::default_for(&shape);
    let mark = halopdf_annot::NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Reviewer".into() };
    s.apply(id, Edit::AddAnnotation(mark)).unwrap();
    s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
    assert_eq!(kept(&s), []);
}

/// A mark over black lines and a red one: what is under its new letters keeps its own colour.
#[test]
fn a_mark_over_text_in_two_inks_leaves_both_as_they_are() {
    let mut rows = marked([0.86, 0.14, 0.14], Ink::Hides(0.34));
    rows.rotate_left(12);
    rows[1].colour = [0.78, 0.12, 0.16];
    let out = changed("over two inks", &rows, 4 + 5, "内部", "外部");
    assert!(out.error < 0.3 && out.gap <= 0.15, "{out:?}");
}

/// A letter of a mark that the edge of the page cuts isn't in the text. It is neither changed nor taken for the first one of it.
#[test]
fn a_mark_the_edge_of_the_page_cuts_stays_where_it_is() {
    let whole = Row { em: 44.0, colour: [0.72, 0.72, 0.74], spread: 0.03, ..row("示例单位内部使用", [-30.0, 420.0], -35.0) };
    let (sin, cos) = whole.falls.to_radians().sin_cos();
    let first = glyph('示').width * whole.em;
    let seen = Row { text: "例单位内部使用", at: [whole.at[0] + first * cos, whole.at[1] + first * sin], ..whole };
    let (mut s, id) = saying(&[whole], words(&[seen], 0.0), 0.0);
    let before = shown(&s, id);
    retype(&mut s, id, &seen, "内部", "外部");
    let after = shown(&s, id);
    let wanted = printed(&[Row { text: "示例单位外部使用", ..whole }], 0.0);
    keep("cut by the edge", &[&before, &after, &wanted]);
    let error = apart(&after, &wanted) / apart(&before, &wanted);
    println!("cut by the edge: error {error:.3}");
    assert!(error < 0.2, "{error}");
}

/// How a phrase is printed is kept: read again it gives the very same. Read ahead, when more is known of the rest of the page, it
/// gives what nobody can tell from that.
#[test]
fn a_phrase_read_again_or_ahead_is_set_as_when_it_was_opened_first() {
    let mut rows = marked([0.72, 0.72, 0.74], Ink::Hides(1.0));
    rows.push(row("group meeting notes", [560.0, 130.0], 0.0));
    rows.push(row("Regional", [900.0, 600.0], 90.0));
    let (s, id) = opened(&rows, 0.01, 0.0);
    let (ahead, id_ahead) = opened(&rows, 0.01, 0.0);
    ahead.get(id_ahead).unwrap().scan_page_job(0).unwrap()();
    for (index, from, to) in [(13, "选择", "报读"), (5, "内部", "外部"), (16, "notes", "minutes"), (17, "Regional", "Original")] {
        let set = |s: &Session, id: DocId| {
            let (block, text) = block(s, id, from, &rows[index]);
            let read = s.get(id).unwrap().scan_text_job(0, block).unwrap()(&mut |_| ());
            read.and_then(|read| read.compose(&text.replacen(from, to, 1))).unwrap_or_else(|| panic!("{from}"))
        };
        let (first, ahead) = (set(&s, id), set(&ahead, id_ahead));
        assert!(first.patch.matrix == ahead.patch.matrix && first.chars.len() == ahead.chars.len(), "{from}");
        let most = first.patch.rgb.iter().zip(ahead.patch.rgb.iter()).map(|(a, b)| a.abs_diff(*b)).max();
        println!("{from}: {most:?} levels at most between read ahead and when opened");
        assert!(most.is_some_and(|most| most <= 16), "{from}: {most:?}");
        // Others are opened until it isn't kept any more.
        for (index, says) in [(12, "活动"), (14, "上课"), (15, "课程"), (6, "仅供"), (7, "仅供")] {
            let other = block(&s, id, says, &rows[index]).0;
            let _ = s.get(id).unwrap().scan_text_job(0, other).unwrap()(&mut |_| ());
        }
        assert!(set(&s, id) == first, "{from}: read again");
    }
}

/// The text around a seal is on an arc, however level the box is that it was recognized in; a level or a leaning row isn't.
#[test]
fn a_row_on_an_arc_is_told_from_a_straight_one() {
    let (w, h) = (400usize, 160usize);
    let row = |down: &dyn Fn(f64) -> f64| {
        let mut ink = super::pixels::Field::new(w, h);
        for k in 0..10 {
            let x = 30.0 + 36.0 * f64::from(k);
            let top = 60.0 + down((x - 192.0) / 162.0);
            for (dx, dy) in (0..24i64).flat_map(|dx| (0..28i64).map(move |dy| (dx, dy))).filter(|(dx, dy)| (dx * 5 + dy * 3 + i64::from(k)) % 7 < 3) {
                ink.add(x as i64 - 12 + dx, top as i64 + dy, 1.0);
            }
        }
        let word = super::fit::Word { chars: vec!['字'; 10], left: 18.0, right: 366.0, joined: false };
        super::bent(&super::fit::Line { ink: &ink, words: &[word], top: 60.0, bottom: 88.0 })
    };
    assert!(!row(&|_| 0.0));
    assert!(!row(&|x| 5.0 * x), "a row that falls a little");
    assert!(row(&|x| 24.0 * x * x), "the lower half of a seal");
    assert!(row(&|x| -24.0 * x * x), "the upper half");
}

#[test]
fn as_many_square_letters_take_the_places_of_the_old_ones() {
    let chars = |s: &str| s.chars().collect::<Vec<_>>();
    let cells = |was: &str, new: &str| {
        let (was, new) = (chars(was), chars(new));
        super::cells(&was, &new, &super::kept(&was, &new))
    };
    assert_eq!(cells("仅供内部使用", "仅供外部使用"), [None, None, Some(2), None, None, None]);
    assert_eq!(cells("内部使用", "内部参考"), [None, None, Some(2), Some(3)]);
    assert_eq!(cells("内部使用", "内部参考书"), [None; 5], "one more");
    assert_eq!(cells("共12页", "共13页"), [None; 4], "digits aren't square");
    assert_eq!(cells("证书", "文书"), [Some(0), None]);
}

/// Coloured letters of a sharpened picture have dark rims, which look like the ink of a mark that crosses them. Changed letters leave
/// nothing of these.
#[test]
fn dark_rims_of_coloured_letters_go_with_them() {
    let red = Row { em: 120.0, colour: [0.78, 0.14, 0.2], ..row("三等奖", [260.0, 420.0], 0.0) };
    let rim = Row { colour: [0.36, 0.04, 0.06], spread: 0.022, ..red };
    let mark = Row { colour: [0.45, 0.42, 0.44], ..row("仅供内部使用", [180.0, 520.0], -35.0) };
    let (mut s, id) = saying(&[mark, rim, red], words(&[mark, red], 0.0), 0.0);
    let before = shown(&s, id);
    retype(&mut s, id, &red, "等", "大");
    let after = shown(&s, id);
    let changed = |row: Row| Row { text: "三大奖", ..row };
    let wanted = printed(&[mark, changed(rim), changed(red)], 0.0);
    keep("dark rims", &[&before, &after, &wanted]);
    // Where the old letter was and neither the new one nor the mark is, there is paper.
    let (was, is, other) = (cover(&rim), cover(&changed(rim)), cover(&mark));
    let gone: Vec<usize> = (0..was.len()).filter(|i| was[*i] > 0.3 && is[*i] < 0.01 && other[*i] < 0.01).collect();
    assert!(gone.len() > 500);
    let dark = gone.iter().filter(|i| (0..3).any(|c| wanted[*i * 4 + c].abs_diff(after[*i * 4 + c]) > 24)).count();
    println!("dark rims: {dark} of {} pixels left", gone.len());
    assert!(dark * 100 < gone.len(), "{dark} of {} pixels show the old letter", gone.len());
}

/// Which pixels are within `by` of one that any of `covers` has ink on.
fn near(covers: &[&[f32]], by: usize) -> Vec<bool> {
    let mut out = vec![false; SIZE.0 * SIZE.1];
    for i in (0..out.len()).filter(|i| covers.iter().any(|cover| cover[*i] > 0.01)) {
        let (x, y) = (i % SIZE.0, i / SIZE.0);
        for y in y.saturating_sub(by)..(y + by + 1).min(SIZE.1) {
            out[y * SIZE.0 + x.saturating_sub(by)..y * SIZE.0 + (x + by + 1).min(SIZE.0)].fill(true);
        }
    }
    out
}

/// A worn mark is as dark as text in places. A letter is copied from under one to where another is: the mark that was seen beside both
/// letters stays as it was, to the bit, and none of it comes along.
#[test]
fn a_worn_mark_stays_where_it_is_when_a_letter_under_it_is_copied() {
    let mark = |at| Row { em: 44.0, colour: [0.2, 0.19, 0.21], spread: 0.0, worn: true, ..row("仅供内部使用", at, -35.0) };
    let title = Row { em: 110.0, spread: 0.02, bent: 0.05, ..row("公告通知", [150.0, 430.0], 0.0) };
    let rows = [mark([120.0, 480.0]), mark([560.0, 760.0]), mark([640.0, 300.0]), title];
    let (mut s, id) = opened(&rows, 0.0, 0.0);
    let before = shown(&s, id);
    retype(&mut s, id, &title, "通", "公");
    let after = shown(&s, id);
    let new = Row { text: "公告公知", ..title };
    let wanted = printed(&[rows[0], rows[1], rows[2], new], 0.0);
    keep("a worn mark", &[&before, &after, &wanted]);
    let ink = near(&[&cover(&title), &cover(&new)], 7);
    let other = (0..ink.len()).filter(|i| !ink[*i] && before[i * 4..i * 4 + 3] != after[i * 4..i * 4 + 3]).count();
    // Where the new letter has no ink, nothing of the mark that crosses the one it was copied from may be.
    let is = near(&[&cover(&new)], 3);
    let along = (0..ink.len()).filter(|i| ink[*i] && !is[*i] && (0..3).any(|c| wanted[i * 4 + c].saturating_sub(after[i * 4 + c]) > 40)).count();
    let error = apart(&after, &wanted) / apart(&before, &wanted);
    println!("a worn mark: error {error:.3}, {other} pixels of the mark changed, {along} came along");
    assert_eq!((other, along < 12), (0, true), "{other} pixels of the mark changed, {along} came along");
    assert!(error < 0.3, "{error} off");
}

/// Black text over a red seal is changed: red that was seen stays as it was, and goes on where a stroke was. Then a letter of the seal
/// is changed, and the black over it stays on top.
#[test]
fn a_seal_and_the_text_over_it_are_changed_one_without_the_other() {
    let seal = Row { em: 64.0, colour: [0.8, 0.14, 0.16], spread: 0.03, bent: 0.04, ..row("组织委员会", [300.0, 430.0], 0.0) };
    let text = Row { em: 46.0, spread: 0.02, bent: 0.04, ..row("二零二六年七月八日", [220.0, 392.0], 0.0) };
    let rows = [seal, text];
    for (name, index, old, new) in [("over a seal", 1, "年", "月"), ("a seal under text", 0, "委", "会")] {
        let (mut s, id) = opened(&rows, 0.0, 0.0);
        let before = shown(&s, id);
        retype(&mut s, id, &rows[index], old, new);
        let after = shown(&s, id);
        let mut other = rows;
        other[index].text = String::leak(rows[index].text.replacen(old, new, 1));
        let wanted = printed(&other, 0.0);
        keep(name, &[&before, &after, &wanted]);
        let ink = near(&[&cover(&rows[index]), &cover(&other[index])], 7);
        let beside = (0..ink.len()).filter(|i| !ink[*i] && before[i * 4..i * 4 + 3] != after[i * 4..i * 4 + 3]).count();
        let black = cover(&text);
        let pale = (0..ink.len()).filter(|i| index == 0 && black[*i] > 0.95 && after[*i * 4].abs_diff(before[*i * 4]) > 24).count();
        let error = apart(&after, &wanted) / apart(&before, &wanted);
        println!("{name}: error {error:.3}, {beside} pixels beside it changed, {pale} of the black over it");
        assert_eq!((beside, pale), (0, 0), "{name}: {beside} pixels beside it changed, {pale} of the black over it");
        assert!(error < 0.35, "{name}: {error} off");
    }
}

/// A mark the edge of the page cuts has the characters it shows where a whole one has them.
#[test]
fn a_part_of_a_mark_has_its_characters_where_a_whole_one_does() {
    let whole: super::Places = "只供内部使用".chars().zip(0..).map(|(c, k)| (c, [f64::from(k), f64::from(k) + 0.9])).collect();
    let text = |s: &str| s.chars().collect::<Vec<_>>();
    assert_eq!(super::places_in(&whole, &text("只供内部使用")).unwrap(), whole);
    let part = super::places_in(&whole, &text("内部使用")).unwrap();
    assert_eq!(part.iter().map(|(c, _)| *c).collect::<String>(), "内部使用");
    assert!(part.iter().zip(0..).all(|((_, [from, to]), k)| (from - f64::from(k)).abs() < 1e-9 && (to - f64::from(k) - 0.9).abs() < 1e-9));
    assert!(super::places_in(&whole, &text("年月")).is_none());
}

/// Two slanted strokes that reach over each other's columns are each one letter's, with their soft edges.
#[test]
fn letters_that_reach_over_each_other_are_cut_apart_whole() {
    let mut ink = super::Field::new(40, 20);
    for (from, y) in [(4i64, 0i64), (14, 0)].into_iter().flat_map(|(from, _)| (2..18).map(move |y| (from, y))) {
        // Falling back to the left on the way down, by as much as they are apart.
        for (x, v) in [(0, 0.2), (1, 1.0), (2, 1.0), (3, 0.2)] {
            ink.add(from + 12 - y * 3 / 4 + x, y, v);
        }
    }
    let words = [super::Word { chars: vec!['1', '7'], left: 0.0, right: 40.0, joined: false }];
    let line = super::Line { ink: &ink, words: &words, top: 2.0, bottom: 18.0 };
    let by_column = |_: usize, x: i64| Some(usize::from(x >= 16));
    let whose = super::undivided(&line, &by_column);
    for (k, from) in [(0, 4i64), (1, 14)] {
        for (x, y) in (2..18).flat_map(|y| (0..4).map(move |x| (from + 12 - y * 3 / 4 + x, y))) {
            assert_eq!(whose[(y * 40 + x) as usize].map(|whose| whose.at), Some(k), "{x} {y}");
        }
    }
}
