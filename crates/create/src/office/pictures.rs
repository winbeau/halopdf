//! Pictures: reading a source file, telling whether two pictures are the same one, and writing one
//! into a PDF at its full size.
//!
//! The rules for what counts as the same picture (`image_match`, `placement_match`) and how it is
//! stored (`encoded_image`) are those of PPTX Precise for Mac 1.2.0, Copyright (c) 2026 Wenbiao Zhao,
//! MIT (licenses/pptx-precise-mac/LICENSE). A JPEG goes in as it is here, without being compressed a
//! second time.

use std::collections::HashSet;

use halopdf_cos::{Dict, Document, ImageBudget, Object, Stream};
use halopdf_filters::{Filter, Params};
use halopdf_image_codecs::{ChannelLayout, DecodeOptions, Format, jpeg_probe::probe_jpeg};
use sha2::{Digest, Sha256};

use super::{PictureMode, WhyKept};

/// Pictures with more pixels than this keep PowerPoint's version (memory).
const MAX_PIXELS: u64 = 80_000_000;
/// Smaller pictures, and those with few colours, are stored without loss in either mode: their
/// edges need exact colours.
const SMALL: u64 = 65_536;
const FEW_COLOURS: usize = 512;
const JPEG_QUALITY: u8 = 95;
/// Pictures are compared at this size.
const THUMB: (u32, u32) = (64, 40);

/// A picture's samples, 8 bits each: grey or RGB.
#[derive(Clone, PartialEq)]
pub(super) struct Pixels {
    pub width: u32,
    pub height: u32,
    /// 1 or 3.
    pub components: usize,
    pub data: Vec<u8>,
}

impl Pixels {
    pub fn digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(self.width.to_le_bytes());
        hash.update(self.height.to_le_bytes());
        hash.update([u8::from(self.components == 3)]);
        hash.update(&self.data);
        hash.finalize().into()
    }

    /// The picture, or the part of it `crop` leaves (fractions from its edges), at comparison size.
    pub fn thumbnail(&self, crop: Option<[f64; 4]>) -> Thumbnail {
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let [l, t, r, b] = crop.unwrap_or_default();
        // Whole pixels, at least one.
        let left = (w * l).round().min(w - 1.0).max(0.0) as u32;
        let top = (h * t).round().min(h - 1.0).max(0.0) as u32;
        let width = (((w * (1.0 - r)).round() as u32).min(self.width)).saturating_sub(left).max(1);
        let height = (((h * (1.0 - b)).round() as u32).min(self.height)).saturating_sub(top).max(1);
        let small = match self.components {
            1 => image::ImageBuffer::<image::Luma<u8>, &[u8]>::from_raw(self.width, self.height, &self.data)
                .map(|i| shrink(&i, [left, top, width, height]).into_raw().into_iter().flat_map(|v| [v; 3]).collect()),
            _ => image::ImageBuffer::<image::Rgb<u8>, &[u8]>::from_raw(self.width, self.height, &self.data)
                .map(|i| shrink(&i, [left, top, width, height]).into_raw()),
        };
        Thumbnail { aspect: f64::from(width) / f64::from(height), rgb: small.unwrap_or_default() }
    }

    fn rgb(&self) -> Vec<u8> {
        if self.components == 1 { self.data.iter().flat_map(|v| [*v; 3]).collect() } else { self.data.clone() }
    }

    /// Grey has 256 at most.
    fn many_colours(&self) -> bool {
        let mut seen = HashSet::new();
        self.components == 3 && self.data.as_chunks::<3>().0.iter().any(|c| seen.insert(*c) && seen.len() > FEW_COLOURS)
    }
}

fn shrink<P: image::Pixel<Subpixel = u8> + 'static>(
    picture: &image::ImageBuffer<P, &[u8]>,
    [left, top, width, height]: [u32; 4],
) -> image::ImageBuffer<P, Vec<u8>> {
    use image::imageops::{FilterType, crop_imm, resize};
    resize(&*crop_imm(picture, left, top, width, height), THUMB.0, THUMB.1, FilterType::CatmullRom)
}

/// A picture made small enough to compare.
#[derive(Clone)]
pub(super) struct Thumbnail {
    aspect: f64,
    rgb: Vec<u8>,
}

