//! Which way the lines of a page lie. The box of one line may be off by a pixel at each end, which turns a short one by degrees;
//! together the lines of a page tell their direction well.

use halopdf_geom::Tilted;
use rten_imageproc::{PointF, RotatedRect, Vec2};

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

/// Each of `lines` laid as those like it, and `None` in the place of a level one, which is right as it was found.
pub(crate) fn settled(lines: &[RotatedRect]) -> Vec<Option<RotatedRect>> {
    let known = directions(lines);
    let settle = |line: &RotatedRect| {
        let (w, h, own) = (line.width(), line.height(), falls(line));
        let quarter = ((own + 45.0) / 90.0).floor() * 90.0;
        let rest = own - quarter;
        // Its ends may be a quarter of its height off. A square has no direction.
        let sure = if w < 1.5 * h { 45.0 } else { (0.25 * h / w).atan().to_degrees().clamp(1.0, 8.0) };
        let to = known.iter().copied().find(|k| off(rest, *k) <= sure).or_else(|| (rest.abs() <= sure.max(LEVEL)).then_some(0.0)).unwrap_or(rest);
        // The nearest of the same direction a quarter turn on.
        let turned = to + ((own - to) / 90.0).round() * 90.0;
        let turned = if w < 1.5 * h && known.first().is_some_and(|k| *k != 0.0) { to } else { turned };
        (turned.rem_euclid(360.0) != 0.0).then(|| laid(line, turned))
    };
    lines.iter().map(settle).collect()
}
