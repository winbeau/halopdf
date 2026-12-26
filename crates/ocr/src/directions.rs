//! Which way the lines of a page lie. The box of one line may be off by a pixel at each end, which turns a short one by degrees;
//! together the lines of a page tell their direction well.

use halopdf_geom::Tilted;
use rten_imageproc::{PointF, RotatedRect, Vec2};

use crate::OcrImage;

/// Lines that fall or climb by less are level (degrees): a slope of 0.015, up to which an edit sets letters as they are, too.
const LEVEL: f32 = 0.86;
/// Lines this much longer than high have a direction of their own.
const LONG: f32 = 5.0;

/// How much the text in `at` falls: degrees, clockwise.
pub(crate) fn falls(at: &RotatedRect) -> f32 {
    let up = at.up_axis();
    up.x.atan2(-up.y).to_degrees()
}

/// `at` with its text falling by `degrees`.
pub(crate) fn laid(at: &RotatedRect, degrees: f32) -> RotatedRect {
    // Of the quarter turns nothing is lost to rounding.
    let (sin, cos) = match degrees.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => degrees.to_radians().sin_cos(),
    };
    RotatedRect::new(at.center(), Vec2::from_yx(-cos, sin), at.width(), at.height())
}

/// `at` as the box of its text.
pub(crate) fn tilted(at: &RotatedRect) -> Tilted {
    let up = at.up_axis();
    let (along, down) = ([f64::from(-up.y), f64::from(up.x)], [f64::from(-up.x), f64::from(-up.y)]);
    let (w, h) = (f64::from(at.width()), f64::from(at.height()));
    let centre = [f64::from(at.center().x), f64::from(at.center().y)];
    let origin = [0, 1].map(|i| centre[i] - 0.5 * (w * along[i] + h * down[i]));
    Tilted { origin, along, down, size: [w, h] }
}

/// The point `u` along and `v` down from the middle of `at`.
pub(crate) fn point(at: &RotatedRect, u: f32, v: f32) -> PointF {
    let (up, centre) = (at.up_axis(), at.center());
    PointF::from_yx(centre.y + u * up.x - v * up.y, centre.x - u * up.y - v * up.x)
}

/// How much of `at` the boxes `others` cover, from 0 to 1.
pub(crate) fn covered<'a>(at: &RotatedRect, others: impl Iterator<Item = &'a RotatedRect> + Clone) -> f32 {
    let (across, down) = (((at.width() / at.height().max(1.0)) * 4.0).clamp(4.0, 40.0) as usize, 4);
    let places = (0..across * down).map(|i| {
        let share = |k: usize, of: usize| (k as f32 + 0.5) / of as f32 - 0.5;
        point(at, share(i % across, across) * at.width(), share(i / across, down) * at.height())
    });
    places.filter(|p| others.clone().any(|other| other.contains(*p))).count() as f32 / (across * down) as f32
}

/// How far `a` is from `b`, both told apart from their quarter turns only.
fn off(a: f32, b: f32) -> f32 {
    ((a - b + 45.0).rem_euclid(90.0) - 45.0).abs()
}

/// The directions the long lines of `lines` have, those of most first: degrees between -45 and 45, whichever way a line
/// turned by a quarter reads. Level is 0.
pub(crate) fn directions(lines: &[RotatedRect]) -> Vec<f32> {
    /// Lines within this of each other lie the same way (degrees).
    const ALIKE: f32 = 1.5;
    let mut long: Vec<(f32, f32)> = lines.iter().filter(|l| l.width() >= LONG * l.height()).map(|l| (l.width(), falls(l))).collect();
    long.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The direction the first was found in, the sums of the weights and of the turns from it, and the length.
    let mut found: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (width, falls) in long {
        let own = (falls + 45.0).rem_euclid(90.0) - 45.0;
        // The longer, the surer.
        let weight = width * width;
        match found.iter_mut().find(|f| off(own, f.0) < ALIKE) {
            Some(f) => *f = (f.0, f.1 + weight, f.2 + weight * ((own - f.0 + 45.0).rem_euclid(90.0) - 45.0), f.3 + width),
            None => found.push((own, weight, 0.0, width)),
        }
    }
    found.sort_by(|a, b| b.3.total_cmp(&a.3));
    let middle = |f: (f32, f32, f32, f32)| (f.0 + f.2 / f.1 + 45.0).rem_euclid(90.0) - 45.0;
    found.into_iter().map(middle).map(|own| if own.abs() < LEVEL { 0.0 } else { own }).collect()
}

