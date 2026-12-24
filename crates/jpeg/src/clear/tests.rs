use super::*;
use crate::{ChromaSubsampling, Decoded, Samples, decode, encode_baseline};

/// The rectangle of columns `x` and rows `y`.
fn area(x: Range<u32>, y: Range<u32>) -> Vec<Span> {
    y.map(|row| Span { row, columns: x.clone() }).collect()
}

fn cleared(bytes: &[u8], size: (u32, u32), covered: &[Span]) -> Vec<u8> {
    clear(bytes, &Limits::default(), size, covered, None).unwrap().expect("pixels were cleared")
}

fn decoded(bytes: &[u8]) -> (Decoded, Vec<u8>) {
    let d = decode(bytes, &Limits::default(), markers(bytes).adobe).unwrap();
    let Samples::U8(px) = d.samples.clone() else { panic!("8-bit") };
    (d, px)
}

/// A page-like picture: a slow gradient with dark strokes, `channels` samples a pixel. Pixels in
/// `x` × `y` are `other`'s instead.
fn picture(w: usize, h: usize, channels: usize, other: Option<(&Range<u32>, &Range<u32>)>) -> Vec<u8> {
    let mut px = Vec::with_capacity(w * h * channels);
    for y in 0..h {
        for x in 0..w {
            let inside = other.is_some_and(|(xs, ys)| xs.contains(&(x as u32)) && ys.contains(&(y as u32)));
            for c in 0..channels {
                let paper = 200 + (x + 2 * y + 9 * c) % 50;
                let v = if inside {
                    (x * 37 + y * 91 + c * 50) % 256
                } else if x % 11 < 3 && y % 13 < 9 {
                    20 + 30 * c
                } else {
                    paper
                };
                px.push(v as u8);
            }
        }
    }
    px
}

/// Asserts that `after` is `before` with `x` × `y` black: the blocks of `mcu` pixels without a
/// covered pixel decode to the same samples (but for the ones beside them, which the neighbour's
/// chroma is blended into), and those wholly inside are zero.
fn assert_cleared(before: &[u8], after: &[u8], x: &Range<u32>, y: &Range<u32>, mcu: u32) {
    let ((a, a_px), (b, b_px)) = (decoded(before), decoded(after));
    assert_eq!((a.width, a.height, a.components, b.damaged), (b.width, b.height, b.components, false));
    let n = usize::from(a.components);
    let grown = |r: &Range<u32>| (r.start / mcu * mcu).saturating_sub(4)..r.end.div_ceil(mcu) * mcu + 4;
    let (near_x, near_y) = (grown(x), grown(y));
    let (mut kept, mut black) = (0, 0);
    for (i, (p, q)) in a_px.chunks(n).zip(b_px.chunks(n)).enumerate() {
        let (px, py) = (i as u32 % a.width, i as u32 / a.width);
        if !near_x.contains(&px) || !near_y.contains(&py) {
            assert_eq!(p, q, "pixel {px},{py} is outside");
            kept += 1;
        }
        let solid = |v: u32, r: &Range<u32>, end: u32| v / mcu * mcu >= r.start + mcu && (v / mcu * mcu + 2 * mcu <= r.end || r.end >= end);
        if solid(px, x, a.width) && solid(py, y, a.height) {
            assert!(q.iter().all(|&v| v == 0), "pixel {px},{py} is covered: {q:?}");
            black += 1;
        }
    }
    assert!(kept > 0 && black > 0, "both kinds were compared: {kept}, {black}");
}

const SAMPLINGS: [(usize, ChromaSubsampling, u32); 4] =
    [(1, ChromaSubsampling::S444, 8), (3, ChromaSubsampling::S444, 8), (3, ChromaSubsampling::S422, 16), (3, ChromaSubsampling::S420, 16)];

#[test]
fn blocks_outside_keep_their_samples_and_covered_ones_are_black() {
    let (w, h) = (203usize, 157usize);
    for (channels, sampling, mcu) in SAMPLINGS {
        let jpeg = encode_baseline(&picture(w, h, channels, None), w, h, channels, 80, sampling, &[]).unwrap();
        // In the middle, off the block grid; up to the right and bottom edges; the top left corner.
        for (x, y) in [(37..131, 21..90), (90..203, 60..157), (0..70, 0..70)] {
            let out = cleared(&jpeg, (203, 157), &area(x.clone(), y.clone()));
            assert_cleared(&jpeg, &out, &x, &y, mcu);
        }
    }
}

