//! Clearing pixels of a JPEG while every block that holds none of them keeps its coefficients.
//!
//! Decoding a photo or a scan and coding it again costs quality everywhere. [`clear`] works on
//! the quantized coefficients instead: a block with a covered sample is made anew, every other
//! block is written with the numbers it had, so it decodes to the samples it did. The file is
//! built from those coefficients, the quantization tables and the component layout alone:
//! thumbnails, Exif, comments, colour profiles and whatever followed the image are left out,
//! since any of them can hold the picture as it was.
//!
//! What a block's covered samples are replaced with never depends on them: the darkest value when
//! the whole block is covered, and otherwise the mean of its samples outside, which keeps those
//! close to what they were. As with any picture coded before it is cleared, the samples outside in
//! such a block still carry the rounding their block got when the covered ones were in it.

use std::ops::Range;

use super::encode::{Bits, Freq, Huff, block_symbols, dht, fdct_quant, optimal_table, recip_table, segment};
use super::idct::{Idct, idct_basis, idct_block, is_ycc};
use super::parse::{Component, Frame, be16};
use super::scan::decode_coefficients;
use super::{Error, Limits, ZIGZAG, err, unsupported};

/// Covered pixels: `columns` of `row`, both counted from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The pixel row.
    pub row: u32,
    /// The first covered column and the one past the last.
    pub columns: Range<u32>,
}

/// `bytes` with the pixels `covered` cleared, as a sequential Huffman-coded JPEG with the same
/// size, components, sampling and quantization; `None` when `covered` holds no pixel of it.
///
/// `size` is the size `covered` was worked out for. `transform` is the colour transform in force
/// when the file has no Adobe segment to say it (`/ColorTransform` in a PDF); it only decides
/// which stored value is dark.
///
/// Fails, so that nothing uncertain is written, when the image is damaged or cut short, has
/// another size or other than 8 bits a sample, or can't be written as one sequential scan.
pub fn clear(bytes: &[u8], limits: &Limits, size: (u32, u32), covered: &[Span], transform: Option<u8>) -> Result<Option<Vec<u8>>, Error> {
    let mut frame = open(bytes, limits, size)?;
    let markers = markers(bytes);
    let ycc = is_ycc(frame.comps.iter().map(|c| c.id), markers.adobe.or(transform));
    let masks: Vec<Vec<u64>> = frame.comps.iter().map(|c| covered_samples(&frame, c, covered)).collect();
    if masks.iter().flatten().all(|&m| m == 0) {
        return Ok(None);
    }
    let idct = idct_basis();
    for (c, (comp, masks)) in frame.comps.iter_mut().zip(&masks).enumerate() {
        clear_component(comp, masks, ycc && matches!(c, 1 | 2), &idct)?;
    }
    write(&frame, &markers).map(Some)
}

/// The coefficients of `bytes`, when they are all there and [`write`] can give them back.
fn open(bytes: &[u8], limits: &Limits, size: (u32, u32)) -> Result<Frame, Error> {
    let (frame, _, damaged) = decode_coefficients(bytes, limits)?;
    if damaged {
        return Err(err("the image data is damaged or cut short"));
    }
    if (frame.width as u64, frame.height as u64) != (u64::from(size.0), u64::from(size.1)) {
        return Err(err(format!("the image is {}x{}, not {}x{}", frame.width, frame.height, size.0, size.1)));
    }
    if frame.precision != 8 {
        return Err(unsupported("clearing a JPEG of other than 8 bits a sample is not supported"));
    }
    let mut ids: Vec<u8> = frame.comps.iter().map(|c| c.id).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != frame.comps.len() {
        return Err(err("two components have the same identifier"));
    }
    // B.2.3: at most 10 blocks in an interleaved MCU.
    if frame.comps.len() > 1 && frame.comps.iter().map(|c| c.h * c.v).sum::<usize>() > 10 {
        return Err(unsupported("the components can't share one scan"));
    }
    Ok(frame)
}

/// What a file says about its colours outside the frame header.
struct Markers {
    /// It has a JFIF segment.
    jfif: bool,
    /// The transform flag of its last Adobe segment.
    adobe: Option<u8>,
}

/// The markers before the first scan, walked as [`decode_coefficients`] walks them.
fn markers(bytes: &[u8]) -> Markers {
    let mut found = Markers { jfif: false, adobe: None };
    let mut at = 2;
    while let (Some(&v), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        if v != 0xFF || marker == 0xFF {
            at += 1;
            continue;
        }
        if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD8) {
            at += 2;
            continue;
        }
        if matches!(marker, 0xD9 | 0xDA) {
            break;
        }
        let Ok(len) = be16(bytes, at + 2) else { break };
        let end = at + 2 + usize::from(len);
        let Some(seg) = bytes.get(at + 4..end) else { break };
        if marker == 0xE0 && seg.starts_with(b"JFIF\0") {
            found.jfif = true;
        } else if marker == 0xEE && seg.starts_with(b"Adobe") {
            found.adobe = seg.get(11).copied().or(found.adobe);
        }
        at = end;
    }
    found
}

