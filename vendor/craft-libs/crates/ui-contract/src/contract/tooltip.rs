//! `contract::tooltip`: the one step-16 function that shows every tooltip (3.4, 15.5).
//!
//! A tooltip shows after one delay while the pointer rests on the component, or on keyboard focus after the same
//! delay, and at once while a neighbour's tooltip was hiding a moment ago. A press, a menu that owns keys and a
//! running drag hide it.
//!
//! A component with no tooltip shows its own label as the tooltip when its type declares `Component::SHOWS_LABEL`
//! false (or an instance does, through `Component::shows_label`): no text paints that name, inside a field or not. A
//! component with no label of its own is named by its field label, which is on screen, and shows none.
//! A component that paints its label shows it whole as the tooltip when the paint cut it. A canvas control shows no
//! label as its tooltip: its rect is the canvas, and its parts carry their own tooltips.
//!
//! A control's own tooltip of several lines sets them apart: its name in semibold, what it does, and in muted text why it
//! is off ([`TipWords`]).

use super::cx::{Decls, PartExtras};
use super::overlay::{self, Anchor, Layer, Overlay, Place};
use super::{Common, Component, Cx, Props as _, Show, TipFn, Tooltip, TooltipAt, TooltipSpec, TooltipWhen};
use crate::primitives::sensing::PartDecl;
use crate::primitives::{TextLayout, TextRun, Wrap};
use crate::runtime::access::scope::LabelPatch;
use crate::runtime::access::{Access, Name};
use crate::runtime::egui::memory as store;
use crate::runtime::egui::{areas, pass, repaint};
use crate::runtime::env::Env;
use crate::runtime::memory::{self, sub};
use crate::runtime::motion;
use crate::runtime::pass_state;
use crate::runtime::{drag, frame, pointer};
use crate::style::{ComponentStyle, Flags, Span, StyleColor, StyleCx, SurfaceKind, SurfaceLook};
use craft_behavior::PartRef;
use craft_behavior::overlay::{Align, Side};
use craft_behavior::{Metrics, OwnerClass};
use craft_theme::Stateful;
use egui::{Rect, Ui, Vec2};

/// Seconds the pointer rests on a component before its tooltip shows.
pub(in crate) const DELAY: f64 = 0.6;
/// Seconds after a tooltip hides during which the next one shows at once.
pub(in crate) const GRACE: f64 = 0.3;

#[derive(Clone, Copy, Default)]
struct TipState {
    since: Option<f64>,
    shown: bool,
    /// The part the tooltip belongs to; `None` for the component's own.
    subject: Option<PartRef>,
}

/// When the last tooltip of the context hid.
#[derive(Default)]
pub(crate) struct Grace(Option<f64>);

/// What step 16 hands the tooltip: the component's facts and the pass's `Ui`.
pub(crate) struct TipIn<'a> {
    pub(in crate) ui: &'a Ui,
    pub(in crate) env: &'a Env,
    /// The rich content closure of `show_with_tip`.
    pub(in crate) rich: Option<TipFn<'a>>,
    /// The parts the component declared this pass, with their tooltips.
    pub(in crate) parts: &'a Decls,
    /// The instance's `shows_label` fact.
    pub(in crate) shows_label: bool,
    /// The type is a canvas control (`Meta::CANVAS_CONTROL`): its label is never its tooltip.
    pub(in crate) canvas_control: bool,
    /// The validity message no enclosing container shows as its status line (step 16's report).
    pub(in crate) message: Option<String>,
}

/// The text a tooltip shows for `spec`: the disabled text while disabled.
fn spec_text(ctx: &egui::Context, env: &crate::runtime::env::EnvView<'_>, spec: &TooltipSpec, enabled: bool) -> String {
    count_text(ctx);
    resolve_spec(env, spec, enabled)
}

/// Counts a tooltip text built in this pass.
fn count_text(ctx: &egui::Context) {
    #[cfg(feature = "testing")]
    crate::runtime::measure::count_tip_text(ctx);
    #[cfg(not(feature = "testing"))]
    let _ = ctx;
}

