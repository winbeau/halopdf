//! A gallery of samples: four to a row on the ribbon, each showing what it stands for, and all of them with their names
//! under More.

use craft::behavior::{DisplayOrder, ItemSource, Selection, SelectionChange};
use craft::menu::ribbon::{Gallery, GalleryFace, GalleryItem, GalleryMore};
use craft::ui::contract::{Bind, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, Sizing};
use craft::ui::list::{ThumbAspect, ThumbSize};
use craft::ui::primitives::ContentPainterCx;
use craft::ui::tile_grid::{CaptionPlace, GridZoom, Tile, TileGrid};
use egui::{Rect, Ui};

/// The size of the samples in the drop-down that holds all of the gallery: about those of the ribbon, with room for
/// their names.
const MORE_ZOOM: f64 = 0.42;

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
        let grid = TileGrid::<usize>::new(label).natural_height(true).zoom(GridZoom::Fixed(MORE_ZOOM)).card_columns(4).sizing(Sizing::Content);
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
