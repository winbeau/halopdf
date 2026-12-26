//! Pages with text in any direction, in layers of ink, and with every word where it is in the text layer: one word is
//! changed, and the page compared with the same page printed with the other word.

use halopdf_fonts::GlyphOutline;
use halopdf_ocr::PlacedWord;
use halopdf_render::{PageRenderer, RenderRequest};

use super::faces::{Em, stamp};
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
}

const fn row(text: &'static str, at: [f64; 2], falls: f64) -> Row {
    Row { text, at, falls, em: 34.0, colour: BLACK, ink: Ink::Hides(1.0) }
}

/// A pale mark that says "internal use only" all over the page, and lines of text over it.
fn marked(colour: [f32; 3], ink: Ink) -> Vec<Row> {
    let mark = |at| Row { em: 44.0, colour, ink, ..row("仅供内部使用", at, -35.0) };
    let mut rows: Vec<Row> = (0..12).map(|k| mark([30.0 + 330.0 * f64::from(k % 4), 330.0 + 260.0 * f64::from(k / 4)])).collect();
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

/// The page with `rows` on it, one over the other.
fn printed(rows: &[Row]) -> Vec<u8> {
    let mut px = vec![PAPER; SIZE.0 * SIZE.1];
    for row in rows {
        let mut cover = vec![0.0f32; px.len()];
        let (sin, cos) = row.falls.to_radians().sin_cos();
        let mut pen = 0.0;
        for c in row.text.chars() {
            let g = glyph(c);
            let at = [row.at[0] + pen * cos, row.at[1] + pen * sin];
            pen += g.width * row.em;
            let s = stamp(&turned(g, row.falls), Em { across: row.em, down: row.em }, at, [0.9; 2]);
            for (i, v) in s.ink.v.iter().enumerate() {
                let (x, y) = (s.x + (i % s.ink.w) as i64, s.y + (i / s.ink.w) as i64);
                if (0..SIZE.0 as i64).contains(&x) && (0..SIZE.1 as i64).contains(&y) {
                    cover[y as usize * SIZE.0 + x as usize] += v;
                }
            }
        }
        for (p, v) in px.iter_mut().zip(cover).filter(|(_, v)| *v > 0.0) {
            let v = v.min(1.0);
            *p = [0, 1, 2].map(|c| match row.ink {
                Ink::Hides(much) => p[c] * (1.0 - v * much) + row.colour[c] * v * much,
                Ink::Through(much) => p[c] * (1.0 - v * much * (1.0 - row.colour[c])),
            });
        }
    }
    px.iter().flat_map(|c| [c[0], c[1], c[2], 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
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

fn opened(rows: &[Row], off: f64) -> (Session, DocId) {
    let png = export::encode_png(SIZE.0 as u32, SIZE.1 as u32, &printed(rows)).unwrap();
    let mut s = Session::new();
    let bytes = s.create_from_images_with_resolution(&[("scan.png".into(), png)], crate::ImageResolution::Dpi(150.0)).unwrap();
    let id = s.open("scan.pdf", None, bytes, None).unwrap();
    s.apply(id, Edit::AddOcrText { page: 0, words: words(rows, off) }).unwrap();
    (s, id)
}

fn shown(s: &Session, id: DocId) -> Vec<u8> {
    let doc = s.get(id).unwrap();
    let scale = (SIZE.0 as f64 / f64::from(doc.info.pages[0].width)) as f32;
    let out = PageRenderer::new(doc.bytes.clone(), Default::default()).render(RenderRequest { page: 0, scale, ..Default::default() });
    assert_eq!((out.error, out.width as usize, out.height as usize), (None, SIZE.0, SIZE.1));
    out.rgba.to_vec()
}

fn block(s: &Session, id: DocId, says: &str) -> (usize, String) {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let found = blocks.iter().position(|b| b.editor_text.contains(says));
    let found = found.unwrap_or_else(|| panic!("{says:?} in {:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>()));
    (found, blocks[found].editor_text.clone())
}

fn retype(s: &mut Session, id: DocId, from: &str, to: &str) {
    let (block, text) = block(s, id, from);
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

/// Change `old` for `new` in row `index` of `rows` and give how far the page is from one printed so, as a share of the change.
/// Whatever is further from the row than its letters are high keeps its pixels, the words lie as they did, and a file saved
/// and opened again shows the same.
fn changed(name: &str, rows: &[Row], index: usize, old: &'static str, new: &str) -> f64 {
    let (mut s, id) = opened(rows, 0.0);
    let before = shown(&s, id);
    let own = rows[index];
    let text: String = own.text.replacen(old, new, 1);
    let mut other = rows.to_vec();
    other[index].text = String::leak(text.clone());
    let wanted = printed(&other);
    let hidden = |s: &Session| {
        let says = |b: &halopdf_edit::TextBlock| (b.editor_text.split_whitespace().collect::<String>(), b.invisible);
        s.get(id).unwrap().text_blocks(0).iter().map(says).collect::<Vec<_>>()
    };
    let mut texts = hidden(&s);
    let first = texts.iter().position(|(t, _)| t.contains(old)).unwrap();
    texts[first].0 = texts[first].0.replacen(old, new, 1);
    retype(&mut s, id, old, new);
    let after = shown(&s, id);
    keep(name, &[&before, &after, &wanted]);
    assert_eq!(hidden(&s), texts, "{name}");
    assert!(texts.iter().all(|(_, hidden)| *hidden), "{name}: nothing is typed over the scan");
    let (found, _) = block(&s, id, &text);
    let frame = s.get(id).unwrap().text_blocks(0)[found].frame;
    let falls = -frame.along[1].atan2(frame.along[0]).to_degrees();
    assert!(((falls - own.falls + 540.0).rem_euclid(360.0) - 180.0).abs() < 0.3, "{name}: the words fall by {falls}, the row by {}", own.falls);
    // Away from the row, and with nothing longer than it was, the page is as it was.
    let (sin, cos) = own.falls.to_radians().sin_cos();
    for i in 0..SIZE.0 * SIZE.1 {
        let p = [(i % SIZE.0) as f64 + 0.5 - own.at[0], (i / SIZE.0) as f64 + 0.5 - own.at[1]];
        let down = p[1] * cos - p[0] * sin;
        if down.abs() > 1.4 * own.em {
            assert_eq!(before[i * 4..i * 4 + 3], after[i * 4..i * 4 + 3], "{name}: {} {}", i % SIZE.0, i / SIZE.0);
        }
    }
    let mut again = Session::new();
    let saved = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    assert_eq!(apart(&shown(&again, saved), &after), 0.0, "{name}: opened again");
    s.undo(id).unwrap();
    assert_eq!(apart(&shown(&s, id), &before), 0.0, "{name}: undone");
    apart(&after, &wanted) / apart(&before, &wanted)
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
        let error = changed(name, &[row], 0, old, new);
        println!("{name}: {error:.3}");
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
        println!("{name}: {body:.3} and {own:.3}");
        assert!(body < 0.2 && own < 0.35, "{name}: {body} and {own} off");
    }
}

#[test]
fn text_under_a_seal_is_changed_and_the_seal_stays() {
    let seal = Row { em: 60.0, colour: [0.82, 0.16, 0.16], ink: Ink::Through(0.95), ..row("专用章", [330.0, 330.0], 0.0) };
    let rows = [row("单位名称示例贸易公司", [200.0, 310.0], 0.0), row("签署日期另行通知", [200.0, 420.0], 0.0), seal];
    let error = changed("seal", &rows, 0, "贸易", "建筑");
    println!("seal: {error:.3}");
    assert!(error < 0.2, "{error} off");
}
