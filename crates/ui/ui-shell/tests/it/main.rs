//! The integration binary of halopdf-ui-shell: every test is a registered trial.

// The test files name the library as `halopdf_ui`, as the crates that use it do.
extern crate halopdf_ui_shell as halopdf_ui;

pub(crate) mod body;
pub(crate) mod commands;
pub(crate) mod contract;
pub(crate) mod dialog;
pub(crate) mod measure;
pub(crate) mod notices;

pub(crate) mod shell;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_ui::testing::register, halopdf_ui_test_kit::testing::register]),
    );
}