/// Which samples of `comp` hold some of the pixels `covered`: a bit for each of a block's 64
/// samples, row by row, for each of its blocks. A sample of a component with fewer samples than
/// the image has pixels counts when any pixel it stands for is covered. The samples past the
/// image's edge, which encoders fill with copies of the last column and row, count as those do.
fn covered_samples(frame: &Frame, comp: &Component, covered: &[Span]) -> Vec<u64> {
    let mut masks = vec![0u64; comp.coefs.len()];
    for span in covered {
        let row = span.row as usize;
        let (x0, x1) = (span.columns.start as usize, (span.columns.end as usize).min(frame.width));
        if row >= frame.height || x0 >= x1 {
            continue;
        }
        let (sx0, mut sx1) = (x0 * comp.h / frame.hmax, (x1 * comp.h).div_ceil(frame.hmax));
        let (sy0, mut sy1) = (row * comp.v / frame.vmax, ((row + 1) * comp.v).div_ceil(frame.vmax));
        if sx1 >= comp.cw {
            sx1 = comp.bw * 8;
        }
        if sy1 >= comp.ch {
            sy1 = comp.bh * 8;
        }
        for y in sy0..sy1 {
            for x in sx0..sx1 {
                if let Some(mask) = masks.get_mut(y / 8 * comp.bw + x / 8) {
                    *mask |= 1 << (y % 8 * 8 + x % 8);
                }
            }
        }
    }
    masks
}

/// Make the blocks with covered samples (`masks`) anew. `neutral`: the component's darkest value
/// is the middle one (Cb and Cr), not zero.
fn clear_component(comp: &mut Component, masks: &[u64], neutral: bool, idct: &Idct) -> Result<(), Error> {
    let quant = comp.quant.ok_or_else(|| err("a component has no image data"))?;
    if quant.contains(&0) {
        return Err(err("a quantization step is zero"));
    }
    let mut natural = [1u16; 64];
    for (&z, &q) in ZIGZAG.iter().zip(&quant) {
        natural[z] = q;
    }
    let recip = recip_table(&natural);
    // Rounded up, so that every sample decodes to zero.
    let dark = if neutral { 0 } else { -(1024 + i32::from(quant[0]) - 1) / i32::from(quant[0]) };
    for (n, (blk, &mask)) in comp.coefs.iter_mut().zip(masks).enumerate() {
        if (n % comp.bw) * 8 >= comp.cw || (n / comp.bw) * 8 >= comp.ch {
            // Wholly past the image's edge: no decoder shows it.
            *blk = [0; 64];
        } else if mask == u64::MAX {
            *blk = [0; 64];
            blk[0] = dark;
        } else if mask != 0 {
            *blk = refilled(blk, mask, &quant, &recip, idct);
        }
    }
    Ok(())
}

/// `blk` with the samples in `mask`, which are not all of them, replaced with the mean of the rest.
fn refilled(blk: &[i32; 64], mask: u64, quant: &[u16; 64], recip: &[f32; 64], idct: &Idct) -> [i32; 64] {
    let covered = |i: usize| mask >> i & 1 == 1;
    let mut px = [0f32; 64];
    idct_block(blk, quant, idct, 255.0, &mut px, 8);
    let (sum, n) = px.iter().enumerate().filter(|(i, _)| !covered(*i)).fold((0f32, 0f32), |(sum, n), (_, p)| (sum + p, n + 1.0));
    let mean = sum / n.max(1.0);
    for (i, p) in px.iter_mut().enumerate() {
        *p = if covered(i) { mean } else { *p } - 128.0;
    }
    let mut out = [0i16; 64];
    fdct_quant(&px, recip, &mut out);
    let mut zigzag = [0i32; 64];
    for (k, (v, &z)) in zigzag.iter_mut().zip(&ZIGZAG).enumerate() {
        *v = i32::from(out[z]).clamp(*range(k).start(), *range(k).end());
    }
    zigzag
}

/// The values coefficient `k` (0: DC) of an 8-bit sequential frame can have (F.1.2.1, F.1.2.2).
fn range(k: usize) -> std::ops::RangeInclusive<i32> {
    if k == 0 { -1024..=1023 } else { -1023..=1023 }
}

/// Every block in the order one scan of all the components codes them (A.2): the component's
/// index and the coefficients in natural order.
fn blocks(frame: &Frame, mut each: impl FnMut(usize, &[i16; 64])) -> Result<(), Error> {
    let mut one = |c: usize, comp: &Component, bx: usize, by: usize| -> Result<(), Error> {
        let blk = comp.coefs.get(by * comp.bw + bx).ok_or_else(|| err("block out of range"))?;
        let mut natural = [0i16; 64];
        for (k, (&z, &v)) in ZIGZAG.iter().zip(blk).enumerate() {
            natural[z] = i16::try_from(v).ok().filter(|_| range(k).contains(&v)).ok_or_else(|| unsupported("a coefficient is out of range"))?;
        }
        each(c, &natural);
        Ok(())
    };
    if let [comp] = frame.comps.as_slice() {
        for by in 0..comp.ch.div_ceil(8) {
            for bx in 0..comp.cw.div_ceil(8) {
                one(0, comp, bx, by)?;
            }
        }
        return Ok(());
    }
    for m in 0..frame.mcux * frame.mcuy {
        let (mx, my) = (m % frame.mcux, m / frame.mcux);
        for (c, comp) in frame.comps.iter().enumerate() {
            for b in 0..comp.h * comp.v {
                one(c, comp, mx * comp.h + b % comp.h, my * comp.v + b / comp.h)?;
            }
        }
    }
    Ok(())
}

