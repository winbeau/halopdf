//! A gallery of samples: four to a row on the ribbon, each showing what it stands for, and all of them with their names
//! under More. The samples stand on the gallery's own surface, light or dark, so each paints in colours that read there
//! ([`on_card`]).

use craft::behavior::{DisplayOrder, ItemSource, Selection, SelectionChange};
use craft::menu::ribbon::{Gallery, GalleryFace, GalleryItem, GalleryMore};
use craft::theme::{Rgba, contrast_ratio};
use craft::ui::contract::{Bind, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, Sizing};
use craft::ui::list::{ThumbAspect, ThumbSize};
use craft::ui::primitives::ContentPainterCx;
use craft::ui::tile_grid::{CaptionPlace, Tile, TileGrid};
use egui::{Color32, Rect, Ui};

/// The width of a sample's place under More over its height, which is the ribbon's: room for its name.
const MORE_ASPECT: f32 = 2.6;

/// How much a sample's colour stands out from the card it is on at the least.
const LEAST_CONTRAST: f64 = 2.6;

/// `color` as a line or a word of it reads on the gallery's surface: as it is, or as far towards the text's ink as it
/// takes. A black pen is white on a dark card, as automatic colour is in Word.
pub(super) fn on_card(cx: &ContentPainterCx<'_>, color: [u8; 3]) -> Color32 {
    let style = cx.style_cx();
    let colors = &style.tokens.color;
    let (card, ink) = (colors.surface.raised, colors.text.normal);
    let mix = |share: f32| {
        let towards = |from: u8, to: u8| egui::lerp(f32::from(from)..=f32::from(to), share).round() as u8;
        Rgba([towards(color[0], ink.0[0]), towards(color[1], ink.0[1]), towards(color[2], ink.0[2]), 255])
    };
    let read = (0..=10).map(|step| mix(step as f32 / 10.0)).find(|color| contrast_ratio(*color, card) >= LEAST_CONTRAST).unwrap_or(ink);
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
    let shape = ThumbAspect::new(3, 2);
    let mut from_more = None;
    let mut more = |ui: &mut Ui| {
        let marked: Selection<usize> = all.iter().position(|(sample, _)| Some(*sample) == current).map(Selection::single).unwrap_or_default();
        let grid = TileGrid::<usize>::new(label).natural_height(true).thumb_size(ThumbSize::Medium).aspect(MORE_ASPECT);
        let grid = grid.card_columns(4).sizing(Sizing::Content);
        let grid = grid.caption(CaptionPlace::Below).select(SelectMode::Single).selection(Bind::given(marked));
        let out = grid.show_items(ui, &Samples(all.len()), &mut |at, _| match all.get(*at) {
            Some(&(sample, name)) => Tile::new(name).thumb(shape, move |cx, rect| paint(sample, cx, rect)),
            None => Tile::new(""),
        });
        for event in out.response.events {
            let at = match event {
                CollectionEvent::Activate(at) => Some(at),
                CollectionEvent::Selection(SelectionChange::Set(at)) => at.last().copied(),
                _ => None,
            };
            if let Some((sample, _)) = at.and_then(|at| all.get(at)) {
                from_more = Some(*sample);
                craft::ui::runtime::overlay::close_popups(ui.ctx());
            }
        }
    };
    let gallery = Gallery::new(label, &items, current.as_ref()).tiles(4, 2).more(GalleryMore::Body(&mut more));
    let picked = gallery.framed().aspect(shape).thumb(ThumbSize::Medium).show(ui).picked;
    picked.or(from_more)
}

/// The samples by their place.
struct Samples(usize);

impl DisplayOrder<usize> for Samples {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Samples {}