/// [`spec_text`] without the count, for a builder that counted its text already, or one that is no tooltip (a
/// component's `tooltip_text`).
pub(crate) fn resolve_spec(env: &crate::runtime::env::EnvView<'_>, spec: &TooltipSpec, enabled: bool) -> String {
    let label = match (&spec.disabled_text, enabled) {
        (Some(disabled), false) => disabled,
        _ => &spec.text,
    };
    env.resolve(label).as_str().to_owned()
}

/// What a tooltip says.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TipWords {
    /// The text.
    said: String,
    /// Why the control is off.
    off: Option<String>,
    /// The text is of a control: with more than its name to say, the name, which is the first line, stands out.
    control: bool,
}

impl TipWords {
    /// A tooltip of `text` alone.
    fn plain(text: String) -> Self {
        TipWords { said: text, ..TipWords::default() }
    }

    /// All of it, a line each.
    fn text(&self) -> String {
        self.off.as_ref().map_or_else(|| self.said.clone(), |off| format!("{}\n{off}", self.said))
    }

    /// The parts that stand apart, in reading order: the name, what else is said, and why the control is off.
    fn runs(&self) -> impl Iterator<Item = TextRun<'_>> {
        let (name, more) = match self.said.split_once('\n').filter(|_| self.control) {
            Some((name, more)) => (name, Some(more)),
            None => (self.said.as_str(), None),
        };
        let strong = more.is_some() || self.off.is_some();
        let name = if strong { Span::new(name).strong() } else { Span::new(name) };
        let off = self.off.as_deref().map(|off| Span::new(off).muted());
        let spans = [Some(name), more.map(Span::new), off].into_iter().flatten();
        spans.map(|span| TextRun::spans(vec![span]).wrap(Wrap::Wrap))
    }

    /// The top of each part laid out as `parts`, and the foot of the last: baselines of neighbouring parts stand `pitch`
    /// apart, whatever room the fonts of a part's line take.
    fn tops(parts: &[TextLayout], pitch: f32) -> (Vec<f32>, f32) {
        let (mut tops, mut foot, mut baseline) = (Vec::new(), 0.0, None);
        for part in parts {
            let top = baseline.map_or(0.0, |last: f32| last + pitch - part.first_baseline);
            let rows = &part.galley.rows;
            let below = rows.first().zip(rows.last()).map_or(0.0, |(first, last)| last.pos.y - first.pos.y);
            baseline = Some(top + part.first_baseline + below);
            foot = top + part.size().y;
            tops.push(top);
        }
        (tops, foot)
    }
}

