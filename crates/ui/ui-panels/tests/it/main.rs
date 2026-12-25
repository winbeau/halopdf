//! The integration binary of halopdf-ui-panels: every test is a registered trial.

// The test files name the library as `halopdf_ui`, as the crates that use it do.
extern crate halopdf_ui_panels as halopdf_ui;

pub(crate) mod access;
pub(crate) mod body;
pub(crate) mod dialogs;
pub(crate) mod dock_group;
// outer edit
pub(crate) mod edit;
// end of outer edit
pub(crate) mod focus;
pub(crate) mod internals;
pub(crate) mod list;
pub(crate) mod popup_surface;

pub(crate) mod rails;
pub(crate) mod sections;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register, halopdf_ui::testing::register]));
}
