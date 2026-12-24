//! Flipping an image on a page that is turned: the flips follow the displayed axes.

use halopdf_engine::{DocId, Edit, ImageEdit, Session};

use crate::support::pdf;

/// The four corners of the page's first image as displayed.
fn corners(s: &Session, id: DocId) -> [[f64; 2]; 4] {
    let doc = s.get(id).unwrap();
    let [a, b, c, d, e, f] = doc.page_images(0)[0].matrix;
    [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
        .map(|(x, y)| doc.info.pages[0].user_to_view((a * x + c * y + e) as f32, (b * x + d * y + f) as f32).map(f64::from))
}

/// The page drawn at 72 dpi: width, height and RGBA bytes.
fn raster(s: &Session, id: DocId) -> (usize, usize, Vec<u8>) {
    let (w, h, rgba) = pdf::render(&s.get(id).unwrap().bytes, 0, 1.0);
    (w as usize, h as usize, rgba)
}

/// The displayed flips of an image follow the displayed axes whatever the page's rotation: the
/// engine names the axes of user space, and a page turned a quarter swaps them, so a displayed
/// horizontal flip is a user-space vertical one there. Each corner of the image moves to the
/// mirrored corner and the raster is the mirror image of the one before; one undo restores it.
#[test]
fn image_flips_follow_displayed_axes_on_every_page_rotation() {
    let colors = [[240u8, 20, 30], [20, 230, 40], [30, 40, 220], [220, 210, 20]];
    let pixels: Vec<u8> = (0..4).flat_map(|y| (0..8).flat_map(move |x| colors[usize::from(x >= 4) + 2 * usize::from(y >= 2)])).collect();
    let image = halopdf_image_codecs::Image::from_u8(8, 4, halopdf_image_codecs::ChannelLayout::Rgb, pixels).unwrap();
    let png = halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default()).unwrap();

    let mut failures = Vec::new();
    for rotation in [0, 90, 180, 270] {
        let mut s = Session::new();
        let bytes = s.create_from_images(&[("quadrants.png".into(), png.clone())]).unwrap();
        let id = s.open("quadrants.pdf", None, bytes, None).unwrap();
        if rotation != 0 {
            s.apply(id, Edit::RotatePages { pages: vec![0], degrees: rotation }).unwrap();
        }
        let before = corners(&s, id);
        let (width, height, shown) = raster(&s, id);
        let xs = before.map(|p| p[0]);
        let ys = before.map(|p| p[1]);
        let (xmin, xmax) = (xs.into_iter().fold(f64::INFINITY, f64::min), xs.into_iter().fold(f64::NEG_INFINITY, f64::max));
        let (ymin, ymax) = (ys.into_iter().fold(f64::INFINITY, f64::min), ys.into_iter().fold(f64::NEG_INFINITY, f64::max));
        for horizontal in [true, false] {
            let action = if horizontal { "flip_horizontal" } else { "flip_vertical" };
            // What the displayed axis is, in user space.
            let change = ImageEdit::Flip { horizontal: horizontal ^ (rotation % 180 == 90) };
            s.apply(id, Edit::EditPageImage { page: 0, index: 0, change }).unwrap();
            let after = corners(&s, id);
            for (old, new) in before.into_iter().zip(after) {
                let expected = if horizontal { [xmin + xmax - old[0], old[1]] } else { [old[0], ymin + ymax - old[1]] };
                if new.into_iter().zip(expected).any(|(actual, want)| (actual - want).abs() > 0.001) {
                    failures.push(format!("rotation {rotation} {action}: corner {old:?} became {new:?}, expected {expected:?}"));
                    break;
                }
            }
            let (new_width, new_height, flipped) = raster(&s, id);
            assert_eq!((new_width, new_height), (width, height));
            let mut expected_pixels = Vec::new();
            for y in 0..height {
                for x in 0..width {
                    let source = if horizontal { (y * width + width - 1 - x) * 4 } else { ((height - 1 - y) * width + x) * 4 };
                    expected_pixels.extend_from_slice(&shown[source..source + 4]);
                }
            }
            if flipped.iter().zip(&expected_pixels).any(|(actual, want)| actual.abs_diff(*want) > 1) {
                failures.push(format!("rotation {rotation} {action}: the raster flipped the wrong displayed axis"));
            }
            assert_ne!(flipped, shown, "the asymmetric image makes both flip axes observable");
            s.undo(id).unwrap();
            assert_eq!(corners(&s, id), before, "one undo restores the original placement");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
