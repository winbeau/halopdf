//! The fixture, the suite runner and the story helpers.
//!
//! `Fixture` shows a closure or a story over [`Frames`]; `suite` runs the shared cases over every registered type.
//!
//! The registration half of the kit: `#[trial]` functions list themselves in `TRIALS`, and [`run`],
//! every test executable's runner, collects them. The fixture half drives frames ([`Frames`]) and reaches the runtime's
//! crate-private services the trials check.

pub mod access;
pub mod contract;
pub mod fixture;
pub mod frames;
#[cfg(feature = "suite")]
pub(crate) mod host_key_trials;
#[cfg(feature = "suite")]
pub(crate) mod icon_trials;
#[cfg(feature = "suite")]
pub mod index;
#[cfg(feature = "suite")]
pub(crate) mod key_trials;
pub mod layout;
pub mod pointer;
#[cfg(feature = "suite")]
mod registry;
#[cfg(feature = "suite")]
pub(crate) mod replay_trials;
#[cfg(all(feature = "snapshot", not(target_arch = "wasm32")))]
pub mod snapshot;
mod stage;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub mod story;
pub mod style;
#[cfg(feature = "suite")]
pub mod suite;
pub mod windows;

pub use crate::runtime::audit::set as audit_replays;
pub use crate::runtime::measure::{MemoRun, last_frame_memo_runs, last_pass_runs};
pub use craft_ui_macros::trial;
pub use fixture::{Fixture, Target};
pub use frames::Frames;
#[cfg(feature = "suite")]
pub use registry::{Registered, Registry};
pub use stage::stage;
#[doc(hidden)]
pub use story::{Story, StoryOutput};
pub use windows::install_spec;

/// Runs a test executable and exits: the `#[trial]`s declared in the crate whose root module is `crate_root` or in
/// `package`'s library crate, and the suite's trials over `registered`. Every test executable's `main` calls it, with
/// its own `module_path!()`.
#[cfg(feature = "suite")]
pub fn run(crate_root: &str, package: &'static str, registry: &Registry) -> ! {
    if !registry.install_story_sets() {
        eprintln!("the selected story commands are invalid");
        std::process::exit(1);
    }
    let library = package.replace('-', "_");
    let own = |module: &str| {
        [crate_root, library.as_str()].into_iter().any(|root| module.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with("::")))
    };
    let mut tests: Vec<libtest_mimic::Trial> = registry
        .trials()
        .iter()
        .filter(|trial| own(trial.module))
        .map(|trial| {
            let run = trial.run;
            let story_sets = registry.story_selection();
            libtest_mimic::Trial::test(trial.full_name(), move || {
                crate::runtime::commands::with_story_sets(&story_sets, || {
                    run();
                    Ok(())
                })
            })
            .with_ignored_flag(trial.ignored)
        })
        .collect();
    tests.extend(suite::trials(package, registry));
    // A trial that re-runs its executable as a stand-in for another program passes that program's arguments after
    // `--`; they are the stand-in's, not the runner's.
    let args = libtest_mimic::Arguments::from_iter(std::env::args().take_while(|arg| arg != "--"));
    libtest_mimic::run(&args, tests).exit()
}

#[cfg(feature = "suite")]
craft_ui_macros::registry!();
