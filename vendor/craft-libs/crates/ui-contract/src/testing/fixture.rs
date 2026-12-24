//! `Fixture`: one story or closure shown over [`Frames`], with the env a test varies and input by AccessKit query or part.

use super::Frames;
use super::story::{StoryData, StoryOutput};
use crate::contract::Tracked;
use crate::runtime::access::Role;
use crate::runtime::commands::{CommandInput, CommandStates};
use crate::runtime::egui::access::{AccessTree, NodeKey};
use crate::runtime::egui::fixture::{self, AccessActionKind};
use crate::runtime::egui::injected;
use crate::runtime::env::RootEnv;
use craft_behavior::PartRef;
use craft_theme::{Contrast, Mode};
use egui::{Event, Id, Key, Modifiers, Pos2, Rect, Ui, Vec2};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

/// The most frames [`Fixture::settle`] runs.
const SETTLE_FRAMES: usize = 4;

/// A node of the AccessKit tree, as input addresses it.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// The node.
    pub node: NodeKey,
    /// Its bounds in points.
    pub rect: Rect,
}

impl Target {
    /// The middle of the node's bounds.
    pub fn center(&self) -> Pos2 {
        self.rect.center()
    }
}

/// A closure or story shown frame by frame.
#[non_exhaustive]
pub struct Fixture {
    frames: Frames,
    show: Box<dyn FnMut(&mut Ui)>,
    root: RootEnv,
    commands: CommandInput,
    /// The app-scope command states, held as an app holds them.
    states: Tracked<CommandStates>,
    room: Vec2,
    tree: AccessTree,
    shown: Rect,
    data: Rc<RefCell<StoryData>>,
    outputs: Rc<RefCell<Vec<StoryOutput>>>,
    /// The id of the latest output, which stays when the outputs are taken.
    root_id: Rc<Cell<Option<Id>>>,
    passes: usize,
    /// The passes of the current frame a story's closure has run.
    pass: Rc<Cell<usize>>,
    /// Whether the story's passes run under the purity probe ([`Fixture::probe_purity`]).
    probed: Rc<Cell<bool>>,
    impure: Rc<RefCell<Vec<Impure>>>,
}

/// A pass in which a story's drawing code changed state it must leave alone, as a fixture under
/// [`Fixture::probe_purity`] sees it: in the measuring run the probe adds before each real pass, or in a rerun pass
/// (the second and later pass of a frame), where nothing may change.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Impure {
    /// The pass of its frame, from 1.
    pub pass: usize,
    /// Whether it happened in the measuring run (`true`) or in the real run of a rerun pass (`false`).
    pub measuring: bool,
    /// The story values that changed.
    pub changed: Vec<&'static str>,
    /// The effects (commands, announcements, toasts, requests) the measuring run skipped. Empty for a rerun pass.
    pub effects: Vec<&'static str>,
}

impl Fixture {
    /// A fixture that shows `show` in a room of 400 by 300 points.
    pub fn new(show: impl FnMut(&mut Ui) + 'static) -> Self {
        Fixture {
            frames: Frames::new(),
            show: Box::new(show),
            root: RootEnv::default(),
            commands: CommandInput::new(),
            states: Tracked::default(),
            room: Vec2::new(400.0, 300.0),
            tree: AccessTree::none(),
            shown: Rect::NOTHING,
            data: Rc::default(),
            outputs: Rc::default(),
            root_id: Rc::default(),
            passes: 0,
            pass: Rc::default(),
            probed: Rc::default(),
            impure: Rc::default(),
        }
    }

    fn set_root(&mut self, change: impl FnOnce(&mut RootEnv)) -> &mut Self {
        change(&mut self.root);
        self.frames.root(self.root.clone());
        self
    }

    /// The root values of every following frame, whole: the env an app's settings restore.
    pub fn root(&mut self, root: RootEnv) -> &mut Self {
        self.set_root(|held| *held = root)
    }

