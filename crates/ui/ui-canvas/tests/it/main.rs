//! The integration binary of halopdf-ui-canvas: every test is a registered trial.

// The test files name the library as `halopdf_ui`, as the crates that use it do.
extern crate halopdf_ui_canvas as halopdf_ui;

pub(crate) mod canvas;
pub(crate) mod canvas_controls;
pub(crate) mod contract;
// full-window parts
// end of full-window parts

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_ui::testing::register, halopdf_ui_test_kit::testing::register]),
    );
}