impl Thumbnail {
    /// The mean squared difference of the samples; `None` when the shapes differ, so that one can't
    /// be the other.
    fn difference(&self, other: &Self) -> Option<f64> {
        if self.rgb.is_empty() || self.rgb.len() != other.rgb.len() || (self.aspect / other.aspect - 1.0).abs() > 0.012 {
            return None;
        }
        let sum: f64 = self.rgb.iter().zip(&other.rgb).map(|(a, b)| (f64::from(*a) - f64::from(*b)).powi(2)).sum();
        Some(sum / self.rgb.len() as f64)
    }
}

/// Which of `candidates` is `picture`: one that is very close, and that no other comes near. Each
/// has a key; `None` stands for something that must not be put back (the cropped part of a picture),
/// so when that is the best or as good, the answer is none.
pub(super) fn same_picture<'t>(picture: &Thumbnail, candidates: impl Iterator<Item = (Option<usize>, &'t Thumbnail)>) -> Option<(usize, f64)> {
    let mut scores: Vec<(f64, Option<usize>)> = candidates.filter_map(|(key, t)| Some((picture.difference(t)?, key))).collect();
    scores.sort_by(|a, b| a.0.total_cmp(&b.0));
    let &(best, key) = scores.first()?;
    if best > 36.0 || scores.get(1).is_some_and(|&(next, _)| next < f64::max(64.0, best * 4.0)) {
        return None;
    }
    Some((key?, best))
}

/// Which source lies where a picture is drawn, all of whose places are `boxes`: the only one at
/// each of them, and like enough to look at. `sources` are the places of each key on the slide.
pub(super) fn picture_in_place(picture: &Thumbnail, boxes: &[[f64; 4]], sources: &[(usize, [f64; 4], &Thumbnail)]) -> Option<(usize, f64)> {
    let mut found = None;
    for place in boxes {
        let near = |at: &[f64; 4]| at.iter().zip(place).all(|(a, b)| (a - b).abs() < 0.02);
        let mut here: Vec<usize> = sources.iter().filter(|(_, at, _)| near(at)).map(|(key, ..)| *key).collect();
        here.dedup();
        let &[key] = here.as_slice() else { return None };
        if found.is_some_and(|f| f != key) {
            return None;
        }
        found = Some(key);
    }
    let key = found?;
    let (_, _, thumbnail) = sources.iter().find(|(k, ..)| *k == key)?;
    picture.difference(thumbnail).filter(|d| *d <= 144.0).map(|d| (key, d))
}

/// A source picture, decoded.
pub(super) struct Source {
    pub width: u32,
    pub height: u32,
    pixels: Pixels,
    icc: Option<Vec<u8>>,
    /// The JPEG it is stored as, without the camera's notes.
    jpeg: Option<Vec<u8>>,
}

impl Source {
    /// Reads a picture file. `Err(None)` for one that isn't a bitmap.
    pub fn read(bytes: &[u8]) -> Result<Self, Option<WhyKept>> {
        let format = halopdf_image_codecs::detect(bytes).ok_or(None)?;
        let (pixels, icc, jpeg) = match format {
            Format::Jpeg => read_jpeg(bytes)?,
            Format::Png | Format::Bmp | Format::Gif | Format::Tiff => {
                let (pixels, icc) = read_bitmap(format, bytes)?;
                (pixels, icc, None)
            }
            _ => return Err(None),
        };
        Ok(Self { width: pixels.width, height: pixels.height, pixels, icc, jpeg })
    }

    pub fn digest(&self) -> [u8; 32] {
        self.pixels.digest()
    }

    pub fn thumbnail(&self, crop: Option<[f64; 4]>) -> Thumbnail {
        self.pixels.thumbnail(crop)
    }

