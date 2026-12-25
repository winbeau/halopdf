//! Word, Excel and PowerPoint files into PDFs: every way of opening one ends here.
//!
//! The conversion starts at once with the choices made last time and runs in the background, one file after
//! another. A small window beside the page lists the files and how far each is; it goes by itself when all are
//! done. What fails stays in it, with the reason, what to do about it, and the ways to go on.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use halopdf_behavior::IconId;
use halopdf_engine::DocId;
use halopdf_engine::office::{Converted, Engine, Follow, KeptPicture, OfficeProblem, PictureMode, Pictures, Program, Request, Step, WhyKept};
use halopdf_host::queue::{Cancel, JobQueue, Priority, QueueOptions, QueueOrder};
use halopdf_host::{Host, PickRequest, Wake};
use halopdf_theme::TypeRole;
use halopdf_theme::variant::Tone;
use halopdf_ui::buttons::{Button, IconButton};
use halopdf_ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _, Sizing};
use halopdf_ui::dialog::Dialog;
use halopdf_ui::display::{Divider, Icon, Shade, Spinner, Text};
use halopdf_ui::form::{Field, FieldGroup};
use halopdf_ui::layout_components::{Row, Stack};
use halopdf_ui::notices::PostedNotice;
use halopdf_ui::pickers::Select;
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::focus::Initial;
use halopdf_ui::sections::{DialogRole, FooterButton};

use crate::HaloPdfApp;
use crate::i18n::fmt;

/// How long a program may be busy before the window says where it may be waiting for an answer.
const SLOW: Duration = Duration::from_secs(12);
/// The System Settings page where a program is allowed to control another.
const AUTOMATION_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation";
/// The window's inner width: room for a file name and two lines of reason.
const WIDTH: f32 = 440.0;
/// Kept pictures named in the message at the end; the others are counted.
const NAMED: usize = 3;

/// Converts one document. The app's own is [`halopdf_engine::convert_office`]; a test puts in another.
pub(crate) type Converter = Arc<dyn Fn(&Request<'_>, Follow<'_>) -> Result<Converted, OfficeProblem> + Send + Sync>;

/// Which programs the app may drive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OfficePrograms {
    /// Only LibreOffice, which runs unseen in a profile of its own: what an app without a user gets, a test's say.
    #[default]
    Unseen,
    /// The user's PowerPoint too.
    Installed,
}

/// The choices, kept from one run of the app to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OfficeOptions {
    pub engine: Engine,
    pub pictures: PictureMode,
}

impl OfficeOptions {
    const ENGINES: [(Engine, &'static str); 3] =
        [(Engine::Automatic, "automatic"), (Engine::Microsoft, "microsoft"), (Engine::LibreOffice, "libreoffice")];

    /// As the settings keep them: the engine's name, and whether pictures are stored without loss.
    pub(crate) fn saved(self) -> (String, bool) {
        let engine = Self::ENGINES.iter().find(|(e, _)| *e == self.engine).map_or("automatic", |(_, name)| name);
        (engine.to_owned(), self.pictures == PictureMode::Lossless)
    }

    /// Takes what the settings keep; an unknown name leaves the choice as it is.
    pub(crate) fn restore(&mut self, engine: Option<&str>, lossless: Option<bool>) {
        if let Some((engine, _)) = Self::ENGINES.iter().find(|(_, name)| Some(*name) == engine) {
            self.engine = *engine;
        }
        if let Some(lossless) = lossless {
            self.pictures = if lossless { PictureMode::Lossless } else { PictureMode::Compact };
        }
    }
}

/// A document to convert, and what to do with its PDF.
pub(crate) struct OfficeFile {
    pub name: String,
    pub path: Option<PathBuf>,
    pub bytes: Arc<Vec<u8>>,
    /// Bring the PDF to the front.
    pub activate: bool,
    /// The command to run on it.
    pub then: Option<&'static str>,
    pub target_group: Option<(crate::tab_group::TabGroupId, crate::panes::Place)>,
}

enum State {
    /// Waiting for its turn or being converted; `cancel` stops it.
    Running {
        cancel: Cancel,
        step: Arc<AtomicU8>,
        started: Arc<Mutex<Option<Instant>>>,
    },
    Done,
    Failed(OfficeProblem),
}

struct Work {
    key: u64,
    file: OfficeFile,
    state: State,
}

impl Work {
    fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }

    fn problem(&self) -> Option<&OfficeProblem> {
        if let State::Failed(problem) = &self.state { Some(problem) } else { None }
    }
}

/// The conversions of the app.
pub(crate) struct OfficeWork {
    list: Vec<Work>,
    next: u64,
    jobs: JobQueue<u64, Result<Converted, OfficeProblem>>,
    pub options: OfficeOptions,
    pub converter: Converter,
    /// The user asked for the window, to choose files or change the options.
    asked: bool,
    /// The files the PDFs came from: a PDF not saved yet is saved beside its own.
    sources: Vec<(DocId, PathBuf)>,
}

impl OfficeWork {
    pub(crate) fn new(host: &Host, wake: Wake, programs: OfficePrograms) -> Self {
        // One lane: the programs take one document at a time.
        let options = QueueOptions { lanes: 1, name: "halopdf-office", order: QueueOrder::OldestFirst };
        let converter: Converter = match programs {
            OfficePrograms::Installed => Arc::new(halopdf_engine::convert_office),
            OfficePrograms::Unseen => {
                Arc::new(|request, follow| halopdf_engine::convert_office(&Request { engine: Engine::LibreOffice, ..*request }, follow))
            }
        };
        Self {
            list: Vec::new(),
            next: 0,
            jobs: JobQueue::new(host.jobs_shared().clone(), wake, options),
            options: OfficeOptions::default(),
            converter,
            asked: false,
            sources: Vec::new(),
        }
    }

