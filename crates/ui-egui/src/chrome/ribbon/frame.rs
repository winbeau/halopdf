//! The size and angle of the selected picture or stamp, as fields of its tab.

use craft::menu::RibbonRow;
use craft::menu::ribbon::{SmallRows, small_rows};
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, MemoProps, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::runtime::env::UnitKind;
use craft::ui::text::NumberField;
use halopdf_content::Matrix;
use halopdf_engine::{Edit, ImageEdit, PageImage, StampShape};
use halopdf_render::PageInfo;

use super::airy_group;
use crate::units::Unit;

/// Points in an inch.
const INCH: f64 = 72.0;
/// The smallest and largest side a field takes, in points.
const SIDES: std::ops::RangeInclusive<f64> = 1.0..=14_400.0;

/// The size of something on a page and how it is turned, as its tab shows them. Hundredths, so that a tab runs again only when
/// what it shows changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(super) struct Frame {
    /// In points.
    width: i64,
    height: i64,
    /// Clockwise as displayed, from 0 to 360 degrees.
    turn: i64,
    inches: bool,
    /// A change of one side changes the other.
    linked: bool,
}

/// A change to a [`Frame`], in hundredths as it has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(super) enum FrameChange {
    Width(i64),
    Height(i64),
    Turn(i64),
    Link(bool),
}

fn hundredths(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

impl Frame {
    fn new(width: f64, height: f64, turn: f64, units: Unit, linked: bool) -> Self {
        let turn = hundredths(turn.rem_euclid(360.0)) % 36_000;
        Self { width: hundredths(width), height: hundredths(height), turn, inches: units == Unit::Inches, linked }
    }

    /// The frame of a picture on `page`.
    pub(super) fn of_picture(image: &PageImage, page: &PageInfo, units: Unit, linked: bool) -> Self {
        let (width, height, turn) = picture(image);
        let k = scale(page);
        Self::new(width * k, height * k, f64::from(page.rotation) - turn, units, linked)
    }

    /// The frame of a stamp on `page`.
    pub(super) fn of_stamp(shape: StampShape, page: &PageInfo, units: Unit, linked: bool) -> Self {
        let k = scale(page);
        Self::new(shape.width * k, shape.height * k, f64::from(page.rotation) - shape.turn, units, linked)
    }

    /// The sides in points and the turn in degrees after `change`; `None` for one that changes nothing or makes no sense.
    fn after(&self, change: FrameChange) -> Option<(f64, f64, f64)> {
        let (w, h, turn) = (self.width as f64 / 100.0, self.height as f64 / 100.0, self.turn as f64 / 100.0);
        let ratio = if w > 0.0 && h > 0.0 { w / h } else { return None };
        let out = match change {
            FrameChange::Width(v) => {
                let v = v as f64 / 100.0;
                (v, if self.linked { v / ratio } else { h }, turn)
            }
            FrameChange::Height(v) => {
                let v = v as f64 / 100.0;
                (if self.linked { v * ratio } else { w }, v, turn)
            }
            FrameChange::Turn(v) => (w, h, v as f64 / 100.0),
            FrameChange::Link(_) => return None,
        };
        let same = [out.0 - w, out.1 - h, out.2 - turn].iter().all(|d| d.abs() < 0.005);
        (!same && SIDES.contains(&out.0) && SIDES.contains(&out.1)).then_some(out)
    }

    /// What `change` makes of the picture `image`.
    pub(super) fn change_picture(&self, change: FrameChange, image: &PageImage, page: &PageInfo) -> Option<ImageEdit> {
        let (w, h, turn) = self.after(change)?;
        if let FrameChange::Turn(_) = change {
            return Some(ImageEdit::RotateBy(turn - self.turn as f64 / 100.0));
        }
        let (now_w, now_h, angle) = picture(image);
        let k = scale(page);
        let (sx, sy) = (w / k / now_w, h / k / now_h);
        let r = image.visible_rect.unwrap_or(image.rect);
        let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        let turned = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            // A quarter turn exactly, so that an upright picture stays one.
            let clean = |v: f64| if v.abs() < 1e-12 { 0.0 } else { v };
            Matrix([clean(cos), clean(sin), clean(-sin), clean(cos), 0.0, 0.0])
        };
        let sized = Matrix([1.0, 0.0, 0.0, 1.0, -cx, -cy])
            .then(&turned(-angle))
            .then(&Matrix([sx, 0.0, 0.0, sy, 0.0, 0.0]))
            .then(&turned(angle))
            .then(&Matrix([1.0, 0.0, 0.0, 1.0, cx, cy]));
        Some(ImageEdit::Transform(sized.0))
    }

    /// What `change` makes of the stamp at `index` on page `at`.
    pub(super) fn change_stamp(&self, change: FrameChange, (at, index): (usize, usize), page: &PageInfo) -> Option<Edit> {
        let (w, h, turn) = self.after(change)?;
        let k = scale(page);
        let shape = StampShape { width: w / k, height: h / k, turn: f64::from(page.rotation) - turn };
        Some(Edit::ShapeStamp { page: at, index, shape })
    }

    fn shown(&self, points: i64) -> f64 {
        let points = points as f64 / 100.0;
        if self.inches { points / INCH } else { points / INCH * 25.4 }
    }

    fn points(&self, shown: f64) -> i64 {
        hundredths(if self.inches { shown * INCH } else { shown / 25.4 * INCH })
    }
}

