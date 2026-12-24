//! Seals: pictures of a company's or a person's seal, put on pages as large as the seal is, on many pages at once, or in
//! strips over the edges of several pages laid out like a fan.

use std::sync::Arc;

use halopdf_cutout::Picture;
use halopdf_render::{DocInfo, PageInfo};

use crate::{Edit, MarkFile};

/// Points in a millimetre.
pub const MM: f64 = 72.0 / 25.4;
/// The smallest and largest side of a seal, in millimetres.
pub const SIDES_MM: std::ops::RangeInclusive<f64> = 3.0..=300.0;
/// The largest file a seal is taken from.
pub const MAX_SOURCE_BYTES: usize = 64 << 20;
/// The largest PNG kept for a seal.
pub const MAX_SEAL_BYTES: usize = 4 << 20;

/// The picture in `bytes`, named `name`, the right way up: an image of any kind that can be put on a page, or the first page
/// of a PDF.
pub fn read_picture(name: &str, bytes: &[u8]) -> Result<Picture, String> {
    crate::guard(|| read(name, bytes))?
}

fn read(name: &str, bytes: &[u8]) -> Result<Picture, String> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(format!("{name}: the picture is larger than {} MB", MAX_SOURCE_BYTES >> 20));
    }
    if bytes.get(..bytes.len().min(1024)).unwrap_or_default().windows(5).any(|w| w == b"%PDF-") {
        let file = MarkFile { name: name.into(), bytes: Arc::new(bytes.to_vec()), page: 0 };
        let page = crate::mark_picture(&file, crate::MAX_MARK_PICTURE_SIDE)?;
        let own = |v: u8, a: u8| if a == 0 { 0 } else { (u32::from(v) * 255 / u32::from(a)).min(255) as u8 };
        let rgba = page.rgba.as_chunks::<4>().0.iter().flat_map(|[r, g, b, a]| [own(*r, *a), own(*g, *a), own(*b, *a), *a]).collect();
        return Picture::new(page.width, page.height, rgba).map_err(|e| e.to_string());
    }
    let converted;
    let bytes = if halopdf_create::is_heic(bytes) {
        converted = halopdf_create::heic_to_jpeg(name, bytes).map_err(|e| e.to_string())?;
        &converted
    } else {
        bytes
    };
    let limits = halopdf_image_codecs::Limits { max_pixels: halopdf_cutout::MAX_PIXELS, max_alloc: 1 << 30, ..Default::default() };
    let options = halopdf_image_codecs::DecodeOptions { keep_orientation: false, limits };
    let format = halopdf_image_codecs::detect(bytes).ok_or_else(|| format!("{name}: this is not a picture HaloPDF can read"))?;
    let image = halopdf_image_codecs::decode_as_with(format, bytes, &options).map_err(|e| format!("{name}: {e}"))?;
    Picture::new(image.width(), image.height(), image.to_rgba8()).map_err(|e| format!("{name}: {e}"))
}

/// `picture` as a PNG file.
pub fn png_of(picture: &Picture) -> Result<Vec<u8>, String> {
    let image =
        halopdf_image_codecs::Image::from_u8(picture.width(), picture.height(), halopdf_image_codecs::ChannelLayout::Rgba, picture.rgba().to_vec());
    let image = image.map_err(|e| e.to_string())?;
    halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())
}

/// The width in millimetres of a seal that looks like `mark`: a company's is 42 mm across, an invoice seal 40 by 30, a
/// person's 20.
pub fn usual_width(mark: &Picture) -> f64 {
    match halopdf_cutout::outline(mark) {
        halopdf_cutout::Outline::Round => 42.0,
        halopdf_cutout::Outline::Square => 20.0,
        halopdf_cutout::Outline::Oval | halopdf_cutout::Outline::Other => 40.0,
    }
}

/// The user space box of a mark `size` points large whose centre is at `centre` on the page as it is displayed (points from
/// its top left corner).
pub fn upright_box(page: &PageInfo, centre: [f64; 2], size: (f64, f64)) -> [f64; 4] {
    let (w, h) = (size.0 / 2.0, size.1 / 2.0);
    view_box(page, [centre[0] - w, centre[1] - h, centre[0] + w, centre[1] + h])
}

