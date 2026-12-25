//! The integration binary of halopdf-ui: every test is a registered trial.

pub(crate) mod api_map;
pub(crate) mod canvas;
pub(crate) mod components_index;

pub(crate) mod shell;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_ui::testing::register_library]),
    );
}
