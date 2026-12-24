//! The guide layout calculation and the units the guide dialogs measure in.

use craft_behavior::Axis;
use craft_ui::canvas::Guide;
use craft_ui::patterns::form_dialogs::{GuideGroup, GuideLayoutError, GuideLayoutOptions, GuideLength, GuideRect, GuideTarget, GuideUnits};
use craft_ui::runtime::env::UnitKind;
use craft_ui::testing::trial;

const WIDTH: f64 = 1000.0;
const HEIGHT: f64 = 800.0;
/// Edges of 8 columns: both sides of each.
const EIGHT_COLUMN_EDGES: usize = 16;
/// The most columns the engine takes, one more than allowed.
const TOO_MANY_COLUMNS: u32 = 1000;
const TARGETS_OVER_LIMIT: usize = 8;

fn pixel_units() -> GuideUnits {
    GuideUnits::new(UnitKind::Pixels, WIDTH, HEIGHT, 72.0)
}

fn document() -> GuideRect {
    GuideRect::new(0.0, 0.0, WIDTH, HEIGHT)
}

fn just_margin(margin: [f64; 4]) -> GuideLayoutOptions {
    let mut options = GuideLayoutOptions::default();
    options.columns.enabled = false;
    options.margin = margin.map(GuideLength::pixels);
    options
}

fn made(options: &GuideLayoutOptions, targets: &[GuideRect], existing: &[Guide]) -> Result<Vec<Guide>, GuideLayoutError> {
    options.lines(targets, existing, &pixel_units(), 1, None)
}

fn positions(guides: &[Guide], along: Axis) -> Vec<f64> {
    guides.iter().filter(|guide| guide.along == along).map(|guide| guide.position).collect()
}