fn view_box(page: &PageInfo, [x0, y0, x1, y1]: [f64; 4]) -> [f64; 4] {
    let (a, b) = (page.view_to_user_f64(x0, y0), page.view_to_user_f64(x1, y1));
    [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
}

/// A place on a page told from its nearest corner, so that it is the same place on a page of another size or turned the
/// other way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// From the right side instead of the left one, and from the bottom instead of the top.
    pub right: bool,
    pub bottom: bool,
    /// How far the centre is from those sides, in points.
    pub across: f64,
    pub down: f64,
}

impl Spot {
    /// The spot at `centre` on `page` as it is displayed.
    pub fn of(page: &PageInfo, centre: [f64; 2]) -> Self {
        let (w, h) = (f64::from(page.width), f64::from(page.height));
        let (right, bottom) = (centre[0] > w / 2.0, centre[1] > h / 2.0);
        Self { right, bottom, across: if right { w - centre[0] } else { centre[0] }, down: if bottom { h - centre[1] } else { centre[1] } }
    }

    /// The same spot on `page`, moved in as far as a mark of `size` needs to lie on it whole.
    pub fn on(&self, page: &PageInfo, size: (f64, f64)) -> [f64; 2] {
        let place = |from_end: bool, off: f64, side: f64, mark: f64| {
            let at = if from_end { side - off } else { off };
            if mark >= side { side / 2.0 } else { at.clamp(mark / 2.0, side - mark / 2.0) }
        };
        let (w, h) = (f64::from(page.width), f64::from(page.height));
        [place(self.right, self.across, w, size.0), place(self.bottom, self.down, h, size.1)]
    }
}

/// The edit that puts one mark at the same spot of each of `pages`, as one step.
pub fn stamp_pages(info: &DocInfo, pages: &[usize], spot: Spot, size: (f64, f64), mark: Mark<'_>) -> Option<Edit> {
    let place = |page: &usize| info.pages.get(*page).map(|p| (*page, upright_box(p, spot.on(p, size), size)));
    let places: Vec<_> = pages.iter().filter_map(place).collect();
    (!places.is_empty()).then(|| Edit::StampPages {
        places,
        name: mark.name.into(),
        file: mark.file.clone(),
        author: mark.author.into(),
        ink: mark.ink,
    })
}

/// What is stamped, and who does it.
#[derive(Clone, Copy, Debug)]
pub struct Mark<'a> {
    pub name: &'a str,
    pub file: &'a MarkFile,
    pub author: &'a str,
    /// What is printed under it shows through, as it does through ink.
    pub ink: bool,
}

/// The side of the pages a seal goes over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Right,
    Left,
}

/// A seal over the edges of several pages: laid on each other a little apart, like a fan, their strips are the whole seal.
#[derive(Clone, Debug, PartialEq)]
pub struct Across {
    /// The pages, from the top of the pile.
    pub pages: Vec<usize>,
    pub side: Side,
    /// How far the middle of the seal is from the top of the page, in points.
    pub down: f64,
    /// The most pages one seal goes over; there are as many seals as it takes. A page that would be left alone joins the
    /// seal before it.
    pub per_seal: usize,
    /// The size of the whole seal, in points.
    pub size: (f64, f64),
    /// What is printed under it shows through, as it does through ink.
    pub ink: bool,
}

/// One strip of a seal on the edge of a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub page: usize,
    /// Which seal it is of, and which of that seal's strips from the left.
    pub seal: usize,
    pub part: usize,
    pub parts: usize,
    /// The columns of the seal's picture it shows.
    pub columns: (u32, u32),
    /// Where it lies on the page as displayed: points from the top left corner.
    pub place: [f64; 4],
}

/// How many pages each seal goes over: as many as asked for, then those that are left; a single one that is left goes with
/// the seal before it.
fn seals(pages: usize, per_seal: usize) -> Vec<usize> {
    let per = per_seal.max(2);
    let mut out = vec![per; pages / per];
    match (pages % per, out.last_mut()) {
        (0, Some(_)) => {}
        (1, Some(last)) => *last += 1,
        (left, _) => out.push(left),
    }
    out
}

/// Why a seal can't go over the edges of these pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AcrossError {
    #[error("Choose at least two pages.")]
    Pages,
    #[error("The seal would be cut into too many strips. Put fewer pages under one seal.")]
    Strips,
}