/// What the component's own tooltip says, or `None` when it has none: its validity message when no container
/// shows it (`message`); else a base text with the bound command's chord, and the bound command's hint on a line
/// after it; else, with no base text, the hint alone with the chord. The base is the tooltip's text, or its disabled
/// text while disabled, whose lines after the first say why, as the tooltip's `reason` and the hint of a command that is
/// off do; else the full label when the paint cut it, or its own label when the component declares it
/// paints no label (`shows_label`), its face dropped the label (`PaintRecord::label_dropped`) or its command has a
/// hint that is not shown alone (`CommandState::hint_alone`).
///
/// A canvas control (`canvas_control`) never shows its label: its rect is the canvas it is shown over, not a face of
/// its own, so the label would show wherever the pointer rests on the page ("Rulers margins" over a whole page). Its
/// parts name themselves with their own tooltips (a margin edge's "Left Margin").
fn text_of(core: &super::CxCore<'_>, shows_label: bool, canvas_control: bool, message: Option<&str>) -> Option<TipWords> {
    count_text(&core.ctx);
    if let Some(message) = message {
        return Some(TipWords::plain(message.to_owned()));
    }
    let hint = core.command.as_deref().and_then(|command| command.hint.as_deref()).filter(|hint| !hint.is_empty());
    let enabled = core.resolved.enabled;
    let mut why: Vec<String> = Vec::new();
    let base = match core.resolved.tooltip.map(|tooltip| tooltip.spec()) {
        Some(spec) => {
            let mut text = resolve_spec(&core.env, spec, enabled);
            if !enabled
                && spec.disabled_text.is_some()
                && let Some((name, more)) = text.split_once('\n')
            {
                why.push(more.to_owned());
                text = name.to_owned();
            }
            why.extend(spec.reason.as_ref().filter(|_| !enabled).map(|reason| core.env.resolve(reason).as_str().to_owned()));
            Some(text)
        }
        None if canvas_control => return None,
        None => {
            let paint = core.paint.borrow();
            // A hint shown alone (`CommandState::hint_alone`) does not bring the label that shows whole with it.
            let alone = hint.is_some() && core.command.as_deref().is_some_and(|command| command.hint_alone);
            let unpainted = !shows_label || paint.label_dropped || (hint.is_some() && !alone);
            paint.elided.clone().or_else(|| (unpainted && !core.resolved.label.is_empty()).then(|| core.resolved.label.to_owned()))
        }
    };
    let command = core.command.as_deref();
    let platform = crate::runtime::windows::os_of(&core.ctx);
    let chorded = |text: &str| match command.and_then(|command| command.chord.as_ref()) {
        Some(chord) => with_chord(text, chord, platform),
        None => text.to_owned(),
    };
    let said = match (base, hint) {
        (Some(base), Some(hint)) if enabled => format!("{}\n{hint}", chorded(&base)),
        (Some(base), hint) => {
            why.extend(hint.map(str::to_owned));
            chorded(&base)
        }
        (None, Some(hint)) => chorded(hint),
        (None, None) => return None,
    };
    Some(TipWords { said, off: (!why.is_empty()).then(|| why.join("\n")), control: true })
}

/// A tooltip's text with the chord that does the same, as every tooltip shows a key: "Hide Layers (⌘,)". In a text of
/// several lines the first is the name, and the chord follows it.
pub fn with_chord(base: &str, chord: &craft_keymap::Chord, os: craft_keymap::Platform) -> String {
    let (name, more) = base.split_at(base.find('\n').unwrap_or(base.len()));
    format!("{name} ({}){more}", chord.display(os))
}

/// The tooltip of a member of a collection's run (`Collection::MEMBERS`) the pointer rests on: shown by the
/// collection's step 16 as a part's, under the collection's timer, with the member's part as its subject.
pub(crate) struct MemberTip {
    pub(in crate) part: PartRef,
    pub(in crate) spec: TooltipSpec,
    pub(in crate) rect: Rect,
    pub(in crate) pressed: bool,
}

/// A part's tooltip, for the part the pointer is over or the keyboard is on.
struct PartTip<'a> {
    part: PartRef,
    spec: &'a TooltipSpec,
    rect: Rect,
    hovered: bool,
}

/// The part whose tooltip shows: the hovered one with a tooltip, else the keyboard's active part.
fn part_tip<'a>(core: &super::CxCore<'_>, parts: &'a Decls) -> Option<PartTip<'a>> {
    let tip = |decl: &PartDecl, extras: &'a PartExtras, hovered: bool| {
        let part = PartRef { key: decl.key, index: decl.index };
        let rect = core.results.get(&(part.key, part.index))?.rect;
        Some(PartTip { part, spec: extras.tooltip.as_ref()?.spec(), rect, hovered })
    };
    let hovered = parts.iter().find_map(|(decl, extras)| {
        let result = core.results.get(&(decl.key, decl.index))?;
        if result.hovered { tip(decl, extras, true) } else { None }
    });
    hovered.or_else(|| {
        let active = core.active.filter(|_| core.state.flags.contains(Flags::FOCUS_VISIBLE))?;
        parts.iter().find(|(decl, _)| decl.key == active.key && decl.index == active.index).and_then(|(decl, extras)| tip(decl, extras, false))
    })
}