    /// Sets the user's binding overrides for every following pass, as an app's `FrameInput.commands` does: the keymap is
    /// rebuilt when the `Arc` is another one.
    pub fn overrides(&mut self, overrides: std::sync::Arc<craft_keymap::Overrides>) -> &mut Self {
        self.commands = self.commands.clone().overrides(overrides);
        self.frames.commands(self.commands.clone());
        self
    }

    /// Light or dark, and standard or high contrast.
    pub fn theme(&mut self, mode: Mode, contrast: Contrast) -> &mut Self {
        self.set_root(|root| {
            root.mode = mode.into();
            root.contrast = contrast.into();
        })
    }

    /// The component set.
    pub fn set(&mut self, set: craft_theme::ComponentSet) -> &mut Self {
        self.root_value(set)
    }

    /// Sets the root app value of type `T` for every following frame, as an app's `FrameInput.root.values` does.
    pub fn root_value<T: crate::runtime::env::EnvValue>(&mut self, value: T) -> &mut Self {
        self.set_root(|root| {
            root.values.set(value);
        })
    }

    /// The host every following frame is given: its language, catalogs and services.
    pub fn host(&mut self, host: std::sync::Arc<craft_host::Host>) -> &mut Self {
        self.frames.host(host);
        self
    }

    /// The manual clock, moved on by `seconds` before the next frame.
    pub fn advance(&mut self, seconds: f64) -> &mut Self {
        self.frames.advance(seconds);
        self
    }

    /// The frames' context.
    pub fn ctx(&self) -> &egui::Context {
        &self.frames.ctx
    }

    /// The component id of the latest shown output, kept when the outputs are taken.
    pub fn root_id(&self) -> Option<Id> {
        self.root_id.get()
    }

    /// The text runs the latest frame painted.
    pub fn texts(&self) -> &[fixture::PaintedText] {
        self.frames.texts()
    }

    /// Whether anything asked for another pass since the latest frame ended.
    pub fn repaint_requested(&self) -> bool {
        self.frames.repaint_requested()
    }

    /// The area the latest pass allocated.
    pub fn shown(&self) -> Rect {
        self.shown
    }

    /// One frame with `events`.
    pub fn frame(&mut self, events: Vec<Event>) -> &mut Self {
        let room = Rect::from_min_size(Pos2::ZERO, self.room);
        self.pass.set(0);
        let (show, shown) = (&mut self.show, &mut self.shown);
        self.passes = self.frames.frame(events, |ui| {
            let used = super::layout::in_region(ui, room, |ui| {
                show(ui);
                fixture::used_rect(ui)
            });
            *shown = used;
        });
        self.tree = self.frames.tree();
        self
    }

    /// `n` frames with no events.
    pub fn idle(&mut self, n: usize) -> &mut Self {
        for _ in 0..n {
            self.frame(Vec::new());
        }
        self
    }

    /// Frames with no events until the latest one is stable, where an app stops painting: it ran one pass, asked for
    /// no repaint, and has the shown rect, root id and access node count of the frame before it. The frame before the
    /// first one counts when the fixture has run one, so a settle after input runs at least one frame and a settle of
    /// a fresh fixture at least two. A story that never comes to rest (a running animation) gets four frames.
    pub fn settle(&mut self) -> &mut Self {
        let mut before = (self.passes > 0).then(|| self.signature());
        for _ in 0..SETTLE_FRAMES {
            self.frame(Vec::new());
            let now = self.signature();
            if self.passes == 1 && !self.repaint_requested() && before == Some(now) {
                break;
            }
            before = Some(now);
        }
        self
    }

    /// What [`Fixture::settle`] compares between two frames.
    fn signature(&self) -> (Rect, Option<Id>, usize) {
        (self.shown, self.root_id(), self.tree.node_count())
    }

    /// The node by key, with its bounds, when the latest tree has it.
    pub fn target(&self, node: NodeKey) -> Option<Target> {
        Some(Target { node, rect: self.tree.bounds_of(node)? })
    }