/// The frame as a file: the segments a decoder needs, tables made for it, one scan.
fn write(frame: &Frame, markers: &Markers) -> Result<Vec<u8>, Error> {
    // Components 1 and 2 (Cb and Cr as a rule) share the second pair of Huffman tables.
    let base = |c: usize| if matches!(c, 1 | 2) { 2 } else { 0 };
    let mut counts: [Freq; 4] = [[0; 256]; 4];
    let mut pred = [0i32; 4];
    blocks(frame, |c, q| block_symbols(q, &mut pred[c], |ac, symbol, _, _| counts[base(c) + usize::from(ac)][symbol & 0xFF] += 1))?;
    let tables = counts.each_ref().map(optimal_table);

    let mut out = vec![0xFF, 0xD8];
    if markers.jfif {
        segment(&mut out, 0xE0, b"JFIF\0\x01\x02\0\0\x01\0\x01\0\0");
    }
    if let Some(transform) = markers.adobe {
        segment(&mut out, 0xEE, &[&b"Adobe\0\x64\0\0\0\0"[..], &[transform]].concat());
    }
    let slots = write_quantization(frame, &mut out)?;
    write_frame_header(frame, &slots, &mut out)?;
    for (id, (bits, vals)) in tables.iter().enumerate().take(if frame.comps.len() == 1 { 2 } else { 4 }) {
        // Class (DC, AC) in the high half, table number in the low.
        dht(&mut out, ((id as u8 & 1) << 4) | (id as u8 >> 1), bits, vals);
    }
    let mut sos = vec![frame.comps.len() as u8];
    for (c, comp) in frame.comps.iter().enumerate() {
        sos.extend_from_slice(&[comp.id, if base(c) == 0 { 0x00 } else { 0x11 }]);
    }
    sos.extend_from_slice(&[0, 63, 0]);
    segment(&mut out, 0xDA, &sos);

    let huff = tables.each_ref().map(|(bits, vals)| Huff::new(bits, vals));
    let mut bits = Bits::after(out);
    let mut pred = [0i32; 4];
    blocks(frame, |c, q| {
        block_symbols(q, &mut pred[c], |ac, symbol, extra, n| {
            let (code, len) = huff[base(c) + usize::from(ac)].code[symbol & 0xFF];
            bits.put(u32::from(code), u32::from(len));
            bits.put(extra, n);
        });
    })?;
    let mut out = bits.finish();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

/// Writes each quantization table in use once; the table number of each component.
fn write_quantization(frame: &Frame, out: &mut Vec<u8>) -> Result<Vec<u8>, Error> {
    let mut tables: Vec<[u16; 64]> = Vec::new();
    let mut slots = Vec::with_capacity(frame.comps.len());
    for comp in &frame.comps {
        let quant = comp.quant.ok_or_else(|| err("a component has no image data"))?;
        let slot = tables.iter().position(|t| *t == quant).unwrap_or_else(|| {
            tables.push(quant);
            tables.len() - 1
        });
        slots.push(slot as u8);
    }
    for (slot, table) in tables.iter().enumerate() {
        let wide = table.iter().any(|&q| q > 255);
        let mut payload = vec![u8::from(wide) << 4 | slot as u8];
        for &q in table {
            let bytes = q.to_be_bytes();
            payload.extend_from_slice(if wide { &bytes } else { &bytes[1..] });
        }
        segment(out, 0xDB, &payload);
    }
    Ok(slots)
}

/// The frame header (B.2.2): baseline, or extended when a table takes 16 bits an entry.
fn write_frame_header(frame: &Frame, slots: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    let side = |n: usize| u16::try_from(n).map_err(|_| err("the image is too large"));
    let mut sof = vec![8];
    sof.extend_from_slice(&side(frame.height)?.to_be_bytes());
    sof.extend_from_slice(&side(frame.width)?.to_be_bytes());
    sof.push(frame.comps.len() as u8);
    for (comp, &slot) in frame.comps.iter().zip(slots) {
        // The factors say nothing about a single component, whose scan is a plain grid of blocks.
        let sampling = if frame.comps.len() == 1 { 0x11 } else { (comp.h as u8) << 4 | comp.v as u8 };
        sof.extend_from_slice(&[comp.id, sampling, slot]);
    }
    let wide = frame.comps.iter().filter_map(|c| c.quant).flatten().any(|q| q > 255);
    segment(out, if wide { 0xC1 } else { 0xC0 }, &sof);
    Ok(())
}

#[cfg(test)]
mod tests;