/// How much further than its box `at` says the text of a line in `image` falls (degrees), `most` at most: the way its ink is
/// gathered in rows and columns with the sharpest ends. A box around a few letters fits their outline rather than their strokes.
fn gathered(image: &OcrImage, at: &RotatedRect, most: f32) -> f32 {
    /// How many turns are tried either way.
    const TURNS: i32 = 32;
    let step_of_turn = most / TURNS as f32;
    let (w, h) = (at.width(), at.height());
    let step = (w * h / 60000.0).sqrt().max(1.0);
    let (columns, rows) = ((w / step) as usize, (h / step) as usize);
    let place = |i: usize| (((i % columns) as f32 + 0.5) * step - 0.5 * w, ((i / columns) as f32 + 0.5) * step - 0.5 * h);
    // The mean of the four pixels around a place, by how near they are.
    let grey = |i: usize| {
        let (u, v) = place(i);
        let p = point(at, u, v);
        let (x, y) = ((p.x - 0.5).floor(), (p.y - 0.5).floor());
        let (right, down) = (p.x - 0.5 - x, p.y - 0.5 - y);
        let four = [(0, 0, (1.0 - right) * (1.0 - down)), (1, 0, right * (1.0 - down)), (0, 1, (1.0 - right) * down), (1, 1, right * down)];
        four.iter().map(|(i, k, share)| share * f32::from(image.gray(x as i64 + i, y as i64 + k).unwrap_or(255))).sum::<f32>() as u8
    };
    let greys: Vec<u8> = (0..columns * rows).map(grey).collect();
    let mut sorted = greys.clone();
    sorted.sort_unstable();
    let Some(paper) = sorted.get(sorted.len() / 2).copied() else { return 0.0 };
    let ink: Vec<(f32, f32, f32)> =
        greys.iter().enumerate().map(|(i, v)| (place(i).0, place(i).1, f32::from(v.abs_diff(paper)))).filter(|(.., much)| *much > 40.0).collect();
    // How sharply the ink is gathered in rows, and how sharply in columns, when it is turned back by `degrees`.
    let gathered = |degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let room = rows + columns;
        let sharp = |place: &dyn Fn(f32, f32) -> f32| {
            let mut sums = vec![0.0f32; 2 * room + 2];
            for (u, v, much) in &ink {
                let at = (place(*u, *v) / step + room as f32).max(0.0);
                for (at, share) in [(at as usize, 1.0 - at.fract()), (at as usize + 1, at.fract())] {
                    if let Some(sum) = sums.get_mut(at) {
                        *sum += share * much;
                    }
                }
            }
            // Where strokes end they all end together.
            sums.windows(2).map(|pair| (pair[1] - pair[0]).powi(2)).sum::<f32>()
        };
        [sharp(&|u, v| v * cos - u * sin), sharp(&|u, v| u * cos + v * sin)]
    };
    let [row, column] = gathered(0.0);
    // A few letters may seem to lie another way by their shapes alone.
    let least = if most < 2.0 { 1.0 } else { 1.02 };
    let better = |[a, b]: [f32; 2]| 0.5 * (a / row.max(1e-6) + b / column.max(1e-6));
    let tried = (-TURNS..=TURNS).map(|k| step_of_turn * k as f32).map(|degrees| (degrees, better(gathered(degrees))));
    let best = tried.max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.abs().total_cmp(&a.0.abs())));
    best.filter(|(degrees, sharp)| degrees.abs() < most && *sharp > least).map_or(0.0, |(degrees, _)| degrees)
}

