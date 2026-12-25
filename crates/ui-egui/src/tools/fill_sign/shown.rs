//! A saved signature as it is shown beside its commands: what it will be on the page. Typed text is drawn from the outlines
//! the page gets, not from the interface's fonts, which stand Chinese upright where a signature leans it.

use egui::{Color32, Pos2, Rect, Vec2};
use halopdf_review::ui::signature::paint_signature;
use halopdf_review::{SavedSignature, SignatureImage};
use halopdf_ui::primitives::Draw;
use halopdf_ui::style::DataColor;

/// The height of a picture of typed text, in pixels, and the most it is wide.
const HEIGHT: f64 = 240.0;
const WIDEST: f64 = 2048.0;
/// The lines a row of pixels is read along.
const LINES: usize = 4;

/// Draws `signature` in `ink` as large as fits `rect`, in the middle.
pub(crate) fn paint_saved(ctx: &egui::Context, draw: &Draw<'_>, rect: Rect, signature: &SavedSignature, ink: Color32) {
    let text = match signature {
        SavedSignature::Typed(text) if halopdf_engine::script_missing(text).is_none() && !text.trim().is_empty() => text.trim(),
        _ => return paint_signature(ctx, draw, rect, signature, DataColor::new(ink)),
    };
    let texture = draw.cached_texture(("typed-signature", text.to_owned(), ink), || picture(text, ink));
    // Kept, so that a frame that draws the picture again need not outline the text for it.
    let size = ctx.data_mut(|kept| {
        *kept.get_temp_mut_or_insert_with(egui::Id::unique(("typed-signature-size", text)), || size_of(halopdf_engine::script_outline(text).bounds()))
    });
    let size = size.map(|side| side as f32);
    let fitted = Vec2::from(size) * (rect.width() / size[0]).min(rect.height() / size[1]);
    draw.texture(Rect::from_center_size(rect.center(), fitted), texture, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
}

/// Makes the pictures of typed text for the signature pad, each once while the text stays.
pub(crate) fn pictures() -> impl FnMut(&str, Color32) -> Option<SignatureImage> + Send + 'static {
    let mut kept: Option<(String, Color32, SignatureImage)> = None;
    move |text, ink| {
        if text.is_empty() || halopdf_engine::script_missing(text).is_some() {
            return None;
        }
        if kept.as_ref().is_none_or(|(of, in_ink, _)| of != text || *in_ink != ink) {
            let shown = picture(text, ink);
            let [width, height] = shown.size.map(|side| side as u32);
            let rgba = shown.pixels.iter().flat_map(|pixel| pixel.to_srgba_unmultiplied()).collect();
            kept = Some((text.to_owned(), ink, SignatureImage::new(width, height, rgba)));
        }
        kept.as_ref().map(|(_, _, picture)| picture.clone())
    }
}

/// The size in pixels of a picture of what has `bounds`.
fn size_of([left, bottom, right, top]: [f64; 4]) -> [usize; 2] {
    let (width, height) = ((right - left).max(0.01), (top - bottom).max(0.01));
    let scale = (HEIGHT / height).min(WIDEST / width);
    [width, height].map(|side| (side * scale).ceil().max(1.0) as usize)
}

/// `text` as a signature on nothing, in `ink`.
fn picture(text: &str, ink: Color32) -> egui::ColorImage {
    let outline = halopdf_engine::script_outline(text);
    let bounds = outline.bounds();
    let size = size_of(bounds);
    let pixels = covered(&outline.contours, bounds, size).into_iter().map(|share| ink.gamma_multiply(share)).collect();
    egui::ColorImage::new(size, pixels)
}

