//! PowerPoint presentation (.pptx, Office Open XML PresentationML): a slide per page, with the
//! page's paragraphs, pictures and tables where the page has them. The largest text is the title.

use std::collections::HashMap;
use std::sync::Arc;

use crate::as_docx::{APPLICATION, image_mime, room_for};
use crate::{Block, Drawing, Drawn, Face, Image, Page, Run, Step, Table, hex};
use halopdf_pptx::table::{Cell, Table as DmlTable};
use halopdf_pptx::text::{Anchor, BodyProps, ParaProps, Paragraph, Run as DmlRun, RunKind, RunProps, Spacing, TextBody};
use halopdf_pptx::{
    Background, ColorBase, ColorRef, CustomPath, Defaults, Fill, Geom, Line, Master, MediaId, MediaItem, Plain, Presentation, Rgba, Shape, ShapeId,
    ShapeKind, Size, Slide, SlideId, Xfrm, style::PictureFill,
};

/// The plain master and theme, in a file that names HaloPDF as the program that wrote it.
struct Ours;

impl Defaults for Ours {
    fn master(&self, size: Size, after: u32) -> (Master, u32) {
        Plain.master(size, after)
    }
    fn application(&self) -> &str {
        APPLICATION
    }
}

/// Items on a slide in reading order.
enum SlideBodyItem<'a> {
    /// A paragraph's runs (at least one).
    Para(Vec<Run<'a>>),
    Table(Table),
    Img(&'a Image),
}

/// Clamp slide dimensions in points to PowerPoint's allowed range: 1 inch (72 pt) to 56 inches (4032 pt).
fn slide_pt(pt: f64, default_pt: f64) -> f64 {
    if pt.is_finite() && pt > 0.0 { pt.clamp(72.0, 4032.0) } else { default_pt }
}

/// The furthest a position or size may be from the slide's corner (about 1,100 inches in points).
const MAX_ITEM_PT: f64 = 78_740.0;

/// Where a page's parts go on the slide: a page of another size or shape than the slides is made
/// to fit, and stands in the middle.
struct Placing {
    scale: f64,
    left: f64,
    top: f64,
    page_height: f64,
}

impl Placing {
    fn of(page: &Page, (sw, sh): (f64, f64)) -> Self {
        let usable = |v: f64| v.is_finite() && (1.0..=1e6).contains(&v);
        if !usable(page.width) || !usable(page.height) {
            return Self { scale: 1.0, left: 0.0, top: 0.0, page_height: sh };
        }
        let scale = (sw / page.width).min(sh / page.height);
        Self { scale, left: (sw - page.width * scale) / 2.0, top: (sh - page.height * scale) / 2.0, page_height: page.height }
    }

    /// `rect` ([x0, y0, x1, y1], y up) on the slide. A page that says something lies nowhere near it
    /// has it at the slide's corner.
    fn place(&self, rect: [f64; 4]) -> Xfrm {
        let near = |v: f64| if v.is_finite() && v.abs() <= MAX_ITEM_PT { v } else { 0.0 };
        let size = |v: f64| if v.is_finite() { v.clamp(1.0, MAX_ITEM_PT) } else { 1.0 };
        let (x, y) = (self.left + rect[0] * self.scale, self.top + (self.page_height - rect[3]) * self.scale);
        Xfrm::new(near(x), near(y), size((rect[2] - rect[0]) * self.scale), size((rect[3] - rect[1]) * self.scale))
    }

    /// [`Self::place`] for something `width` × `height` that is turned by `rotation` degrees,
    /// counterclockwise, in the middle of `rect`.
    fn place_turned(&self, rect: [f64; 4], [width, height]: [f64; 2], rotation: f64) -> Xfrm {
        let upright = self.place(rect);
        let turn = (-rotation).rem_euclid(360.0);
        if !turn.is_finite() || turn < 0.1 || turn > 359.9 || !(width.is_finite() && height.is_finite()) {
            return upright;
        }
        let (w, h) = ((width * self.scale).clamp(1.0, MAX_ITEM_PT), (height * self.scale).clamp(1.0, MAX_ITEM_PT));
        Xfrm { x: upright.x + (upright.w - w) / 2.0, y: upright.y + (upright.h - h) / 2.0, w, h, rot: turn, ..Default::default() }
    }
}

/// The box around the blocks of a paragraph's runs.
fn bounds(runs: &[Run]) -> [f64; 4] {
    runs.iter().map(|r| r.block.rect).fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |a, b| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    })
}

