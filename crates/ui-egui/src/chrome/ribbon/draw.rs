//! The Draw tab: pens ready to use, shapes and measuring.

use craft::behavior::IconId;
use craft::menu::{RibbonGroup, RibbonRow};
use craft::ui::contract::{MemoProps, Outbox, Pad, PadEdges, Props as _, ShowContainer as _, Sizing};
use craft::ui::layout_components::Row;
use craft::ui::primitives::{ContentPainterCx, PaintShape};
use craft::ui::style::DataColor;
use egui::{CornerRadius, Rect, Shape, Stroke, pos2, vec2};

use super::items::{Item, choice, large, named, small};
use super::samples::{gallery, highlighter, on_card};
use super::{RibbonAction, RibbonState, airy_group};
use crate::HaloPdfApp;
use crate::comments::CommentTool;

/// A pen: a drawing tool in a colour and a thickness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, MemoProps)]
pub(super) struct Pen {
    /// A highlighter, which lets the page show through.
    marker: bool,
    /// In sRGB bytes.
    color: [u8; 3],
    /// In tenths of a point.
    width: u16,
}

const BLACK: [u8; 3] = [26, 26, 26];
const BLUE: [u8; 3] = [0, 120, 214];
const RED: [u8; 3] = [214, 40, 40];
const GREEN: [u8; 3] = [30, 138, 76];
const YELLOW: [u8; 3] = [255, 235, 59];
const LIME: [u8; 3] = [118, 214, 122];

impl Pen {
    const fn line(color: [u8; 3], width: u16) -> Self {
        Pen { marker: false, color, width }
    }

    const fn marker(color: [u8; 3]) -> Self {
        Pen { marker: true, color, width: 120 }
    }

    /// The gallery, most used first.
    fn all() -> [(Pen, &'static str); 8] {
        [
            (Pen::line(BLACK, 10), tl!("Black pen")),
            (Pen::line(BLUE, 10), tl!("Blue pen")),
            (Pen::line(RED, 10), tl!("Red pen")),
            (Pen::marker(YELLOW), tl!("Yellow highlighter")),
            (Pen::line(GREEN, 10), tl!("Green pen")),
            (Pen::line(BLACK, 30), tl!("Thick black pen")),
            (Pen::line(RED, 30), tl!("Thick red pen")),
            (Pen::marker(LIME), tl!("Green highlighter")),
        ]
    }

    fn tool(self) -> CommentTool {
        if self.marker { CommentTool::FreehandHighlight } else { CommentTool::Ink }
    }

    /// Takes the pen in hand.
    pub(super) fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        app.comment_prefs.set_color(self.tool(), self.color.map(|v| f64::from(v) / 255.0));
        app.comment_prefs.set_width(self.tool(), f64::from(self.width) / 10.0);
        app.run_command(ctx, self.tool().command());
    }

    /// The pen in hand.
    pub(super) fn in_hand(app: &HaloPdfApp) -> Option<Self> {
        Self::all().into_iter().map(|(pen, _)| pen).find(|pen| {
            let style = app.comment_prefs.style(pen.tool());
            app.quick_tool == crate::QuickTool::Comment(pen.tool())
                && style.color.map(|v| (v * 255.0).round() as u8) == pen.color
                && (style.width * 10.0).round() as u16 == pen.width
        })
    }

    /// A stroke of the pen: a wave, or a highlighter's broad band.
    fn paint(self, cx: &ContentPainterCx<'_>, rect: Rect) {
        let stroke = rect.shrink2(vec2(rect.width() * 0.16, 0.0));
        if self.marker {
            // The highlighter's own width would fill the sample.
            let band = Rect::from_center_size(stroke.center(), vec2(stroke.width(), rect.height() * 0.4));
            let band = PaintShape::Rect(band, CornerRadius::same(3));
            return cx.with_draw(|draw| draw.data_fill(&band, DataColor::new(highlighter(self.color))));
        }
        let (color, width, swing) = (on_card(cx, self.color), 1.2 + f32::from(self.width) / 13.0, rect.height() * 0.19);
        let (left, right, middle) = (stroke.left(), stroke.right(), stroke.center().y);
        let points: Vec<_> = (0..=32)
            .map(|step| {
                let along = step as f32 / 32.0;
                pos2(egui::lerp(left..=right, along), middle - swing * (along * std::f32::consts::TAU * 1.25).sin())
            })
            .collect();
        let ends: Vec<_> = [points.first(), points.last()].into_iter().flatten().map(|end| Shape::circle_filled(*end, width / 2.0, color)).collect();
        cx.data_shapes(ends.into_iter().chain([Shape::line(points, Stroke::new(width, color))]));
    }
}

pub(super) fn draw_tab(row: &mut RibbonRow<'_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    let pens = RibbonGroup::new("draw.pens", tl!("Pens"), IconId::new("fluent-ink-stroke-24").into()).first_to_shrink();
    row.group(pens, |ui| {
        ui.add_space(6.0);
        Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).sizing(Sizing::FillHeight).show(ui, |ui, _| {
            if let Some(pen) = gallery(ui, tl!("Pens"), &Pen::all(), state.pen, Pen::paint) {
                actions.send(RibbonAction::TakePen(pen));
            }
        });
        ui.add_space(6.0);
    });

    let tool = |command: &'static str, label, icons| Item::tool(command, state.comment_tool == Some(command), label, icons);
    airy_group(row, "draw.eraser", tl!("Eraser"), "fluent-eraser-24", |ui| {
        large(ui, &[tool("comment.eraser", tl!("Eraser"), ("fluent-eraser", "fluent-eraser-24")).full(tl!("Erase drawings"))]);
    });

    airy_group(row, "draw.shapes", tl!("Shapes"), "fluent-shapes-24", |ui| {
        large(
            ui,
            &[
                tool("comment.line", tl!("Line"), ("fluent-line", "fluent-line-24")),
                tool("comment.arrow", tl!("Arrow"), ("fluent-arrow-up-right", "fluent-arrow-up-right-24")),
                tool("comment.square", tl!("Rectangle"), ("fluent-rectangle-landscape", "fluent-rectangle-landscape-24")),
                tool("comment.circle", tl!("Oval"), ("fluent-oval", "fluent-oval-24")),
            ],
        );
        small(
            ui,
            &[
                tool("comment.polygon", tl!("Polygon"), ("fluent-pentagon", "fluent-pentagon")),
                tool("comment.polyline", tl!("Connected lines"), ("fluent-data-line", "fluent-data-line")),
                tool("comment.cloud", tl!("Cloud"), ("fluent-cloud", "fluent-cloud")),
            ],
        );
    });

    airy_group(row, "draw.measure", tl!("Measure"), "fluent-ruler-24", |ui| {
        let more = vec![named("measure.perimeter", tl!("Perimeter")), named("measure.area", tl!("Area"))];
        large(ui, &[Item::split("measure.distance", more, tl!("Distance"), ("fluent-ruler", "fluent-ruler-24")).full(tl!("Measure distance"))]);
        small(
            ui,
            &[
                Item::run("measure.scale", tl!("Drawing scale"), ("fluent-scale-fit", "fluent-scale-fit")),
                Item::menu(
                    ["measure.snap", "measure.info", "measure.export"].map(choice).into(),
                    tl!("Options"),
                    ("fluent-options", "fluent-options"),
                )
                .full(tl!("Measuring options"))
                .about(tl!("Snaps to the drawing, shows the results or exports them.")),
            ],
        );
    });
}
