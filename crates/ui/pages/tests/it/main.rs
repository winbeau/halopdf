//! The integration binary of halopdf-pages: every test is a registered trial.

pub(crate) mod access;
pub(crate) mod range;
pub(crate) mod sync_views;
pub(crate) mod text_select;
pub(crate) mod thumbnails;
pub(crate) mod views;

halopdf_ui::registry!();

fn main() {
    halopdf_ui::testing::run(
        module_path!(),
        env!("CARGO_PKG_NAME"),
        &halopdf_ui::testing::Registry::of(&[register, halopdf_pages::testing::register]),
    );
}
