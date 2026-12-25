//! The tooltip of a control that paints no label: its own label shows there, inside a field or not; a control named
//! only by its field label shows none, and the field's label stays where it was. A bound command's hint is the
//! tooltip's second line, and makes a disabled control a focus stop that shows it.

use super::kit::PlainStyle;
use egui::{Id, Key, Modifiers, Pos2, Rect, Response, Ui, Vec2};
use halopdf_behavior::Sense;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::tooltip::DELAY;
use halopdf_ui::contract::{
    CommandSet, Common, Component, Cx, GlyphLabel, LabelKind, MeasureCx, Props as _, Role, Show as _, ShowContainer as _, SideLabel,
};
use halopdf_ui::form::Field;
use halopdf_ui::runtime::commands::CommandState;
use halopdf_ui::style::StyleCx;
use halopdf_ui::testing::pointer::moved;
use halopdf_ui::testing::{Fixture, trial};
use halopdf_ui::tile_grid::{CaptionPlace, Tile};
use std::cell::Cell;
use std::rc::Rc;

/// A mark that paints no text.
#[derive(halopdf_ui::contract::Component)]
struct Mark {
    #[common]
    common: Common,
}

impl Component for Mark {
    const ROLE: Role = Role::IMAGE;
    const SHOWS_LABEL: bool = false;
    type Style = PlainStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: MarkStyleKey) -> PlainStyle {
        PlainStyle::default()
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::splat(24.0)
    }

    fn sense(&self) -> Sense {
        Sense::HOVER
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// The texts the pointer's rest on what `show` shows (it returns its rect) adds after the tooltip delay.
fn texts_added_by_hover(show: impl Fn(&mut Ui) -> Rect + 'static) -> Vec<String> {
    texts_added_by_hover_in(show, |_| {})
}

/// [`texts_added_by_hover`] in a fixture `prepare` sets up first (the state of a command).
fn texts_added_by_hover_in(show: impl Fn(&mut Ui) -> Rect + 'static, prepare: impl FnOnce(&mut Fixture)) -> Vec<String> {
    let at = Rc::new(Cell::new(Rect::NOTHING));
    let seen = Rc::clone(&at);
    let mut fixture = Fixture::new(move |ui| seen.set(show(ui)));
    prepare(&mut fixture);
    fixture.settle();
    // A cut run carries its full text too: runs are told apart by whether they are cut.
    let before: Vec<(String, bool)> = fixture.texts().iter().map(|run| (run.text.clone(), run.elided)).collect();
    let placed: Vec<(String, Rect)> = fixture.texts().iter().map(|run| (run.text.clone(), run.rect)).collect();
    fixture.frame(vec![moved(at.get().center())]);
    fixture.advance(DELAY);
    fixture.settle();
    // The tooltip shows on its own layer: every text shown before stays where it was, a field's label included.
    for shown in &placed {
        assert!(
            fixture.texts().iter().any(|run| run.text == shown.0 && run.rect == shown.1),
            "{:?} stays at {:?} under the tooltip",
            shown.0,
            shown.1
        );
    }
    let after = fixture.texts().iter().map(|run| (run.text.clone(), run.elided));
    after.filter(|run| !before.contains(run)).map(|(text, _)| text).collect()
}

/// A mark in the field "Layer", with `own` as its own label.
fn mark_in_field(own: Option<&'static str>) -> Vec<String> {
    texts_added_by_hover(move |ui| {
        let shown = Field::new("Layer").show(ui, |ui, _| {
            let mark = Mark { common: Common::new() };
            let mark = match own {
                Some(label) => mark.label(label),
                None => mark,
            };
            mark.show(ui).rect
        });
        shown.inner.unwrap_or(Rect::NOTHING)
    })
}

/// A mark in the field "Leading", whose label shows as a glyph at the row's start, with `hint` as its tooltip.
fn glyph_label(hint: Option<&'static str>) -> Vec<String> {
    texts_added_by_hover(move |ui| {
        let side = SideLabel::new().kind(LabelKind::Glyph(GlyphLabel::text("A")));
        let side = match hint {
            Some(hint) => side.tooltip(hint),
            None => side,
        };
        Field::new("Leading").side(side).show(ui, |ui, _| Mark { common: Common::new() }.show(ui));
        // The glyph sits at the start of the row.
        Rect::from_min_size(Pos2::ZERO, Vec2::new(8.0, 24.0))
    })
}

#[trial]
fn a_control_that_paints_no_label_shows_its_own_label_as_tooltip() {
    assert_eq!(mark_in_field(Some("Lock")), ["Lock"], "a mark with its own label shows it inside a field");
    assert!(mark_in_field(None).is_empty(), "a mark the field names shows no tooltip");

    let tile = texts_added_by_hover(|ui| {
        let rect = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::splat(96.0));
        Tile::new("Harbour at dusk").caption(CaptionPlace::None).show_at(ui, rect);
        rect
    });
    assert_eq!(tile, ["Harbour at dusk"], "a tile with no caption shows its name");

    let long = "Harbour at dusk, seen from the lighthouse on the northern breakwater";
    let cut = texts_added_by_hover(move |ui| {
        let rect = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(96.0, 128.0));
        Tile::new(long).show_at(ui, rect);
        rect
    });
    assert_eq!(cut, [long], "a tile whose caption is cut shows its whole name");

    assert_eq!(glyph_label(None), ["Leading"], "a glyph label shows its name");
    assert_eq!(glyph_label(Some("Leading (1/1000 em)")), ["Leading (1/1000 em)"], "a glyph label's tooltip replaces its name");
}