/// Each of `lines` of `image` laid as those like it, and `None` in the place of a level one, which is right as it was found.
pub(crate) fn settled(image: &OcrImage, lines: &[RotatedRect]) -> Vec<Option<RotatedRect>> {
    // Measured by the longest that lie so.
    let measured = |known: f32| {
        let mut alike: Vec<&RotatedRect> = lines.iter().filter(|l| l.width() >= LONG * l.height() && off(falls(l), known) < 1.5).collect();
        // Many together are surer than the ink of a few.
        if alike.iter().map(|line| line.width() / line.height()).sum::<f32>() > 5.0 * LONG {
            return known;
        }
        alike.sort_by(|a, b| b.width().total_cmp(&a.width()));
        let turns = alike.iter().take(3).map(|line| {
            let at = laid(line, known + ((falls(line) - known) / 90.0).round() * 90.0);
            (line.width(), gathered(image, &at, (line.height() / line.width()).atan().to_degrees().clamp(1.0, 8.0)))
        });
        let (long, turn) = turns.fold((0.0, 0.0), |(long, sum), (width, turn)| (long + width, sum + width * turn));
        known + if long > 0.0 { turn / long } else { 0.0 }
    };
    let known: Vec<f32> = directions(lines).into_iter().map(|known| if known == 0.0 { 0.0 } else { measured(known) }).collect();
    let first = known.first().copied();
    let settle = |line: &RotatedRect| {
        let (w, h, own) = (line.width(), line.height(), falls(line));
        let quarter = ((own + 45.0) / 90.0).floor() * 90.0;
        let rest = own - quarter;
        // Its ends may be a quarter of its height off. A square has no direction.
        let sure = if w < 1.5 * h { 45.0 } else { (0.25 * h / w).atan().to_degrees().clamp(1.0, 8.0) };
        // Among level lines one that ends less than half its height lower than it starts is level, with letters of two sizes.
        let level = if first == Some(0.0) { (0.5 * h / w).atan().to_degrees().max(LEVEL) } else { sure.max(LEVEL) };
        let level = (rest.abs() <= level).then_some(0.0);
        let known = level.filter(|_| first == Some(0.0)).or_else(|| known.iter().copied().find(|k| off(rest, *k) <= sure)).or(level);
        let to = known.unwrap_or_else(|| rest + gathered(image, line, 8.0));
        // The nearest of the same direction a quarter turn on.
        let turned = to + ((own - to) / 90.0).round() * 90.0;
        let turned = if w < 1.5 * h && first.is_some_and(|k| k != 0.0) { to } else { turned };
        (turned.rem_euclid(360.0) != 0.0).then(|| laid(line, turned))
    };
    lines.iter().map(settle).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(degrees: f32, w: f32, h: f32) -> RotatedRect {
        laid(&RotatedRect::new(PointF::from_yx(300.0, 400.0), Vec2::from_yx(-1.0, 0.0), w, h), degrees)
    }

    fn white() -> OcrImage {
        OcrImage::new(900, 700, vec![255; 900 * 700 * 4]).unwrap()
    }

    #[test]
    fn a_box_and_its_text_lie_the_same_way() {
        for degrees in [0.0f32, 12.0, -35.0, 90.0, 180.0, -90.0] {
            let at = line(degrees, 200.0, 40.0);
            assert!((falls(&at) - degrees).rem_euclid(360.0).min((degrees - falls(&at)).rem_euclid(360.0)) < 1e-3, "{degrees}");
            let own = tilted(&at);
            assert!((own.centre()[0] - 400.0).abs() < 1e-3 && (own.centre()[1] - 300.0).abs() < 1e-3);
            let end = point(&at, 100.0, 20.0);
            let corner = own.corners()[2];
            assert!((f64::from(end.x) - corner[0]).abs() < 1e-2 && (f64::from(end.y) - corner[1]).abs() < 1e-2, "{degrees}: {end:?} {corner:?}");
        }
    }

    /// Short lines are off by more than long ones; they lie as those do. A level page stays as it was found.
    #[test]
    fn short_lines_lie_as_the_long_ones() {
        let all = |falls: &[(f32, f32)]| -> Vec<Option<f32>> {
            let lines: Vec<RotatedRect> = falls.iter().map(|(degrees, w)| line(*degrees, *w, 40.0)).collect();
            settled(&white(), &lines).iter().map(|at| at.as_ref().map(super::falls)).collect()
        };
        assert_eq!(all(&[(0.2, 900.0), (-0.3, 700.0), (3.0, 120.0), (-5.0, 80.0)]), [None; 4]);
        let slanted = all(&[(-34.9, 700.0), (-35.1, 700.0), (-33.0, 150.0), (0.1, 900.0), (55.5, 500.0)]);
        for (own, to) in slanted.iter().zip([Some(-35.0), Some(-35.0), Some(-35.0), None, Some(55.0)]) {
            assert!(own.is_some() == to.is_some() && own.zip(to).is_none_or(|(a, b)| (a - b).abs() < 0.2), "{slanted:?}");
        }
        assert_eq!(all(&[(90.4, 700.0), (89.8, 600.0), (93.0, 100.0)]), [Some(90.0); 3], "a page on its side");
        assert!(
            all(&[(2.0, 900.0), (2.1, 800.0), (0.0, 100.0)]).iter().all(|own| own.is_some_and(|own| (own - 2.05).abs() < 0.1)),
            "one scanned askew"
        );
        assert!(all(&[(15.0, 160.0)])[0].is_some_and(|own| (own - 15.0).abs() < 0.01), "one that is alone keeps its own");
    }

    /// The box around two letters fits their outline. Their rows say how they lie.
    #[test]
    fn a_few_letters_lie_as_their_strokes_do() {
        let mut page = crate::test_page::Page::new(900, 700);
        let at = page.set("EFH", [300.0, 450.0], -30.0, 200.0, [20, 20, 20], 1.0);
        let [x, y] = at.centre().map(|v| v as f32);
        for off in [-2.5f32, 0.0, 1.75] {
            let found = laid(&RotatedRect::new(PointF::from_yx(y, x), Vec2::from_yx(-1.0, 0.0), 420.0, 170.0), -30.0 + off);
            let own = settled(&page.image(), &[found])[0].as_ref().map(falls);
            assert!(own.is_some_and(|own| (own + 30.0).abs() < 0.3), "{off}: {own:?}");
        }
    }

    #[test]
    fn what_covers_a_box_is_told_along_its_slant() {
        let (level, across) = (line(0.0, 400.0, 40.0), line(-45.0, 400.0, 40.0));
        assert!(covered(&level, [across].iter()) < 0.2);
        assert!(covered(&level, [across, line(1.0, 300.0, 50.0)].iter()) > 0.7);
    }
}