    /// The picture as a stream that takes the place of `native`, at its full size, and the samples
    /// that must come out of it. `unchanged` says that PowerPoint kept the numbers of the colours, so
    /// they mean what its own colour space says. `None` when it can't stand in for `native`.
    pub fn replacement(&self, doc: &Document, native: &Stream, mode: PictureMode, unchanged: bool) -> Option<Replacement> {
        let components = components(doc, native.dict.get(b"ColorSpace")?)?;
        let mut dict = native.dict.clone();
        for key in [&b"Filter"[..], b"DecodeParms", b"Length", b"DL"] {
            dict.remove(key);
        }
        dict.set(b"Width".to_vec(), Object::Int(i64::from(self.width)));
        dict.set(b"Height".to_vec(), Object::Int(i64::from(self.height)));
        dict.set(b"BitsPerComponent".to_vec(), Object::Int(8));
        let own_profile = self.icc.clone().filter(|p| !unchanged && !is_srgb(p)).and_then(|p| crate::icc_for(p, self.pixels.components));
        let expanded;
        let pixels = match (components, self.pixels.components) {
            (3, 1) if own_profile.is_none() => {
                expanded = Pixels { width: self.width, height: self.height, components: 3, data: self.pixels.rgb() };
                &expanded
            }
            (a, b) if a == b => &self.pixels,
            // A colour picture drawn in grey was recoloured.
            _ => return None,
        };
        let as_jpeg = |mut dict: Dict, data: Vec<u8>| {
            dict.set(b"Filter".to_vec(), Object::name("DCTDecode"));
            Stream::from_raw(dict, data)
        };
        let whole = self.jpeg.as_ref().filter(|_| pixels.components == self.pixels.components);
        let photo = u64::from(self.width) * u64::from(self.height) >= SMALL && pixels.many_colours();
        let smaller = (mode == PictureMode::Compact && photo).then(|| encode_jpeg(pixels)).flatten();
        let (stream, pixels, stored) = match (whole, smaller) {
            // The very JPEG of the presentation: nothing is lost, and nothing is smaller unless it was
            // stored at a needlessly high quality.
            (Some(whole), smaller) if smaller.as_ref().is_none_or(|s| s.0.len() >= whole.len()) => {
                (as_jpeg(dict, whole.clone()), pixels.clone(), Stored::Original)
            }
            (_, Some((jpeg, decoded))) => {
                let exact = flate(&dict, pixels)?;
                if jpeg.len() < exact.raw.len() { (as_jpeg(dict, jpeg), decoded, Stored::Jpeg) } else { (exact, pixels.clone(), Stored::Lossless) }
            }
            _ => (flate(&dict, pixels)?, pixels.clone(), Stored::Lossless),
        };
        Some(Replacement { stream, digest: pixels.digest(), profile: own_profile, stored })
    }
}

/// How a picture put back is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stored {
    /// The presentation's own JPEG.
    Original,
    /// Compressed once, at high quality and full colour resolution.
    Jpeg,
    /// Every pixel as it was.
    Lossless,
}

pub(super) struct Replacement {
    pub stream: Stream,
    /// The [`Pixels::digest`] of what the stream decodes to.
    pub digest: [u8; 32],
    /// The source's colour profile, when the picture has to bring its own.
    pub profile: Option<Vec<u8>>,
    pub stored: Stored,
}

/// The samples as a PNG stores them: each row predicted from the one above, then deflated.
fn flate(dict: &Dict, pixels: &Pixels) -> Option<Stream> {
    let (colors, columns) = (i64::try_from(pixels.components).ok()?, i64::from(pixels.width));
    let params = Params { predictor: 15, colors, bits_per_component: 8, columns, ..Params::default() };
    let data = halopdf_filters::encode(&Filter::Flate, &params, &pixels.data).ok()?;
    let mut dict = dict.clone();
    let mut parms = Dict::new();
    for (key, value) in [("Predictor", 15), ("Colors", colors), ("BitsPerComponent", 8), ("Columns", columns)] {
        parms.set(key.as_bytes().to_vec(), Object::Int(value));
    }
    dict.set(b"Filter".to_vec(), Object::name("FlateDecode"));
    dict.set(b"DecodeParms".to_vec(), Object::Dict(parms));
    Some(Stream::from_raw(dict, data))
}

/// The picture as a JPEG with colour at full resolution, and the samples a reader gets back.
fn encode_jpeg(pixels: &Pixels) -> Option<(Vec<u8>, Pixels)> {
    let (w, h) = (usize::try_from(pixels.width).ok()?, usize::try_from(pixels.height).ok()?);
    let full_colour = halopdf_jpeg::ChromaSubsampling::S444;
    let jpeg = halopdf_jpeg::encode_baseline(&pixels.data, w, h, pixels.components, JPEG_QUALITY, full_colour, &[]).ok()?;
    let decoded = decode_jpeg(&jpeg)?;
    ((decoded.width, decoded.height, decoded.components) == (pixels.width, pixels.height, pixels.components)).then_some((jpeg, decoded))
}

fn decode_jpeg(bytes: &[u8]) -> Option<Pixels> {
    let mut limits = halopdf_jpeg::Limits::default();
    limits.max_pixels = MAX_PIXELS;
    let decoded = halopdf_jpeg::decode(bytes, &limits, halopdf_jpeg::adobe_transform(bytes)).ok().filter(|d| !d.damaged)?;
    let halopdf_jpeg::Samples::U8(data) = decoded.samples else { return None };
    let components = usize::from(decoded.components);
    matches!(components, 1 | 3).then_some(Pixels { width: decoded.width, height: decoded.height, components, data })
}