/// How much of each pixel the area inside `contours` covers, 0 to 1, in a picture of `bounds` of `size` pixels, its first row
/// at the top. Inside is where the contours go round in all more often one way than the other, as in the PDF.
fn covered(contours: &[Vec<[f64; 2]>], [left, bottom, right, top]: [f64; 4], size: [usize; 2]) -> Vec<f32> {
    let [width, height] = size;
    let (across, down) = (width as f64 / (right - left).max(0.01), (height * LINES) as f64 / (top - bottom).max(0.01));
    // Where the contours cross the middle of each line, and whether on the way down.
    let mut lines: Vec<Vec<(f64, i32)>> = vec![Vec::new(); height * LINES];
    for contour in contours {
        let ends = contour.iter().cycle().skip(1);
        for (from, to) in contour.iter().zip(ends) {
            let at = |p: &[f64; 2]| ((p[0] - left) * across, (top - p[1]) * down - 0.5);
            let ((x0, y0), (x1, y1)) = (at(from), at(to));
            let (first, last) = (y0.min(y1).ceil().max(0.0), y0.max(y1).ceil());
            for (line, crossings) in lines.iter_mut().enumerate().take(last.max(0.0) as usize).skip(first as usize) {
                crossings.push((x0 + (line as f64 - y0) * (x1 - x0) / (y1 - y0), if y1 > y0 { 1 } else { -1 }));
            }
        }
    }
    let mut shares = vec![0.0f32; width * height];
    for (row, lines) in shares.chunks_mut(width).zip(lines.chunks_mut(LINES)) {
        for crossings in lines {
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut round = 0;
            for (this, next) in crossings.iter().zip(crossings.iter().skip(1)) {
                round += this.1;
                if round != 0 {
                    cover(row, this.0, next.0);
                }
            }
        }
    }
    shares
}

/// Adds one line from `from` to `to` to the pixels of `row`.
fn cover(row: &mut [f32], from: f64, to: f64) {
    let (from, to) = (from.max(0.0), to.min(row.len() as f64));
    if to <= from {
        return;
    }
    for (x, share) in row.iter_mut().enumerate().take(to.ceil() as usize).skip(from as usize) {
        let part = (to.min(x as f64 + 1.0) - from.max(x as f64)).max(0.0);
        *share = (*share + part as f32 / LINES as f32).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `at` is inside `contours`.
    fn inside(contours: &[Vec<[f64; 2]>], at: [f64; 2]) -> bool {
        let mut round = 0;
        for contour in contours {
            for (from, to) in contour.iter().zip(contour.iter().cycle().skip(1)) {
                if (from[1] <= at[1]) != (to[1] <= at[1]) && at[0] < from[0] + (at[1] - from[1]) * (to[0] - from[0]) / (to[1] - from[1]) {
                    round += if to[1] > from[1] { 1 } else { -1 };
                }
            }
        }
        round != 0
    }

    /// The picture shows what a click puts on the page: the same letters at the same places of their box, leaning alike.
    #[test]
    fn a_typed_signature_is_shown_as_the_page_gets_it() {
        for text in ["Ada 0.8", "Саша", "张三", "Li 欧阳娜"] {
            if halopdf_engine::script_missing(text).is_some() {
                eprintln!("skipping {text}: built without craft-fonts (set CRAFT_FONTS_DIR)");
                continue;
            }
            let Some(halopdf_engine::Shape::TypedSignature { contours, .. }) = halopdf_engine::typed_signature_shape([0.0, 0.0], text, 40.0, 0)
            else {
                panic!("{text}: nothing to place");
            };
            let shown = picture(text, Color32::BLACK);
            let [width, height] = shown.size;
            let (mut ink, mut checked) = (0, 0);
            for y in (0..height).step_by(3) {
                for x in (0..width).step_by(3) {
                    let alpha = shown[(x, y)].a();
                    // At the edges it is in between.
                    if (1..255).contains(&alpha) {
                        continue;
                    }
                    let at = [(x as f64 + 0.5) / width as f64, 1.0 - (y as f64 + 0.5) / height as f64];
                    assert_eq!(alpha == 255, inside(&contours, at), "{text} at {x}, {y}");
                    checked += 1;
                    ink += usize::from(alpha == 255);
                }
            }
            assert!(ink * 50 > checked, "{text}: {ink} of {checked}");
        }
    }

    /// Long names and none at all.
    #[test]
    fn a_picture_is_of_a_bounded_size() {
        assert!(picture(&"W".repeat(halopdf_engine::MAX_SIGNATURE_CHARS), Color32::BLACK).size[0] <= WIDEST as usize);
        assert!(picture("", Color32::BLACK).pixels.iter().all(|pixel| *pixel == Color32::TRANSPARENT));
    }
}
