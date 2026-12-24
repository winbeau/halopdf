//! The fixture, the suite runner and the story helpers.
//!
//! `Fixture` shows a closure or a story over [`Frames`]; `suite` runs the shared cases over every registered type.
//!
//! The registration half of the kit: `#[trial]` functions list themselves in `TRIALS`, and [`run`],
//! every test executable's runner, collects them. The fixture half drives frames ([`Frames`]) and reaches the runtime's
//! crate-private services the trials check.

pub(in crate) mod access;
pub(in crate) mod bypass;
pub(in crate) mod contract;
pub(in crate) mod dump;
pub(in crate) mod face_runs;
pub(in crate) mod fixture;
pub(in crate) mod focus;
pub(in crate) mod frames;
#[cfg(feature = "suite")]
pub(crate) mod host_key_trials;
#[cfg(feature = "suite")]
pub(crate) mod icon_trials;
#[cfg(feature = "suite")]
pub mod index;
pub(in crate) mod input;
#[cfg(feature = "suite")]
pub(crate) mod key_trials;
pub(in crate) mod layout;
pub(in crate) mod memory;
pub(in crate) mod pictures;
pub(in crate) mod pointer;
#[cfg(feature = "suite")]
mod registry;
pub(in crate) mod relations;
#[cfg(feature = "suite")]
pub(crate) mod replay_trials;
pub(in crate) mod sensing;
#[cfg(all(feature = "snapshot", not(target_arch = "wasm32")))]
pub(in crate) mod snapshot;
mod stage;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(in crate) mod story;
pub(in crate) mod style;
#[cfg(feature = "suite")]
pub mod suite;
pub(in crate) mod surface;
pub(in crate) mod text;
pub(in crate) mod wheel;
pub(in crate) mod windows;

 /*G114*/
pub(in crate) use crate::contract::PatternKind; /*G114*/
pub(in crate) use crate::contract::PatternProbe; /*G114*/
pub(in crate) use crate::contract::Probe; /*G114*/
pub(in crate) use crate::contract::Registration; /*G114*/
 /*G115*/
pub(in crate) use crate::runtime::audit::set as audit_replays; /*G115*/
pub(in crate) use crate::runtime::measure::MemoRun; /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
pub(in crate) use crate::runtime::measure::last_frame_memo_runs; /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
pub(in crate) use crate::runtime::measure::last_pass_runs; /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
 /*G116*/
pub(in crate) use crate::runtime::measure::run as measuring_run; /*G116*/
pub(in crate) use crate::runtime::measure::take_effects; /*G116*/
 /*G116*/
pub(in crate) use craft_ui_macros::story; /*G117*/
pub(in crate) use craft_ui_macros::trial; /*G117*/
pub(in crate) use fixture::Fixture; /*G118*/
 /*G118*/
pub(in crate) use fixture::Room; /*G118*/
pub(in crate) use fixture::Target; /*G118*/
pub(in crate) use frames::Frames;
#[cfg(feature = "suite")]
pub use registry::{Registered, Registry};
 /*G119*/
pub(in crate) use stage::room_height; /*G119*/
pub(in crate) use stage::stage; /*G119*/
 /*G119*/
 /*G119*/
 /*G120*/
#[doc(hidden)]
pub(in crate) use story::Drive; /*G120*/
#[doc(hidden)]
pub(in crate) use story::EditKind; /*G120*/
#[doc(hidden)]
pub(in crate) use story::Grip; /*G120*/
#[doc(hidden)]
pub(in crate) use story::Required; /*G120*/
#[doc(hidden)]
pub(in crate) use story::Story; /*G120*/
#[doc(hidden)]
pub(in crate) use story::StoryData; /*G120*/
#[doc(hidden)]
pub use story::StoryOutput; /*G120*/
#[doc(hidden)]
pub(in crate) use story::StoryRegistration; /*G120*/
 /*G120*/
 /*G120*/
 /*G120*/
 /*G120*/
pub(in crate) use windows::install_spec;

/// One registered trial.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub(in crate) struct Trial {
    /// The module path of the function, crate name first.
    pub(in crate) module: &'static str,
    /// The function's name.
    pub(in crate) name: &'static str,
    /// The trial; it fails by panicking.
    pub(in crate) run: fn(),
    /// Whether it runs only when asked for (`--ignored`): a fixture that another trial starts as a subprocess.
    pub(in crate) ignored: bool,
}

impl Trial {
    /// A registration, as `#[trial]` writes it.
    pub(in crate) const fn new(module: &'static str, name: &'static str, run: fn()) -> Trial {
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
