//! What is on the pages of the `watermark` group. The words are made up.

use std::sync::Arc;

use anyhow::{Context, Result};

use super::print::Type;
use super::sheet::{Kind, Paper, Row, Shape, Sheet, Way};
use super::typed::{Mark, Press};
use super::watermark::{Case, Change};
use super::{Face, Fonts, SONGTI, TIMES};

const SONGTI_BOLD: Face = Face(SONGTI, 1, None, 0.0, 0);
const SONGTI_BLACK: Face = Face(SONGTI, 0, None, 0.0, 0);
const SONGTI_BOOK: Face = Face(SONGTI, 6, None, 0.0, 0);
const HEITI: Face = Face("STHeiti Medium.ttc", 1, None, 0.0, 0);

/// A photographed page and one from a scanner.
const PHOTO: Paper = Paper { colour: [240.0, 235.0, 231.0], shade: 0.07, web: 0.012, grain: 2.4 };
const SCANNED: Paper = Paper { colour: [252.0, 252.0, 250.0], shade: 0.0, web: 0.0, grain: 1.0 };

/// Sets rows of one sheet.
struct Set<'a>(&'a mut Fonts);

impl Set<'_> {
    fn face(&mut self, face: Face, size: f64) -> Result<Type> {
        self.0.set(&Face(face.0, face.1, face.2, size, face.4))
    }

    /// The bundled Chinese face that looks written, which is what certificates are set in.
    fn kai(&self, size: f64) -> Result<Type> {
        let face = halopdf_fonts::CRAFT_FONTS.iter().find(|f| f.family == "LXGW WenKai Lite").context("built without craft-fonts")?;
        Ok(Type { font: Arc::new(face.bytes.to_vec()), index: 0, weight: None, size, spread: 0.0 })
    }
}

fn body(text: &str, set: &Type, at: [f64; 2]) -> Row {
    Row {
        text: text.into(),
        set: set.clone(),
        kind: Kind::Body,
        ink: [22, 22, 26],
        strength: 1.0,
        way: Way::Straight(0.0),
        at,
        tracking: 0.0,
        hollow: None,
    }
}

/// `texts` one under the other, `pitch` apart.
fn rows(texts: &[&str], set: &Type, [x, y]: [f64; 2], pitch: f64) -> Vec<Row> {
    texts.iter().enumerate().map(|(i, text)| body(text, set, [x, y + pitch * i as f64])).collect()
}

/// A watermark all over a page of `size`: `mark` again and again, `along` apart on a line and the lines `down` apart, every
/// second line moved on by half of `along`. Those that aren't on the page at all are left out.
fn all_over(size: (usize, usize), mark: &Row, along: f64, down: f64) -> Vec<Row> {
    let falls = mark.falls().unwrap_or(0.0);
    let (sin, cos) = falls.to_radians().sin_cos();
    let mut out = Vec::new();
    for j in -30..=30i32 {
        for i in -12..=12i32 {
            let (u, v) = (along * (f64::from(i) + 0.5 * f64::from(j.rem_euclid(2))), down * f64::from(j));
            let at = [mark.at[0] + u * cos - v * sin, mark.at[1] + u * sin + v * cos];
            let end =
                [at[0] + mark.set.size * mark.text.chars().count() as f64 * cos, at[1] + mark.set.size * mark.text.chars().count() as f64 * sin];
            let inside = |p: [f64; 2]| (-20.0..size.0 as f64 + 20.0).contains(&p[0]) && (-20.0..size.1 as f64 + 20.0).contains(&p[1]);
            if inside(at) || inside(end) || inside([0.5 * (at[0] + end[0]), 0.5 * (at[1] + end[1])]) {
                out.push(Row { at, ..mark.clone() });
            }
        }
    }
    out
}

fn mark(text: &str, set: Type, ink: [u8; 3], strength: f64, falls: f64, at: [f64; 2]) -> Row {
    Row { text: text.into(), set, kind: Kind::Mark, ink, strength, way: Way::Straight(falls), at, tracking: 0.0, hollow: None }
}

