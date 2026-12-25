//! The integration binary of halopdf-font-manager: every test is a registered trial.

pub(crate) mod picker;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_font_manager::testing::register]),
    );
}
