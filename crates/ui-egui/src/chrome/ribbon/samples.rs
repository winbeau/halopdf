//! A gallery of samples: four to a row on the ribbon, each showing what it stands for, and all of them with their names
//! under More. The samples stand on the gallery's own surface, light or dark, so each paints in colours that read there
//! ([`on_card`]).

use egui::{Color32, Rect, Ui};
use halopdf_menu::ribbon::{Gallery, GalleryFace, GalleryItem, GalleryMore};
use halopdf_theme::{Rgba, contrast_ratio};
use halopdf_ui::contract::Show as _;
use halopdf_ui::list::{ThumbAspect, ThumbSize};
use halopdf_ui::primitives::ContentPainterCx;

/// How much a sample's colour stands out from the card it is on at the least.
const LEAST_CONTRAST: f64 = 3.0;

/// `color` as a line or a word of it reads on the gallery's surface: as it is where it stands out, else a grey as the
/// text's own ink (a black pen is white on a dark card, as automatic colour is in Word) and any other as far towards
/// that ink as it takes.
pub(super) fn on_card(cx: &ContentPainterCx<'_>, color: [u8; 3]) -> Color32 {
    let style = cx.style_cx();
    let colors = &style.tokens.color;
    let (card, ink) = (colors.surface.raised, colors.text.normal);
    let grey = color.iter().max().zip(color.iter().min()).is_some_and(|(most, least)| most - least < 24);
    let mix = |share: f32| {
        let towards = |from: u8, to: u8| egui::lerp(f32::from(from)..=f32::from(to), share).round() as u8;
        Rgba([towards(color[0], ink.0[0]), towards(color[1], ink.0[1]), towards(color[2], ink.0[2]), 255])
    };
    let steps = (0..=10).step_by(if grey { 10 } else { 1 });
    let read = steps.map(|step| mix(step as f32 / 10.0)).find(|color| contrast_ratio(*color, card) >= LEAST_CONTRAST).unwrap_or(ink);
    let [r, g, b, _] = read.0;
    Color32::from_rgb(r, g, b)
}

/// `color` as a highlighter leaves it: lighter than the ink in the pen.
pub(super) fn highlighter(color: [u8; 3]) -> Color32 {
    let [r, g, b] = color.map(|part| egui::lerp(f32::from(part)..=255.0, 0.3).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// The gallery `label` of `all`, each with its name and painted by `paint`; the one picked. `current` is marked.
pub(super) fn gallery<T: Copy + Eq + std::hash::Hash + Send + Sync + 'static>(
    ui: &mut Ui,
    label: &'static str,
    all: &[(T, &'static str)],
    current: Option<T>,
    paint: impl Fn(T, &ContentPainterCx<'_>, Rect) + Copy,
) -> Option<T> {
    let paints: Vec<_> = all.iter().map(|(sample, _)| move |cx: &ContentPainterCx<'_>, rect: Rect| paint(*sample, cx, rect)).collect();
    let items: Vec<GalleryItem<'_, T>> = all
        .iter()
        .zip(&paints)
        .map(|((sample, name), paint)| GalleryItem { key: *sample, label: (*name).into(), face: GalleryFace::Paint(paint) })
        .collect();
    let gallery = Gallery::new(label, &items, current.as_ref()).tiles(4, 2).more(GalleryMore::Named(4)).framed();
    gallery.aspect(ThumbAspect::new(3, 2)).thumb(ThumbSize::Medium).show(ui).picked
}
