//! PowerPoint presentation (.pptx, Office Open XML PresentationML): a slide per page, with the
//! page's paragraphs, pictures and tables where the page has them. The largest text is the title.

use std::collections::HashMap;
use std::sync::Arc;

use crate::as_docx::{image_mime, room_for};
use crate::{Image, Page, Run, Table, hex};
use craft_pptx::table::{Cell, Table as DmlTable};
use craft_pptx::text::{BodyProps, ParaProps, Paragraph, Run as DmlRun, RunKind, RunProps, Spacing, TextBody};
use craft_pptx::{
    Background, ColorBase, ColorRef, Fill, Geom, Line, MediaId, MediaItem, Plain, Presentation, Rgba, Shape, ShapeId, ShapeKind, Size, Slide,
    SlideId, Xfrm, style::PictureFill,
};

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

/// Whether `text` has Chinese, Japanese or Korean characters: PowerPoint then checks and breaks it
/// as such.
fn east_asian(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}'))
}

/// A formatted DrawingML text run.
fn dml_run(text: &str, size: f64, bold: bool, italic: bool, color: [f64; 3]) -> DmlRun {
    let sz = if size.is_finite() { size.clamp(1.0, 4000.0) } else { 12.0 };
    let fill =
        hex(color).and_then(|h| rgba_from_hex(&h)).map(|c| Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb: c }, mods: Vec::new() } });
    DmlRun {
        text: text.to_string(),
        props: RunProps {
            size: Some(sz),
            lang: Some(if east_asian(text) { "zh-CN" } else { "en-US" }.to_owned()),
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
    let lines = if turned { 1.0 } else { (bh / (size * 1.25)).round().clamp(1.0, 10_000.0) };
    let wraps = lines > 1.0;
    if wraps {
        // Room for a font a little wider than the page's.
        xfrm.w = (xfrm.w * 1.02 + 1.0).min(MAX_ITEM_PT);
    }
    let line_spacing = wraps.then(|| Spacing::Pts((bh / lines * placing.scale).clamp(1.0, 1584.0)));
    let dml_runs = runs.iter().map(|r| dml_run(&r.text, r.block.size * placing.scale, r.block.bold, r.block.italic, r.block.color)).collect();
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
            let run = dml_run(&c.text, c.size * placing.scale, c.bold, c.italic, c.color);
            cells.push(Cell {
                text: TextBody { paragraphs: vec![Paragraph { runs: vec![run], ..Default::default() }], ..Default::default() },
                grid_span: span as u32,
                row_span: 1,
                borders: borders.clone(),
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
        rows.push(craft_pptx::table::Row { height: row_h, cells });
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
    let dummy = [Page::default()];
    let pages = if pages.is_empty() { &dummy[..] } else { pages };

    let (sw, sh) = pages.first().map_or((720.0, 540.0), |p| (slide_pt(p.width, 720.0), slide_pt(p.height, 540.0)));

    let mut global_media: Vec<(String, &Image)> = Vec::new();
    // Shared picture bytes remain alive throughout export; only admitted media enter this map.
    let mut media_of: HashMap<*const u8, usize> = HashMap::new();
    let mut slides: Vec<Arc<Slide>> = Vec::new();
    let body = crate::layout::body_size(pages);

    for (slide_idx, p) in pages.iter().enumerate() {
        let (tables, consumed) = crate::tables(&p.blocks, &p.rules);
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
                    under.push(Shape {
                        id: ShapeId(shape_id),
                        name: format!("Picture {shape_id}"),
                        xfrm: Some(placing.place_turned(im.rect, im.size, im.rotation)),
                        kind: ShapeKind::Picture { fill: PictureFill { media: MediaId(global_img_idx as u32), ..Default::default() } },
                        geom: Geom::Preset { name: "rect".into(), adj: Vec::new() },
                        ..Default::default()
                    });
                }
            }
            shape_id += 1;
        }
        // The largest first, so that a small picture on a large one shows.
        under.sort_by(|a, b| {
            let area = |s: &Shape| s.xfrm.map_or(0.0, |x| x.w * x.h);
            area(b).total_cmp(&area(a))
        });
        let shapes = under.into_iter().chain(text).collect();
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

    craft_pptx::export(&pres, &Plain).unwrap_or_default()
}

#[cfg(test)]
mod tests;