const SPOT: halopdf_behavior::PartKey = halopdf_behavior::PartKey::new("spot");

/// A layer of pointer-only spots over content it does not paint (comments over a page): it takes no room of its own,
/// is shown at a rect, and each spot carries a tip.
#[derive(halopdf_ui::contract::Component)]
struct Spots {
    #[common]
    common: Common,
    spot: Rect,
    at: halopdf_ui::contract::TooltipAt,
}

impl Component for Spots {
    const ROLE: Role = Role::GROUP;
    type Style = PlainStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: SpotsStyleKey) -> PlainStyle {
        PlainStyle::default()
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::ZERO
    }

    fn parts(&mut self, _: Rect, cx: &mut halopdf_ui::contract::PartsCx<'_, Self>) {
        let tip = halopdf_ui::contract::TooltipSpec::new(halopdf_ui::runtime::env::Label::from("Alpha\nUnchecked comment")).at(self.at);
        let _ =
            cx.part(SPOT, self.spot).sense(Sense::CLICK | Sense::CONTEXT_CLICK | Sense::DRAG).tooltip(tip).pointer_only("a panel reaches the spots");
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// A part's tip shows when the pointer rests on the part, hung from the part or from the pointer, also on a component
/// that takes no room of its own and is shown at a rect.
#[trial]
fn a_part_tip_shows_on_a_rest_on_the_part() {
    use halopdf_ui::contract::TooltipAt;
    for at in [TooltipAt::Pointer, TooltipAt::Control] {
        let spot = Rect::from_min_size(Pos2::new(60.0, 60.0), Vec2::splat(30.0));
        let added = texts_added_by_hover(move |ui| {
            Spots { common: Common::new(), spot, at }.show_at(ui, Rect::from_min_size(Pos2::ZERO, Vec2::splat(200.0)));
            spot
        });
        assert!(added.iter().any(|text| text.contains("Alpha")), "the spot's tip shows ({at:?}): {added:?}");
    }
}

/// The command the hint trials bind: an app command with a chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, CommandSet)]
#[command(prefix = "tooltipHintTrial")]
#[non_exhaustive]
enum HintCommand {
    #[command(label = "Bold", default = "Cmd+B", modal = "always")]
    Bold,
}

const HINT: &str = "Make the selected text heavier";

/// The lines of the texts `added` holds, in order: a run with a line break counts as its lines.
fn lines(added: &[String]) -> Vec<String> {
    added.iter().flat_map(|text| text.lines().map(str::to_owned)).filter(|line| !line.is_empty()).collect()
}

#[trial]
fn a_command_hint_is_the_tooltips_second_line() {
    let button = || {
        |ui: &mut Ui| {
            ui.add_space(20.0);
            Button::command(HintCommand::Bold).show(ui).rect
        }
    };
    let hinted = texts_added_by_hover_in(button(), |fixture| {
        fixture.command_state(HintCommand::Bold, CommandState::new().hint(HINT));
    });
    let shown = lines(&hinted);
    assert_eq!(shown.len(), 2, "the tooltip has two lines: {shown:?}");
    assert!(shown[0].contains("Bold") && shown[0] != "Bold", "the first is the label with its chord added: {shown:?}");
    assert!(shown[1].contains(HINT), "the second is the hint: {shown:?}");

    let plain = texts_added_by_hover_in(button(), |fixture| {
        fixture.command_state(HintCommand::Bold, CommandState::new());
    });
    assert!(plain.is_empty(), "with no hint a button that paints its label shows no tooltip: {plain:?}");
}

/// The tooltip of a control that is off says its name, what it does and why it is off as three runs, their lines evenly set,
/// however the control says why: by its command's hint, by the tooltip's reason, or by its disabled text.
#[trial]
fn a_disabled_controls_tooltip_sets_its_name_its_use_and_its_reason_apart() {
    use halopdf_ui::contract::TooltipSpec;
    const USE: &str = "Bold\nMakes the letters heavier";
    const WHY: &str = "Select some text first";
    type Show = fn(&mut Ui) -> Rect;
    let cases: [(Show, bool); 3] = [
        (|ui| Button::command(HintCommand::Bold).tooltip(USE).show(ui).rect, true),
        (|ui| Button::new("B").enabled(false).tooltip(TooltipSpec::new(USE).reason(WHY)).show(ui).rect, true),
        (|ui| Button::new("B").enabled(false).tooltip(TooltipSpec::new("Bold").disabled_text("Bold\nSelect some text first")).show(ui).rect, false),
    ];
    for (at, (show, three)) in cases.into_iter().enumerate() {
        let place = Rc::new(Cell::new(Rect::NOTHING));
        let seen = Rc::clone(&place);
        let mut fixture = Fixture::new(move |ui| seen.set(show(ui)));
        fixture.command_state(HintCommand::Bold, CommandState::new().enabled(false).hint(WHY));
        fixture.settle();
        let before = fixture.texts().len();
        fixture.frame(vec![moved(place.get().center())]);
        fixture.advance(DELAY);
        fixture.settle();
        let runs: Vec<(String, f32)> = fixture.texts()[before..].iter().map(|run| (run.text.clone(), run.baseline)).collect();
        assert_eq!(runs.len(), if three { 3 } else { 2 }, "case {at}: {runs:?}");
        assert!(runs[0].0.starts_with("Bold") && !runs[0].0.contains('\n'), "case {at}: the name first: {runs:?}");
        assert!(runs.last().is_some_and(|(text, _)| text == WHY), "case {at}: why it is off last: {runs:?}");
        let steps: Vec<f32> = runs.windows(2).map(|pair| pair[1].1 - pair[0].1).collect();
        assert!(steps.iter().all(|step| *step > 14.0 && (step - steps[0]).abs() < 0.6), "case {at}: evenly set lines: {steps:?}");
    }
}

/// The stops Tab reaches, in order, among the buttons Before, Bold (disabled, bound to `HintCommand::Bold`) and After,
/// and the texts the tooltip adds once the keyboard rests on Bold.
fn tab_through_disabled(hint: Option<&'static str>) -> (Vec<&'static str>, Vec<String>) {
    let ids = Rc::new(Cell::new([Id::NULL; 3]));
    let seen = Rc::clone(&ids);
    let mut fixture = Fixture::new(move |ui| {
        let before = Button::new("Before").show(ui).id;
        let bold = Button::command(HintCommand::Bold).show(ui).id;
        let after = Button::new("After").show(ui).id;
        seen.set([before, bold, after]);
    });
    let state = CommandState::new().enabled(false);
    fixture.command_state(HintCommand::Bold, hint.map_or(state.clone(), |hint| state.hint(hint)));
    fixture.settle();
    let names = ["Before", "Bold", "After"];
    let mut reached = Vec::new();
    let mut added = Vec::new();
    for _ in 0..3 {
        fixture.key(Key::Tab, Modifiers::NONE);
        fixture.settle();
        let Some(at) = fixture.focused().and_then(|focused| ids.get().iter().position(|id| *id == focused)) else { continue };
        reached.push(names[at]);
        if at == 1 {
            let before: Vec<String> = fixture.texts().iter().map(|run| run.text.clone()).collect();
            fixture.advance(DELAY);
            fixture.settle();
            added = fixture.texts().iter().map(|run| run.text.clone()).filter(|text| !before.contains(text)).collect();
        }
    }
    (reached, added)
}

#[trial]
fn a_disabled_command_with_a_hint_is_a_tab_stop_that_shows_its_reason() {
    let (reached, added) = tab_through_disabled(Some(HINT));
    assert_eq!(reached, ["Before", "Bold", "After"], "Tab reaches the disabled button with a hint");
    assert!(lines(&added).iter().any(|line| line == HINT), "and its tooltip shows the hint on keyboard focus: {added:?}");

    let (reached, _) = tab_through_disabled(None);
    assert_eq!(&reached[..2], ["Before", "After"], "without a hint Tab skips the disabled button");
}

/// The tooltip of a control inside a body (a canvas control over a page body, its tip kept at the screen's bottom
/// edge): its layer is not part of the body's flow, so the body's kept transcript does not check the tip's text. Once
/// it shows, it keeps one rect and every frame runs one pass, none a discard pass for a tip that measured another
/// size.
#[trial]
fn a_tooltip_shown_from_inside_a_body_keeps_its_rect_frame_to_frame() {
    let mut fixture = Fixture::new(|ui| {
        halopdf_ui::layout_components::Stack::new().show(ui, |ui, _| {
            Mark { common: Common::new() }.label("Lock").show_at(ui, Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 380.0)));
        });
    });
    fixture.room(Vec2::new(600.0, 400.0));
    fixture.settle();
    fixture.frame(vec![moved(Pos2::new(300.0, 200.0))]);
    fixture.advance(DELAY);
    fixture.settle();
    assert!(fixture.texts().iter().any(|run| run.text == "Lock"), "the tooltip shows");
    let mut frames = Vec::new();
    for _ in 0..6 {
        fixture.frame(Vec::new());
        frames.push((fixture.passes(), fixture.texts().iter().find(|run| run.text == "Lock").map(|run| run.rect)));
    }
    let first = frames[0].1;
    assert!(first.is_some() && frames.iter().all(|(passes, rect)| *passes == 1 && *rect == first), "one pass a frame and one rect: {frames:?}");
}

