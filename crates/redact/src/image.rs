//! Clearing the pixels of an image under redaction regions. The image is decoded, every pixel
//! whose footprint intersects a region is set to zero (no ink for image masks), and the result is
//! written as a new image, Flate, or for a one-bit image of one component Group 4, or JBIG2 when it
//! was JBIG2, whichever is smallest; the original object is untouched (other pages may use it).
//! A JPEG stays one: only its blocks with covered pixels are coded again ([`halopdf_jpeg::clear`]).
//! CCITT fax and JBIG2 images decode through `ImageBudget::decode`, but for Group 3 on
//! bytes, which HaloPDF's renderer may draw as other rows, and a JBIG2 page of other rows than the
//! image's. Images whose codec HaloPDF can't decode (JPX), JPEGs that are damaged or of another
//! size than the image's, and those, return `None`, and the caller removes the whole image instead;
//! that is fail-closed. An image's masks are cleared with it ([`clear_masks`]).

use std::borrow::Cow;
use std::ops::Range;

use halopdf_content::{Matrix, overlaps};
use halopdf_cos::{Dict, Document, ImageBudget, Object, Stream};

/// Most pixels an image may have to be cleared in place (larger ones are removed), or to be stored
/// again without shared `/JBIG2Globals` (see [`crate::globals::without_dictionary`]).
pub(crate) const MAX_PIXELS: u64 = halopdf_cos::MAX_REDACTED_IMAGE_PIXELS;

