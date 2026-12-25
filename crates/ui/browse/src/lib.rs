//! Folders and volumes for the file chooser that stands in for a missing native panel ([`places`]): the roots of a folder
//! tree and lazy, cached folder listings.
//!
//! Every listing runs as a job on the host's queue; nothing here spawns a thread.
#![warn(missing_docs)]

pub mod places;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