/// The tooltip of a control goes while the popup it opened shows, over whose first rows it would lie, and shows on a rest
/// again once that is closed.
#[trial]
fn a_tooltip_goes_while_the_popup_of_its_control_shows() {
    use halopdf_ui::contract::{Bind, Entry};
    use halopdf_ui::pickers::Select;
    use halopdf_ui::testing::pointer::{press, release};
    const TIP: &str = "Picks a number";
    let at = Rc::new(Cell::new(Rect::NOTHING));
    let seen = Rc::clone(&at);
    let mut fixture = Fixture::new(move |ui| {
        let entries = [Entry::new(0u8, "One"), Entry::new(1, "Two")];
        seen.set(Select::new("Number", Bind::given(0u8), &entries).tooltip(TIP.to_owned()).show(ui).response.rect);
    });
    fixture.room(Vec2::new(300.0, 300.0));
    fixture.settle();
    let shows = |fixture: &Fixture| fixture.texts().iter().any(|run| run.text == TIP);
    let on = at.get().center();
    let rest = |fixture: &mut Fixture| {
        fixture.frame(vec![moved(on)]);
        fixture.advance(DELAY);
        fixture.settle();
    };
    rest(&mut fixture);
    assert!(shows(&fixture), "it shows on a rest");
    let click = |fixture: &mut Fixture| {
        fixture.frame(vec![press(on)]);
        fixture.frame(vec![release(on)]);
        fixture.settle();
        rest(fixture);
    };
    click(&mut fixture);
    assert!(fixture.by_label("Two").is_some(), "the list is open");
    assert!(!shows(&fixture), "and has nothing over it");
    fixture.frame(vec![halopdf_ui::testing::pointer::gone()]);
    fixture.key(Key::Escape, Modifiers::NONE);
    fixture.settle();
    rest(&mut fixture);
    assert!(fixture.by_label("Two").is_none() && shows(&fixture), "the list is closed");
}
