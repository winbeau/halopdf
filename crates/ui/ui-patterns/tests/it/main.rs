//! The integration binary of halopdf-ui-patterns: every test is a registered trial.

// The test files name the library as `halopdf_ui`, as the crates that use it do.
extern crate halopdf_ui_patterns as halopdf_ui;

pub(crate) mod blend_keys;
pub(crate) mod docking;
pub(crate) mod form_dialogs;

// Panels family.
pub(crate) mod panels;

pub(crate) mod preferences;
pub(crate) mod presets;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_ui::testing::register, halopdf_ui_test_kit::testing::register]),
    );
}
