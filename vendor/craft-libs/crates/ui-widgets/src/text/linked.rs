//! `LinkedFields`: number fields joined by a link toggle that keeps their values in proportion (width and height) or
//! equal (four sides).

use crate::buttons::ToggleButton;
use crate::contract::Bind;
use crate::runtime::env::Label;
use craft_behavior::IconId;
use egui::{Rect, Vec2, pos2};

/// What the link keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkMode {
    /// A value typed into one field scales the others by the same factor: width and height.
    #[default]
    Ratio,
    /// A value typed into one field is copied to the others: four sides, X and Y offsets.
    Equal,
}

/// How the fields and the link are placed in the room offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkedLayout {
    /// The fields in one row, the link after the first.
    #[default]
    Row,
    /// The fields stacked, the link beside them, centred on their height.
    Column,
    /// Two columns of fields (the first half, the second half) with the link between them, centred on their height.
    Columns,
}

/// The chain toggle as a `ToggleButton` face: an unlinked chain while off, a linked chain while on, named by `label`
/// (`LinkMode::label`). `LinkedFields` shows it between its fields; a transform bar or form that keeps its own fields
/// shows the same toggle beside them and applies `follow_ratio` or `follow_equal` to its edits.
pub fn link_toggle<'a>(label: impl Into<Label>, linked: Bind<'a, bool>) -> ToggleButton<'a> {
    ToggleButton::new(label, linked).icon(IconId::new("unlink")).on_icon(IconId::new("link")).icon_only()
}

/// The rects of the `n` fields and of the link in a room of `size`, in logical coordinates from its start edge and top.
fn arrange(layout: LinkedLayout, n: usize, size: Vec2, gap: f32) -> (Vec<Rect>, Rect) {
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(x, y), Vec2::new(w, h));
    let count = n.max(1) as f32;
    match layout {
        LinkedLayout::Row => {
            let side = size.y;
            let width = ((size.x - side - count * gap) / count).max(0.0);
            let mut cells = Vec::with_capacity(n);
            let mut link = rect(0.0, 0.0, side, side);
            let mut x = 0.0;
            for i in 0..n {
                cells.push(rect(x, 0.0, width, size.y));
                x += width + gap;
                if i == 0 {
                    link = rect(x, 0.0, side, size.y);
                    x += side + gap;
                }
            }
            (cells, link)
        }
        LinkedLayout::Column => {
            let height = ((size.y - (count - 1.0) * gap) / count).max(0.0);
            let width = (size.x - gap - height).max(0.0);
            let cells = (0..n).map(|i| rect(0.0, i as f32 * (height + gap), width, height)).collect();
            (cells, rect(width + gap, (size.y - height) / 2.0, height, height))
        }
        LinkedLayout::Columns => {
            let first = n.div_ceil(2);
            let rows = first.max(1) as f32;
            let height = ((size.y - (rows - 1.0) * gap) / rows).max(0.0);
            let width = ((size.x - 2.0 * gap - height) / 2.0).max(0.0);
            let second = width + gap + height + gap;
            let cells = (0..n)
                .map(|i| {
                    if i < first {
                        rect(0.0, i as f32 * (height + gap), width, height)
                    } else {
                        rect(second, (i - first) as f32 * (height + gap), width, height)
                    }
                })
                .collect();
            (cells, rect(width + gap, (size.y - height) / 2.0, height, height))
        }
    }
}