/// The pixels just outside the area share their block with covered ones, so they are coded again:
/// on a page they stay close to what they were.
#[test]
fn pixels_beside_the_area_stay_close() {
    let (w, h) = (160usize, 160usize);
    for (channels, sampling, _) in SAMPLINGS {
        let mut px = vec![235u8; w * h * channels];
        // Writing under the area only.
        for y in 45..99 {
            for x in 45..99 {
                if (x / 3 + y / 5) % 2 == 0 {
                    px[(y * w + x) * channels..][..channels].fill(10);
                }
            }
        }
        let jpeg = encode_baseline(&px, w, h, channels, 85, sampling, &[]).unwrap();
        let (_, after) = decoded(&cleared(&jpeg, (160, 160), &area(43..101, 43..101)));
        for (i, p) in after.chunks(channels).enumerate() {
            let (x, y) = (i % w, i / w);
            if !(43..101).contains(&x) || !(43..101).contains(&y) {
                assert!(p.iter().all(|&v| v.abs_diff(235) <= 12), "{sampling:?} pixel {x},{y}: {p:?}");
            }
        }
    }
}

/// Two pictures that differ only under an area on the block grid come out as the same bytes:
/// nothing in the file, its tables and the padding past the image's edges included, depends on what
/// was there.
#[test]
fn nothing_written_depends_on_what_was_covered() {
    let (w, h) = (203usize, 157usize);
    for (channels, sampling, _) in SAMPLINGS {
        for (x, y) in [(32..96, 48..96), (128..203, 96..157), (0..203, 144..157)] {
            let [a, b] = [None, Some((&x, &y))].map(|other| {
                let jpeg = encode_baseline(&picture(w, h, channels, other), w, h, channels, 80, sampling, &[]).unwrap();
                (cleared(&jpeg, (203, 157), &area(x.clone(), y.clone())), jpeg)
            });
            assert_ne!(a.1, b.1, "the pictures differ");
            assert_eq!(a.0, b.0, "{sampling:?} {x:?} {y:?}");
        }
    }
}

/// Exif (which holds a thumbnail), comments, profiles and bytes after the image are left out; what
/// says how to read the colours stays.
#[test]
fn segments_that_can_hold_the_picture_are_left_out() {
    let (w, h) = (64usize, 64usize);
    let secret = |kind: &[u8]| [kind, b"SECRET THUMBNAIL"].concat();
    let segments = [
        (0xE0, secret(b"JFIF\0\x01\x02\0\0\x01\0\x01\x02\x02")),
        (0xE0, secret(b"JFXX\0\x10")),
        (0xE1, secret(b"Exif\0\0")),
        (0xE2, secret(b"ICC_PROFILE\0\x01\x01")),
        (0xED, secret(b"Photoshop 3.0\0")),
        (0xEE, b"Adobe\0\x64\0\0\0\0\x01".to_vec()),
    ];
    let mut jpeg = encode_baseline(&picture(w, h, 3, None), w, h, 3, 80, ChromaSubsampling::S420, &segments).unwrap();
    // A comment after the segments' start of image, and data after the end.
    jpeg.splice(2..2, [&[0xFF, 0xFE, 0, 8][..], b"SECRET"].concat());
    jpeg.extend_from_slice(b"SECRET");
    let out = cleared(&jpeg, (64, 64), &area(0..32, 0..32));
    assert!(jpeg.windows(6).any(|w| w == b"SECRET") && !out.windows(6).any(|w| w == b"SECRET"));
    let kept = markers(&out);
    assert_eq!((kept.jfif, kept.adobe), (true, Some(1)));
    assert!(out.ends_with(&[0xFF, 0xD9]));
}

/// Progressive and arithmetic-coded files are cleared too, and an independent decoder reads the
/// result as this one does.
#[test]
fn progressive_and_arithmetic_files_are_cleared() {
    for bytes in [
        &include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testorig.jpg")[..],
        include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testorig-huffman-progressive.jpg"),
        include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testorig-ari-progressive-restart.jpg"),
        include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testimgari.jpg"),
    ] {
        let (d, _) = decoded(bytes);
        let (x, y) = (35..110, 20..90);
        let out = cleared(bytes, (d.width, d.height), &area(x.clone(), y.clone()));
        assert_cleared(bytes, &out, &x, &y, 16);
        let theirs = jpeg_decoder::Decoder::new(&out[..]).decode().unwrap();
        let (_, ours) = decoded(&out);
        assert_eq!(theirs.len(), ours.len());
        let zune = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(&out)).decode().unwrap();
        let far = |other: &[u8]| ours.iter().zip(other).filter(|(a, b)| a.abs_diff(**b) > 24).count();
        // Decoders differ in how they blend chroma, on few samples by much.
        assert!(far(&theirs) * 50 < ours.len() && far(&zune) * 50 < ours.len(), "{} and {} of {}", far(&theirs), far(&zune), ours.len());
    }
}

