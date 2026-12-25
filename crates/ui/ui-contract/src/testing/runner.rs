//! Runs the trials of a test executable by name, on several threads, and reports them as Rust's own test runner does: `cargo test`,
//! its filters and what reads its output work the same for them.

use std::collections::VecDeque;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Why a trial failed.
#[derive(Debug)]
pub struct Failed(String);

impl<M: std::fmt::Display> From<M> for Failed {
    fn from(message: M) -> Self {
        Failed(message.to_string())
    }
}

type Body = Box<dyn FnOnce() -> Result<(), Failed> + Send>;

/// A named check. It fails by returning [`Failed`] or by panicking.
pub struct Trial {
    name: String,
    ignored: bool,
    body: Body,
}

impl Trial {
    /// A trial called `name`.
    pub fn test(name: impl Into<String>, body: impl FnOnce() -> Result<(), Failed> + Send + 'static) -> Self {
        Trial { name: name.into(), ignored: false, body: Box::new(body) }
    }

    /// Whether it runs only when asked for with `--ignored` or `--include-ignored`.
    #[must_use]
    pub fn with_ignored_flag(self, ignored: bool) -> Self {
        Trial { ignored, ..self }
    }

    /// The name that filters match.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn run(self) -> Result<(), Failed> {
        catch_unwind(AssertUnwindSafe(self.body)).unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
            Err(Failed::from(text.unwrap_or("it panicked")))
        })
    }
}

/// What to run and how, from the arguments of a test executable.
#[derive(Clone, Debug, Default)]
pub struct Arguments {
    /// Run the trials whose name contains one of these; all when there is none.
    pub filters: Vec<String>,
    /// Leave out the trials whose name contains one of these.
    pub skip: Vec<String>,
    /// Filters and `skip` match whole names only.
    pub exact: bool,
    /// Run the ignored trials only.
    pub ignored: bool,
    /// Run the ignored trials with the others.
    pub include_ignored: bool,
    /// Print the names instead of running.
    pub list: bool,
    /// How many trials run at a time.
    pub test_threads: Option<usize>,
    /// Print nothing.
    pub quiet: bool,
}

impl Arguments {
    /// Reads `args`, the first of which is the executable. The error names an argument no test executable knows.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let (mut read, mut args) = (Arguments::default(), args.into_iter().skip(1));
        while let Some(arg) = args.next() {
            let (option, joined) = match arg.split_once('=') {
                Some((option, value)) if option.starts_with("--") => (option.to_owned(), Some(value.to_owned())),
                _ => (arg.clone(), None),
            };
            match option.as_str() {
                "--exact" => read.exact = true,
                "--ignored" => read.ignored = true,
                "--include-ignored" => read.include_ignored = true,
                "--list" => read.list = true,
                "-q" | "--quiet" | "--nocapture" | "--no-capture" | "--show-output" => {}
                "--skip" => read.skip.extend(joined.or_else(|| args.next())),
                "--test-threads" => {
                    let count = joined.or_else(|| args.next()).unwrap_or_default();
                    read.test_threads = Some(count.parse().map_err(|_| format!("--test-threads takes a number, not {count:?}"))?);
                }
                "--format" | "--color" | "--logfile" | "-Z" => drop(joined.or_else(|| args.next())),
                option if option.starts_with('-') => return Err(format!("unknown argument {arg}")),
                _ => read.filters.push(arg),
            }
        }
        Ok(read)
    }

    fn picks(&self, trial: &Trial) -> bool {
        let matches = |filter: &String| if self.exact { trial.name == *filter } else { trial.name.contains(filter.as_str()) };
        (self.filters.is_empty() || self.filters.iter().any(matches)) && !self.skip.iter().any(matches) && (trial.ignored || !self.ignored)
    }

    fn threads(&self) -> usize {
        let from_cargo = || std::env::var("RUST_TEST_THREADS").ok()?.parse().ok();
        let cores = || std::thread::available_parallelism().map_or(1, usize::from);
        self.test_threads.or_else(from_cargo).unwrap_or_else(cores).max(1)
    }
}

/// How a run went.
#[derive(Clone, Copy, Debug, Default)]
pub struct Conclusion {
    /// Trials that passed.
    pub num_passed: usize,
    /// Trials that failed.
    pub num_failed: usize,
    /// Trials that did not run, as they are ignored.
    pub num_ignored: usize,
    /// Trials the arguments left out.
    pub num_filtered_out: usize,
}

impl Conclusion {
    /// Ends the process, with an error when a trial failed.
    pub fn exit(self) -> ! {
        std::process::exit(if self.num_failed > 0 { 101 } else { 0 })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs the trials `args` picks and prints how each went. With one thread they run on the calling one.
pub fn run(args: &Arguments, trials: Vec<Trial>) -> Conclusion {
    let say = |text: String| {
        if !args.quiet {
            // A closed pipe (`| head`) is no reason to fail.
            let _ = writeln!(std::io::stdout().lock(), "{text}");
        }
    };
    let all = trials.len();
    let picked: Vec<Trial> = trials.into_iter().filter(|trial| args.picks(trial)).collect();
    let mut conclusion = Conclusion { num_filtered_out: all - picked.len(), ..Conclusion::default() };
    if args.list {
        picked.iter().for_each(|trial| say(format!("{}: test", trial.name)));
        return conclusion;
    }
    say(format!("\nrunning {} test{}", picked.len(), if picked.len() == 1 { "" } else { "s" }));
    let (ignored, queued): (Vec<_>, Vec<_>) = picked.into_iter().partition(|trial| trial.ignored && !args.ignored && !args.include_ignored);
    ignored.iter().for_each(|trial| say(format!("test {} ... ignored", trial.name)));
    conclusion.num_ignored = ignored.len();
    let threads = args.threads().min(queued.len());
    let (queue, done) = (Mutex::new(VecDeque::from(queued)), Mutex::new((0, Vec::<(String, Failed)>::new())));
    let work = || {
        loop {
            let Some(trial) = lock(&queue).pop_front() else { break };
            let name = trial.name.clone();
            let result = trial.run();
            say(format!("test {name} ... {}", if result.is_ok() { "ok" } else { "FAILED" }));
            match result {
                Ok(()) => lock(&done).0 += 1,
                Err(why) => lock(&done).1.push((name, why)),
            }
        }
    };
    if threads <= 1 {
        work();
    } else {
        std::thread::scope(|scope| (0..threads).for_each(|_| drop(scope.spawn(work))));
    }
    let (passed, mut failures) = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    failures.sort_by(|a, b| a.0.cmp(&b.0));
    (conclusion.num_passed, conclusion.num_failed) = (passed, failures.len());
    if !failures.is_empty() {
        say("\nfailures:\n".into());
        failures.iter().for_each(|(name, Failed(why))| say(format!("---- {name} ----\n{why}\n")));
        say("\nfailures:".into());
        failures.iter().for_each(|(name, _)| say(format!("    {name}")));
    }
    say(format!(
        "\ntest result: {}. {passed} passed; {} failed; {} ignored; 0 measured; {} filtered out\n",
        if failures.is_empty() { "ok" } else { "FAILED" },
        failures.len(),
        conclusion.num_ignored,
        conclusion.num_filtered_out
    ));
    conclusion
}