/// Step 16, after the component's report: advances the component's tooltip timer and shows its tooltip, or the
/// tooltip of the part the pointer or the keyboard is on.
pub(crate) fn run(core: &super::CxCore<'_>, input: TipIn<'_>) {
    // A hovered part's tooltip, else the hovered member's, else the keyboard's active part's.
    let part = match (part_tip(core, input.parts), &core.member_tip) {
        (Some(tip), _) if tip.hovered => Some(tip),
        (_, Some(member)) => Some(PartTip { part: member.part, spec: &member.spec, rect: member.rect, hovered: true }),
        (tip, None) => tip,
    };
    let member_pressed =
        core.member_tip.as_ref().filter(|member| part.as_ref().is_some_and(|tip| tip.part == member.part)).map(|member| member.pressed);
    let keyboard = core.state.flags.contains(Flags::FOCUS_VISIBLE);
    let (spec, rect, hovered, subject) = match &part {
        Some(part) => (Some(part.spec), part.rect, part.hovered || keyboard, Some(part.part)),
        None => (core.resolved.tooltip.map(Tooltip::spec), core.rect, core.response.hovered() || keyboard, None),
    };
    let (shows_label, canvas_control, message) = (input.shows_label, input.canvas_control, input.message.as_deref());
    let text = || match &part {
        Some(part) => Some(TipWords::plain(spec_text(&core.ctx, &core.env, part.spec, core.resolved.enabled))),
        None => text_of(core, shows_label, canvas_control, message),
    };
    let call = TipCall {
        ctx: &core.ctx,
        owner: core.memory.owner(),
        id: core.id,
        env: input.env,
        layer: input.ui.layer_id(),
        rect,
        text: &text,
        rich: if part.is_some() { None } else { input.rich },
        spec,
        at_pointer: false,
        wants_input: hovered,
        pressed: member_pressed.unwrap_or_else(|| core.press.phase.is_press()),
        subject,
        describes: subject.is_none().then_some(core.id),
    };
    show_tip(call);
}

/// Shows `tooltip` for a raw egui response during the app migration: the same delay, grace and placement as a
/// component's tooltip, none of its pipeline.
pub(in crate) fn attach(response: &egui::Response, tooltip: &Tooltip) {
    let ctx = &response.ctx;
    let Some(env) = Env::root_of(ctx) else { return };
    memory::register_owner(ctx, response.id);
    let spec = tooltip.spec();
    let text = || Some(TipWords::plain(spec_text(ctx, &env.view(), spec, response.enabled())));
    let call = TipCall {
        ctx,
        owner: response.id,
        id: response.id,
        env: &env,
        layer: response.layer_id,
        rect: response.rect,
        text: &text,
        rich: None,
        spec: Some(spec),
        at_pointer: false,
        wants_input: response.hovered() || response.has_focus(),
        pressed: crate::runtime::egui::response::is_pressed(response),
        subject: None,
        describes: Some(response.id),
    };
    show_tip(call);
}

/// Shows `tip` at the pointer for a surface whose tips have no part of their own (a canvas tool's hover tip): the same
/// delay, grace, look and hiding as a component's tooltip, placed at the pointer whatever the tip's `at` says.
///
/// `owner` is the component whose memory keeps the timer. `at` is where the pointer rests in `ui`'s layer, `None` once
/// it left; `pressed` is a press or drag that hides the tip. With no tip, a tip shown hides.
pub fn at_pointer(ui: &Ui, owner: egui::Id, tip: Option<&Tooltip>, at: Option<egui::Pos2>, pressed: bool) {
    let ctx = ui.ctx();
    let env = Env::of(ui);
    let spec = tip.map(Tooltip::spec);
    let text = || spec.map(|spec| TipWords::plain(spec_text(ctx, &env.view(), spec, true)));
    let call = TipCall {
        ctx,
        owner,
        id: sub(owner, "pointer tip"),
        env: &env,
        layer: ui.layer_id(),
        rect: Rect::from_center_size(at.unwrap_or_default(), Vec2::ZERO),
        text: &text,
        rich: None,
        spec,
        at_pointer: true,
        wants_input: at.is_some(),
        pressed,
        subject: None,
        describes: Some(owner),
    };
    show_tip(call);
}

