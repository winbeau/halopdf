//! Where the text of a page is on screen, whichever way it runs. A paragraph, its caret, its selection and its handles are laid
//! out in screen coordinates of the paragraph's own, in which it is level, and go to the screen from there. Those of text that
//! is level on screen are the screen's, so nothing about it is any other than if there were no slanted text.

use egui::{Pos2, Rect, Shape, Vec2, pos2, vec2};
use halopdf_behavior::CanvasView;
use halopdf_behavior::hit::HitShape;
use halopdf_behavior::kurbo::BezPath;
use halopdf_engine::{TextBlock, TextLine, TextTurn, Tilted};
use halopdf_render::{DocInfo, PageInfo};

use super::{EDGE_REACH, ROOM, doc_rect, rect_path};
use crate::canvas::PageXform;

/// How text runs on screen: the coordinates of its own are the screen's turned about `about`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slant {
    about: Pos2,
    /// The way the text runs, one long.
    along: Vec2,
}

impl Default for Slant {
    /// That of level text, whose coordinates are the screen's.
    fn default() -> Self {
        Slant { about: Pos2::ZERO, along: vec2(1.0, 0.0) }
    }
}

impl Slant {
    fn is_level(self) -> bool {
        self.along == vec2(1.0, 0.0)
    }

    /// The way from the text's top to its bottom.
    fn down(self) -> Vec2 {
        vec2(-self.along.y, self.along.x)
    }

    /// How far it is turned clockwise from level text, in radians.
    pub(crate) fn angle(self) -> f32 {
        self.along.y.atan2(self.along.x)
    }

    /// Where a point given in its own coordinates is on screen.
    pub(crate) fn to_screen(self, own: Pos2) -> Pos2 {
        if self.is_level() { own } else { self.about + self.turned(own - self.about) }
    }

    /// Its own coordinates of a point on screen.
    pub(crate) fn own(self, at: Pos2) -> Pos2 {
        if self.is_level() { at } else { self.about + self.own_way(at - self.about) }
    }

    /// The way on screen that `own` is in its own coordinates.
    pub(crate) fn turned(self, own: Vec2) -> Vec2 {
        if self.is_level() { own } else { self.along * own.x + self.down() * own.y }
    }

    /// The way in its own coordinates that `by` is on screen.
    fn own_way(self, by: Vec2) -> Vec2 {
        if self.is_level() { by } else { vec2(by.dot(self.along), by.dot(self.down())) }
    }

    /// Whether text of `other` runs the same way, or nearly.
    fn runs_with(self, other: Slant) -> bool {
        self.along.dot(other.along) > 0.9998
    }

    /// `shape`, laid out from the start of the text in its own coordinates, as it is on screen from there.
    pub(super) fn shape(self, shape: Shape) -> Shape {
        if self.is_level() {
            return shape;
        }
        let turned = |p: Pos2| self.turned(p.to_vec2()).to_pos2();
        match shape {
            Shape::LineSegment { points, stroke } => Shape::LineSegment { points: points.map(turned), stroke },
            Shape::Text(mut text) => {
                text.pos = turned(text.pos);
                text.angle += self.angle();
                Shape::Text(text)
            }
            other => other,
        }
    }
}

/// A box on screen along the text in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextFrame {
    /// It in the coordinates of `slant`.
    pub(crate) rect: Rect,
    pub(crate) slant: Slant,
}

impl TextFrame {
    pub(crate) fn level(rect: Rect) -> Self {
        TextFrame { rect, slant: Slant::default() }
    }

    /// Whether its text is level on screen.
    pub(super) fn is_level(self) -> bool {
        self.slant.is_level()
    }

    /// The box `at`, on screen.
    fn of(at: &Tilted) -> Self {
        let pos = |[x, y]: [f64; 2]| pos2(x as f32, y as f32);
        let slant = Slant { about: pos(at.origin), along: vec2(at.along[0] as f32, at.along[1] as f32) };
        TextFrame { rect: Rect::from_min_size(slant.about, vec2(at.size[0] as f32, at.size[1] as f32)), slant }
    }

    /// Another box of the same text.
    pub(crate) fn with(self, rect: Rect) -> Self {
        TextFrame { rect, ..self }
    }

    pub(super) fn expand(self, by: f32) -> Self {
        self.with(self.rect.expand(by))
    }

