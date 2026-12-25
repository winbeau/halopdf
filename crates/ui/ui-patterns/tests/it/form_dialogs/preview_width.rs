//! A picture in a dialog sized from its content needs no width of its own: the dialog does not follow the window,
//! and the picture spans the width a wider sibling sets.

use egui::{Rect, Vec2, vec2};
use halopdf_ui::contract::{Show as _, ShowContainer as _};
use halopdf_ui::dialog::Dialog;
use halopdf_ui::display::Text;
use halopdf_ui::layout_components::Stack;
use halopdf_ui::patterns::form_dialogs::{PreviewPane, PreviewState, PreviewView};
use halopdf_ui::testing::snapshot::layer_rects;
use halopdf_ui::testing::{Fixture, trial};

/// The dialog's rect and the preview's, in a window of `room`; `wide` puts a field wider than the preview's least
/// width above it.
fn shown(room: Vec2, wide: bool) -> (Rect, Rect) {
    let mut fixture = Fixture::new(move |ui| {
        Dialog::new("Preview").show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| {
                if wide {
                    Text::new("A caption that sets the column wider than a preview needs").show(ui);
                }
                PreviewPane::state("Preview", PreviewState::Pending(None), &PreviewView::fitting()).show(ui);
            });
        });
    });
    fixture.room(room);
    fixture.settle();
    let layers = layer_rects(fixture.ctx());
    assert_eq!(layers.len(), 1, "one dialog layer");
    (layers[0], fixture.by_label("Preview").expect("the preview").rect)
}

#[trial]
fn a_preview_in_a_dialog_sized_from_its_content_sets_no_width() {
    let (small, large) = (vec2(800.0, 600.0), vec2(1600.0, 1000.0));
    let (dialog, preview) = shown(small, false);
    assert_eq!(dialog.width(), shown(large, false).0.width(), "the dialog's width does not follow the window's");
    assert!(dialog.width() < small.x * 0.8 - 1.0, "the dialog is narrower than its share of the window: {dialog:?}");
    let (wide_dialog, wide_preview) = shown(small, true);
    assert!(wide_preview.width() > preview.width() + 1.0, "the preview spans the wider column: {wide_preview:?} vs {preview:?}");
    assert_eq!(wide_dialog.width(), shown(large, true).0.width());
}

/// A width given to a document thumbnail is that pane's alone, larger or smaller than the usual one, and a short window
/// bounds it.
#[trial]
fn a_document_thumbnail_override_is_scoped_and_window_bounded() {
    fn pane(room: Vec2, width: Option<f32>) -> Rect {
        let mut fixture = Fixture::new(move |ui| {
            let mut pane = PreviewPane::state("Page preview", PreviewState::Pending(None), &PreviewView::fixed()).thumbnail(true);
            if let Some(width) = width {
                pane = pane.thumbnail_width(width);
            }
            pane.show(ui);
        });
        fixture.room(room).settle();
        fixture.by_label("Page preview").expect("the preview").rect
    }
    let normal = vec2(1000.0, 800.0);
    let original = pane(normal, None);
    for (width, larger) in [(240.0, true), (142.5, false)] {
        let given = pane(normal, Some(width));
        assert!((given.width() - width).abs() < 1.0, "the pane takes the width it is given: {given:?}");
        assert_eq!(given.width() > original.width(), larger, "the usual width is {original:?}");
        assert!((given.height() / given.width() - 4.0 / 3.0).abs() < 0.01, "in a page's proportion: {given:?}");
    }
    assert_eq!(pane(normal, None), original, "the other panes keep theirs");
    let low = pane(vec2(1000.0, 480.0), None);
    assert!(low.width() < original.width() - 1.0 && low.height() < 480.0 * 0.6, "a low window bounds the thumbnail: {low:?}");
}
