//! The colour area: a key reaches another colour.

use egui::{Key, Modifiers, Ui};
use halopdf_color_ui::AreaMode;
use halopdf_color_ui::ui::ColorArea;
use halopdf_theme::{ColorModel, HsbModel, ModelValues, Srgba};
use halopdf_ui::contract::Show as _;
use halopdf_ui::testing::{Fixture, Story, StoryData, StoryOutput, trial};

fn web_safe_area(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let (values, values_at) = data.value_at("values", HsbModel.from_srgb(Srgba::rgb(0.4, 0.6, 0.8)));
    ColorArea::new("Saturation and brightness", AreaMode::Hue, values_at.bind(values)).quantize(6).show(ui).into()
}

/// A key on a quantising area steps by the channel's step and goes on until the colour is a different one, so each
/// press reports a new web-safe colour.
#[trial]
fn each_key_on_a_web_safe_area_reaches_another_colour() {
    let mut fixture = Fixture::story(&Story::new("web safe", web_safe_area));
    fixture.settle();
    let color = |fixture: &Fixture| HsbModel.to_srgb(&fixture.data().value("values", ModelValues::new("hsb", &[])).values);
    fixture.key(Key::Tab, Modifiers::NONE);
    fixture.idle(2);
    for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowDown, Key::ArrowDown] {
        let before = color(&fixture);
        fixture.key(key, Modifiers::NONE);
        fixture.idle(2);
        assert_ne!(color(&fixture), before, "{key:?} reaches another colour");
    }
}
