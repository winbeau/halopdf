//! The suite's own rules: which states a type must show, and the runs a drag drive makes.

use egui::{Ui, vec2};
use halopdf_behavior::Mixed;
use halopdf_ui::contract::{Props as _, Show as _};
use halopdf_ui::testing::story::{Story, StoryData, StoryOutput};
use halopdf_ui::testing::suite::{measure_pure_case, required_states, values_case};
use halopdf_ui::testing::{Drive, Grip, Probe, Registration, Required, trial};
use halopdf_ui::text::TextField;
use halopdf_ui::value_drag::PointPicker;

fn probe_of<T: 'static>() -> &'static Probe {
    let name = std::any::type_name::<T>();
    static REGISTRY: std::sync::OnceLock<halopdf_ui::testing::Registry> = std::sync::OnceLock::new();
    REGISTRY
        .get_or_init(|| halopdf_ui::testing::Registry::of(&[crate::register, halopdf_ui::testing::register]))
        .registrations()
        .iter()
        .filter_map(Registration::probe)
        .find(|probe| probe.type_name() == name)
        .expect("the type is registered")
}

#[trial]
fn a_field_that_carries_a_value_needs_an_invalid_story() {
    assert!(required_states(probe_of::<TextField<'static>>()).contains(&Required::Invalid));
}

fn point(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    PointPicker::new(data.bind("point", Mixed::each([50.0, 50.0])), 0.0..=100.0, 0.0..=100.0).label("Center").show(ui).into()
}

#[trial]
fn a_drag_in_two_axes_also_runs_cancelled_by_escape() {
    let grip = Grip::new(PointPicker::WELL).toward(vec2(-1.0, 1.0));
    let story = Story::new("two-axes", point).drive(Drive::Drag(grip));
    let runs = values_case(probe_of::<PointPicker<'static>>(), &story);
    assert_eq!(runs, Ok(vec!["drag", "drag with Escape"]));
}

fn counting_draws(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    *data.value("draws", 0u32) += 1;
    halopdf_ui::buttons::Button::new("Count").show(ui).into()
}

#[trial]
fn measure_pure_fails_a_story_that_counts_its_draws() {
    let probe = probe_of::<halopdf_ui::buttons::Button<'static>>();
    let failure = measure_pure_case(probe, &Story::new("draw-counter", counting_draws)).expect_err("counting draws is impure");
    assert!(failure.contains("draw-counter") && failure.contains("draws"), "{failure}");
}