/// What `show_tip` shows a tooltip from.
struct TipCall<'a> {
    ctx: &'a egui::Context,
    /// Whose memory holds the timer: the component, or the raw response.
    owner: egui::Id,
    id: egui::Id,
    env: &'a Env,
    /// The layer the rect is in.
    layer: areas::Layer,
    /// The rect the tooltip hangs from, in the layer's space.
    rect: Rect,
    /// Builds the text; `show_tip` calls it only for a tooltip that is wanted or shown.
    text: &'a dyn Fn() -> Option<TipWords>,
    rich: Option<TipFn<'a>>,
    spec: Option<&'a TooltipSpec>,
    /// The tooltip shows at the pointer whatever its spec's `at` says.
    at_pointer: bool,
    /// The pointer rests on the subject or the keyboard is on it.
    wants_input: bool,
    pressed: bool,
    subject: Option<PartRef>,
    /// The node the tooltip describes; `None` for a part's tooltip.
    describes: Option<egui::Id>,
}

fn show_tip(call: TipCall<'_>) {
    let TipCall { ctx, owner, id, env, layer: rect_layer, rect, text: build, rich, spec, at_pointer, wants_input, pressed, subject, describes } =
        call;
    let state_id = sub(id, "tip_state");
    let built = std::cell::OnceCell::new();
    let text = || built.get_or_init(build).as_ref();
    let wants = wants_input && (rich.is_some() || text().is_some());
    // A component no pointer or keyboard wants a tooltip of, with no timer or fading layer left from before, has
    // nothing to advance.
    if !wants && !store::exists::<TipState>(ctx, state_id) {
        return;
    }
    let now = frame::clock(ctx);
    let mut state = store::take::<TipState>(ctx, state_id).unwrap_or_else(|| {
        memory::adopt::<TipState>(ctx, owner, state_id);
        TipState::default()
    });
    if state.subject != subject {
        state = TipState { subject, ..TipState::default() };
    }
    let when_now = spec.is_some_and(|spec| spec.when == TooltipWhen::Now);
    let screen = areas::layer_to_screen(ctx, rect_layer) * rect;
    let suppressed = pressed || overlay_blocks(ctx, screen.center()) || pointer::press_captured(ctx) || drag::running(ctx);
    if wants {
        state.since.get_or_insert(now);
    } else {
        state.since = None;
    }
    let due = state.since.map(|since| since + if when_now { 0.0 } else { DELAY });
    let in_grace = pass_state::with::<Grace, _>(ctx, |grace| grace.0.is_some_and(|hid| now - hid < GRACE));
    let show = wants && !suppressed && due.is_some_and(|due| now >= due || in_grace);
    if let (Some(due), true, false) = (due, wants, show)
        && !suppressed
        && due > now
    {
        repaint::request_after(ctx, pass::current_viewport(ctx), due - now);
    }
    if state.shown && !show {
        pass_state::with::<Grace, _>(ctx, |grace| grace.0 = Some(now));
    }
    state.shown = show;
    let tip_id = sub(id, "tip");
    let presence = motion::layer_presence(ctx, tip_id, owner, env.motion, show, overlay_motion());
    if state.shown || state.since.is_some() || presence.visible {
        store::put(ctx, state_id, state);
    }
    if !presence.visible {
        overlay::forget_layer(ctx, tip_id, owner);
        return;
    }
    let at_pointer = at_pointer || spec.is_some_and(|spec| spec.at == TooltipAt::Pointer);
    let place = if at_pointer {
        Place::anchored(Anchor::Pointer, Side::Below, Align::Start)
    } else {
        Place::anchored(Anchor::Rect(rect), Side::Below, Align::Start)
    };
    let tooltip = Overlay::tooltip().place(place);
    let layer = Layer {
        id: tip_id,
        owner,
        overlay: &tooltip,
        anchor: areas::layer_to_screen(ctx, rect_layer) * rect,
        env,
        exiting: !show,
        fade: presence.t,
        size: None,
        region: None,
    };
    let mut rich = rich;
    overlay::host(ctx, &layer, &mut |ui| match rich.take() {
        Some(content) => content(ui),
        None => {
            if let Some(words) = text() {
                let tip = TipText { common: Common::default(), words: words.clone() }.id_salt(tip_id).show(ui);
                if let Some(node) = describes {
                    // The described control's node was written earlier in the pass; the relation joins it.
                    let patch = LabelPatch::DescribedBy { node, label: tip.id };
                    crate::runtime::egui::access::write_label_patch(ctx, &patch);
                }
            }
        }
    });
}

