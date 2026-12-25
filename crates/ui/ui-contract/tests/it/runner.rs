//! The runner the trials of every test executable go through.

use halopdf_ui::testing::runner::{Arguments, Failed, Trial, run};
use halopdf_ui::testing::trial;

fn three() -> Vec<Trial> {
    vec![
        Trial::test("shapes::passes", || Ok(())),
        Trial::test("shapes::returns_an_error", || Err(Failed::from("no"))),
        Trial::test("panics", || panic!("on purpose, for the runner's own trial")),
        Trial::test("waits", || Err(Failed::from("only when asked for"))).with_ignored_flag(true),
    ]
}

/// Passed, failed, ignored and left out.
fn counts(args: &[&str]) -> [usize; 4] {
    let args = Arguments::parse(std::iter::once("it").chain(args.iter().copied()).map(str::to_owned)).unwrap();
    let done = run(&Arguments { quiet: true, ..args }, three());
    [done.num_passed, done.num_failed, done.num_ignored, done.num_filtered_out]
}

#[trial]
fn a_failing_or_panicking_trial_is_counted_as_failed() {
    assert_eq!(counts(&[]), [1, 2, 1, 0]);
    assert_eq!(counts(&["--test-threads=1"]), [1, 2, 1, 0]);
    assert_eq!(counts(&["--test-threads", "3"]), [1, 2, 1, 0]);
}

#[trial]
fn arguments_pick_trials_as_the_standard_runner_does() {
    assert_eq!(counts(&["shapes"]), [1, 1, 0, 2]);
    assert_eq!(counts(&["passes", "panics"]), [1, 1, 0, 2]);
    assert_eq!(counts(&["--exact", "passes"]), [0, 0, 0, 4]);
    assert_eq!(counts(&["--exact", "shapes::passes"]), [1, 0, 0, 3]);
    assert_eq!(counts(&["--skip", "panics", "--skip", "error"]), [1, 0, 1, 2]);
    assert_eq!(counts(&["--ignored"]), [0, 1, 0, 3]);
    assert_eq!(counts(&["--include-ignored"]), [1, 3, 0, 0]);
    assert_eq!(counts(&["--format", "terse", "--list"]), [0, 0, 0, 0]);
    assert!(Arguments::parse(["it".to_owned(), "--no-such-option".to_owned()]).is_err());
    assert!(Arguments::parse(["it".to_owned(), "--test-threads=many".to_owned()]).is_err());
}