    /// The file the document `id` was converted from.
    pub(crate) fn source_of(&self, id: DocId) -> Option<&Path> {
        self.sources.iter().find(|(doc, _)| *doc == id).map(|(_, path)| path.as_path())
    }

    /// Whether the window shows.
    pub(crate) fn is_shown(&self) -> bool {
        self.asked || !self.list.is_empty()
    }

    fn submit(&mut self, file: OfficeFile, engine: Engine) {
        let key = self.next;
        self.next += 1;
        let (cancel, step, started) = (Cancel::new(), Arc::new(AtomicU8::new(0)), Arc::new(Mutex::new(None)));
        let job = (file.name.clone(), file.path.clone(), file.bytes.clone(), self.converter.clone(), self.options.pictures);
        let (stopped, at, since) = (cancel.clone(), step.clone(), started.clone());
        self.jobs.submit(key, Priority::VISIBLE, move |_| {
            let (name, path, bytes, convert, pictures) = job;
            // Cancelled while it waited for its turn.
            if stopped.is_cancelled() {
                return Err(OfficeProblem::Cancelled);
            }
            let request = Request { name: &name, bytes: &bytes, path: path.as_deref(), engine, pictures };
            let report = |step: Step| {
                at.store(code_of(step), Ordering::Relaxed);
                since.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Instant::now);
            };
            halopdf_engine::guard(|| convert(&request, Follow { step: &report, cancelled: &|| stopped.is_cancelled() }))
                .unwrap_or_else(|why| Err(OfficeProblem::Local(why)))
        });
        let state = State::Running { cancel, step, started };
        // Tried again, a file keeps its place in the list.
        self.list.push(Work { key, file, state });
    }

    /// Converts the files that failed once more, with `engine`.
    fn retry(&mut self, engine: Engine) {
        let (failed, rest): (Vec<Work>, Vec<Work>) = std::mem::take(&mut self.list).into_iter().partition(|w| w.problem().is_some());
        self.list = rest;
        for work in failed {
            let mut file = work.file;
            // It may have been saved or mended since.
            if let Some(bytes) = file.path.as_deref().and_then(|p| std::fs::read(p).ok()) {
                file.bytes = Arc::new(bytes);
            }
            self.submit(file, engine);
        }
    }

    /// Stops the files not done yet, or the one of `key`, and drops them from the list.
    fn cancel(&mut self, key: Option<u64>) {
        self.list.retain(|work| match &work.state {
            State::Running { cancel, .. } if key.is_none_or(|k| k == work.key) => {
                cancel.cancel();
                false
            }
            _ => true,
        });
    }

    fn close(&mut self) {
        self.cancel(None);
        self.list.clear();
        self.asked = false;
    }
}