fn overlay_motion() -> motion::MotionSpec {
    motion::spec::OPEN_FADE
}

/// Whether a menu owns the keys: tooltips stay hidden then.
/// An open menu blocks the tooltips of what lies outside it; its own rows keep theirs. A popup of any kind blocks that of
/// the control it was opened from, which would lie over its first rows.
fn overlay_blocks(ctx: &egui::Context, at: egui::Pos2) -> bool {
    crate::runtime::overlay::class_open_away_from(ctx, OwnerClass::Menu, at) || crate::runtime::overlay::popup_opened_from(ctx, at)
}

/// The look of a tooltip card.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub(in crate) struct TipStyle {
    #[style(surface)]
    surface: SurfaceLook,
    #[style(metrics)]
    metrics: Metrics,
    /// Between the lines of the name, what the control does and why it is off: a line of the label role and
    /// `space.gap.tight`.
    pitch: f32,
}

/// The text of a tooltip, on a popup surface.
#[derive(crate::contract::Component)]
#[component(sample = TipText::sample)]
pub(crate) struct TipText {
    #[common]
    common: Common,
    words: TipWords,
}

impl TipText {
    fn sample() -> Self {
        TipText { common: Common::default(), words: TipWords::plain("Hides the layer".to_owned()) }
    }
}

impl Component for TipText {
    const ROLE: super::Role = super::Role::TOOLTIP;
    const PARTS: bool = false;
    const INPUT: craft_behavior::Input = craft_behavior::Input::Display;
    type Style = TipStyle;
    type Output = egui::Response;

    fn style(cx: &StyleCx<'_>, _: TipTextStyleKey) -> TipStyle {
        let fill = StyleColor(cx.surface(SurfaceKind::Popup).fill);
        let mut metrics = cx.control().metrics();
        // A control's least height keeps its one line clear of its edges; several lines need as much as at the sides.
        let clear = metrics.padding.start;
        metrics.padding.top = metrics.padding.top.max(clear);
        metrics.padding.bottom = metrics.padding.bottom.max(clear);
        let pitch = cx.tokens.typography.label.line_height + cx.tokens.space.gap.tight;
        TipStyle { surface: SurfaceLook::new(Stateful::new(fill)).kind(SurfaceKind::Popup), metrics, pitch }
    }

    fn measure(&mut self, cx: &super::MeasureCx<'_, Self>) -> Vec2 {
        let parts: Vec<TextLayout> = self.words.runs().map(|run| cx.layout(&run)).collect();
        let width = parts.iter().map(|part| part.size().x).fold(0.0, f32::max);
        Vec2::new(width, TipWords::tops(&parts, cx.style.pitch).1)
    }

    fn sense(&self) -> craft_behavior::Sense {
        craft_behavior::Sense::empty()
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.name(Name::Text(self.words.text()));
    }

    fn paint(&mut self, ui: &mut super::PaintUi<'_>, cx: &Cx<'_, Self>) {
        let (rect, draw): (Rect, _) = (cx.content_rect, ui.draw());
        let parts: Vec<TextLayout> = self.words.runs().map(|run| draw.layout(&run, rect.width())).collect();
        for ((run, part), top) in self.words.runs().zip(&parts).zip(TipWords::tops(&parts, cx.style.pitch).0) {
            // In a room as high as itself: a single line would stand in the middle of a higher one.
            draw.text(Rect::from_min_size(rect.min + egui::vec2(0.0, top), egui::vec2(rect.width(), part.size().y)), &run);
        }
    }

    fn finish(self, cx: Cx<'_, Self>) -> egui::Response {
        cx.response.clone()
    }
}
