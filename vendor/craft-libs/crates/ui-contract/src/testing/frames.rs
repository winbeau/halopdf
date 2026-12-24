//! A fixed-rate frame driver over a context.

use crate::runtime::commands::CommandInput;
use crate::runtime::egui::access::AccessTree;
use crate::runtime::egui::fixture;
use crate::runtime::env::RootEnv;
use crate::runtime::frame::{FrameInput, set_input};
use craft_host::Host;
use egui::{Context, Event, Ui, Vec2};
use std::sync::Arc;
use std::time::Duration;

const DT: f64 = 1.0 / 60.0;

/// One context, advanced frame by frame at 60 Hz.
#[non_exhaustive]
pub struct Frames {
    /// The context the frames run on.
    pub ctx: Context,
    time: f64,
    /// Whether a frame leaves the clock where it is: only [`Frames::advance`] moves it on.
    still: bool,
    /// The time of the last frame these frames ran, to tell when another driver of the context has run it since.
    given: f64,
    root: RootEnv,
    cursor: egui::CursorIcon,
    cursor_image: Option<egui::CustomCursorImage>,
    repaint_delay: Duration,
    host: Option<Arc<Host>>,
    commands: CommandInput,
    /// The modifiers the app holds down for the user in every following frame.
    latched: craft_keymap::Mods,
    tree: Option<AccessTree>,
    ime: Option<fixture::ImeSeen>,
    copied: Vec<String>,
    opened: Vec<(String, bool)>,
    texts: Vec<fixture::PaintedText>,
    bounds: Vec<egui::Rect>,
    overshoot: Vec<f32>,
    modifiers: egui::Modifiers,
    /// The modifiers the context was last told about.
    told: egui::Modifiers,
    /// The OS files hovering over the window in every following frame.
    files: fixture::OsFiles,
    /// The size of the egui screen rect: the window every press has to land in.
    screen: Vec2,
    /// The window's pixels per point; egui's default when `None`.
    pixels_per_point: Option<f32>,
    /// What the frames painted since the last `take_paint`, when they are recorded.
    paint: Option<Recorded>,
}

impl Default for Frames {
    fn default() -> Self {
        Self::new()
    }
}

/// What recorded frames painted since the last `take_paint`. What nobody took when the frames drop goes unrendered,
/// its texture changes with it.
#[derive(Default)]
struct Recorded(fixture::FullOutput);

impl Drop for Recorded {
    fn drop(&mut self) {
        self.0.textures_delta.clear();
    }
}

impl Frames {
    /// The size of the egui screen rect unless `screen` sets another.
    const SCREEN: Vec2 = Vec2::new(800.0, 600.0);

    /// A fresh context with the runtime installed.
    pub fn new() -> Self {
        let mut frames = Self::uninstalled();
        frames.install();
        frames
    }

    /// A fresh context without the runtime, for frames that ran before `install`.
    pub fn uninstalled() -> Self {
        Self::on(fixture::bare_context())
    }

    fn on(ctx: Context) -> Self {
        Frames {
            ctx,
            time: 0.0,
            still: false,
            given: 0.0,
            root: RootEnv::default(),
            cursor: egui::CursorIcon::Default,
            cursor_image: None,
            repaint_delay: Duration::MAX,
            host: None,
            commands: CommandInput::new(),
            latched: craft_keymap::Mods::NONE,
            tree: None,
            ime: None,
            copied: Vec::new(),
            opened: Vec::new(),
            texts: Vec::new(),
            bounds: Vec::new(),
            overshoot: Vec::new(),
            modifiers: egui::Modifiers::NONE,
            told: egui::Modifiers::NONE,
            files: fixture::OsFiles::default(),
            screen: Self::SCREEN,
            pixels_per_point: None,
            paint: None,
        }
    }

    /// Installs the runtime on the context.
    pub fn install(&mut self) {
        let installed = crate::install(&self.ctx, super::install_spec());
        debug_assert!(installed.is_ok(), "the context takes the runtime once");
    }

    /// The host every following frame is given.
    pub fn host(&mut self, host: Arc<Host>) {
        self.host = Some(host);
    }

    fn input(&self) -> FrameInput {
        let input = FrameInput::new(self.root.clone()).commands(self.commands.clone()).latched(self.latched);
        match &self.host {
            Some(host) => input.host(host.clone()),
            None => input,
        }
    }