/// Parse a 6-digit hex color string into `Rgba`.
fn rgba_from_hex(h: &str) -> Option<Rgba> {
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Rgba::rgb(r, g, b))
}

fn solid(rgb: Rgba) -> Fill {
    Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb }, mods: Vec::new() } }
}

/// A formatted DrawingML text run.
fn dml_run(text: &str, size: f64, bold: bool, italic: bool, color: [f64; 3], face: Face) -> DmlRun {
    let sz = if size.is_finite() { size.clamp(1.0, 4000.0) } else { 12.0 };
    let east_asian = face.east_asian(text);
    let fill =
        hex(color).and_then(|h| rgba_from_hex(&h)).map(|c| Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb: c }, mods: Vec::new() } });
    DmlRun {
        text: text.to_string(),
        props: RunProps {
            size: Some(sz),
            lang: Some(if east_asian.is_some() { "zh-CN" } else { "en-US" }.to_owned()),
            font: (face != Face::Sans).then(|| face.latin().to_owned()),
            font_ea: east_asian.map(str::to_owned),
            bold: if bold { Some(true) } else { None },
            italic: if italic { Some(true) } else { None },
            fill,
            ..Default::default()
        },
        kind: RunKind::Text,
    }
}

/// A paragraph in a box where the page has it. A line of its own never wraps, whatever font shows it;
/// a longer paragraph keeps its width and the distance of its lines.
fn text_shape(id: u32, name: &str, runs: &[Run], placing: &Placing) -> Shape {
    let rect = bounds(runs);
    let first = runs.first().map(|r| r.block);
    let (size, rotation) = first.map_or((12.0, 0.0), |b| (b.size, b.rotation));
    let size = if size.is_finite() && size > 0.0 { size } else { 12.0 };
    let turned = rotation.is_finite() && rotation.abs() > 0.1;
    let (bw, bh) = (rect[2] - rect[0], rect[3] - rect[1]);
    // How long a turned line is, from the box around it: along the axis it leans to.
    let (sin, cos) = (rotation.to_radians().sin().abs(), rotation.to_radians().cos().abs());
    let line = size * 1.2;
    let along = if cos > sin { (bw - line * sin) / cos } else { (bh - line * cos) / sin };
    let mut xfrm = if turned { placing.place_turned(rect, [along, line], rotation) } else { placing.place(rect) };
    let several = crate::line_layout(runs).filter(|_| !turned);
    let wraps = several.is_some();
    if wraps {
        // Room for a font a little wider than the page's.
        xfrm.w = (xfrm.w * 1.05).min(MAX_ITEM_PT);
    }
    let line_spacing = several.map(|(_, distance)| Spacing::Pts((distance * placing.scale).clamp(1.0, 1584.0)));
    let dml_runs =
        runs.iter().map(|r| dml_run(&r.text, r.block.size * placing.scale, r.block.bold, r.block.italic, r.block.color, r.block.face)).collect();
    Shape {
        id: ShapeId(id),
        name: format!("{name} {id}"),
        xfrm: Some(xfrm),
        kind: ShapeKind::Shape,
        geom: Geom::Preset { name: "rect".into(), adj: Vec::new() },
        fill: Some(Fill::None),
        text_box: true,
        text: Some(TextBody {
            body: BodyProps {
                inset_l: Some(0.0),
                inset_t: Some(0.0),
                inset_r: Some(0.0),
                inset_b: Some(0.0),
                wrap: Some(wraps),
                ..Default::default()
            },
            paragraphs: vec![Paragraph { runs: dml_runs, props: ParaProps { line_spacing, ..Default::default() }, ..Default::default() }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A shape of the page, as one that can be edited: a plain box where the outline is one.
fn drawing_shape(id: u32, drawing: &Drawing, placing: &Placing) -> Option<Shape> {
    let rect = drawing.bounds()?;
    let xfrm = placing.place(rect);
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let mut outline = String::new();
    let mut put = |letter: char, points: &[[f64; 2]]| {
        outline.push(letter);
        points.iter().for_each(|[x, y]| outline.push_str(&format!(" {:.2} {:.2}", x - rect[0], rect[3] - y)));
        outline.push(' ');
    };
    for step in &drawing.outline {
        match step {
            Step::Move(p) => put('M', &[*p]),
            Step::Line(p) => put('L', &[*p]),
            Step::Curve(a, b, c) => put('C', &[*a, *b, *c]),
            Step::Close => put('Z', &[]),
        }
    }
    let corner =
        |p: &[f64; 2]| [p[0] - rect[0], rect[2] - p[0]].iter().any(|d| *d < 0.01) && [p[1] - rect[1], rect[3] - p[1]].iter().any(|d| *d < 0.01);
    let is_box = matches!(drawing.outline.as_slice(), [Step::Move(a), Step::Line(b), Step::Line(c), Step::Line(d), Step::Close | Step::Line(_)] | [Step::Move(a), Step::Line(b), Step::Line(c), Step::Line(d), Step::Line(_), Step::Close] if [a, b, c, d].iter().all(|p| corner(p)) && w > 0.01 && h > 0.01);
    let geom = if is_box {
        Geom::preset("rect")
    } else {
        // A straight line has no extent across it.
        Geom::Custom {
            paths: vec![CustomPath { w: w.max(0.01), h: h.max(0.01), d: outline.trim_end().to_owned(), stroke: true, ..Default::default() }],
        }
    };
    let colour = |c: [f64; 3]| hex(c).and_then(|h| rgba_from_hex(&h)).map(solid);
    let line = match drawing.stroke {
        Some((c, width)) => Line { width: Some((width * placing.scale).clamp(0.1, 1584.0)), fill: colour(c), ..Default::default() },
        None => Line { fill: Some(Fill::None), ..Default::default() },
    };
    Some(Shape {
        id: ShapeId(id),
        name: format!("Shape {id}"),
        xfrm: Some(xfrm),
        kind: ShapeKind::Shape,
        geom,
        fill: Some(drawing.fill.and_then(colour).unwrap_or(Fill::None)),
        line: Some(line),
        ..Default::default()
    })
}

/// Whether text that lines up is no table on a slide, where it stays in its place and looks the same
/// without a grid: a list of contents, whose rows end with page numbers that never go down, or text of
/// which too little shares its rows and columns with others.
fn only_lines_up(t: &Table) -> bool {
    let numbers: Option<Vec<u32>> = t.rows.iter().map(|row| row.last().and_then(|c| c.text.trim().parse().ok())).collect();
    let contents = numbers.is_some_and(|n| n.len() > 1 && n.is_sorted());
    let filled = t.rows.iter().flatten().filter(|c| !c.text.trim().is_empty()).count();
    t.ruled.is_none() && (contents || filled * 3 < t.rows.len() * t.cols.len() * 2)
}

/// A DrawingML table shape with explicit cell borders, where the page has the table.
fn pptx_table(shape_id: u32, t: &Table, placing: &Placing) -> Shape {
    let mut edges = t.cols.clone();
    edges.push(t.rect[2]);
    let widths_pt: Vec<f64> = edges.windows(2).map(|w| (w[1] - w[0]).max(20.0)).collect();
    let widths: Vec<f64> = widths_pt.iter().map(|w| if w.is_finite() { (w * placing.scale).clamp(10.0, MAX_ITEM_PT) } else { 20.0 }).collect();
    let place = placing.place(t.rect);
    let table_w = widths.iter().sum::<f64>().min(MAX_ITEM_PT);
    let table_h = place.h;
    let row_h = table_h / t.rows.len().max(1) as f64;

    let border = Some(Line {
        width: Some(1.0),
        fill: Some(Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb: Rgba::rgb(0x99, 0x99, 0x99) }, mods: Vec::new() } }),
        ..Default::default()
    });
    let borders = [border.clone(), border.clone(), border.clone(), border];

    let mut rows = Vec::with_capacity(t.rows.len());
    for row in &t.rows {
        let mut cells = Vec::new();
        for c in row {
            let span = c.span.max(1);
            let run = dml_run(&c.text, c.size * placing.scale, c.bold, c.italic, c.color, c.face);
            cells.push(Cell {
                text: TextBody { paragraphs: vec![Paragraph { runs: vec![run], ..Default::default() }], ..Default::default() },
                grid_span: span as u32,
                row_span: 1,
                borders: borders.clone(),
                anchor: Some(Anchor::Middle),
                ..Default::default()
            });
            for _ in 1..span {
                cells.push(Cell { h_merge: true, borders: borders.clone(), ..Default::default() });
            }
        }
        let used: usize = row.iter().map(|c| c.span).sum();
        for _ in used..t.cols.len() {
            cells.push(Cell { borders: borders.clone(), ..Default::default() });
        }
        rows.push(halopdf_pptx::table::Row { height: row_h, cells });
    }

    Shape {
        id: ShapeId(shape_id),
        name: format!("Table {shape_id}"),
        xfrm: Some(Xfrm { w: table_w, ..place }),
        // PDF cells already carry their formatting; do not invent a themed header or banding.
        kind: ShapeKind::Table(DmlTable { cols: widths, rows, style: "none".into(), first_row: false, band_row: false, ..Default::default() }),
        ..Default::default()
    }
}

/// A PowerPoint presentation (.pptx, Office Open XML PresentationML): each page becomes a slide with
/// its paragraphs, pictures and tables in their places, text over pictures. All slides have the size
/// of the first page; pages of another size are made to fit it.
///
/// When `pages` is empty, produces a presentation with a single blank slide so the resulting
/// `.pptx` file is a valid OpenXML package that PowerPoint can open without repair warnings.
pub fn pptx(pages: &[Page], title: &str) -> Vec<u8> {
    pptx_with_drawings(pages, &[], title)
}

/// [`pptx`] with the shapes each page draws, in the order it draws them: they go under its pictures,
/// but for those that are only lines, which mark something in a picture.
pub fn pptx_with_drawings(pages: &[Page], drawn: &[Drawn], title: &str) -> Vec<u8> {
    let dummy = [Page::default()];
    let pages = if pages.is_empty() { &dummy[..] } else { pages };

    let (sw, sh) = pages.first().map_or((720.0, 540.0), |p| (slide_pt(p.width, 720.0), slide_pt(p.height, 540.0)));

    let mut global_media: Vec<(String, &Image)> = Vec::new();
    // Shared picture bytes remain alive throughout export; only admitted media enter this map.
    let mut media_of: HashMap<*const u8, usize> = HashMap::new();
    let mut slides: Vec<Arc<Slide>> = Vec::new();
    let body = crate::layout::body_size(pages);

    for (slide_idx, p) in pages.iter().enumerate() {
        let (tables, mut consumed) = crate::tables(&p.blocks, &p.rules);
        let (text, tables): (Vec<Table>, Vec<Table>) = tables.into_iter().partition(only_lines_up);
        let within = |tables: &[Table], b: &Block| {
            let (x, y) = ((b.rect[0] + b.rect[2]) / 2.0, (b.rect[1] + b.rect[3]) / 2.0);
            tables.iter().any(|t| t.rect[0] <= x && x <= t.rect[2] && t.rect[1] <= y && y <= t.rect[3])
        };
        for (taken, b) in consumed.iter_mut().zip(&p.blocks) {
            *taken &= !within(&text, b) || within(&tables, b);
        }
        let title_idx = p
            .blocks
            .iter()
            .enumerate()
            .filter(|(i, b)| !consumed.get(*i).copied().unwrap_or(false) && !b.text.trim().is_empty())
            .max_by(|(_, a), (_, b)| a.size.total_cmp(&b.size))
            .map(|(i, _)| i);

        let mut parts: Vec<([f64; 4], f64, SlideBodyItem)> = Vec::new();
        // The title is a shape of its own, so it joins no paragraph.
        let skip: Vec<bool> = (0..p.blocks.len()).map(|bi| Some(bi) == title_idx || consumed.get(bi).copied().unwrap_or(false)).collect();
        for runs in crate::flowing_paragraphs(&p.blocks, &skip, body) {
            let Some(first) = runs.first().map(|r| r.block) else { continue };
            let x1 = runs.iter().map(|r| r.block.rect[2]).fold(first.rect[2], f64::max);
            parts.push(([first.rect[0], first.rect[1], x1, first.rect[3]], first.size, SlideBodyItem::Para(runs)));
        }
        let table_rects: Vec<[f64; 4]> = tables.iter().map(|t| t.rect).collect();
        for t in tables {
            parts.push((t.rect, 11.0, SlideBodyItem::Table(t)));
        }
        for im in &p.images {
            parts.push((im.rect, (im.rect[3] - im.rect[1]).max(11.0), SlideBodyItem::Img(im)));
        }
        let items = crate::reading_order(p, parts);

        let placing = Placing::of(p, (sw, sh));
        // Text stands over pictures and tables, as it does on nearly every page.
        let (mut under, mut text): (Vec<Shape>, Vec<Shape>) = (Vec::new(), Vec::new());
        let mut shape_id = 2u32;
        if let Some(title_block) = title_idx.and_then(|ti| p.blocks.get(ti)) {
            let run = Run { block: title_block, text: title_block.text.clone() };
            text.push(text_shape(shape_id, "Title", &[run], &placing));
            shape_id += 1;
        }
        for item in &items {
            match item {
                SlideBodyItem::Para(runs) => text.push(text_shape(shape_id, "TextBox", runs, &placing)),
                SlideBodyItem::Table(t) => under.push(pptx_table(shape_id, t, &placing)),
                SlideBodyItem::Img(im) => {
                    let global_img_idx = match media_of.get(&im.bytes.as_ptr()) {
                        Some(&idx) => idx,
                        None if room_for(&global_media, im) => {
                            let n = global_media.len() + 1;
                            global_media.push((format!("image{n}.{}", im.ext), *im));
                            media_of.insert(im.bytes.as_ptr(), n);
                            n
                        }
                        None => continue,
                    };
                    let near = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.5);
                    let part = drawn.get(slide_idx).and_then(|d| d.cropped.iter().find(|[whole, _]| near(whole, &im.rect))).map(|[_, part]| *part);
                    // How much is cut off at the left, top, right and bottom, as fractions of the picture.
                    let (w, h) = (im.rect[2] - im.rect[0], im.rect[3] - im.rect[1]);
                    let crop = part.filter(|_| im.rotation.abs() < 0.1 && w > 0.0 && h > 0.0).map(|p| {
                        [(p[0] - im.rect[0]) / w, (im.rect[3] - p[3]) / h, (im.rect[2] - p[2]) / w, (p[1] - im.rect[1]) / h]
                            .map(|v| v.clamp(0.0, 0.99))
                    });
                    let xfrm = match part.filter(|_| crop.is_some()) {
                        Some(part) => placing.place(part),
                        None => placing.place_turned(im.rect, im.size, im.rotation),
                    };
                    under.push(Shape {
                        id: ShapeId(shape_id),
                        name: format!("Picture {shape_id}"),
                        xfrm: Some(xfrm),
                        kind: ShapeKind::Picture {
                            fill: PictureFill { media: MediaId(global_img_idx as u32), crop: crop.unwrap_or_default(), ..Default::default() },
                        },
                        geom: Geom::Preset { name: "rect".into(), adj: Vec::new() },
                        ..Default::default()
                    });
                }
            }
            shape_id += 1;
        }
        let is_line = |r: &[f64; 4]| r[2] - r[0] <= 3.0 || r[3] - r[1] <= 3.0;
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for drawing in drawn.get(slide_idx).into_iter().flat_map(|d| &d.shapes) {
            let Some(rect) = drawing.bounds() else { continue };
            // The lines of a table are its borders already.
            let inside = |t: &[f64; 4]| rect[0] >= t[0] - 3.0 && rect[1] >= t[1] - 3.0 && rect[2] <= t[2] + 3.0 && rect[3] <= t[3] + 3.0;
            if is_line(&rect) && table_rects.iter().any(inside) {
                continue;
            }
            let Some(shape) = drawing_shape(shape_id, drawing, &placing) else { continue };
            shape_id += 1;
            if drawing.fill.is_some() { &mut below } else { &mut above }.push(shape);
        }
        // The largest first, so that a small picture on a large one shows.
        under.sort_by(|a, b| {
            let area = |s: &Shape| s.xfrm.map_or(0.0, |x| x.w * x.h);
            area(b).total_cmp(&area(a))
        });
        let shapes = below.into_iter().chain(under).chain(above).chain(text).collect();
        let background = p
            .background
            .and_then(hex)
            .and_then(|h| rgba_from_hex(&h))
            .map(|rgb| Background::Fill { fill: Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb }, mods: Vec::new() } } });

        slides.push(Arc::new(Slide { id: SlideId(256 + slide_idx as u32), shapes, background, ..Default::default() }));
    }

    let media: Vec<MediaItem> = global_media
        .into_iter()
        .enumerate()
        .map(|(idx, (name, im))| MediaItem {
            id: MediaId((idx + 1) as u32),
            name,
            content_type: image_mime(im.ext).to_string(),
            data: Arc::new(im.bytes.to_vec()),
            link: None,
        })
        .collect();

    let mut pres = Presentation { slide_size: Size::new(sw, sh), slides, media, ..Default::default() };
    pres.props.title = title.to_string();

    halopdf_pptx::export(&pres, &Ours).unwrap_or_default()
}

#[cfg(test)]
mod tests;