impl Across {
    /// The strips on the pages, from the first page to the last, of a seal whose picture is `width` pixels wide.
    pub fn strips(&self, info: &DocInfo, width: u32) -> Result<Vec<Strip>, AcrossError> {
        let pages: Vec<usize> = self.pages.iter().copied().filter(|p| *p < info.pages.len()).collect();
        if pages.len() < 2 {
            return Err(AcrossError::Pages);
        }
        let mut out = Vec::with_capacity(pages.len());
        let mut next = pages.iter();
        for (seal, parts) in seals(pages.len(), self.per_seal).into_iter().enumerate() {
            if parts as u64 > u64::from(width) {
                return Err(AcrossError::Strips);
            }
            let column = |i: usize| (i as u64 * u64::from(width) / parts as u64) as u32;
            for (at, page) in next.by_ref().take(parts).enumerate() {
                let Some(p) = info.pages.get(*page) else { continue };
                // Fanned out to the right the first page shows the left of the seal; fanned out to the left, the right of it.
                let part = if self.side == Side::Right { at } else { parts - 1 - at };
                let columns = (column(part), column(part + 1));
                let wide = f64::from(columns.1 - columns.0) / f64::from(width) * self.size.0;
                let (w, h) = (f64::from(p.width), f64::from(p.height));
                let middle = if self.size.1 >= h { h / 2.0 } else { self.down.clamp(self.size.1 / 2.0, h - self.size.1 / 2.0) };
                let (left, top) = (if self.side == Side::Right { w - wide } else { 0.0 }, middle - self.size.1 / 2.0);
                out.push(Strip { page: *page, seal, part, parts, columns, place: [left, top, left + wide, top + self.size.1] });
            }
        }
        Ok(out)
    }

    /// The edit that puts the strips of `seal` on the pages, as one step. Each page gets its own strip and no more of the
    /// seal.
    pub fn edit(&self, info: &DocInfo, seal: &Picture, name: &str, author: &str) -> Result<Edit, String> {
        let strips = self.strips(info, seal.width()).map_err(|e| e.to_string())?;
        let mut files: Vec<((usize, usize), MarkFile)> = Vec::new();
        let mut edits = Vec::with_capacity(strips.len());
        for strip in strips {
            let key = (strip.parts, strip.part);
            let file = match files.iter().find(|(k, _)| *k == key) {
                Some((_, file)) => file.clone(),
                None => {
                    let parts = halopdf_cutout::strips(seal, strip.parts).ok_or_else(|| AcrossError::Strips.to_string())?;
                    for (part, picture) in parts.iter().enumerate() {
                        files.push(((strip.parts, part), MarkFile { name: "seal.png".into(), bytes: Arc::new(png_of(picture)?), page: 0 }));
                    }
                    files.iter().find(|(k, _)| *k == key).map(|(_, f)| f.clone()).ok_or("the seal could not be cut")?
                }
            };
            let Some(page) = info.pages.get(strip.page) else { continue };
            edits.push(Edit::StampPages {
                places: vec![(strip.page, view_box(page, strip.place))],
                name: name.into(),
                file,
                author: author.into(),
                ink: self.ink,
            });
        }
        Ok(Edit::Batch { label: ACROSS_LABEL.into(), edits })
    }
}

/// What Undo calls a seal put over the edges of pages.
pub const ACROSS_LABEL: &str = "Stamp over page edges";

#[cfg(test)]
mod tests {
    use super::*;

    fn page(width: f32, height: f32, rotation: u16) -> PageInfo {
        let (w, h) = if rotation.is_multiple_of(180) { (width, height) } else { (height, width) };
        PageInfo { width, height, label: String::new(), crop: [10.0, 20.0, 10.0 + w, 20.0 + h], rotation }
    }

    #[test]
    fn no_page_is_left_under_a_seal_of_its_own() {
        assert_eq!(seals(3, 20), [3]);
        assert_eq!(seals(2, 2), [1 + 1]);
        assert_eq!(seals(3, 2), [3]);
        assert_eq!(seals(25, 10), [10, 10, 5]);
        assert_eq!(seals(11, 5), [5, 6]);
        assert_eq!(seals(21, 20), [21]);
        for pages in 2..60 {
            for per in 2..12 {
                let all = seals(pages, per);
                assert_eq!(all.iter().sum::<usize>(), pages);
                assert!(all.iter().all(|n| *n >= 2 && *n <= per + 1), "{pages} pages, {per} a seal: {all:?}");
            }
        }
    }