/// Four components keep their layout and transform; covered pixels come out dark whichever way the
/// inks are stored.
#[test]
fn cmyk_files_are_cleared() {
    let (w, h) = (96u16, 80u16);
    let ink = picture(96, 80, 4, None);
    // The ink amounts of a covered pixel: every ink, or black alone.
    for (color, dark) in [(jpeg_encoder::ColorType::Cmyk, [255; 4]), (jpeg_encoder::ColorType::CmykAsYcck, [0, 0, 0, 255])] {
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90).encode(&ink, w, h, color).unwrap();
        let out = cleared(&jpeg, (96, 80), &area(16..64, 16..64));
        assert_eq!(markers(&out).adobe, markers(&jpeg).adobe);
        let ((_, before), (after, px)) = (decoded(&jpeg), decoded(&out));
        assert_eq!(after.components, 4);
        for (i, (p, q)) in before.chunks(4).zip(px.chunks(4)).enumerate() {
            let (x, y) = (i % 96, i / 96);
            if !(8..72).contains(&x) || !(8..72).contains(&y) {
                assert_eq!(p, q, "{color:?} {x},{y}");
            }
            if (24..56).contains(&x) && (24..56).contains(&y) {
                assert_eq!(q, dark, "{color:?} {x},{y}");
            }
        }
    }
}

#[test]
fn an_area_without_a_pixel_changes_nothing() {
    let jpeg = encode_baseline(&picture(40, 30, 3, None), 40, 30, 3, 80, ChromaSubsampling::S420, &[]).unwrap();
    for covered in [vec![], area(40..50, 0..30), area(0..40, 30..31), area(5..5, 0..30)] {
        assert_eq!(clear(&jpeg, &Limits::default(), (40, 30), &covered, None), Ok(None));
    }
}

/// What can't be cleared for certain is an error: data cut short, another size than the area was
/// worked out for, 12 bits a sample, a quantization step of zero.
#[test]
fn uncertain_files_are_refused() {
    let jpeg = encode_baseline(&picture(160, 120, 3, None), 160, 120, 3, 80, ChromaSubsampling::S420, &[]).unwrap();
    let covered = area(0..20, 0..20);
    let refused = |bytes: &[u8], size| clear(bytes, &Limits::default(), size, &covered, None).is_err();
    assert!(!refused(&jpeg, (160, 120)));
    assert!(refused(&jpeg, (160, 121)) && refused(&jpeg, (80, 60)));
    assert!(refused(&jpeg[..jpeg.len() / 2], (160, 120)));
    let twelve = include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testorig12-ari-progressive.jpg");
    let d = decode(twelve, &Limits::default(), None).unwrap();
    assert!(refused(twelve, (d.width, d.height)));
    let mut zero = jpeg.clone();
    let table = zero.windows(2).position(|w| w == [0xFF, 0xDB]).unwrap();
    zero[table + 5] = 0;
    assert!(refused(&zero, (160, 120)));
}

/// Damaged files give an error or a file that decodes, never a panic.
#[test]
fn damaged_files_do_not_panic() {
    let jpeg = encode_baseline(&picture(64, 48, 3, None), 64, 48, 3, 70, ChromaSubsampling::S420, &[]).unwrap();
    let progressive = &include_bytes!("../../../../vendor/craft-libs/test-data/jpeg/testorig-huffman-progressive.jpg")[..];
    let (d, _) = decoded(progressive);
    let (mut state, mut written) = (0x9E37_79B9u32, 0);
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize % n
    };
    for (bytes, size, rounds) in [(&jpeg[..], (64, 48), 3000), (progressive, (d.width, d.height), 150)] {
        for _ in 0..rounds {
            let mut hurt = bytes.to_vec();
            for _ in 0..1 + next(3) {
                let at = next(hurt.len());
                hurt[at] = next(256) as u8;
            }
            if let Ok(Some(out)) = clear(&hurt, &Limits::default(), size, &area(5..40, 9..33), None) {
                assert!(!decoded(&out).0.damaged);
                written += 1;
            }
        }
    }
    assert!(written > 0, "some damage still decodes");
}