/// A step as one byte, which the frame reads while the conversion runs.
fn code_of(step: Step) -> u8 {
    match step {
        Step::Waiting => 1,
        Step::Converting(Program::PowerPoint) => 2,
        Step::Converting(Program::Word) => 3,
        Step::Converting(Program::Excel) => 4,
        Step::Converting(Program::LibreOffice) => 5,
        Step::Pictures => 6,
    }
}

fn program_of(code: u8) -> Option<Program> {
    match code {
        2 => Some(Program::PowerPoint),
        3 => Some(Program::Word),
        4 => Some(Program::Excel),
        5 => Some(Program::LibreOffice),
        _ => None,
    }
}

fn step_text(code: u8) -> String {
    match (code, program_of(code)) {
        (_, Some(program)) => fmt(tl!("Converting with {program}…"), &[("program", program.name())]),
        (1, _) => tl!("Waiting for another conversion to finish…").to_owned(),
        (6, _) => tl!("Putting the original pictures back and checking the result…").to_owned(),
        _ => tl!("Waiting").to_owned(),
    }
}

/// What went wrong and what to do about it.
fn problem_text(problem: &OfficeProblem) -> String {
    let with = |text: &'static str, program: &Program| fmt(tl!(text), &[("program", program.name())]);
    match problem {
        OfficeProblem::NotOffice => tl!("This isn't a Word, Excel or PowerPoint file.").to_owned(),
        OfficeProblem::Missing(Program::LibreOffice) => {
            tl!("No program that can convert it is installed. LibreOffice is free, from libreoffice.org.").to_owned()
        }
        OfficeProblem::Missing(p) => with("{program} isn't installed.", p),
        OfficeProblem::Password => tl!("It needs a password to open. Save a copy without one and convert that.").to_owned(),
        OfficeProblem::Unsaved(p) => with("It has unsaved changes in {program}. Save it there, then try again.", p),
        OfficeProblem::NotAllowed(p) => with(
            "HaloPDF isn't allowed to control {program}. Turn it on in System Settings under Privacy & Security ▸ Automation, then try again.",
            p,
        ),
        OfficeProblem::NoAccess(p) => with(
            "{program} may not save into HaloPDF's work folder yet. Try again, and when {program} asks for access, choose the folder Work and allow it. It asks once.",
            p,
        ),
        OfficeProblem::TimedOut(p, seconds) => fmt(
            tl!("{program} gave no answer in {seconds} seconds. Look whether it is showing a question, answer it, then try again."),
            &[("program", p.name()), ("seconds", &seconds.to_string())],
        ),
        OfficeProblem::Closed(p) => with("{program} was closed before the PDF was finished. Try again.", p),
        OfficeProblem::NotStarted(p, why) => fmt(tl!("{program} couldn't be started: {why}"), &[("program", p.name()), ("why", why)]),
        OfficeProblem::Refused(p, why) => fmt(tl!("{program} couldn't convert it: {why}"), &[("program", p.name()), ("why", why)]),
        OfficeProblem::NoPdf(p) => with("{program} made no PDF. The file may be damaged or protected by a password.", p),
        OfficeProblem::TooLarge(size) => fmt(tl!("The PDF is larger than {n} MB."), &[("n", &size.to_string())]),
        OfficeProblem::Local(why) => fmt(tl!("It couldn't be converted: {why}"), &[("why", why)]),
        OfficeProblem::Cancelled => tl!("Cancelled").to_owned(),
    }
}

fn why_text(why: WhyKept) -> &'static str {
    match why {
        WhyKept::Transparent => tl!("transparent"),
        WhyKept::Cropped => tl!("cropped"),
        WhyKept::Effects => tl!("recoloured on the slide"),
        WhyKept::Linked => tl!("only linked to"),
        WhyKept::Colours => tl!("in colours PDF pictures don't have here"),
        WhyKept::Unreadable => tl!("can't be read"),
        WhyKept::TooLarge => tl!("too large"),
        WhyKept::Smaller => tl!("already larger in the PDF"),
        WhyKept::NotFound => tl!("no certain match"),
    }
}