    /// The root values every following frame is given.
    pub fn root(&mut self, root: RootEnv) {
        self.root = root;
    }

    /// The command input every following frame is given.
    pub fn commands(&mut self, commands: CommandInput) {
        self.commands = commands;
    }

    /// One frame with `events`; `ui` runs once per pass. Returns the number of passes.
    pub fn frame(&mut self, events: Vec<Event>, ui: impl FnMut(&mut Ui)) -> usize {
        self.frame_in_viewport(egui::ViewportId::ROOT, events, ui)
    }

    /// One frame of `viewport`, a child window of the root while the root stays live, with `events`; `ui` runs once
    /// per pass. Returns the number of passes. The child opens with its first frame and stays open, listed in the root's
    /// frames too, until [`close_viewport`](Self::close_viewport) or a `ViewportCommand::Close` for it.
    pub fn frame_in_viewport(&mut self, viewport: egui::ViewportId, events: Vec<Event>, mut ui: impl FnMut(&mut Ui)) -> usize {
        // The app's input is the root's, once per app frame: a child window's frame runs inside it.
        if viewport == egui::ViewportId::ROOT {
            set_input(&self.ctx, self.input());
        }
        let mut passes = 0;
        self.run(viewport, events, |root| {
            passes += 1;
            ui(root);
        });
        passes
    }

    /// The modifiers [`Frames::hold`] keeps.
    pub(crate) fn held(&self) -> egui::Modifiers {
        self.modifiers
    }

    /// Moves the clock on by `seconds` before the next frame.
    pub fn advance(&mut self, seconds: f64) {
        self.time += seconds;
    }

    /// Moves the clock on one frame. When another driver of the context (an app's own harness) has run it past the
    /// last frame these frames gave it, the clock first catches up with the context's, so it never takes its time
    /// back; otherwise it keeps its own time, [`advance`](Self::advance) steps included.
    fn tick(&mut self) {
        let context = self.ctx.input(|i| i.time);
        if context > self.given {
            self.time = self.time.max(context);
        }
        if !self.still {
            self.time += DT;
        }
        self.given = self.time;
    }

    fn run(&mut self, viewport: egui::ViewportId, mut events: Vec<Event>, ui: impl FnMut(&mut Ui)) -> bool {
        self.tick();
        if self.told != self.modifiers {
            self.told = self.modifiers;
            events.insert(0, fixture::modifiers_changed(self.modifiers));
        }
        // A real pointer button event carries the modifiers held as it happens, and a new press reads its event's
        // modifiers (F-144): a generated press or release that names none (`pointer::press`) carries the held ones.
        if self.modifiers != egui::Modifiers::NONE {
            for event in &mut events {
                if let Event::PointerButton { modifiers, .. } = event
                    && *modifiers == egui::Modifiers::NONE
                {
                    *modifiers = self.modifiers;
                }
            }
        }
        let files = fixture::OsFiles {
            hovered: self.files.hovered.clone(),
            dropped: std::mem::take(&mut self.files.dropped),
            read: std::mem::take(&mut self.files.read),
            given: std::mem::take(&mut self.files.given),
        };
        let mut result = fixture::run_frame(&self.ctx, self.time, self.screen, self.pixels_per_point, viewport, events, files, ui);
        match &mut self.paint {
            Some(Recorded(paint)) => {
                paint.textures_delta.append(std::mem::take(&mut result.textures));
                paint.shapes = std::mem::take(&mut result.shapes);
                paint.pixels_per_point = result.pixels_per_point;
            }
            None => result.textures.clear(),
        }
        self.cursor = result.cursor;
        self.cursor_image = result.cursor_image;
        self.repaint_delay = result.repaint_delay;
        self.tree = result.tree;
        self.ime = result.ime;
        self.copied = result.copied;
        self.opened.extend(result.opened);
        self.texts = result.texts;
        self.bounds = result.bounds;
        self.overshoot = result.overshoot;
        result.closed
    }

    /// The text runs the last frame painted.
    pub fn texts(&self) -> &[fixture::PaintedText] {
        &self.texts
    }

    /// The AccessKit tree the last frame produced.
    pub fn tree(&mut self) -> AccessTree {
        self.tree.take().unwrap_or_else(AccessTree::none)
    }

    /// Whether anything asked for a pass since the last frame ended.
    pub fn repaint_requested(&self) -> bool {
        fixture::repaint_requested(&self.ctx)
    }
}
