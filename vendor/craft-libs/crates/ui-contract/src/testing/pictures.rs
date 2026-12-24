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

use craft_behavior::PixelSize;
use egui::{ColorImage, Context, Rect};

use crate::primitives::ContentPainterCx;
use crate::primitives::textures::{FakeThumbSource, Priority, ThumbFit, ThumbPaint, ThumbRequest, ThumbnailOptions, Thumbnails, fake_thumb_image};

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