    #[test]
    fn a_spot_keeps_its_corner_on_other_pages() {
        let a4 = page(595.0, 842.0, 0);
        let spot = Spot::of(&a4, [495.0, 742.0]);
        assert_eq!(spot, Spot { right: true, bottom: true, across: 100.0, down: 100.0 });
        assert_eq!(spot.on(&page(842.0, 595.0, 0), (60.0, 60.0)), [742.0, 495.0]);
        // Too close to the edge for the mark: it moves in.
        assert_eq!(Spot::of(&a4, [590.0, 10.0]).on(&a4, (60.0, 40.0)), [565.0, 20.0]);
        assert_eq!(spot.on(&page(50.0, 50.0, 0), (60.0, 60.0)), [25.0, 25.0], "a mark larger than the page is centred");
    }

    #[test]
    fn a_box_is_upright_on_turned_pages() {
        for rotation in [0, 90, 180, 270] {
            let p = page(400.0, 300.0, rotation);
            let r = upright_box(&p, [100.0, 50.0], (60.0, 20.0));
            let (a, b) = (p.user_to_view_f64(r[0], r[1]), p.user_to_view_f64(r[2], r[3]));
            let shown = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
            assert!(shown.iter().zip([70.0, 40.0, 130.0, 60.0]).all(|(a, b)| (a - b).abs() < 1e-6), "{rotation}: {shown:?}");
        }
    }

    #[test]
    fn strips_lie_on_the_edge_and_add_up() {
        let info = DocInfo { pages: vec![page(595.0, 842.0, 0), page(842.0, 595.0, 90), page(595.0, 842.0, 0)], ..DocInfo::default() };
        for side in [Side::Right, Side::Left] {
            let across = Across { pages: vec![0, 1, 2], side, down: 400.0, per_seal: 20, size: (119.0, 119.0), ink: true };
            let strips = across.strips(&info, 100).unwrap();
            assert_eq!(strips.iter().map(|s| s.page).collect::<Vec<_>>(), [0, 1, 2]);
            let first = if side == Side::Right { [0, 1, 2] } else { [2, 1, 0] };
            assert_eq!(strips.iter().map(|s| s.part).collect::<Vec<_>>(), first);
            let mut columns: Vec<_> = strips.iter().map(|s| s.columns).collect();
            columns.sort_unstable();
            assert_eq!((columns[0].0, columns[0].1, columns[1].1, columns[2].1), (0, columns[1].0, columns[2].0, 100), "no gap, no overlap");
            assert!((strips.iter().map(|s| s.place[2] - s.place[0]).sum::<f64>() - 119.0).abs() < 1e-9);
            for s in &strips {
                let w = f64::from(info.pages[s.page].width);
                assert_eq!(if side == Side::Right { s.place[2] } else { s.place[0] }, if side == Side::Right { w } else { 0.0 }, "on the edge");
                assert!((s.place[3] - s.place[1] - 119.0).abs() < 1e-9);
            }
        }
        let one = Across { pages: vec![1, 9], side: Side::Right, down: 0.0, per_seal: 2, size: (50.0, 50.0), ink: true };
        assert_eq!(one.strips(&info, 100), Err(AcrossError::Pages));
        let narrow = Across { pages: vec![0, 1, 2], ..one };
        assert_eq!(narrow.strips(&info, 2), Err(AcrossError::Strips));
    }

    /// A picture of a rare kind under a picture's name is recognised, and refused saying which kind it is.
    #[test]
    fn a_rare_picture_kind_is_named_when_refused() {
        let texture = [&b"DDS "[..], &[0; 124]].concat();
        for (bytes, kind) in [(&texture[..], "Dds"), (b"SIMPLE  =                    T", "Fits"), (b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf", "Avif")]
        {
            assert_eq!(read_picture("seal.png", bytes).unwrap_err(), format!("seal.png: {kind}: decoding is not available for this format"));
        }
        assert_eq!(read_picture("seal.png", b"nothing of the kind").unwrap_err(), "seal.png: this is not a picture HaloPDF can read");
    }
}