type Read = (Pixels, Option<Vec<u8>>, Option<Vec<u8>>);

fn read_jpeg(bytes: &[u8]) -> Result<Read, Option<WhyKept>> {
    let probe = probe_jpeg(bytes).map_err(|_| Some(WhyKept::Unreadable))?;
    if u64::from(probe.width) * u64::from(probe.height) > MAX_PIXELS {
        return Err(Some(WhyKept::TooLarge));
    }
    if probe.color_space == "DeviceCMYK" || halopdf_jpeg::frame(bytes).is_none_or(|f| f.precision != 8) {
        return Err(Some(WhyKept::Colours));
    }
    let pixels = decode_jpeg(bytes).ok_or(Some(WhyKept::Unreadable))?;
    let bare = bare_jpeg(bytes).filter(|bare| decode_jpeg(bare).is_some_and(|d| d == pixels));
    Ok((pixels, probe.icc, bare))
}

fn read_bitmap(format: Format, bytes: &[u8]) -> Result<(Pixels, Option<Vec<u8>>), Option<WhyKept>> {
    let (w, h) = halopdf_image_codecs::probe_size(bytes).map_err(|_| Some(WhyKept::Unreadable))?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Some(WhyKept::TooLarge));
    }
    let limits = halopdf_image_codecs::Limits { max_alloc: MAX_PIXELS * 8, ..Default::default() };
    let options = DecodeOptions { keep_orientation: true, limits };
    let picture = halopdf_image_codecs::decode_as_with(format, bytes, &options).map_err(|_| Some(WhyKept::Unreadable))?;
    let samples = picture.as_u8().ok_or(Some(WhyKept::Colours))?;
    let (width, height, icc) = (picture.width(), picture.height(), picture.icc.clone());
    let (components, data) = match picture.layout() {
        ChannelLayout::Gray => (1, samples.to_vec()),
        ChannelLayout::Rgb => (3, samples.to_vec()),
        ChannelLayout::GrayA => (1, opaque::<2>(samples)?.iter().map(|p| p[0]).collect()),
        ChannelLayout::Rgba => (3, opaque::<4>(samples)?.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()),
        _ => return Err(Some(WhyKept::Colours)),
    };
    Ok((Pixels { width, height, components, data }, icc))
}

/// The pixels of a picture with an alpha channel, when none of them lets anything through.
fn opaque<const N: usize>(samples: &[u8]) -> Result<&[[u8; N]], Option<WhyKept>> {
    let pixels = samples.as_chunks::<N>().0;
    if pixels.iter().all(|p| p.last() == Some(&255)) { Ok(pixels) } else { Err(Some(WhyKept::Transparent)) }
}

/// A JPEG with only what a reader needs to draw it: no camera notes, place, thumbnail or second
/// picture. `None` when readers may disagree about its colours, or it isn't laid out as expected.
fn bare_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes.get(..2).filter(|b| *b == [0xFF, 0xD8])?.to_vec();
    let mut at = 2;
    let (mut adobe, mut letters) = (false, false);
    loop {
        // Any number of fill bytes may stand before a marker.
        while bytes.get(at)? == &0xFF && bytes.get(at + 1)? == &0xFF {
            at += 1;
        }
        let marker = (*bytes.get(at)? == 0xFF).then_some(*bytes.get(at + 1)?)?;
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            return (adobe || !letters).then_some(out);
        }
        let length = usize::from(u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]));
        let end = at.checked_add(2)?.checked_add(length.max(2))?;
        let segment = bytes.get(at..end)?;
        let body = segment.get(4..)?;
        match marker {
            0xC0..=0xC2 => letters = body.get(5) == Some(&3) && [6, 9, 12].iter().zip(b"RGB").all(|(i, c)| body.get(*i) == Some(c)),
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xEE if body.starts_with(b"Adobe") => adobe = true,
            _ => {}
        }
        let wanted = match marker {
            0xE0 => body.starts_with(b"JFIF\0") && length == 16,
            0xEE => body.starts_with(b"Adobe"),
            0xE1..=0xEF | 0xFE => false,
            _ => true,
        };
        if wanted {
            out.extend_from_slice(segment);
        }
        at = end;
        if marker == 0xDA {
            // The coded data runs to the next marker that isn't a restart or a stuffed zero.
            let rest = bytes.get(at..)?;
            let length = rest.windows(2).position(|w| w[0] == 0xFF && !matches!(w[1], 0x00 | 0xD0..=0xD7 | 0xFF))?;
            out.extend_from_slice(rest.get(..length)?);
            at += length;
        }
    }
}

