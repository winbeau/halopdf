//! Stories of `FontSample`.

use egui::Ui;
use halopdf_ui::contract::Show as _;
use halopdf_ui::testing::{Drive, StoryData, StoryOutput, story};

use super::{FontSample, SampleFace};
use crate::panel::faces::Owner;
use crate::panel::fixtures::story_catalog;

/// A sentence with every letter.
const PANGRAM: &str = "The quick brown fox jumps over the lazy dog";

/// The sample size of the stories: the panel's default sample size in points.
const POINTS: f32 = 24.0;

#[story(FontSample<'static>, covers = [Default], drive = Drive::Never)]
fn ready(ui: &mut Ui, _: &mut StoryData) -> StoryOutput {
    let catalog = story_catalog();
    let faces = catalog.styles("Hack");
    let face = match faces.first() {
        Some(face) => SampleFace::Face { catalog: &catalog, owner: Owner::Installed, face },
        None => SampleFace::Missing,
    };
    FontSample::new("Hack: sample", PANGRAM, face, POINTS).show(ui).into()
}

#[story(FontSample<'static>, covers = [], drive = Drive::Never)]
fn unavailable(ui: &mut Ui, _: &mut StoryData) -> StoryOutput {
    FontSample::new("Hack: sample", PANGRAM, SampleFace::Missing, POINTS).show(ui).into()
}