    /// It without `by` at each side.
    pub(super) fn shrink(self, by: f32) -> Self {
        self.with(self.rect.shrink(by.min(0.5 * self.rect.width()).min(0.5 * self.rect.height())))
    }

    /// It moved `by` on screen.
    pub(crate) fn moved(self, by: Vec2) -> Self {
        self.with(self.rect.translate(self.slant.own_way(by)))
    }

    pub(crate) fn contains(self, at: Pos2) -> bool {
        self.rect.contains(self.slant.own(at))
    }

    /// Its corners from the start of the text's top, on round the end of the top.
    pub(crate) fn corners(self) -> [Pos2; 4] {
        [self.rect.left_top(), self.rect.right_top(), self.rect.right_bottom(), self.rect.left_bottom()].map(|p| self.slant.to_screen(p))
    }

    /// The upright box round it.
    pub(crate) fn bounds(self) -> Rect {
        if self.slant.is_level() { self.rect } else { Rect::from_points(&self.corners()) }
    }

    /// The least box round it that runs as `slant` does, in the coordinates of that.
    pub(super) fn within(self, slant: Slant) -> Rect {
        if self.slant == slant { self.rect } else { Rect::from_points(&self.corners().map(|p| slant.own(p))) }
    }

    /// How far text that starts where it does can go on until the edge of the page at `page`.
    pub(super) fn room_in(self, page: Rect) -> f32 {
        if self.slant.is_level() {
            return page.right() - self.rect.left();
        }
        let (from, way) = (self.slant.to_screen(self.rect.left_center()), self.slant.along);
        let until = |from: f32, way: f32, least: f32, most: f32| match way {
            way if way > 1e-6 => (most - from) / way,
            way if way < -1e-6 => (least - from) / way,
            _ => f32::INFINITY,
        };
        until(from.x, way.x, page.left(), page.right()).min(until(from.y, way.y, page.top(), page.bottom())).max(0.0)
    }

    /// Whether `other` is a box of text that runs the same way.
    pub(super) fn runs_with(self, other: TextFrame) -> bool {
        self.slant.runs_with(other.slant)
    }

    /// Whether any of it is in the upright box `area`.
    pub(crate) fn meets(self, area: Rect) -> bool {
        let apart = |a: Rect, b: Rect| !a.intersects(b);
        // Two boxes are apart when they are along a side of one of them.
        !apart(self.bounds(), area) && !apart(self.rect, TextFrame::level(area).within(self.slant))
    }

    /// What of it can be hit on the page at `page`; `None` for one beside it.
    pub(crate) fn shape(self, page: Rect) -> Option<HitShape> {
        if self.slant.is_level() {
            let rect = self.rect.intersect(page);
            return rect.is_positive().then_some(HitShape::Rect(rect));
        }
        polygon(&self.corners(), page)
    }

    /// The corners of `points`, which are in its own coordinates, as a shape to hit on the page at `page`.
    pub(super) fn points(self, points: &[Pos2], page: Rect) -> Option<HitShape> {
        let points: Vec<Pos2> = points.iter().map(|p| self.slant.to_screen(*p)).collect();
        if self.slant.is_level() { Some(HitShape::Polygon(points)) } else { polygon(&points, page) }
    }

    /// Its outline in document units.
    pub(crate) fn path(self, view: &CanvasView) -> BezPath {
        if self.slant.is_level() {
            return rect_path(doc_rect(view, self.rect));
        }
        let mut path = BezPath::new();
        for (i, corner) in self.corners().into_iter().enumerate() {
            let at = view.to_doc(corner);
            if i == 0 { path.move_to(at) } else { path.line_to(at) }
        }
        path.close_path();
        path
    }

    /// Whether its text runs neither level nor turned by quarters.
    pub(super) fn is_along_a_slant(self) -> bool {
        self.way() == 2
    }

    /// Whether `other` is text that runs another way: level, turned, or along a slant.
    pub(super) fn runs_otherwise(self, other: TextFrame) -> bool {
        self.way() != other.way()
    }

    /// Whether its text is level, or as askew as a scanned page may be.
    fn is_level_text(self) -> bool {
        self.way() == 0
    }

