#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The integration binary of halopdf-text's interface: every test is a registered trial.

pub(crate) mod editor;
#[cfg(feature = "find")]
pub(crate) mod find_bar;
#[cfg(feature = "find")]
pub(crate) mod find_matches;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_text::testing::register]),
    );
}