fn is_srgb(profile: &[u8]) -> bool {
    let wide: Vec<u8> = "sRGB".encode_utf16().flat_map(u16::to_be_bytes).collect();
    [&b"sRGB"[..], &wide].iter().any(|name| profile.windows(name.len()).any(|w| w == *name))
}

/// The number of components of a grey or RGB colour space; `None` for any other.
fn components(doc: &Document, space: &Object) -> Option<usize> {
    match &*doc.resolve(space) {
        Object::Name(n) => match n.as_slice() {
            b"DeviceGray" => Some(1),
            b"DeviceRGB" => Some(3),
            _ => None,
        },
        Object::Array(a) => match a.first()?.as_name()? {
            b"CalGray" => Some(1),
            b"CalRGB" => Some(3),
            b"ICCBased" => match &*doc.resolve(a.get(1)?) {
                Object::Stream(icc) => icc.dict.int(b"N").and_then(|n| usize::try_from(n).ok()).filter(|n| matches!(n, 1 | 3)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// The samples of a picture in a PDF: a plain one of 8 bits, grey or RGB, that hides nothing: without
/// a mask, or with one that lets every pixel show.
pub(super) fn native_pixels(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Option<Pixels> {
    let hides = s.dict.get(b"SMask").map(|m| doc.resolve(m)).is_some_and(|mask| match &*mask {
        Object::Null => false,
        Object::Stream(mask) => !lets_all_through(doc, mask, budget),
        _ => true,
    });
    if hides {
        return None;
    }
    samples_of(doc, s, budget)
}

/// Whether a soft mask is opaque everywhere.
fn lets_all_through(doc: &Document, mask: &Stream, budget: &mut ImageBudget) -> bool {
    let ends: Option<Vec<f64>> = mask
        .dict
        .get(b"Decode")
        .map(|d| doc.resolve(d).as_array().map(|a| a.iter().filter_map(|v| doc.resolve(v).as_f64()).collect()).unwrap_or_default());
    // Which sample stands for opaque: some writers store their masks upside down.
    let opaque = match ends.as_deref() {
        None | Some([0.0, 1.0]) => 255,
        Some([1.0, 0.0]) => 0,
        _ => return false,
    };
    let mut plain = mask.clone();
    plain.dict.remove(b"Decode");
    samples_of(doc, &plain, budget).is_some_and(|m| m.components == 1 && m.data.iter().all(|v| *v == opaque))
}

/// The samples of a picture, whatever its soft mask.
fn samples_of(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Option<Pixels> {
    let d = &s.dict;
    let set = |key: &[u8]| d.get(key).is_some_and(|v| !matches!(&*doc.resolve(v), Object::Null | Object::Bool(false)));
    if [&b"Mask"[..], b"Decode", b"ImageMask", b"Matte"].iter().any(|key| set(key)) {
        return None;
    }
    let number = |key: &[u8]| d.get(key).and_then(|v| doc.resolve(v).as_int());
    if number(b"BitsPerComponent") != Some(8) {
        return None;
    }
    let side = |key: &[u8]| number(key).and_then(|v| u32::try_from(v).ok()).filter(|v| *v > 0);
    let (width, height) = (side(b"Width")?, side(b"Height")?);
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let components = components(doc, d.get(b"ColorSpace")?)?;
    let size = usize::try_from(width).ok()?.checked_mul(usize::try_from(height).ok()?)?.checked_mul(components)?;
    let filters = s.filters();
    if let [(Filter::Dct, _)] = filters.as_slice() {
        if d.contains(b"DecodeParms") || !budget.pay_jpeg(u64::try_from(size).ok()?, &s.raw) {
            return None;
        }
        return decode_jpeg(&s.raw).filter(|p| (p.width, p.height, p.components) == (width, height, components));
    }
    if filters.iter().any(|(f, _)| f.is_image_codec()) {
        return None;
    }
    // A row predicted as in a PNG has one more byte.
    let max = size.checked_add(usize::try_from(height).ok()?)?.checked_mul(3)?.checked_add(4096)?;
    let mut data = budget.decode_filters(doc, s, max).ok()?;
    if data.len() < size {
        return None;
    }
    data.truncate(size);
    Some(Pixels { width, height, components, data })
}