    /// The nodes of `wanted` in tree order: depth first from the root, children in their declared order. `by_label`
    /// takes the first match in this order, so repeated labels resolve to the first on screen.
    fn in_tree_order(&self, wanted: &HashSet<NodeKey>) -> Vec<NodeKey> {
        let mut ordered = Vec::with_capacity(wanted.len());
        let mut pending: Vec<NodeKey> = self.tree.root_key().into_iter().collect();
        while let Some(key) = pending.pop() {
            if wanted.contains(&key) {
                ordered.push(key);
            }
            pending.extend(self.tree.children_of(key).into_iter().rev());
        }
        ordered
    }

    /// The nodes of `role` in tree order.
    pub fn by_role(&self, role: Role) -> Vec<Target> {
        let wanted: HashSet<NodeKey> = self.tree.with_role(role).into_iter().collect();
        self.in_tree_order(&wanted).into_iter().filter_map(|node| self.target(node)).collect()
    }

    /// The sub-node of `part` below the component `component`.
    pub fn part(&self, component: Id, part: impl Into<PartRef>) -> Option<Target> {
        let id = crate::runtime::access::sub_node_id(component, part.into());
        self.target(NodeKey::of(id))
    }

    /// The piece of `target` that can be seen (`target` ∩ the clip of the arena the shown component is in), where a
    /// press on it lands; `None` when none of it is visible. A part past the window's edge is pressed on its visible
    /// piece, and one wholly past it cannot be pressed.
    pub fn visible(&self, target: &Target) -> Option<Target> {
        let clip = self.root_id().and_then(|root| crate::runtime::pointer::arena_clip(self.ctx(), root));
        let rect = clip.map_or(target.rect, |clip| target.rect.intersect(clip));
        (rect.width() >= 0.0 && rect.height() >= 0.0).then_some(Target { node: target.node, rect })
    }

    /// The frames of `frames`, one pass each.
    fn play(&mut self, frames: Vec<injected::Frame>) -> &mut Self {
        for events in frames {
            self.frame(events);
        }
        self
    }

    /// Press on `target`.
    pub fn press(&mut self, target: &Target) -> &mut Self {
        let at = target.center();
        self.frame(vec![super::pointer::moved(at)]);
        self.frame(vec![injected::button(at, egui::PointerButton::Primary, true, self.frames.held())])
    }

    /// Release at the middle of `target`.
    pub fn release(&mut self, target: &Target) -> &mut Self {
        self.frame(vec![injected::button(target.center(), egui::PointerButton::Primary, false, self.frames.held())])
    }

    /// Press on `target`, move by `by` in four steps, release.
    pub fn drag(&mut self, target: &Target, by: Vec2) -> &mut Self {
        self.drag_at(target.center(), by)
    }

    /// A drag from the point `from` by `by`: the same frames as [`Fixture::drag`], for a point that is no target.
    pub fn drag_at(&mut self, from: Pos2, by: Vec2) -> &mut Self {
        self.frame(vec![super::pointer::moved(from)]);
        self.frame(vec![injected::button(from, egui::PointerButton::Primary, true, self.frames.held())]);
        for step in 1..=4 {
            self.frame(vec![super::pointer::moved(from + by * (step as f32 / 4.0))]);
        }
        self.frame(vec![injected::button(from + by, egui::PointerButton::Primary, false, self.frames.held())]);
        self.frame(Vec::new())
    }

    /// A key press and release with `modifiers` and the ones [`Fixture::hold`] keeps, as a keyboard reports them:
    /// the modifiers `modifiers` adds go down in the press's frame, the key comes up in the next, and a last frame
    /// returns to the held ones when `modifiers` added any.
    pub fn key(&mut self, key: Key, modifiers: Modifiers) -> &mut Self {
        let held = self.frames.held();
        let pressed = held | modifiers;
        let added = pressed != held;
        let down = added.then(|| injected::modifiers_changed(pressed)).into_iter().chain([injected::key_press(key, pressed)]).collect();
        let mut frames = vec![down, vec![injected::key_release(key, pressed)]];
        if added {
            frames.push(vec![injected::modifiers_changed(held)]);
        }
        self.play(frames)
    }

    /// An AccessKit action on `target`.
    pub fn access(&mut self, kind: AccessActionKind, target: &Target) -> &mut Self {
        self.frame(vec![fixture::access_request_node(kind, target.node)])
    }
}