/// A change in a watermark that is whole on the page, and one in a watermark that the edge of the page cuts, if there is any: of all
/// that have one of `words` whole, those where most of it is crossed by the text. A mark that stands alone has all of them changed,
/// one at a time.
fn marks_to_change(sheet: &Sheet, words: &[(&'static str, &'static str)]) -> Result<Vec<Change>> {
    let body = sheet.rows.iter().filter(|r| r.kind == Kind::Body).map(|r| sheet.cover(r)).collect::<Result<Vec<_>>>()?;
    let times = sheet.grown.unwrap_or(1.0);
    let marks: Vec<usize> = (0..sheet.rows.len()).filter(|k| sheet.rows[*k].kind == Kind::Mark).collect();
    if let [only] = marks[..] {
        // One mark over the page: each of its words.
        return Ok(words.iter().map(|(old, new)| Change(only, old, new)).collect());
    }
    // How much of the word's ink lies where the text has some, too.
    let mut best: [Option<(usize, Change)>; 2] = [None, None];
    for (k, row) in sheet.rows.iter().enumerate().filter(|(_, r)| r.kind == Kind::Mark) {
        let (placed, own) = (sheet.placed(row)?, sheet.cover(row)?);
        let cut = placed.iter().any(|(_, whole)| !whole);
        if placed.iter().filter(|(_, whole)| *whole).count() < 2 {
            continue;
        }
        for (old, new) in words {
            let Some(at) = row.text.find(old).map(|at| row.text[..at].chars().count()) else { continue };
            let word = &placed[at..at + old.chars().count()];
            if word.iter().any(|(_, whole)| !whole) {
                continue;
            }
            let points = word.iter().flat_map(|(l, _)| l.corners).map(|p| p.map(|v| v / times));
            let b = points.fold([f64::MAX, f64::MAX, 0.0, 0.0], |b: [f64; 4], p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
            let [x0, y0, x1, y1] = b.map(|v| v as usize);
            let crossed = |(x, y): &(usize, usize)| own.at(*x, *y) > 0.5 && body.iter().any(|c| c.at(*x, *y) > 0.5);
            let n = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(crossed).count();
            let slot = &mut best[usize::from(cut)];
            if slot.as_ref().is_none_or(|(most, _)| n > *most) {
                *slot = Some((n, Change(k, old, new)));
            }
        }
    }
    Ok(best.into_iter().flatten().map(|(_, change)| change).collect())
}

/// The rows of an ordinary Chinese page.
const PROSE: [&str; 8] = [
    "本次活动面向全体学员开放，报名时间为三月一日至三月十五日。",
    "每位学员最多选择两门课程，选定以后不能随意更换。",
    "上课地点在东楼二层，请提前十分钟到场并完成签到。",
    "课程结束后统一组织考核，成绩合格者发给结业证明。",
    "考核分为笔试和实际操作两部分，各占总分的一半。",
    "因故不能参加的学员，应当在开课前三天提出申请。",
    "教室内请保持安静，离开时带走自己的物品和纸张。",
    "其他事项另行通知，如有疑问可以向值班人员询问。",
];

const SHEET: (usize, usize) = (1400, 1000);

fn plain_sheet(rows: Vec<Row>) -> Sheet {
    Sheet {
        size: SHEET,
        paper: SCANNED,
        shapes: Vec::new(),
        rows,
        over: false,
        turned: 0.0,
        blur: 0.8,
        quality: 88,
        grown: None,
        grain: 0,
        worn: 0.0,
        sharp: 0.0,
    }
}

fn certificate(set: &mut Set, worn: bool) -> Result<Case> {
    const SIZE: (usize, usize) = (2400, 1680);
    let (title, text, prize, foot) = (set.kai(150.0)?, set.face(SONGTI_BOLD, 52.0)?, set.face(SONGTI_BLACK, 132.0)?, set.face(HEITI, 46.0)?);
    let mut all = vec![
        Row { tracking: 0.55, ..body("荣誉", &title, [620.0, 350.0]) },
        Row { tracking: 0.55, ..body("证书", &title, [1420.0, 350.0]) },
        body("示例学院作品《云上书房——面向社区读者的借阅与共读平台》", &text, [296.0, 575.0]),
        body("在第一届校园阅读节作品征集活动中荣获", &text, [186.0, 655.0]),
        Row { ink: [188, 34, 40], tracking: 1.0, ..body("二等奖", &prize, [870.0, 885.0]) },
        body("参赛学生：张三、李四、王五、赵六", &text, [296.0, 1070.0]),
        body("指导教师：甲老师、乙老师", &text, [296.0, 1147.0]),
        body("证书编号：00001234", &text, [296.0, 1224.0]),
        body("校园阅读节示例组织委员会", &foot, [1190.0, 1432.0]),
        body("2026年12月25日", &foot, [1440.0, 1500.0]),
    ];
    let grey = [128, 128, 132];
    let long = mark("第一届校园阅读节示例证书样张", set.kai(46.0)?, grey, 1.0, -34.0, [420.0, 1010.0]);
    // A thin face, and brown.
    let long = if worn { Row { set: set.face(SONGTI_BOOK, 46.0)?, ink: [112, 92, 94], ..long } } else { long };
    let short = Row { text: "YD2026".into(), at: [470.0, 1235.0], ..long.clone() };
    let marks = [all_over(SIZE, &long, 1130.0, 300.0), all_over(SIZE, &short, 1130.0, 300.0)].concat();
    let (ring, seal_ink) = (set.face(SONGTI_BOLD, 50.0)?, [206, 44, 44]);
    let seal = |text: &str, set: &Type, way, at| Row { kind: Kind::Seal, ink: seal_ink, strength: 0.92, way, ..body(text, set, at) };
    let middle = [1675.0, 1425.0];
    all.push(seal("校园阅读节示例专用章", &ring, Way::Round(118.0), middle));
    all.push(seal("示例印章", &set.face(SONGTI_BOLD, 44.0)?, Way::Straight(0.0), [middle[0] - 88.0, middle[1] + 118.0]));
    all.extend(marks);
    let blue = [36, 50, 96];
    let mut shapes = vec![
        (Shape::Ring { centre: middle, radius: 182.0, width: 7.0 }, Kind::Seal, seal_ink),
        (Shape::Star { centre: middle, radius: 48.0 }, Kind::Seal, seal_ink),
        (Shape::Star { centre: [1200.0, 285.0], radius: 95.0 }, Kind::Body, [226, 92, 40]),
        (Shape::Ring { centre: [1200.0, 285.0], radius: 105.0, width: 10.0 }, Kind::Body, [120, 40, 60]),
    ];
    for (inset, width) in [(46.0, 7.0), (64.0, 3.0), (84.0, 2.0)] {
        let (r, b) = (SIZE.0 as f64 - inset, SIZE.1 as f64 - inset);
        for (from, to) in [([inset, inset], [r, inset]), ([r, inset], [r, b]), ([r, b], [inset, b]), ([inset, b], [inset, inset])] {
            shapes.push((Shape::Line { from, to, width }, Kind::Body, blue));
        }
    }
    for (x, y) in [(160.0, 160.0), (2240.0, 160.0), (160.0, 1520.0), (2240.0, 1520.0)] {
        for (dx, dy, radius) in [(0.0, 0.0, 44.0), (-32.0, 20.0, 26.0), (30.0, -22.0, 26.0), (0.0, 0.0, 14.0)] {
            shapes.push((Shape::Ring { centre: [x + dx, y + dy], radius, width: 4.0 }, Kind::Body, blue));
        }
    }
    let mut changes = vec![
        Change(0, "誉", "光"),
        Change(1, "证", "文"),
        Change(2, "借阅", "交流"),
        Change(3, "征集", "评选"),
        Change(4, "等", "级"),
        Change(5, "李四", "周七"),
        Change(6, "甲", "丙"),
        Change(7, "0000", "5802"),
        Change(8, "组织", "评审"),
        Change(9, "25", "28"),
        // Letters that the row has elsewhere, under a mark: what is copied is the letter, not the mark over it.
        Change(0, "荣", "誉"),
        Change(2, "书房", "阅读"),
        Change(7, "1234", "1004"),
    ];
    let sheet = Sheet {
        size: SIZE,
        paper: PHOTO,
        shapes,
        rows: all,
        over: false,
        turned: 0.0,
        blur: 0.9,
        quality: 85,
        grown: None,
        grain: 0,
        worn: 0.0,
        sharp: 0.0,
    };
    if worn {
        // As a phone photographs a pale print. Each new word is copied from letters under a mark; the marks themselves are changed on
        // the other sheets, as nobody could print the same wear twice.
        let copied =
            [(0, "荣", "誉"), (1, "书", "证"), (2, "书房", "阅读"), (3, "征集", "校园"), (4, "二", "等"), (5, "李四", "张三"), (7, "1234", "1004")];
        let changes = copied.into_iter().map(|(row, old, new)| Change(row, old, new)).collect();
        let sheet = Sheet { worn: 0.85, sharp: 0.9, blur: 1.1, ..sheet };
        return Ok(Case { name: "worn marks", ppi: 205.0, sheet, changes, typed: None });
    }
    changes.extend(marks_to_change(&sheet, &[("阅读", "诗歌"), ("示例", "演示"), ("证书", "奖状")])?);
    changes.extend(marks_to_change(&sheet, &[("2026", "2025")])?);
    Ok(Case { name: "certificate", ppi: 205.0, sheet, changes, typed: None })
}

/// [`PROSE`] under the marks `marks`, one of which is changed too. The words of `changes` lie under a mark, but for one that
/// shows how a word beside them comes out.
fn marked(name: &'static str, set: &Type, marks: Vec<Row>, changes: &[Change], words: &[(&'static str, &'static str)]) -> Result<Case> {
    let mut all = rows(&PROSE, set, [130.0, 190.0], 92.0);
    all.extend(marks);
    let sheet = plain_sheet(all);
    let changes = changes.iter().copied().chain(marks_to_change(&sheet, words)?).collect();
    Ok(Case { name, ppi: 150.0, sheet, changes, typed: None })
}

/// The samples.
pub(super) fn cases(fonts: &mut Fonts) -> Result<Vec<Case>> {
    let set = &mut Set(fonts);
    let mut out = vec![certificate(set, false)?, certificate(set, true)?];
    let (book, bold) = (set.face(SONGTI_BOOK, 36.0)?, set.face(SONGTI_BOLD, 36.0)?);
    let beside = Change(5, "三天", "五天");
    // What nothing crosses is read and changed as ever, and as fast.
    let clean = plain_sheet(rows(&PROSE, &book, [130.0, 190.0], 92.0));
    out.push(Case { name: "no marks", ppi: 150.0, sheet: clean, changes: vec![beside, Change(3, "合格", "优秀")], typed: None });
    let dense = mark("内部资料请勿外传", set.face(SONGTI_BOLD, 40.0)?, [134, 134, 138], 1.0, -30.0, [500.0, 560.0]);
    let changes = [Change(1, "不能", "不得"), Change(3, "合格", "优秀"), Change(5, "参加", "出席")];
    out.push(marked(
        "dark and dense",
        &book,
        all_over(SHEET, &dense, 420.0, 112.0),
        &changes,
        &[("请勿", "不可"), ("资料", "文件"), ("内部", "公开")],
    )?);
    let red = mark("示例单位专用", set.face(HEITI, 62.0)?, [220, 36, 36], 0.34, -35.0, [470.0, 620.0]);
    let blue = Row { ink: [36, 76, 214], way: Way::Straight(28.0), at: [470.0, 380.0], ..red.clone() };
    let changes = [Change(1, "更换", "变动"), Change(3, "合格", "优秀"), Change(4, "操作", "动手"), beside];
    out.push(marked(
        "red over the text",
        &bold,
        all_over(SHEET, &red, 560.0, 210.0),
        &changes,
        &[("专用", "存档"), ("单位", "公司"), ("示例", "演示")],
    )?);
    let changes = [Change(1, "最多", "至少"), Change(3, "合格", "优秀"), Change(4, "实际", "动手"), beside];
    out.push(marked(
        "blue over the text",
        &bold,
        all_over(SHEET, &blue, 560.0, 210.0),
        &changes,
        &[("单位", "公司"), ("内部", "外部"), ("使用", "参考")],
    )?);
    for case in out.iter_mut().filter(|c| c.name.ends_with("over the text")) {
        case.sheet.over = true;
        case.sheet.rows[3].ink = [186, 30, 36];
    }
    let big = Row { tracking: 0.1, ..mark("机密", set.face(HEITI, 470.0)?, [206, 206, 212], 1.0, -30.0, [300.0, 875.0]) };
    let hollow = Row { hollow: Some(9.0), ink: [222, 70, 70], strength: 0.8, ..big.clone() };
    let changes = [Change(1, "随意", "自行"), Change(4, "笔试", "面谈"), Change(5, "参加", "出席"), Change(0, "学员", "居民")];
    out.push(marked("one large word", &book, vec![big], &changes, &[("机", "绝"), ("密", "要")])?);
    out.push(marked("one large outline", &book, vec![hollow], &changes, &[("机", "绝"), ("密", "要")])?);
    out.push(table(set)?);
    out.push(contract(set)?);
    let faint = mark("示例单位内部使用", set.face(SONGTI_BOLD, 44.0)?, [186, 186, 190], 1.0, -35.0, [480.0, 640.0]);
    let faint = all_over(SHEET, &faint, 520.0, 170.0);
    let changes = [Change(1, "选择", "报读"), Change(3, "组织", "安排"), beside];
    let mut askew = marked("askew by 2 degrees", &book, faint.clone(), &changes, &[("单位", "公司"), ("内部", "外部"), ("使用", "参考")])?;
    askew.sheet.turned = 2.0;
    out.push(askew);
    let mut poor = marked("compressed and enlarged", &bold, faint, &changes, &[("单位", "公司"), ("内部", "外部"), ("使用", "参考")])?;
    // Drawn as small as it was taken from the screen, then made as large as the others.
    const LESS: f64 = 0.62;
    for row in &mut poor.sheet.rows {
        (row.set.size, row.at) = (row.set.size * LESS, row.at.map(|v| v * LESS));
    }
    poor.sheet.size = SHEET_SMALL;
    (poor.sheet.blur, poor.sheet.quality, poor.sheet.grown) = (0.45, 38, Some(1.0 / LESS));
    out.push(poor);
    out.push(directions(set)?);
    out.push(seal(set)?);
    let ways = [
        ("typed, marks as text", Mark::Text),
        ("typed, marks beneath", Mark::Beneath),
        ("typed, marks in a form", Mark::Form),
        ("typed, marks a picture", Mark::Picture),
    ];
    for (name, mark) in ways {
        out.push(typed_page(set, name, mark)?);
    }
    Ok(out)
}

/// A page of a PDF, with text in two languages and a watermark over it.
fn typed_page(set: &mut Set, name: &'static str, mark: Mark) -> Result<Case> {
    const TEXT: [&str; 4] = [
        "The meeting room on the second floor is open to all members.",
        "Please book it two days ahead and leave it as you found it.",
        "Lost keys are replaced at the front desk for a small fee.",
        "Questions about these rules can be sent to the office.",
    ];
    let latin = set.face(Face("Supplemental/Arial.ttf", 0, None, 0.0, 0), 34.0)?;
    let mut all = rows(&PROSE[..4], &set.kai(36.0)?, [130.0, 190.0], 92.0);
    all.extend(rows(&TEXT, &latin, [130.0, 570.0], 92.0));
    let grey = self::mark("示例单位内部使用", set.kai(60.0)?, [90, 90, 96], 0.4, -35.0, [330.0, 640.0]);
    all.extend(all_over(SHEET, &grey, 660.0, 230.0));
    let mut changes = vec![Change(1, "学员", "居民"), Change(3, "合格", "优秀"), Change(4, "second", "fourth"), Change(6, "keys", "bags")];
    let sheet = Sheet { over: mark != Mark::Beneath, ..plain_sheet(all) };
    if mark != Mark::Picture {
        changes.extend(marks_to_change(&sheet, &[("单位", "公司"), ("内部", "外部"), ("示例", "演示")])?);
    }
    let press = Press::of(&sheet, 150.0)?;
    Ok(Case { name, ppi: 150.0, sheet, changes, typed: Some((press, mark)) })
}

const SHEET_SMALL: (usize, usize) = (868, 620);

fn table(set: &mut Set) -> Result<Case> {
    let (head, cell) = (set.face(HEITI, 32.0)?, set.face(Face(TIMES, 0, None, 0.0, 0), 34.0)?);
    let columns = [120.0, 400.0, 640.0, 880.0, 1120.0];
    let lines = [
        ["材料名称", "数量", "单价", "金额", "备注"],
        ["甲类钢板", "128", "36.50", "4672.00", "A-01"],
        ["乙类钢板", "96", "41.25", "3960.00", "A-02"],
        ["铝合金条", "540", "7.80", "4212.00", "B-07"],
        ["紧固螺栓", "2300", "0.65", "1495.00", "C-11"],
        ["密封垫片", "860", "1.20", "1032.00", "C-15"],
        ["绝缘胶带", "75", "9.90", "742.50", "D-03"],
        ["合计", "3999", "", "16113.50", ""],
    ];
    let mut all = Vec::new();
    for (j, line) in lines.iter().enumerate() {
        for (text, x) in line.iter().zip(columns).filter(|(t, _)| !t.is_empty()) {
            let set = if text.is_ascii() { &cell } else { &head };
            all.push(body(text, set, [x + 24.0, 170.0 + 96.0 * j as f64]));
        }
    }
    let find = |text: &str| all.iter().position(|r| r.text == text).with_context(|| format!("no cell says {text}"));
    let mut changes = vec![
        Change(find("36.50")?, "36", "58"),
        Change(find("4212.00")?, "00", "75"),
        Change(find("C-11")?, "11", "24"),
        Change(find("3999")?, "3999", "4068"),
        Change(find("紧固螺栓")?, "螺栓", "铆钉"),
        Change(find("128")?, "128", "175"),
    ];
    let grey = mark("样张仅供测试", set.face(SONGTI_BOLD, 50.0)?, [178, 178, 184], 1.0, -35.0, [480.0, 620.0]);
    all.extend(all_over(SHEET, &grey, 480.0, 170.0));
    let ink = [60, 60, 66];
    let mut sheet = plain_sheet(all);
    let (left, right, top, bottom) = (columns[0], 1300.0, 110.0, 110.0 + 96.0 * lines.len() as f64);
    let across = (0..=lines.len()).map(|j| top + 96.0 * j as f64).map(|y| Shape::Line { from: [left, y], to: [right, y], width: 2.0 });
    let down = columns.into_iter().chain([right]).map(|x| Shape::Line { from: [x, top], to: [x, bottom], width: 2.0 });
    sheet.shapes = across.chain(down).map(|s| (s, Kind::Body, ink)).collect();
    changes.extend(marks_to_change(&sheet, &[("测试", "练习"), ("样张", "草稿"), ("仅供", "只作")])?);
    Ok(Case { name: "table", ppi: 150.0, sheet, changes, typed: None })
}

fn contract(set: &mut Set) -> Result<Case> {
    const TEXT: [&str; 10] = [
        "This agreement is made between the Supplier and the Customer named",
        "on the first page, and takes effect on 14 March 2026. The Supplier",
        "shall deliver the goods listed in Schedule A within thirty days of",
        "each order. Payment is due within sixty days of the invoice date.",
        "Either party may end this agreement by giving ninety days notice in",
        "writing. The Customer shall keep all drawings, prices and samples",
        "secret, both during the agreement and for five years afterwards.",
        "Any change to these terms must be made in writing and signed by",
        "both parties. If one term is found to be void, the others remain",
        "in force. Disputes are settled by the courts at the seller's seat.",
    ];
    let text = set.face(Face(TIMES, 0, None, 0.0, 0), 40.0)?;
    let mut all = rows(&TEXT, &text, [130.0, 150.0], 80.0);
    let grey =
        mark("CONFIDENTIAL", set.face(Face("Supplemental/Arial Bold.ttf", 0, None, 0.0, 0), 124.0)?, [198, 198, 204], 1.0, -33.0, [330.0, 800.0]);
    let above = [[-0.0, -430.0], [0.0, 0.0], [330.0, 390.0]].map(|[x, y]| Row { at: [grey.at[0] + x, grey.at[1] + y], ..grey.clone() });
    all.extend(above);
    let mut changes = vec![Change(0, "between", "amongst"), Change(3, "days", "week"), Change(6, "the", "its"), Change(1, "March", "April")];
    let sheet = plain_sheet(all);
    changes.extend(marks_to_change(&sheet, &[("CONFID", "CREDID"), ("ENT", "UND")])?);
    Ok(Case { name: "contract", ppi: 150.0, sheet, changes, typed: None })
}

/// Rows of text in several directions on one page.
fn directions(set: &mut Set) -> Result<Case> {
    let (text, wide) = (set.face(SONGTI_BOLD, 40.0)?, set.face(HEITI, 40.0)?);
    let turned = |text: &str, set: &Type, falls, at| Row { way: Way::Straight(falls), ..body(text, set, at) };
    let all = vec![
        body("同一页上有几种方向的文字", &text, [420.0, 110.0]),
        turned("向下倾斜十五度的一行说明文字", &text, 15.0, [150.0, 220.0]),
        turned("向上倾斜三十五度的另一行", &wide, -35.0, [180.0, 860.0]),
        turned("横放着的九十度文字", &text, 90.0, [1240.0, 220.0]),
        Row { way: Way::Stacked, ..body("从上到下竖排的字", &wide, [1080.0, 250.0]) },
        turned("Rising text at 35 degrees", &set.face(Face(TIMES, 0, None, 0.0, 0), 42.0)?, -35.0, [560.0, 900.0]),
        body("最后一行仍然是水平的", &text, [300.0, 950.0]),
    ];
    let changes = vec![
        Change(0, "几种", "三种"),
        Change(1, "说明", "普通"),
        Change(2, "另一行", "第二行"),
        Change(3, "文字", "标题"),
        Change(4, "竖排", "直排"),
        Change(5, "text", "line"),
    ];
    Ok(Case { name: "several directions", ppi: 150.0, sheet: plain_sheet(all), changes, typed: None })
}

/// Text round a seal, which nothing is asked of yet, and rows under it.
fn seal(set: &mut Set) -> Result<Case> {
    let (text, ring) = (set.face(SONGTI_BOLD, 42.0)?, set.face(SONGTI_BOLD, 54.0)?);
    let (ink, middle) = ([206, 40, 42], [900.0, 560.0]);
    let pressed = |text: &str, set: &Type, way, at| Row { kind: Kind::Seal, ink, strength: 0.92, way, ..body(text, set, at) };
    let all = vec![
        body("以上内容经双方核对无误，特此确认。", &text, [140.0, 240.0]),
        body("单位名称：示例贸易有限公司", &text, [560.0, 540.0]),
        body("签署日期：2026年12月25日", &text, [560.0, 630.0]),
        pressed("示例贸易有限公司专用章", &ring, Way::Round(150.0), middle),
        pressed("合同专用", &set.face(SONGTI_BOLD, 46.0)?, Way::Straight(0.0), [middle[0] - 92.0, middle[1] + 150.0]),
    ];
    let mut sheet = plain_sheet(all);
    sheet.shapes = vec![
        (Shape::Ring { centre: middle, radius: 225.0, width: 9.0 }, Kind::Seal, ink),
        (Shape::Star { centre: middle, radius: 62.0 }, Kind::Seal, ink),
    ];
    let changes = vec![Change(0, "双方", "三方"), Change(1, "贸易", "建筑"), Change(2, "25日", "26号"), Change(4, "专用", "备案")];
    Ok(Case { name: "seal", ppi: 150.0, sheet, changes, typed: None })
}
