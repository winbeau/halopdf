//! Stories of `ColorStrip`: a hue strip and a web-safe one.

use super::ColorStrip;
use crate::AreaMode;
use egui::Ui;
use halopdf_theme::{ColorModel, HsbModel, Srgba};
use halopdf_ui::contract::{Props as _, Show as _, Validity};
use halopdf_ui::runtime::env::Message;
use halopdf_ui::testing::{Drive, StoryData, StoryOutput, story};

#[story(ColorStrip<'static>, covers = [Default], drive = Drive::Step)]
fn color_strip(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let (values, values_at) = data.value_at("values", HsbModel.from_srgb(Srgba::rgb(0.2, 0.5, 0.8)));
    ColorStrip::new("Hue", AreaMode::Hue, values_at.bind(values)).show(ui).into()
}

#[story(ColorStrip<'static>, covers = [], drive = Drive::Never)]
fn color_strip_web_safe(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let (values, values_at) = data.value_at("values", HsbModel.from_srgb(Srgba::rgb(0.2, 0.6, 0.8)));
    ColorStrip::new("Hue", AreaMode::Hue, values_at.bind(values)).quantize(6).show(ui).into()
}

#[story(ColorStrip<'static>, covers = [Invalid], drive = Drive::Never)]
fn color_strip_invalid(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let refuse_dim =
        |values: &halopdf_theme::ModelValues| if values.values[2] < 50.0 { Validity::Refuse(Message::new("Too dim")) } else { Validity::Ok };
    let (values, values_at) = data.value_at("values", HsbModel.from_srgb(Srgba::rgb(0.1, 0.2, 0.3)));
    ColorStrip::new("Hue", AreaMode::Hue, values_at.bind(values).check(refuse_dim)).show(ui).into()
}

#[story(ColorStrip<'static>, covers = [], drive = Drive::Never)]
fn color_strip_disabled(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let (values, values_at) = data.value_at("values", HsbModel.from_srgb(Srgba::rgb(0.2, 0.5, 0.8)));
    ColorStrip::new("Hue", AreaMode::Hue, values_at.bind(values)).enabled(false).show(ui).into()
}