/// Points in a unit of the page's user space.
fn scale(page: &PageInfo) -> f64 {
    let across = if page.rotation % 180 == 0 { page.crop[2] - page.crop[0] } else { page.crop[3] - page.crop[1] };
    if across > 0.0 { f64::from(page.width) / f64::from(across) } else { 1.0 }
}

/// The sides of what shows of a picture, along its own axes, and the angle of its base line in user space, counterclockwise.
fn picture(image: &PageImage) -> (f64, f64, f64) {
    let [a, b, c, d, ..] = image.matrix;
    let angle = b.atan2(a).to_degrees();
    let quarters = (angle / 90.0).round();
    let r = crate::canvas::image_selectable_bounds(image);
    if (angle - quarters * 90.0).abs() < 0.01 {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        return if quarters as i64 % 2 == 0 { (w, h, angle) } else { (h, w, angle) };
    }
    if image.is_form {
        return (r[2] - r[0], r[3] - r[1], 0.0);
    }
    (a.hypot(b), c.hypot(d), angle)
}

/// The fields of `frame`; what the user changed.
pub(super) fn frame_group(row: &mut RibbonRow<'_>, key: &'static str, frame: &Frame, off: Option<&'static str>) -> Option<FrameChange> {
    let mut change = None;
    let (unit, step, places) = if frame.inches { (UnitKind::Inches, 0.1, 2) } else { (UnitKind::Millimetres, 1.0, 1) };
    airy_group(row, key, tl!("Size"), "fluent-square-multiple", |ui| {
        let mut side = |ui: &mut egui::Ui, label: &'static str, points: i64, of: fn(i64) -> FrameChange| {
            Text::new(label).show(ui);
            let most = frame.shown(hundredths(*SIDES.end()));
            let field = NumberField::new(label, Bind::given(Some(frame.shown(points)))).unit_kind(unit).range(0.0..=most).step(step).decimals(places);
            let edit = field.enabled(off.is_none()).show(ui).edit;
            if let Some(Some(v)) = edit.events.committed() {
                change = Some(of(frame.points(*v)));
            }
        };
        small_rows(ui, SmallRows::Two, |ui| {
            Row::new().gap(Gap::Tight).show(ui, |ui, _| side(ui, tl!("Height"), frame.height, FrameChange::Height));
            Row::new().gap(Gap::Tight).show(ui, |ui, _| side(ui, tl!("Width"), frame.width, FrameChange::Width));
        });
        small_rows(ui, SmallRows::Two, |ui| {
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                Text::new(tl!("Angle")).show(ui);
                let field = NumberField::new(tl!("Angle"), Bind::given(Some(frame.turn as f64 / 100.0)))
                    .unit_kind(UnitKind::Degrees)
                    .range(-360.0..=360.0)
                    .step(1.0)
                    .decimals(1);
                let edit = field.enabled(off.is_none()).show(ui).edit;
                if let Some(Some(v)) = edit.events.committed() {
                    change = Some(FrameChange::Turn(hundredths(*v)));
                }
            });
            let mut linked = frame.linked;
            if Checkbox::new(Bind::bound(&mut linked)).label(tl!("Keep proportions")).enabled(off.is_none()).show(ui).events.committed().is_some() {
                change = Some(FrameChange::Link(linked));
            }
        });
    });
    change
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linked_side_takes_the_other_along() {
        let frame = Frame::new(100.0, 50.0, -30.0, Unit::Millimetres, true);
        assert_eq!((frame.width, frame.height, frame.turn), (10_000, 5_000, 33_000));
        assert_eq!(frame.after(FrameChange::Width(20_000)), Some((200.0, 100.0, 330.0)));
        assert_eq!(frame.after(FrameChange::Height(2_500)), Some((50.0, 25.0, 330.0)));
        assert_eq!(frame.after(FrameChange::Turn(1_000)), Some((100.0, 50.0, 10.0)));
        let free = Frame { linked: false, ..frame };
        assert_eq!(free.after(FrameChange::Width(20_000)), Some((200.0, 50.0, 330.0)));
        assert_eq!((frame.after(FrameChange::Width(10_000)), frame.after(FrameChange::Width(0))), (None, None));
        assert_eq!(frame.points(frame.shown(10_000)), 10_000, "millimetres and back");
    }
}
