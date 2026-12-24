//! Sample content for stories in every crate: photos for tiles and previews, and the brush tips and strokes a
//! brush preview shows, so a story shows what its component shows in an app without a document or an engine.
//!
//! - [`StoryPictures`]: a key's photo painted into a thumbnail, through the one thumbnail store
//!   ([`Thumbnails`]) and a [`FakeThumbSource`] whose pictures are opaque.
//! - [`sample_picture`]: the same photo as an image, for a component that takes pixels rather than a source.
//! - [`paint_tip`], [`paint_wave`] and [`stamped_stroke`]: brush tips, a stroke drawn as a wave and a stroke
//!   stamped with round dabs, as a brush engine renders them.
//! - [`paint_contour`]: a contour curve, as a contour preset shows.
//! - [`test_card`]: colour bars over a grey ramp, as a video frame whose fit and crop show.

use std::f32::consts::PI;

use craft_behavior::PixelSize;
use egui::{ColorImage, Context, Pos2, Rect, Shape, Stroke, pos2};

use crate::primitives::textures::{FakeThumbSource, Priority, ThumbFit, ThumbPaint, ThumbRequest, ThumbnailOptions, Thumbnails, fake_thumb_image};
use crate::primitives::{ContentPainterCx, StrokeWidth};

/// The photos of the stories in one context, keyed by a number: the same key shows the same picture everywhere.
#[derive(Clone)]
pub struct StoryPictures {
    thumbs: Thumbnails<u64>,
}

impl StoryPictures {
    /// The pictures stored in `ctx`.
    pub fn of(ctx: &Context) -> Self {
        Self { thumbs: Thumbnails::in_context(ctx, "craft_ui::testing::pictures", ThumbnailOptions::new()) }
    }

    /// A thumbnail painter that fills its rect with the photo of `key`, cropped to the rect's shape.
    pub fn thumb(&self, key: u64) -> impl FnOnce(&ContentPainterCx, Rect) + 'static {
        let thumbs = self.thumbs.clone();
        move |cx, rect| {
            let ctx = cx.painter.ctx().clone();
            let request = ThumbRequest::for_cell(rect.width().max(rect.height()), ctx.pixels_per_point());
            let state = thumbs.state(&ctx, &FakeThumbSource::<u64>::new().opaque(true), &key, &request, Priority::VISIBLE);
            thumbs.paint(cx, rect, &state, &ThumbPaint::default().fit(ThumbFit::Cover).checker(false));
        }
    }
}

/// The photo of `key` as an image `size` pixels wide and high: the picture [`StoryPictures::thumb`] paints.
pub fn sample_picture(key: u64, [width, height]: [u32; 2]) -> ColorImage {
    fake_thumb_image(&key, PixelSize::new(width, height))
}

/// Contour `n` across `rect` in the ink of the surface: a power curve for even `n`, a cosine wave for odd.
pub(in crate) fn paint_contour(cx: &ContentPainterCx, rect: Rect, n: u32) {
    let area = rect.shrink(rect.width() * 0.1);
    let power = 0.6 + (n % 5) as f32 * 0.35;
    let points: Vec<Pos2> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let y = if n.is_multiple_of(2) { t.powf(power) } else { 0.5 - 0.5 * (t * PI * (1.0 + (n % 3) as f32)).cos() };
            pos2(area.left() + t * area.width(), area.bottom() - y * area.height())
        })
        .collect();
    cx.painter.add(Shape::line(points, Stroke::new(cx.stroke_width(StrokeWidth::Thin), cx.ink())));
}
