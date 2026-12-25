//! Stories of `Inspector`.

use super::Inspector;
use crate::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use crate::primitives::IconSpec;
use crate::sections::Section;
use crate::testing::{Drive, StoryData, StoryOutput, story};
use crate::value_drag::Slider;
use egui::Ui;
use halopdf_behavior::IconId;

const TITLES: [&str; 3] = ["Transform", "Appearance", "Effects"];

#[story(Inspector<'static>, covers = [], drive = Drive::Never)]
fn inspector(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let layer = *data.choice("target", true, &[("Layer", true), ("Document", false)]);
    let inspector = if layer {
        Inspector::new("Properties").target("layer-1").header("Layer 1").icon(IconSpec::svg(IconId::new("settings"))).kind("Pixel layer")
    } else {
        Inspector::new("Properties").target("document").header("Document")
    };
    inspector
        .show(ui, |ui, _| {
            for title in TITLES {
                let open = data.bind(title, true);
                Section::new(title).open(open).show(ui, |ui, _| {
                    Slider::new(Bind::given(30.0), 0.0..=100.0).label("Opacity").show(ui);
                });
            }
        })
        .into()
}

#[story(Inspector<'static>, covers = [], drive = Drive::Never)]
fn inspector_empty(ui: &mut Ui, _: &mut StoryData) -> StoryOutput {
    Inspector::new("Properties").show(ui, |_, _| {}).into()
}