    /// Which way it runs, for a press where several texts lie over each other: level text comes first, then text that is turned
    /// a quarter or upside down, and text along a slant, as watermarks run, last.
    fn way(self) -> u8 {
        /// The sine of the most degrees that a page may be scanned askew.
        const ASKEW: f32 = 0.17;
        let Vec2 { x, y } = self.slant.along;
        match (x > 0.0, x.abs().min(y.abs()) < ASKEW) {
            (true, true) if y.abs() < ASKEW => 0,
            (_, true) => 1,
            _ => 2,
        }
    }
}

/// `points` as a shape to hit, without what of it is beside the page at `page`.
fn polygon(points: &[Pos2], page: Rect) -> Option<HitShape> {
    let inside: [fn(Pos2, Rect) -> f32; 4] = [|p, r| p.x - r.min.x, |p, r| r.max.x - p.x, |p, r| p.y - r.min.y, |p, r| r.max.y - p.y];
    let mut points = points.to_vec();
    for inside in inside {
        let whole = std::mem::take(&mut points);
        for (from, to) in whole.iter().cycle().skip(whole.len().saturating_sub(1)).zip(&whole) {
            let (a, b) = (inside(*from, page), inside(*to, page));
            if (a >= 0.0) != (b >= 0.0) {
                points.push(*from + (*to - *from) * (a / (a - b)));
            }
            if b >= 0.0 {
                points.push(*to);
            }
        }
    }
    (points.len() > 2).then_some(HitShape::Polygon(points))
}

/// The paragraphs of a page, their boxes on screen, and the words and runs they are made of.
pub(crate) type PageText<'a> = (&'a [TextBlock], &'a [TextFrame], &'a [TextLine]);

/// Which paragraph of `page` a press at `at` is for: one with a row there before one that only has the space between two rows, or
/// beside a short one, in which a watermark can be seen. Then level text before what runs another way, and of the others the one
/// whose row is the nearest, a small one before a large one. Just past the end of a level row, where the room of its last full
/// stop is, a press is the row's before it is a watermark's.
pub(crate) fn text_at(xf: &PageXform, info: &DocInfo, page: usize, (blocks, frames, lines): PageText<'_>, at: Pos2) -> Option<usize> {
    let over = blocks.iter().zip(frames).enumerate().filter(|(_, (_, frame))| frame.contains(at));
    // The row that `at` is level with. The space between two words of it belongs to it.
    let row = |block: &TextBlock, frame: &TextFrame| {
        let own = frame.slant.own(at);
        let boxes = block.lines.iter().filter_map(|i| lines.get(*i)).map(|line| xf.line_frame(info, page, line).within(frame.slant));
        boxes.filter(|line| line.y_range().contains(own.y)).reduce(Rect::union)
    };
    let within = |block: &TextBlock, frame: &TextFrame, room: fn(Rect) -> f32| {
        row(block, frame).is_some_and(|row| row.x_range().expand(room(row)).contains(frame.slant.own(at).x))
    };
    let in_row = |block: &TextBlock, frame: &TextFrame| within(block, frame, |_| ROOM);
    // How far the middle of the nearest row is, where rows are as high as one another.
    let away = |block: &TextBlock, frame: &TextFrame| {
        let high = frame.rect.height() / block.rows.len().max(1) as f32;
        let down = (frame.slant.own(at).y - frame.rect.top()) / high.max(1e-3);
        (down.rem_euclid(1.0) - 0.5).abs() * high + 0.5 * high
    };
    let first = |(i, (block, frame)): (usize, (&TextBlock, &TextFrame))| ((!in_row(block, frame), frame.way()), away(block, frame), i);
    // Of two that are as near, the one drawn last.
    let best = over.map(first).min_by(|(a, near_a, i), (b, near_b, j)| a.cmp(b).then(near_a.total_cmp(near_b)).then(j.cmp(i)));
    let best = best.map(|(.., i)| i)?;
    let beside = |(block, frame): (&TextBlock, &TextFrame)| frame.is_level_text() && within(block, frame, |row| (row.height() / 3.0).min(EDGE_REACH));
    let watermark = frames.get(best).is_some_and(|frame| frame.is_along_a_slant());
    watermark.then(|| blocks.iter().zip(frames).position(beside)).flatten().or(Some(best))
}

