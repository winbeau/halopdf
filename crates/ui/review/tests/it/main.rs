//! The integration binary of halopdf-review: every test is a registered trial.

pub(crate) mod annotate;
pub(crate) mod comments;
pub(crate) mod note_popup;
pub(crate) mod signature;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_review::testing::register]),
    );
}