/// The components of image `s`'s colour space, through any references (`None` when unknown).
pub(crate) fn components(doc: &Document, s: &Stream) -> Option<usize> {
    let cs = crate::globals::followed(doc, s.dict.get(b"ColorSpace")?);
    let cs = &*cs;
    let name = match cs {
        Object::Name(n) => n.as_slice(),
        Object::Array(a) => a.first()?.as_name()?,
        _ => return None,
    };
    Some(match name {
        b"DeviceGray" | b"G" | b"CalGray" | b"Indexed" | b"I" | b"Separation" => 1,
        b"DeviceRGB" | b"RGB" | b"CalRGB" | b"Lab" => 3,
        b"DeviceCMYK" | b"CMYK" => 4,
        b"ICCBased" => {
            // /N lives in the ICC profile stream, and shall be 1, 3 or 4 (ISO 32000-2 §8.6.5.5).
            match &*crate::globals::followed(doc, cs.as_array()?.get(1)?) {
                Object::Stream(icc) => usize::try_from(icc.dict.int(b"N")?).ok().filter(|n| matches!(n, 1 | 3 | 4))?,
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// `Ok(Some(copy))` with the covered pixels cleared, `Ok(None)` when no pixel intersects,
/// `Err(())` when the image can't be cleared (the caller removes it).
#[allow(clippy::result_unit_err)]
pub(crate) fn clear(doc: &Document, s: &Stream, ctm: &Matrix, rects: &[[f64; 4]], budget: &mut ImageBudget) -> Result<Option<Stream>, ()> {
    decode_and_clear(doc, s, ctm, rects, budget).ok_or(())
}

fn decode_and_clear(doc: &Document, s: &Stream, ctm: &Matrix, rects: &[[f64; 4]], budget: &mut ImageBudget) -> Option<Option<Stream>> {
    if let Some(at) = jpeg_filter(s) {
        return clear_jpeg(doc, s, at, ctm, rects, budget);
    }
    // A CCITT fax or JBIG2 image (its last filter) decodes through `ImageBudget::decode`,
    // after the filters before it, so a scan stored as Group 4 or JBIG2 is cleared like any other
    // image.
    let fax = |f: &Object| f.as_name().is_some_and(|n| matches!(n, b"CCITTFaxDecode" | b"CCF"));
    let jbig2 = |f: &Object| f.as_name() == Some(b"JBIG2Decode".as_slice());
    let (ok, is_fax, is_jbig2) = match s.dict.get(b"Filter") {
        None => (true, false, false),
        Some(f @ Object::Name(_)) => (readable(f) || crypt(f) || fax(f) || jbig2(f), fax(f), jbig2(f)),
        Some(Object::Array(a)) => {
            let chain: Vec<&Object> = a.iter().filter(|f| !crypt(f)).collect();
            match chain.split_last() {
                Some((last, before)) if fax(last) || jbig2(last) => (before.iter().all(|f| readable(f)), fax(last), jbig2(last)),
                _ => (chain.iter().all(|f| readable(f)), false, false),
            }
        }
        _ => (false, false, false),
    };
    if !ok {
        return None;
    }
    // Group 3 on bytes is removed whole for now. The decoder reads it by its end-of-line codes
    // when the data starts with one, but HaloPDF's renderer draws such rows (the fill ending
    // each code on a byte) as other rows, so the pixels a mark covers on screen needn't be the
    // ones cleared.
    if is_fax && doc.fax_params(s).is_none_or(|p| p.k >= 0 && p.encoded_byte_align) {
        return None;
    }
    let (w, h) = (s.dict.int(b"Width")?, s.dict.int(b"Height")?);
    if w <= 0 || h <= 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let mask = matches!(s.dict.get(b"ImageMask"), Some(Object::Bool(true)));
    let (ncomp, bpc) = if mask { (1, 1) } else { (components(doc, s)?, s.dict.int(b"BitsPerComponent")? as usize) };
    // JBIG2 codes one-bit images of one component (ISO 32000-2 §7.4.7).
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) || (is_jbig2 && (ncomp, bpc) != (1, 1)) {
        return None;
    }
    // Every size comes from the file: multiply checked, so an overflowing product refuses the image
    // instead of sizing the writes below.
    let bits_per_pixel = ncomp.checked_mul(bpc)?;
    let row = w.checked_mul(bits_per_pixel)?.div_ceil(8);
    let bytes = row.checked_mul(h)?;
    let row_bits = row.checked_mul(8)?;
    bytes.checked_mul(8)?;
    // Decode no further than the raster can need: a filter stage may legitimately produce up to
    // three bytes for each of it and a PNG predictor's byte per row (ASCIIHex text under Flate,
    // two digits a byte broken into lines or spaced), as the optimizer allows. A fax image's
    // code, which the filters before its decoder produce, takes at most about a byte per pixel
    // plus each row's end. Data past that can only be a decompression bomb; the image is then
    // removed whole.
    let allowance = if is_fax {
        w.checked_mul(h)?.checked_add(h.checked_mul(4)?)?.checked_add(4096)?
    } else {
        bytes.checked_add(h)?.checked_mul(3)?.checked_add(4096)?
    };
    // Through the document, which reads `/DecodeParms` given by reference (`Stream::decoded*`
    // alone would skip such a predictor, and the cleared bytes would then miss the covered pixels),
    // and refuses a JBIG2 page of another size than the image: the renderer draws the whole page
    // into the image, so the rows cleared wouldn't be the ones a mark covers on screen.
    let mut data = budget.decode(doc, s, allowance).ok()?;
    if data.len() < bytes {
        return None;
    }
    data.truncate(bytes);
    // Image masks: a sample of 0 paints unless /Decode is [1 0]; cleared samples must not paint.
    let clear_bit = if mask {
        // The array, and its first number, given by reference too, through any references.
        let decode = s.dict.get(b"Decode").map(|d| crate::globals::followed(doc, d));
        let first = decode.as_deref().and_then(Object::as_array).and_then(|d| d.first()).map(|v| crate::globals::followed(doc, v));
        let inverted = first.as_deref().and_then(Object::as_f64) == Some(1.0);
        !inverted
    } else {
        false
    };
    let mut cleared = false;
    covered(ctm, rects, w, h, |j, columns| {
        cleared = true;
        // `bytes * 8` fits, and every bit index is below it, so this arithmetic can't overflow.
        for bit in j * row_bits + columns.start * bits_per_pixel..j * row_bits + columns.end * bits_per_pixel {
            let (byte, shift) = (bit / 8, 7 - bit % 8);
            let b = data.get_mut(byte)?;
            if clear_bit {
                *b |= 1 << shift;
            } else {
                *b &= !(1 << shift);
            }
        }
        Some(())
    })?;
    if !cleared {
        return Some(None);
    }
    Some(Some(smallest(dict_without_data(doc, s), &data, w, h, ncomp == 1 && bpc == 1, is_jbig2)))
}

/// `s`'s dictionary for a cleared copy: without what described its data, and without `/Alternates`,
/// which show the picture as it was.
fn dict_without_data(doc: &Document, s: &Stream) -> Dict {
    let mut dict = s.dict.clone();
    for key in [b"Length".as_slice(), b"DecodeParms", b"DP", b"Alternates"] {
        dict.remove(key);
    }
    if !data_elsewhere(doc, s) {
        // Parameters for data in another file mean nothing without `/F`, but may name a dictionary.
        dict.remove(b"FFilter");
        dict.remove(b"FDecodeParms");
    }
    dict
}

/// Calls `each` with every run of pixels a region touches of a `w` × `h` image drawn with `ctm`: the
/// row, counted from the top, and the columns. Stops when `each` gives `None`.
fn covered(ctm: &Matrix, rects: &[[f64; 4]], w: usize, h: usize, mut each: impl FnMut(usize, Range<usize>) -> Option<()>) -> Option<()> {
    for j in 0..h {
        // Image space has its origin at the bottom left; row 0 is at the top.
        let v0 = 1.0 - (j + 1) as f64 / h as f64;
        let v1 = 1.0 - j as f64 / h as f64;
        let row_box = ctm.bbox([0.0, v0, 1.0, v1]);
        if !rects.iter().any(|r| overlaps(*r, row_box, 0.0)) {
            continue;
        }
        let mut from = None;
        for i in 0..w {
            let u0 = i as f64 / w as f64;
            let u1 = (i + 1) as f64 / w as f64;
            // The bounding box may cover extra pixels for a rotated or skewed image; that
            // conservative over-clear prevents a touched sample surviving in the file.
            let pixel_box = ctm.bbox([u0, v0, u1, v1]);
            if rects.iter().any(|r| overlaps(*r, pixel_box, 0.0)) {
                from.get_or_insert(i);
            } else if let Some(from) = from.take() {
                each(j, from..i)?;
            }
        }
        if let Some(from) = from {
            each(j, from..w)?;
        }
    }
    Some(())
}

/// A filter whose data can be read without an image codec.
fn readable(f: &Object) -> bool {
    f.as_name().is_some_and(|n| {
        matches!(
            n,
            b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"ASCII85Decode" | b"A85" | b"ASCIIHexDecode" | b"AHx" | b"RunLengthDecode" | b"RL"
        )
    })
}

/// `/Crypt` was undone when the object was loaded (ISO 32000-2 §7.4.10), and decoding leaves it
/// out wherever it stands.
fn crypt(f: &Object) -> bool {
    f.as_name() == Some(b"Crypt".as_slice())
}

/// The filters of `s` as a list, however they are given.
fn filter_list(s: &Stream) -> &[Object] {
    match s.dict.get(b"Filter") {
        Some(Object::Array(a)) => a,
        Some(f) => std::slice::from_ref(f),
        None => &[],
    }
}

/// Where in its filters `s` has its image codec, when that is JPEG behind filters that can be read.
fn jpeg_filter(s: &Stream) -> Option<usize> {
    let filters = filter_list(s);
    let at = filters.iter().rposition(|f| !crypt(f))?;
    let jpeg = matches!(filters.get(at)?.as_name(), Some(b"DCTDecode" | b"DCT"));
    (jpeg && filters.get(..at)?.iter().all(|f| crypt(f) || readable(f))).then_some(at)
}

/// [`decode_and_clear`] for a JPEG, its codec the filter `at`. Whatever its colour space, the
/// covered samples are stored as zero and the blocks around them keep their data; the thumbnails
/// and other segments a file can carry are left out.
fn clear_jpeg(doc: &Document, s: &Stream, at: usize, ctm: &Matrix, rects: &[[f64; 4]], budget: &mut ImageBudget) -> Option<Option<Stream>> {
    let side = |key: &[u8]| u32::try_from(s.dict.int(key)?).ok();
    let (w, h) = (side(b"Width")?, side(b"Height")?);
    let pixels = u64::from(w) * u64::from(h);
    // A stencil mask holds one bit a pixel, which JPEG doesn't.
    if pixels == 0 || pixels > MAX_PIXELS || matches!(s.dict.get(b"ImageMask"), Some(Object::Bool(true))) {
        return None;
    }
    let mut spans = Vec::new();
    covered(ctm, rects, usize::try_from(w).ok()?, usize::try_from(h).ok()?, |row, columns| {
        let columns = u32::try_from(columns.start).ok()?..u32::try_from(columns.end).ok()?;
        spans.push(halopdf_jpeg::Span { row: u32::try_from(row).ok()?, columns });
        Some(())
    })?;
    if spans.is_empty() {
        return Some(None);
    }
    let (data, transform) = jpeg_data(doc, s, at, pixels, budget)?;
    // What is no JPEG at all can't be cleared however much is left, so it doesn't pay: past the
    // allowance it would stop a run that nothing else is wrong with.
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    if !budget.pay_jpeg(pixels.saturating_mul(4), &data) {
        return None;
    }
    let mut limits = halopdf_jpeg::Limits::default();
    limits.max_pixels = pixels;
    let cleared = halopdf_jpeg::clear(&data, &limits, (w, h), &spans, transform).ok()??;
    let mut dict = dict_without_data(doc, s);
    dict.set(b"Filter".to_vec(), Object::name("DCTDecode"));
    if let Some(transform) = transform {
        let mut parms = Dict::new();
        parms.set(b"ColorTransform".to_vec(), Object::Int(i64::from(transform)));
        dict.set(b"DecodeParms".to_vec(), Object::Dict(parms));
    }
    Some(Some(Stream::from_raw(dict, cleared)))
}

/// The JPEG file in `s`, which its filters before `at` leave, and the `/ColorTransform` its
/// parameters give; `None` when either can't be told for certain.
fn jpeg_data<'s>(doc: &Document, s: &'s Stream, at: usize, pixels: u64, budget: &mut ImageBudget) -> Option<(Cow<'s, [u8]>, Option<u8>)> {
    let filters = filter_list(s);
    let parms = s.dict.get(b"DecodeParms").map(|p| crate::globals::followed(doc, p));
    let parms: Vec<Object> = match parms.as_deref() {
        None | Some(Object::Null) => Vec::new(),
        Some(Object::Array(a)) => a.to_vec(),
        // One dictionary goes with one filter (ISO 32000-2 §7.3.8.2, table 5).
        Some(d @ Object::Dict(_)) if filters.len() == 1 => vec![d.clone()],
        Some(_) => return None,
    };
    let transform = match parms.get(at).map(|p| crate::globals::followed(doc, p)).as_deref() {
        None | Some(Object::Null) => None,
        Some(Object::Dict(d)) => match d.get(b"ColorTransform").map(|t| crate::globals::followed(doc, t)).as_deref() {
            None | Some(Object::Null) => None,
            Some(Object::Int(t)) => Some(u8::try_from(*t).ok()?),
            Some(_) => return None,
        },
        Some(_) => return None,
    };
    let before = filters.get(..at)?;
    if before.iter().all(crypt) {
        return Some((Cow::Borrowed(&s.raw), transform));
    }
    let mut dict = Dict::new();
    dict.set(b"Filter".to_vec(), Object::Array(before.to_vec()));
    dict.set(b"DecodeParms".to_vec(), Object::Array(parms.into_iter().take(at).collect()));
    // Four samples a pixel, three bytes for each as in `decode_and_clear`, and a megabyte for the
    // segments before them.
    let allowance = usize::try_from(pixels.checked_mul(12)?.checked_add(1 << 20)?).ok()?;
    let data = budget.decode_filters(doc, &Stream { dict, raw: s.raw.clone() }, allowance).ok()?;
    Some((Cow::Owned(data), transform))
}

/// Cleared copies of the soft mask and the stencil mask of image `s`, which cover the same square,
/// with the keys that name them: a mask has the outline of what it lets through, and can hold the
/// whole picture. What is cleared doesn't paint, or is drawn from the image's own cleared pixels.
/// `Err(())` when one can't be cleared; the image then can't either.
#[allow(clippy::result_unit_err)]
pub(crate) fn clear_masks(
    doc: &Document,
    s: &Stream,
    ctm: &Matrix,
    rects: &[[f64; 4]],
    budget: &mut ImageBudget,
) -> Result<Vec<(&'static [u8], Stream)>, ()> {
    let mut masks = Vec::new();
    for key in [b"SMask".as_slice(), b"Mask"] {
        let Some(entry) = s.dict.get(key) else { continue };
        let mask = crate::globals::followed(doc, entry);
        let mask = match &*mask {
            Object::Null | Object::Name(_) => continue,
            // A colour key: the samples not to paint, nothing of the picture.
            Object::Array(_) if key == b"Mask" => continue,
            Object::Stream(mask) => mask,
            _ => return Err(()),
        };
        let stencil = matches!(mask.dict.get(b"ImageMask"), Some(Object::Bool(true)));
        // Another kind of image than the key calls for may be read in more than one way.
        let expected = if key == b"Mask" { stencil } else { !stencil && components(doc, mask) == Some(1) };
        if !expected || mask.dict.contains(b"SMask") || mask.dict.contains(b"Mask") {
            return Err(());
        }
        if let Some(cleared) = clear(doc, mask, ctm, rects, budget)? {
            masks.push((key, cleared));
        }
    }
    Ok(masks)
}

/// Whether `s`'s data is in another file, which a reader may draw instead of what is here: a `/F`
/// that isn't null, through any references (a null entry is as if absent, and a reference to no
/// object is null, ISO 32000-2 §7.3.7 and §7.3.10). A ring of references counts as a file.
pub(crate) fn data_elsewhere(doc: &Document, s: &Stream) -> bool {
    s.dict.get(b"F").is_some_and(|f| !matches!(&*crate::globals::followed(doc, f), Object::Null))
}

/// The cleared samples `data` of a `w` × `h` image as a stream with `dict`: Flate, or, for one bit
/// of one component (`bilevel`, a scan as a rule, which Flate stores several times larger), CCITT
/// Group 4, or JBIG2 when the image was JBIG2 (`jbig2`; JBIG2 is PDF 1.4, which such a file already
/// is), whichever is smallest as stored, dictionary included (a tiny image can lose by Group 4's
/// parameters). Both decode to `data`, cleared before it is coded, so nothing of the original's
/// code is carried over; Group 4 or JBIG2 that can't code the rows (too wide) is left out.
pub(crate) fn smallest(dict: Dict, data: &[u8], w: usize, h: usize, bilevel: bool, jbig2: bool) -> Stream {
    let flate = Stream::flate(dict.clone(), data);
    let Some((columns, rows)) = u32::try_from(w).ok().zip(u32::try_from(h).ok()).filter(|_| bilevel) else { return flate };
    let g4 = halopdf_filters::encode_g4(data, columns, rows).ok().map(|coded| {
        let mut dict = dict.clone();
        let mut parms = Dict::new();
        parms.set(b"K".to_vec(), Object::Int(-1));
        parms.set(b"Columns".to_vec(), Object::Int(i64::from(columns)));
        parms.set(b"Rows".to_vec(), Object::Int(i64::from(rows)));
        dict.set(b"Filter".to_vec(), Object::name("CCITTFaxDecode"));
        dict.set(b"DecodeParms".to_vec(), Object::Dict(parms));
        Stream::from_raw(dict, coded)
    });
    let jbig = jbig2.then(|| halopdf_filters::encode_jbig2(data, columns, rows).ok()).flatten().map(|coded| {
        let mut dict = dict.clone();
        dict.set(b"Filter".to_vec(), Object::name("JBIG2Decode"));
        Stream::from_raw(dict, coded)
    });
    [g4, jbig].into_iter().flatten().fold(flate, |best, s| if stored_len(&s) < stored_len(&best) { s } else { best })
}

/// The bytes stream `s` takes in a file: its data and its dictionary as written.
fn stored_len(s: &Stream) -> usize {
    let mut dict = Vec::new();
    halopdf_cos::serialize(&Object::Dict(s.dict.clone()), &mut dict);
    dict.len().saturating_add(s.raw.len())
}
