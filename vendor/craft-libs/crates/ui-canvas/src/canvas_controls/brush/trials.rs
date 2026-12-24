//! Trials of the stroke trail's texture keys.
#![allow(clippy::panic, clippy::expect_used, reason = "trials assert by panicking")]

use crate::testing::trial;

/// Two owners each count from one: their masks have the same serial and revision, and the trials they show at once
/// still upload a texture each.
#[trial]
fn two_owners_masks_with_one_serial_show_two_textures() {
    let (mut first, mut second) = (stamped(&mut Serials::default()), stamped(&mut Serials::default()));
    let mut frames = Frames::new();
    let mut ui = |ui: &mut Ui| {
        for (name, mask) in [("Trail A", &mut first), ("Trail B", &mut second)] {
            crate::testing::memory::scoped_by(ui, name, |ui| {
                on_canvas_view(
                    ui,
                    |room, scale| story_view(room, scale, Point::new(100.0, 100.0), 1.0),
                    None,
                    |ui, rect, _| StrokeTrail::new(name, mask).show_at(ui, rect),
                );
            });
        }
    };
    frames.idle(3, &mut ui);
    let shapes = frames.frame_shapes(&mut ui);
    let mut textures: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Mesh(mesh) => Some(mesh.texture_id),
            _ => None,
        })
        .collect();
    textures.sort_by_key(|id| format!("{id:?}"));
    textures.dedup();
    assert_eq!(textures.len(), 2, "two trials with one serial each show their own texture: {textures:?}");
}