/// How a conversion went, in a sentence.
fn done_text(name: &str, program: Program, pictures: Option<&Pictures>) -> String {
    let mut told = fmt(tl!("{name} was converted with {program}."), &[("name", name), ("program", program.name())]);
    let Some(pictures) = pictures else { return told };
    if pictures.unchecked.is_some() {
        told.push_str(tl!(" The pictures are as PowerPoint made them: the originals couldn't be put back safely."));
        return told;
    }
    let lang = crate::i18n::current();
    if pictures.restored > 0 {
        let n = pictures.restored as u64;
        told.push_str(&crate::i18n::trn(lang, n, " {n} original picture was put back.", " {n} original pictures were put back."));
    }
    if !pictures.kept.is_empty() {
        let named =
            |k: &KeptPicture| fmt(tl!("{name} on slide {n} ({why})"), &[("name", &k.name), ("n", &k.slide.to_string()), ("why", why_text(k.why))]);
        let mut names: Vec<String> = pictures.kept.iter().take(NAMED).map(named).collect();
        if pictures.kept.len() > NAMED {
            names.push(fmt(tl!("{n} more"), &[("n", &(pictures.kept.len() - NAMED).to_string())]));
        }
        told.push_str(&fmt(tl!(" As PowerPoint made them: {names}."), &[("names", &names.join(tl!(", ")))]));
    }
    told
}

impl HaloPdfApp {
    /// Converts `file` in the background; its PDF opens when it is done.
    pub(crate) fn convert_office(&mut self, file: OfficeFile) {
        // The same file asked for twice is converted once.
        let same = |w: &Work| w.running() && w.file.path.is_some() && w.file.path == file.path;
        if self.office.list.iter().any(same) {
            return;
        }
        // One that failed before makes room for the new try.
        self.office.list.retain(|w| w.running() || w.file.name != file.name || w.file.path != file.path);
        let engine = self.office.options.engine;
        self.office.submit(file, engine);
    }

    /// Has `converter` make the PDFs of Office files from now on, in place of the programs on this computer: for
    /// pictures of the window.
    pub fn set_office_converter(&mut self, converter: impl Fn(&Request<'_>, Follow<'_>) -> Result<Converted, OfficeProblem> + Send + Sync + 'static) {
        self.office.converter = Arc::new(converter);
    }

    /// Shows the window with nothing to convert yet: to choose files, or the options.
    pub fn show_office_window(&mut self) {
        self.office.asked = true;
    }

    fn pick_office_files(&mut self) {
        let request =
            PickRequest::open_many("create.office").title(tl!("Choose files…")).filter(tl!("Office documents"), halopdf_engine::OFFICE_EXTENSIONS);
        self.pick_file(request, None, move |app, _, picked| {
            for path in picked.paths() {
                app.open_path_in_group(&path.to_string_lossy(), None);
            }
        });
    }

