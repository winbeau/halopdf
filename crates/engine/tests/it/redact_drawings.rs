//! A mark over a page full of drawings: what shows outside the mark looks the same after applying it.
//! (But for half the width of a line at the very edge of the mark, which is cut along its middle.)

use std::sync::Arc;

use halopdf_engine::{Edit, NewAnnotation, Session, Shape, Style};

use crate::support::pdf;

/// Four pixels a point.
const SCALE: f32 = 4.0;

/// A certificate in small, 300 × 200: a gradient behind everything, a double border, a seal of
/// curves, crossing lines, a title drawn as outlines through a turned matrix, and a form whose
/// clip takes in the mark.
fn certificate() -> Vec<u8> {
    let content = "/Pattern cs /P0 scn 0 0 300 200 re f \
                   0.1 0.2 0.7 rg 5 5 290 190 re 12 12 276 176 re f* \
                   0.8 0.1 0.1 rg 0.4 0 0 RG 1.2 w 150 100 m 150 140 200 160 220 100 c 200 40 150 60 150 100 c b \
                   0 0.4 0 RG 1.4 w 1 J 1 j 20 30 m 280 170 l 280 60 l S 0 J 0.5 w 20 100 m 280 100 l S \
                   q 0.966 0.259 -0.259 0.966 60 40 cm 0.2 g 0 0 m 60 0 l 60 12 l 12 12 l 12 40 l 60 40 l 60 52 l 0 52 l h \
                   80 0 30 52 re 88 8 14 36 re f* Q /Fm Do";
    let form = "q 90 70 m 210 70 l 150 180 l h W n 0.9 0.8 0.2 rg 100 60 100 60 re f Q 0 0 1 RG 2 w 130 20 60 170 re S";
    let gradient = "<< /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 300 200] \
                    /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0.9 0.8] /C1 [0.6 0.8 1] /N 1 >> >> >>";
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 200] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Pattern << /P0 6 0 R >> /XObject << /Fm 5 0 R >> >> >>".to_vec(),
        pdf::stream("", content),
        pdf::stream("/Type /XObject /Subtype /Form /BBox [0 0 300 200]", form),
        gradient.as_bytes().to_vec(),
    ];
    pdf::build(&bodies, "")
}

/// Whether pixel `i` of `after` has, in each channel, a value between those of the pixels of
/// `before` around it: an edge there moved by no more than a pixel.
fn edge_moved_a_pixel_at_most(before: &[u8], after: &[u8], i: usize, w: usize) -> bool {
    let (x, y) = (i % w, i / w);
    (0..4).all(|channel| {
        let around = (y.saturating_sub(1)..=y + 1).flat_map(|y| (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |x| (y * w + x) * 4 + channel));
        let (low, high) = around.filter_map(|at| before.get(at)).fold((u8::MAX, 0), |(low, high), v| (low.min(*v), high.max(*v)));
        (low.saturating_sub(16)..=high.saturating_add(16)).contains(&after[i * 4 + channel])
    })
}

#[test]
fn drawings_look_the_same_outside_an_applied_mark() {
    // Over the middle, over a corner of the border and out of the page, and two that overlap. With
    // each, whether it cuts the curves of the seal: they become short lines, which the renderer
    // smooths a little differently (by a part of a pixel at any scale).
    let cases: [(&[[f64; 4]], bool); 3] = [
        (&[[110.0, 80.0, 180.0, 120.0]], true),
        (&[[250.0, 150.0, 320.0, 220.0]], false),
        (&[[60.0, 90.0, 160.0, 104.0], [100.0, 78.0, 200.0, 92.0]], true),
    ];
    for (areas, cuts_curves) in cases {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("certificate.pdf", None, Arc::new(certificate()), None).unwrap();
        let (w, h, before) = pdf::render(&s.get(id).unwrap().bytes, 0, SCALE);
        let quads = areas.iter().map(|[x0, y0, x1, y1]| [*x0, *y1, *x1, *y1, *x0, *y0, *x1, *y0]).collect();
        let shape = Shape::Redact { quads, overlay: String::new(), look: Default::default() };
        let style = Style::default_for(&shape);
        s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Reviewer".into() })).unwrap();
        s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
        let saved = s.save_full_bytes(id).unwrap();
        let (w2, h2, after) = pdf::render(&saved, 0, SCALE);
        assert_eq!((w, h), (w2, h2));

        let (mut outside, mut under) = (0, 0);
        for (i, (a, b)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
            let (x, y) = ((i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5);
            let (x, y) = (x / f64::from(SCALE), 200.0 - y / f64::from(SCALE));
            // How far the pixel is into the deepest mark, in points.
            let depth = areas.iter().map(|r| (x - r[0]).min(r[2] - x).min(y - r[1]).min(r[3] - y)).fold(f64::MIN, f64::max);
            let changed = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            if depth < -0.75 {
                outside += 1;
                let same = changed <= 16 || (cuts_curves && edge_moved_a_pixel_at_most(&before, &after, i, w as usize));
                assert!(same, "({x}, {y}) changed by {changed}, from {a:?} to {b:?}, outside {areas:?}");
            } else if depth > 0.75 {
                under += usize::from(changed > 16);
            }
        }
        assert!(outside > 600_000 && under > 4_000, "{outside} {under}");
    }
}
