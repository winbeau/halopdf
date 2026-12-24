//! The fixture, the suite runner and the story helpers.
//!
//! `Fixture` shows a closure or a story over [`Frames`]; `suite` runs the shared cases over every registered type.
//!
//! The registration half of the kit: `#[trial]` functions list themselves in `TRIALS`, and [`run`],
//! every test executable's runner, collects them. The fixture half drives frames ([`Frames`]) and reaches the runtime's
//! crate-private services the trials check.

pub mod access;
pub mod bypass;
pub mod contract;
pub(in crate) mod dump;
pub(in crate) mod face_runs;
pub(in crate) mod fixture;
pub mod focus;
pub mod frames;
#[cfg(feature = "suite")]
pub(crate) mod host_key_trials;
#[cfg(feature = "suite")]
pub(crate) mod icon_trials;
#[cfg(feature = "suite")]
pub mod index;
pub mod input;
#[cfg(feature = "suite")]
pub(crate) mod key_trials;
pub mod layout;
pub mod memory;
pub mod pictures;
pub mod pointer;
#[cfg(feature = "suite")]
mod registry;
pub mod relations;
#[cfg(feature = "suite")]
pub(crate) mod replay_trials;
pub mod sensing;
#[cfg(all(feature = "snapshot", not(target_arch = "wasm32")))]
pub mod snapshot;
mod stage;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub mod story;
pub mod style;
#[cfg(feature = "suite")]
pub mod suite;
pub(in crate) mod surface;
pub mod text;
pub mod wheel;
pub mod windows;

pub(in crate) use crate::contract::Exemption; /*G114*/
pub(in crate) use crate::contract::PatternKind; /*G114*/
pub(in crate) use crate::contract::PatternProbe; /*G114*/
pub use crate::contract::Probe; /*G114*/
pub use crate::contract::Registration; /*G114*/
#[cfg(feature = "testing")]
pub use crate::fonts::document::set_budget as document_face_budget;
pub use crate::runtime::audit::in_run as in_audit_run; /*G115*/
pub use crate::runtime::audit::set as audit_replays; /*G115*/
#[cfg(feature = "testing")]
pub use crate::runtime::layout_memory::forget_kept as forget_measurements;
#[cfg(feature = "testing")]
pub use crate::runtime::layout_memory::kept_leaves as kept_measurement_leaves;
pub use crate::runtime::measure::MemoRun; /*G116*/
pub use crate::runtime::measure::active as is_measuring; /*G116*/
pub use crate::runtime::measure::body_runs as measuring_runs; /*G116*/
pub use crate::runtime::measure::contributions as measured_contributions; /*G116*/
pub use crate::runtime::measure::last_frame_derived_builds; /*G116*/
pub use crate::runtime::measure::last_frame_memo_runs; /*G116*/
pub use crate::runtime::measure::last_pass_access_builds; /*G116*/
pub use crate::runtime::measure::last_pass_body_runs as last_pass_measuring_runs; /*G116*/
pub use crate::runtime::measure::last_pass_derived_builds; /*G116*/
pub(in crate) use crate::runtime::measure::last_pass_measure_asks; /*G116*/
pub use crate::runtime::measure::last_pass_memo_key_bytes; /*G116*/
pub use crate::runtime::measure::last_pass_memo_runs; /*G116*/
pub use crate::runtime::measure::last_pass_runs; /*G116*/
pub use crate::runtime::measure::last_pass_text_layouts; /*G116*/
pub use crate::runtime::measure::last_pass_tip_texts; /*G116*/
pub use crate::runtime::measure::least_runs as shrink_least_runs; /*G116*/
pub use crate::runtime::measure::row_builds; /*G116*/
pub use crate::runtime::measure::row_measures; /*G116*/
pub use crate::runtime::measure::run as measuring_run; /*G116*/
pub use crate::runtime::measure::take_effects; /*G116*/
pub use crate::runtime::measure::widest_runs; /*G116*/
pub use craft_ui_macros::story; /*G117*/
pub use craft_ui_macros::trial; /*G117*/
pub use fixture::Fixture; /*G118*/
pub(in crate) use fixture::Impure; /*G118*/
pub use fixture::Room; /*G118*/
pub use fixture::Target; /*G118*/
pub use frames::Frames;
#[cfg(feature = "suite")]
pub use registry::{Registered, Registry};
pub(in crate) use stage::least_stage_width; /*G119*/
pub(in crate) use stage::room_height; /*G119*/
pub use stage::stage; /*G119*/
pub(in crate) use stage::stage_fitting; /*G119*/
pub(in crate) use stage::stage_width; /*G119*/
#[doc(hidden)]
pub(in crate) use story::CollectionKind; /*G120*/
#[doc(hidden)]
pub use story::Drive; /*G120*/
#[doc(hidden)]
pub use story::EditKind; /*G120*/
#[doc(hidden)]
pub use story::Grip; /*G120*/
#[doc(hidden)]
pub use story::Required; /*G120*/
#[doc(hidden)]
pub use story::Story; /*G120*/
#[doc(hidden)]
pub use story::StoryData; /*G120*/
#[doc(hidden)]
pub use story::StoryOutput; /*G120*/
#[doc(hidden)]
pub use story::StoryRegistration; /*G120*/
#[doc(hidden)]
pub(in crate) use story::StorySnapshot; /*G120*/
#[doc(hidden)]
pub use story::ValueAt; /*G120*/
#[doc(hidden)]
pub use story::show_as_only_item; /*G120*/
#[doc(hidden)]
pub use story::show_as_only_item_across; /*G120*/
pub use windows::install_spec;

/// One registered trial.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Trial {
    /// The module path of the function, crate name first.
    pub(in crate) module: &'static str,
    /// The function's name.
    pub name: &'static str,
    /// The trial; it fails by panicking.
    pub(in crate) run: fn(),
    /// Whether it runs only when asked for (`--ignored`): a fixture that another trial starts as a subprocess.
    pub(in crate) ignored: bool,
}

impl Trial {
    /// A registration, as `#[trial]` writes it.
    pub const fn new(module: &'static str, name: &'static str, run: fn()) -> Trial {
        Trial { module, name, run, ignored: false }
    }

    /// The registration of an `#[ignore]`d trial, as `#[trial]` writes it.
    pub(in crate) const fn ignored(module: &'static str, name: &'static str, run: fn()) -> Trial {
        Trial { module, name, run, ignored: true }
    }

    /// The name filters match: the module path below the crate, then the function.
    pub(in crate) fn full_name(&self) -> String {
        match self.module.split_once("::") {
            Some((_, below)) => format!("{below}::{}", self.name),
            None => self.name.to_owned(),
        }
    }
}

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
