//! Stories of `ColorPopover`.

use super::ColorPopover;
use crate::ui::PickedColor;
use egui::Ui;
use halopdf_theme::Srgba;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::ShowContainer as _;
use halopdf_ui::contract::{Bind, Show as _};
use halopdf_ui::layout_components::Stack;
use halopdf_ui::testing::{Drive, StoryData, StoryOutput, story};

fn picked() -> PickedColor {
    PickedColor { color: Srgba::rgb(0.2, 0.5, 0.8), model: None }
}

#[story(ColorPopover<'static>, covers = [Default], drive = Drive::Never)]
fn closed(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    StoryOutput::from(ColorPopover::new("Fill colour", data.bind("color", picked())).show(ui))
}

#[story(ColorPopover<'static>, covers = [], drive = Drive::Never)]
fn open(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let (color, color_at) = data.value_at("color", picked());
    let shown = Stack::new().show(ui, |ui, _| {
        let opener = Button::new("Stop").show(ui);
        ColorPopover::new("Stop colour", color_at.bind(&mut *color)).anchor(&opener, Bind::given(true)).show(ui)
    });
    match shown.inner {
        Some(output) => StoryOutput::from(output),
        None => StoryOutput::from(shown.output),
    }
}
