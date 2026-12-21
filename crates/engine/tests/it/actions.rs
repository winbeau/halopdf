//! An action step that fails fails its file; one that finds nothing to do does not.
//! (`actions::run_on` is what the application's Actions run through.)

use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_engine::actions::{Action, Step, run_on};

fn pdf() -> Arc<Vec<u8>> {
    Session::new().create_from_text("Original", "Original text").unwrap()
}

fn one_step(step: Step) -> Action {
    Action { name: "Custom".into(), description: String::new(), steps: vec![step], builtin: false }
}

/// No font can draw the character (Ethiopic: neither the standard fonts nor the bundled Latin and
/// Thai faces have it, and no CJK face stands in for it), so the watermark step fails and no file
/// is produced. (The tool's test used a Chinese character, which a build with a CJK face draws.)
#[test]
fn failing_watermark_step_fails_the_file_and_publishes_nothing() {
    let r = run_on(&one_step(Step::AddWatermark("\u{1200}".into())), "one.pdf", pdf(), true, |_, _| {});
    let why = r.expect_err("a failed step must fail its file");
    assert!(why.starts_with(Step::AddWatermark(String::new()).label()), "the failing step is named: {why}");
}

/// A comment step on a document with no comments has nothing to do, which is not a failure.
#[test]
fn nothing_to_do_step_still_succeeds() {
    let done = run_on(&one_step(Step::FlattenComments), "one.pdf", pdf(), true, |_, _| {}).expect("a step with nothing to do is not a failure");
    assert_eq!(done.name, "one.pdf");
    assert_eq!(done.log.len(), 1, "{:?}", done.log);
    assert!(done.bytes.starts_with(b"%PDF"));
}

/// A removal step with nothing to remove keeps its note and succeeds; the log says so.
#[test]
fn removal_step_with_nothing_to_remove_still_succeeds() {
    let done = run_on(&one_step(Step::RemoveHiddenInformation), "one.pdf", pdf(), true, |_, _| {}).expect("nothing to remove is not a failure");
    assert_eq!(done.log.len(), 1, "{:?}", done.log);
    assert!(done.log[0].starts_with(Step::RemoveHiddenInformation.label()), "{:?}", done.log);
    assert!(done.bytes.starts_with(b"%PDF"));
}