    /// Takes the finished conversions: a PDF opens as a new, unsaved document.
    pub(crate) fn poll_office(&mut self, ctx: &egui::Context) {
        while let Some(finished) = self.office.jobs.try_recv() {
            // One that was cancelled is no longer in the list.
            let Some(at) = self.office.list.iter().position(|w| w.key == finished.key) else { continue };
            match finished.result {
                Ok(made) => {
                    let Some(work) = self.office.list.get_mut(at) else { continue };
                    work.state = State::Done;
                    let (name, path, activate) = (work.file.name.clone(), work.file.path.clone(), work.file.activate);
                    let (then, group) = (work.file.then.take(), work.file.target_group);
                    let front = self.active;
                    let pictures = made.pictures;
                    let told = done_text(&name, made.program, pictures.as_ref());
                    match self.open_converted_pdf(&name, Ok(Arc::new(made.pdf))) {
                        Ok(()) => {
                            if let Some(index) = self.active {
                                self.attach_tab_to_target_group(index, group);
                            }
                            if let (Some(id), Some(path)) = (self.active_ids().map(|(_, id)| id), path) {
                                self.office.sources.push((id, path));
                            }
                            if !activate && front.is_some() {
                                self.active = front;
                            }
                            let mut notice = PostedNotice::new(told);
                            // Something the user may want to look at stays until it is read.
                            if pictures.as_ref().is_some_and(|p| p.unchecked.is_some() || !p.kept.is_empty()) {
                                notice = notice.sticky();
                            }
                            self.posted_notices.push(notice);
                            if let Some(command) = then {
                                self.execute(ctx, command);
                            }
                        }
                        Err(why) => self.fail_office(at, OfficeProblem::Local(why)),
                    }
                }
                Err(problem) => self.fail_office(at, problem),
            }
        }
        // Done with all of them: the window goes, unless the user opened it.
        if self.office.list.iter().all(|w| matches!(w.state, State::Done)) && !self.office.list.is_empty() {
            self.office.list.clear();
            self.office.asked = false;
        }
        // The hint about a waiting question appears while nothing else asks for a frame.
        if self.office.list.iter().any(Work::running) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn fail_office(&mut self, at: usize, problem: OfficeProblem) {
        if let Some(work) = self.office.list.get_mut(at) {
            work.state = State::Failed(problem);
        }
    }
}

/// What the user pressed in the window.
#[derive(Clone, Copy)]
enum Press {
    Choose,
    Cancel(u64),
    Settings,
}

/// Shows the window.
pub(crate) fn show(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    if !app.office.is_shown() {
        return;
    }
    let running = app.office.list.iter().any(Work::running);
    let failed: Vec<&OfficeProblem> = app.office.list.iter().filter_map(Work::problem).collect();
    let other_way = !running && failed.iter().any(|p| p.is_the_programs()) && Program::LibreOffice.is_installed();
    let again = !running && !failed.is_empty();
    let mut buttons = vec![FooterButton::new(if running { tl!("Cancel") } else { tl!("Close") }, DialogRole::Cancel)];
    // What each button after the first converts with.
    let mut engines = Vec::new();
    if other_way {
        buttons.push(FooterButton::new(tl!("Use LibreOffice"), DialogRole::Alternative).stays_open(true));
        engines.push(Engine::LibreOffice);
    }
    if again {
        buttons.push(FooterButton::new(tl!("Try again"), DialogRole::Accept).stays_open(true));
        engines.push(app.office.options.engine);
    }
    let (mut press, mut open) = (None, true);
    let OfficeWork { list, options, .. } = &mut app.office;
    let shown = Dialog::new(tl!("Convert to PDF")).modeless().initial_focus(Initial::Keep).opened(Bind::bound(&mut open)).buttons(buttons).show(
        ui,
        |ui, _| {
            ui.set_width(WIDTH);
            Stack::new().gap(Gap::Stack).sizing(Sizing::FillWidth).show(ui, |ui, _| {
                if list.is_empty() {
                    Text::new(tl!("Word, Excel and PowerPoint files become PDFs. The files themselves are not changed."))
                        .shade(Shade::Muted)
                        .show(ui);
                    if Button::new(tl!("Choose files…")).icon(IconId::new("file-plus-2")).show(ui).clicked() {
                        press = Some(Press::Choose);
                    }
                }
                for work in list.iter() {
                    press = row(ui, work).or(press);
                }
                Divider::horizontal().show(ui);
                options_rows(ui, options);
            });
        },
    );
    match press {
        Some(Press::Choose) => app.pick_office_files(),
        Some(Press::Cancel(key)) => app.office.cancel(Some(key)),
        Some(Press::Settings) => {
            if let Err(e) = halopdf_desktop::open::open_external(AUTOMATION_SETTINGS) {
                app.notify_error(e);
            }
        }
        None => {}
    }
    if let Some(engine) = shown.output.picked.and_then(|at| at.checked_sub(1)).and_then(|at| engines.get(at)) {
        app.office.retry(*engine);
    } else if shown.output.closed.is_some() {
        app.office.close();
    }
}

/// One file: its state as an icon, its name, how far it is or what went wrong, and what the user can do about it.
fn row(ui: &mut egui::Ui, work: &Work) -> Option<Press> {
    let mut press = None;
    Row::new().gap(Gap::Row).sizing(Sizing::FillWidth).show(ui, |ui, _| {
        let code = if let State::Running { step, .. } = &work.state { step.load(Ordering::Relaxed) } else { 0 };
        match &work.state {
            State::Running { .. } if code > 0 => {
                Spinner::new().show(ui);
            }
            State::Running { .. } => state_icon(ui, "fluent-clock-24", None),
            State::Done => state_icon(ui, "fluent-checkmark-circle", Some(Tone::Good)),
            State::Failed(_) => state_icon(ui, "triangle-alert", Some(Tone::Bad)),
        }
        Stack::new().gap(Gap::Tight).sizing(Sizing::FillWidth).show(ui, |ui, _| {
            Text::new(work.file.name.clone()).show(ui);
            match &work.state {
                State::Running { started, .. } => {
                    Text::new(step_text(code)).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                    let since = *started.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(program) = program_of(code).filter(|p| *p != Program::LibreOffice)
                        && since.is_some_and(|s| s.elapsed() > SLOW)
                    {
                        let hint = tl!(
                            "Still working. The first time, {program} asks for access to the folder Work: choose Select…, then Grant Access. It asks once."
                        );
                        Text::new(fmt(hint, &[("program", program.name())])).role(TypeRole::Caption).show(ui);
                    }
                }
                State::Done => {
                    Text::new(tl!("Converted")).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                }
                State::Failed(problem) => {
                    Text::new(problem_text(problem)).role(TypeRole::Caption).tone(Tone::Bad).show(ui);
                    if cfg!(target_os = "macos")
                        && matches!(problem, OfficeProblem::NotAllowed(_))
                        && Button::new(tl!("Open System Settings")).show(ui).clicked()
                    {
                        press = Some(Press::Settings);
                    }
                }
            }
        });
        let cancel = IconButton::new(IconId::new("fluent-dismiss")).label(fmt(tl!("Cancel {name}"), &[("name", &work.file.name)]));
        if work.running() && cancel.show(ui).clicks > 0 {
            press = Some(Press::Cancel(work.key));
        }
    });
    press
}

/// The icon of a file that isn't being converted now. The words beside it say the same.
fn state_icon(ui: &mut egui::Ui, icon: &'static str, tone: Option<Tone>) {
    let icon = Icon::new(IconSpec::svg(IconId::new(icon)));
    if let Some(tone) = tone { icon.tone(tone) } else { icon }.show(ui);
}

/// The choices, which the next conversions use.
fn options_rows(ui: &mut egui::Ui, options: &mut OfficeOptions) {
    let engines = [
        Entry::new(Engine::Automatic, tl!("Automatic (the best there is)")),
        Entry::new(Engine::Microsoft, tl!("Microsoft Office")),
        Entry::new(Engine::LibreOffice, "LibreOffice"),
    ];
    let pictures = [
        Entry::new(PictureMode::Compact, tl!("Sharp and small (recommended)")),
        Entry::new(PictureMode::Lossless, tl!("Exact originals (larger file)")),
    ];
    FieldGroup::new(tl!("Conversion options")).show(ui, |ui, _| {
        Field::new(tl!("Converted by")).show(ui, |ui, _| {
            Select::new(tl!("Converted by"), Bind::bound(&mut options.engine), &engines).show(ui);
        });
        Field::new(tl!("Pictures")).show(ui, |ui, _| {
            Select::new(tl!("Pictures"), Bind::bound(&mut options.pictures), &pictures).show(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use halopdf_host::{AppInfo, ManualJobs, Picked, ScriptedFiles};

    const PPTX: &[u8] = b"PK\x03\x04slides";

    /// A one-page PDF, as a program would make it.
    fn pdf() -> Vec<u8> {
        let session = halopdf_engine::Session::new();
        session.create_blank(960.0, 540.0, 1).unwrap().to_vec()
    }

    fn made(program: Program, pictures: Option<Pictures>) -> Converted {
        Converted { pdf: pdf(), program, pictures }
    }

    struct Rig {
        h: Harness<'static, HaloPdfApp>,
        jobs: Arc<ManualJobs>,
        files: Arc<ScriptedFiles>,
        /// What the converter was asked: the file's name and the engine.
        asked: Arc<Mutex<Vec<(String, Engine)>>>,
    }

    impl Rig {
        fn new(convert: impl Fn(&Request<'_>, Follow<'_>) -> Result<Converted, OfficeProblem> + Send + Sync + 'static) -> Self {
            let (jobs, files) = (Arc::new(ManualJobs::new()), Arc::new(ScriptedFiles::held()));
            let asked = Arc::new(Mutex::new(Vec::new()));
            let (host_jobs, host_files, log) = (jobs.clone(), files.clone(), asked.clone());
            let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
                HaloPdfApp::install_runtime(&cc.egui_ctx);
                let host = Host::builder(AppInfo { id: "halopdf", name: "HaloPDF", version: "0" }).files(host_files).jobs(host_jobs).build();
                let mut app = HaloPdfApp::for_unit_tests_on(Arc::new(host));
                app.set_option(&cc.egui_ctx, "language", "en").unwrap();
                app.set_office_converter(move |request: &Request<'_>, follow: Follow<'_>| {
                    log.lock().unwrap().push((request.name.to_owned(), request.engine));
                    convert(request, follow)
                });
                app
            });
            h.run_steps(2);
            Self { h, jobs, files, asked }
        }

        fn open(&mut self, name: &str) {
            let ctx = self.h.ctx.clone();
            self.h.state_mut().open_bytes(&ctx, name, None, PPTX.to_vec()).unwrap();
            self.h.run_steps(2);
        }

        fn finish(&mut self) {
            self.jobs.run_all();
            self.h.run_steps(3);
        }

        fn shows(&self, text: &str) -> bool {
            self.h.query_all_by_label_contains(text).next().is_some()
        }

        fn press(&mut self, button: &str) {
            self.h.get_by_role_and_label(egui::accesskit::Role::Button, button).click();
            self.h.run_steps(3);
        }

        fn documents(&self) -> Vec<String> {
            self.h.state().session.docs().iter().map(|d| d.name.clone()).collect()
        }
    }

    /// Opening a presentation asks nothing: it is converted beside the user's work, opens as a new document,
    /// and a sentence says how it went.
    #[test]
    fn a_presentation_opens_as_a_pdf_without_a_question() {
        let pictures =
            Pictures { restored: 5, kept: vec![KeptPicture { slide: 3, name: "image3.png".into(), why: WhyKept::Cropped }], unchecked: None };
        let mut rig = Rig::new(move |_, _| Ok(made(Program::PowerPoint, Some(pictures.clone()))));
        rig.open("Talk.pptx");
        assert!(rig.shows("Talk.pptx") && rig.shows("Convert to PDF"), "the window lists the file");
        assert!(rig.documents().is_empty(), "nothing waits for the conversion");
        rig.finish();
        assert_eq!(rig.documents(), ["Talk.pdf"]);
        let doc = &rig.h.state().session.docs()[0];
        assert!(doc.path.is_none(), "not saved anywhere yet");
        assert!(!rig.h.state().office.is_shown(), "the window goes by itself");
        assert!(rig.shows(
            "Talk.pptx was converted with PowerPoint. 5 original pictures were put back. As PowerPoint made them: image3.png on slide 3 (cropped)."
        ));
    }

    /// One failure doesn't touch the others, and only it is tried again.
    #[test]
    fn a_failure_says_what_to_do_and_only_it_is_tried_again() {
        let broken = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let fails = broken.clone();
        let mut rig = Rig::new(move |request, _| {
            if request.name == "B.pptx" && fails.load(Ordering::Relaxed) {
                return Err(OfficeProblem::NotAllowed(Program::PowerPoint));
            }
            Ok(made(Program::PowerPoint, None))
        });
        for name in ["A.pptx", "B.pptx", "C.pptx"] {
            rig.open(name);
        }
        rig.finish();
        assert_eq!(rig.documents(), ["A.pdf", "C.pdf"], "the others are done");
        assert!(rig.shows("HaloPDF isn't allowed to control PowerPoint."), "the reason, and where to allow it");
        broken.store(false, Ordering::Relaxed);
        rig.press("Try again");
        rig.finish();
        assert_eq!(rig.documents(), ["A.pdf", "C.pdf", "B.pdf"]);
        let asked: Vec<String> = rig.asked.lock().unwrap().iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(asked, ["A.pptx", "B.pptx", "C.pptx", "B.pptx"]);
        assert!(!rig.h.state().office.is_shown());
    }

    /// LibreOffice isn't used in PowerPoint's place until the user says so.
    #[test]
    fn libreoffice_takes_over_only_when_asked() {
        if !Program::LibreOffice.is_installed() {
            eprintln!("skipped: LibreOffice isn't installed, so it isn't offered");
            return;
        }
        let mut rig = Rig::new(|request, _| match request.engine {
            Engine::LibreOffice => Ok(made(Program::LibreOffice, None)),
            _ => Err(OfficeProblem::TimedOut(Program::PowerPoint, 300)),
        });
        rig.open("Talk.pptx");
        rig.finish();
        assert!(rig.documents().is_empty() && rig.shows("PowerPoint gave no answer in 300 seconds."));
        rig.press("Use LibreOffice");
        rig.finish();
        assert_eq!(rig.documents(), ["Talk.pdf"]);
        assert!(rig.shows("Talk.pptx was converted with LibreOffice."));
        assert_eq!(rig.h.state().office.options.engine, Engine::Automatic, "for this file only");
    }

    /// A file no program can help with offers no other program.
    #[test]
    fn a_password_is_the_files_own_trouble() {
        let mut rig = Rig::new(|_, _| Err(OfficeProblem::Password));
        rig.open("Secret.pptx");
        rig.finish();
        assert!(rig.shows("It needs a password to open."));
        assert!(rig.h.query_by_role_and_label(egui::accesskit::Role::Button, "Use LibreOffice").is_none());
        rig.press("Close");
        assert!(!rig.h.state().office.is_shown() && rig.documents().is_empty());
    }

    /// Cancel is immediate, and a result that comes too late opens nothing.
    #[test]
    fn a_cancelled_conversion_opens_nothing() {
        let mut rig = Rig::new(|_, _| Ok(made(Program::PowerPoint, None)));
        rig.open("Talk.pptx");
        rig.press("Cancel");
        assert!(!rig.h.state().office.is_shown());
        rig.finish();
        assert!(rig.documents().is_empty());
        assert!(rig.asked.lock().unwrap().is_empty(), "one that waited for its turn isn't started");
    }

    /// The choices of the window are used and kept.
    #[test]
    fn the_options_are_remembered() {
        let mut rig = Rig::new(|_, _| Ok(made(Program::LibreOffice, None)));
        rig.h.state_mut().office.options = OfficeOptions { engine: Engine::LibreOffice, pictures: PictureMode::Lossless };
        let kept = rig.h.state().settings_snapshot();
        rig.h.state_mut().office.options = OfficeOptions::default();
        rig.h.state_mut().apply_settings(&kept);
        assert_eq!(rig.h.state().office.options, OfficeOptions { engine: Engine::LibreOffice, pictures: PictureMode::Lossless });
        rig.open("Talk.pptx");
        rig.finish();
        assert_eq!(*rig.asked.lock().unwrap(), [("Talk.pptx".to_owned(), Engine::LibreOffice)]);
        // An unknown name from a later version changes nothing.
        let mut options = OfficeOptions { engine: Engine::Microsoft, ..OfficeOptions::default() };
        options.restore(Some("something new"), None);
        assert_eq!(options.engine, Engine::Microsoft);
    }

    /// Save offers the presentation's name, in its folder.
    #[test]
    fn the_pdf_is_saved_beside_its_source() {
        let folder = std::env::temp_dir().join(format!("halopdf-office-ui-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("Talk v1.2.pptx");
        std::fs::write(&source, PPTX).unwrap();
        let mut rig = Rig::new(|_, _| Ok(made(Program::PowerPoint, None)));
        rig.h.state_mut().open_path_in_group(&source.to_string_lossy(), None);
        rig.finish();
        rig.finish();
        assert_eq!(rig.documents(), ["Talk v1.2.pdf"]);
        let ctx = rig.h.ctx.clone();
        rig.h.state_mut().save_active(&ctx, crate::SaveTarget::InPlace);
        rig.h.run_steps(2);
        let requests = rig.files.requests();
        let request = requests.last().expect("it asks where");
        assert_eq!(request.directory.as_deref(), Some(folder.as_path()));
        assert_eq!(request.file_name.as_deref(), Some("Talk v1.2.pdf"));
        rig.files.answer(Picked::Cancelled);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Every reason reads as a sentence of its own, with no placeholder left in it.
    #[test]
    fn every_problem_is_told_in_words() {
        let p = Program::PowerPoint;
        let all = [
            OfficeProblem::NotOffice,
            OfficeProblem::Missing(p),
            OfficeProblem::Missing(Program::LibreOffice),
            OfficeProblem::Password,
            OfficeProblem::Unsaved(p),
            OfficeProblem::NotAllowed(p),
            OfficeProblem::NoAccess(p),
            OfficeProblem::TimedOut(p, 300),
            OfficeProblem::Closed(p),
            OfficeProblem::NotStarted(p, "x".into()),
            OfficeProblem::Refused(p, "x".into()),
            OfficeProblem::NoPdf(p),
            OfficeProblem::TooLarge(512),
            OfficeProblem::Local("x".into()),
            OfficeProblem::Cancelled,
        ];
        let told: std::collections::HashSet<String> = all.iter().map(problem_text).collect();
        assert_eq!(told.len(), all.len());
        assert!(told.iter().all(|t| !t.contains(['{', '}'])), "{told:?}");
    }
}