impl PageXform {
    /// Where a point of the page's view space is on screen, no more rounded than the page's place there.
    fn view_to_screen(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (u, v) = (x / f64::from(self.pw), y / f64::from(self.ph));
        let (a, b) = match self.rot {
            90 => (1.0 - v, u),
            180 => (1.0 - u, 1.0 - v),
            270 => (v, 1.0 - u),
            _ => (u, v),
        };
        let [left, top, wide, high] = [self.rect.left(), self.rect.top(), self.rect.width(), self.rect.height()].map(f64::from);
        [left + a * wide, top + b * high]
    }

    /// Where the box `at` of `page`'s user space, which is `upright` where its text runs level on screen, is there.
    fn text_frame(&self, info: &DocInfo, page: usize, at: &Tilted, upright: [f64; 4]) -> TextFrame {
        let Some(shown) = info.pages.get(page) else { return TextFrame::level(Rect::NOTHING) };
        let at = at.mapped(|[x, y]| self.view_to_screen(shown.user_to_view_f64(x, y)));
        if at.is_level() { TextFrame::level(self.user_rect_f64(info, page, upright)) } else { TextFrame::of(&at) }
    }

    /// Where the word or run `line` of `page` is.
    fn line_frame(&self, info: &DocInfo, page: usize, line: &TextLine) -> TextFrame {
        self.text_frame(info, page, &line.tilted(), line.rect)
    }

    /// Where paragraph `block` of `page` is.
    pub(crate) fn block_frame(&self, info: &DocInfo, page: usize, block: &TextBlock) -> TextFrame {
        self.text_frame(info, page, &block.frame, block.rect)
    }

    /// Where `rect` of `page` as it is turned by `turn` is.
    pub(super) fn turned_frame(&self, info: &DocInfo, page: usize, turn: TextTurn, rect: [f64; 4]) -> TextFrame {
        let at = turn.placed(rect);
        self.text_frame(info, page, &at, if turn.is_none() { rect } else { at.bounds() })
    }

    /// Where the box `rect` (left, top, right, bottom) in the coordinates of `frame`, a box in the page's view space, is.
    pub(super) fn view_frame(&self, frame: &Tilted, rect: [f32; 4]) -> TextFrame {
        let part = frame.part(rect.map(f64::from));
        let at = part.mapped(|p| self.view_to_screen(p));
        if !at.is_level() {
            return TextFrame::of(&at);
        }
        // Text that is level in the view space has the coordinates of that.
        TextFrame::level(self.view_rect(if *frame == Tilted::default() { rect } else { part.bounds().map(|v| v as f32) }))
    }
}

/// Where a point on screen is in the user space of `page`.
pub(super) fn user_at(xf: &PageXform, page: &PageInfo, at: Pos2) -> [f64; 2] {
    let (x, y) = xf.screen_to_view(at);
    page.view_to_user(x, y).map(f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(degrees: f32, rect: Rect) -> TextFrame {
        let angle = degrees.to_radians();
        TextFrame { rect, slant: Slant { about: rect.min, along: vec2(angle.cos(), angle.sin()) } }
    }

    #[test]
    fn a_boxs_own_coordinates_go_to_the_screen_and_back() {
        let rect = Rect::from_min_size(pos2(200.0, 100.0), vec2(80.0, 20.0));
        for degrees in [0.0, 2.0, 15.0, -35.0, 90.0, 180.0] {
            let b = frame(degrees, rect);
            for p in [rect.min, rect.center(), rect.max, pos2(3.0, 700.0)] {
                assert!(b.slant.own(b.slant.to_screen(p)).distance(p) < 1e-2, "{degrees}: {p:?}");
            }
            assert!(b.contains(b.slant.to_screen(rect.center())) && !b.contains(b.slant.to_screen(pos2(240.0, 121.0))), "{degrees}");
            let moved = b.moved(vec2(7.0, -4.0));
            assert!(moved.corners()[2].distance(b.corners()[2] + vec2(7.0, -4.0)) < 1e-3, "{degrees}: it moves as the pointer does");
        }
    }

    #[test]
    fn what_can_be_hit_ends_at_the_page() {
        let page = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
        let over = frame(45.0, Rect::from_min_size(pos2(80.0, 60.0), vec2(80.0, 10.0)));
        let shape = over.shape(page).unwrap();
        assert!(shape.hit(pos2(85.0, 72.0)) && page.expand(0.01).contains_rect(shape.bounds()), "{shape:?}");
        assert!(over.moved(vec2(100.0, 0.0)).shape(page).is_none());
    }
}
