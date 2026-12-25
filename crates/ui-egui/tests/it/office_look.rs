//! The base components of the Word-for-Mac look (docs/interface.md) under HaloPDF's theme: a large
//! split button's arrow beside its icon opens the menu while the rest runs the button, the stepper of a number field
//! steps it, two-tone icons take the theme's fill tokens (the disabled one while disabled), keyboard focus shows in
//! the accent, untitled ribbon groups keep their names for assistive technology, a ribbon row runs again only when what
//! it shows changed, and a dialog takes Enter as its default button and Escape as Cancel.

use egui::accesskit::Role;
use egui::{Color32, Pos2, Rect, Ui};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use halopdf_behavior::IconId;
use halopdf_menu::ribbon::{SmallRows, small_rows};
use halopdf_menu::{Ribbon, RibbonGroup, RibbonRow, RibbonTab};
use halopdf_theme::ModeChoice;
use halopdf_theme::variant::Variant;
use halopdf_ui::buttons::{Arrangement, Button, SplitButton, ToggleButton};
use halopdf_ui::contract::{Bind, Entry, MemoProps, Outbox, Pad, Props as _, Show as _, ShowContainer as _};
use halopdf_ui::dialog::{Dialog, DialogFrame};
use halopdf_ui::display::{Icon, Text};
use halopdf_ui::layout_components::Stack;
use halopdf_ui::primitives::{AppIcons, IconSpec, IconTone, register_app_icons};
use halopdf_ui::runtime::overlay::CloseReason;
use halopdf_ui::sections::{DialogRole, FooterButton};
use halopdf_ui::text::NumberField;

/// A thin ring: the outline layer, which leaves the middle empty.
const RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1"><circle cx="12" cy="12" r="11"/></svg>"##;
/// A full square: the fill layer, which alone covers the middle.
const SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" fill="#000"/></svg>"##;

/// A two-tone icon whose middle shows only its fill layer, in the plain and the warm tone.
static TWO_TONE: AppIcons = AppIcons::new("office-look-test", None, &[("office-look-blue", RING), ("office-look-warm", RING)])
    .with_fills(&[("office-look-blue", IconTone::Fill, SQUARE), ("office-look-warm", IconTone::Warm, SQUARE)]);

/// The same square nearly black, and nearly white for a dark theme.
const DARK_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" fill="#222"/></svg>"##;
const LIGHT_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" fill="#eee"/></svg>"##;

/// An icon drawn in its own colours, with a drawing for each theme.
static COLOURED: AppIcons =
    AppIcons::new("office-look-coloured", None, &[("office-look-own", DARK_SQUARE)]).with_dark(&[("office-look-own", LIGHT_SQUARE)]).in_colour();

/// A component bench under HaloPDF's root values in `mode`: `body` draws into the central panel each pass.
struct Bench<S> {
    mode: ModeChoice,
    state: S,
    body: fn(&mut Ui, &mut S),
}

impl<S> eframe::App for Bench<S> {
    fn raw_input_hook(&mut self, ctx: &egui::Context, _raw: &mut egui::RawInput) {
        let mode = self.mode;
        halopdf_ui::shell::embed::before_input(ctx, |_| halopdf_ui::runtime::frame::FrameInput::new(halopdf_ui_egui::app_root_env(mode)));
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        halopdf_ui::shell::embed::logic(ctx, || halopdf_ui::shell::embed::CloseDecision::Close);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        halopdf_ui::shell::embed::before_ui(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| (self.body)(ui, &mut self.state));
    }
}

fn bench<S: 'static>(mode: ModeChoice, state: S, body: fn(&mut Ui, &mut S)) -> Harness<'static, Bench<S>> {
    register_app_icons(&TWO_TONE);
    register_app_icons(&COLOURED);
    let mut h = Harness::builder().with_size(egui::vec2(640.0, 420.0)).with_pixels_per_point(2.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        Bench { mode, state, body }
    });
    h.run_steps(4);
    h
}

/// A press and release at `at`.
fn click_at<S>(h: &mut Harness<'static, Bench<S>>, at: Pos2) {
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(3);
}

/// The colour of the rendered pixel at `at` (points), at the bench's two pixels per point.
fn pixel(image: &image::RgbaImage, at: Pos2) -> Color32 {
    let [r, g, b, a] = image.get_pixel((at.x * 2.0).round() as u32, (at.y * 2.0).round() as u32).0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Whether two colours match within a rounding step per channel.
fn near(a: Color32, b: Color32) -> bool {
    a.to_array().iter().zip(b.to_array()).all(|(x, y)| x.abs_diff(y) <= 3)
}

#[derive(Default)]
struct SplitState {
    arrangement: Option<Arrangement>,
    clicked: usize,
}

fn split(ui: &mut Ui, state: &mut SplitState) {
    let entries = [Entry::new(1u8, "As Word"), Entry::new(2u8, "As image")];
    let out = SplitButton::new("Convert", &entries)
        .arrow_label("More conversions")
        .icon(IconId::new("office-look-blue"))
        .arrangement(state.arrangement.unwrap_or(Arrangement::Stacked))
        .show(ui);
    if out.response.clicked() {
        state.clicked += 1;
    }
}

#[test]
fn a_large_split_button_opens_its_menu_from_the_arrow_beside_its_icon_and_runs_from_the_rest() {
    let mut h = bench(ModeChoice::Light, SplitState::default(), split);
    let rect = h.get_by_label("Convert").rect();
    // The label under the icon belongs to the body: it runs the button and opens nothing.
    click_at(&mut h, Pos2::new(rect.center().x, rect.bottom() - 4.0));
    assert_eq!(h.state().state.clicked, 1, "the body runs the button");
    assert!(h.query_by_label("As Word").is_none(), "the body opens no menu");
    // The arrow stands right of the icon, in the icon's band at the top: it opens the menu and is no click of the
    // body.
    click_at(&mut h, Pos2::new(rect.right() - 3.0, rect.top() + 8.0));
    assert!(h.query_by_label("As Word").is_some(), "the arrow opens the menu");
    assert_eq!(h.state().state.clicked, 1, "the arrow does not run the button");
}

#[test]
fn an_inline_split_button_s_arrow_opens_its_menu_without_running_the_button() {
    let mut h = bench(ModeChoice::Light, SplitState { arrangement: Some(Arrangement::Inline), clicked: 0 }, split);
    let rect = h.get_by_label("Convert").rect();
    click_at(&mut h, Pos2::new(rect.right() - 3.0, rect.center().y));
    assert!(h.query_by_label("As Word").is_some(), "the arrow at the end opens the menu");
    assert_eq!(h.state().state.clicked, 0, "the arrow does not run the button");
}

#[test]
fn the_stepper_of_a_number_field_steps_it_up_and_down() {
    let mut h = bench(ModeChoice::Light, Some(5.0), |ui, value| {
        NumberField::new("Copies", Bind::bound(value)).range(1.0..=99.0).steppers(true).show(ui);
    });
    let field = h.get_by_role_and_label(Role::SpinButton, "Copies").rect();
    // The stepper is the field's last adornment: its upper half steps up, its lower half down.
    let x = field.right() - 12.0;
    click_at(&mut h, Pos2::new(x, field.center().y - 3.0));
    assert_eq!(h.state().state, Some(6.0), "the upper half steps up");
    click_at(&mut h, Pos2::new(x, field.center().y + 3.0));
    click_at(&mut h, Pos2::new(x, field.center().y + 3.0));
    assert_eq!(h.state().state, Some(4.0), "the lower half steps down");
}

/// Two-tone icons, labelled so they are in the tree: blue enabled, blue disabled, warm enabled.
fn icons(ui: &mut Ui, _: &mut ()) {
    ui.horizontal(|ui| {
        Icon::new(IconSpec::svg(IconId::new("office-look-blue"))).label("Blue").show(ui);
        Icon::new(IconSpec::svg(IconId::new("office-look-blue"))).label("Blue off").enabled(false).show(ui);
        Icon::new(IconSpec::svg(IconId::new("office-look-warm"))).label("Warm").show(ui);
    });
}

/// The middle of the icon labelled `label`, rendered.
fn middle(h: &mut Harness<'static, Bench<()>>, image: &image::RgbaImage, label: &str) -> Color32 {
    pixel(image, h.get_by_label(label).rect().center())
}

#[test]
fn two_tone_icons_fill_in_the_theme_s_tone_and_in_the_disabled_fill_while_disabled() {
    let _gpu = crate::gpu();
    for (mode, blue, warm, off) in [
        (ModeChoice::Light, Color32::from_rgb(0xa9, 0xcb, 0xf2), Color32::from_rgb(0xf7, 0xc8, 0x79), Color32::from_rgb(0xe4, 0xe4, 0xe8)),
        (ModeChoice::Dark, Color32::from_rgb(0x2f, 0x5f, 0x97), Color32::from_rgb(0x9a, 0x6a, 0x1e), Color32::from_rgb(0x38, 0x38, 0x3d)),
    ] {
        let mut h = bench(mode, (), icons);
        let image = h.render().expect("the bench renders");
        let (shown_blue, shown_off, shown_warm) =
            (middle(&mut h, &image, "Blue"), middle(&mut h, &image, "Blue off"), middle(&mut h, &image, "Warm"));
        assert!(near(shown_blue, blue), "{mode:?}: the fill reads icon.fill, got {shown_blue:?}");
        assert!(near(shown_warm, warm), "{mode:?}: the warm fill reads icon.fill_warm, got {shown_warm:?}");
        assert!(near(shown_off, off), "{mode:?}: a disabled icon's fill reads icon.fill_disabled, got {shown_off:?}");
    }
}

#[test]
fn a_disabled_icon_in_its_own_colours_shows_under_either_theme() {
    let _gpu = crate::gpu();
    for (mode, enabled) in [(ModeChoice::Light, Color32::from_gray(0x22)), (ModeChoice::Dark, Color32::from_gray(0xee))] {
        let mut h = bench(mode, (), |ui, _| {
            ui.horizontal(|ui| {
                Icon::new(IconSpec::svg(IconId::new("office-look-own"))).label("Own").show(ui);
                Icon::new(IconSpec::svg(IconId::new("office-look-own"))).label("Own off").enabled(false).show(ui);
            });
        });
        let image = h.render().expect("the bench renders");
        let (shown, off) = (middle(&mut h, &image, "Own"), middle(&mut h, &image, "Own off"));
        let around = pixel(&image, h.get_by_label("Own off").rect().right_bottom() + egui::vec2(40.0, 40.0));
        assert!(near(shown, enabled), "{mode:?}: enabled, it has the theme's own drawing, got {shown:?}");
        assert!(off.r().abs_diff(around.r()) > 40, "{mode:?}: disabled, it still shows: {off:?} on {around:?}");
        assert!(!near(off, shown), "{mode:?}: in the disabled ink, not as drawn: {off:?}");
    }
}

/// The pixels of `area` that read as the accent: red well above green and blue.
fn accent_pixels(image: &image::RgbaImage, area: Rect) -> usize {
    let (x0, y0) = ((area.min.x * 2.0).max(0.0) as u32, (area.min.y * 2.0).max(0.0) as u32);
    let (x1, y1) = (((area.max.x * 2.0) as u32).min(image.width()), ((area.max.y * 2.0) as u32).min(image.height()));
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|(x, y)| {
            let [r, g, b, _] = image.get_pixel(*x, *y).0;
            r > 150 && u16::from(g) + 60 < u16::from(r) && u16::from(b) + 60 < u16::from(r)
        })
        .count()
}

#[test]
fn keyboard_focus_rings_a_plain_button_in_the_accent() {
    let _gpu = crate::gpu();
    let mut h = bench(ModeChoice::Light, (), |ui, _| {
        Button::new("Plain").variant(Variant::SECONDARY).show(ui);
    });
    let area = h.get_by_role_and_label(Role::Button, "Plain").rect().expand(4.0);
    let before = accent_pixels(&h.render().expect("the bench renders"), area);
    assert_eq!(before, 0, "a plain button without focus shows no accent");
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Button, "Plain").is_focused(), "Tab focuses the button");
    let after = accent_pixels(&h.render().expect("the bench renders"), area);
    assert!(after > 20, "the focused button shows an accent ring, {after} accent pixels");
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, MemoProps)]
struct OnlyTab;

fn bars(ui: &mut Ui, _: &mut ()) {
    use halopdf_ui::notices::{Notice, NoticeAction, NoticeLayout};
    let bar =
        |id: &str| Notice::new(halopdf_theme::variant::Tone::Info, "This document has fields.").layout(NoticeLayout::Bar).id_salt(id.to_owned());
    let _ = bar("plain").action(NoticeAction::new("Highlight")).show(ui);
    let _ = bar("default").action(NoticeAction::new("Unlock").default_action()).show(ui);
}

/// In a bar over the pages only what the user is asked to do stands out.
#[test]
fn only_a_default_action_of_a_bar_is_in_the_accent() {
    let _gpu = crate::gpu();
    for mode in [ModeChoice::Light, ModeChoice::Dark] {
        let mut h = bench(mode, (), bars);
        h.run_steps(3);
        let image = h.render().expect("the bench renders");
        let accents = |label: &str| accent_pixels(&image, h.get_by_label(label).rect());
        assert_eq!(accents("Highlight"), 0);
        assert!(accents("Unlock") > 200, "{}", accents("Unlock"));
    }
}

#[test]
fn untitled_ribbon_groups_keep_their_names_for_assistive_technology() {
    let h = bench(ModeChoice::Light, (), |ui, _| {
        let tabs = [RibbonTab::new(OnlyTab, "Home")];
        Ribbon::new("Tools", &tabs, Bind::given(OnlyTab)).look(halopdf_ui_egui::RIBBON_LOOK).show(ui, |row, _| {
            row.group(RibbonGroup::new("bench.clipboard", "Clipboard tools", IconId::new("office-look-blue").into()), |ui| {
                Button::new("Paste").icon(IconId::new("office-look-blue")).arrangement(Arrangement::Stacked).show(ui);
            });
        });
    });
    let named: Vec<Role> = h.query_all_by_label("Clipboard tools").map(|node| node.accesskit_node().role()).collect();
    assert!(!named.is_empty(), "the group is named for assistive technology");
    assert!(!named.contains(&Role::Label), "the group shows no title text: {named:?}");
    assert!(h.query_by_role_and_label(Role::Button, "Paste").is_some(), "its buttons stay in the tree by name");
}

/// Every rect painted this frame with the clip it is painted in.
fn painted_rects<S>(h: &Harness<'static, Bench<S>>) -> Vec<(egui::epaint::RectShape, Rect)> {
    fn collect(shape: &egui::Shape, clip: Rect, into: &mut Vec<(egui::epaint::RectShape, Rect)>) {
        match shape {
            egui::Shape::Rect(rect) => into.push((rect.clone(), clip)),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, clip, into)),
            _ => {}
        }
    }
    let mut rects = Vec::new();
    h.output().shapes.iter().for_each(|shape| collect(&shape.shape, shape.clip_rect, &mut rects));
    rects
}

/// The rects painted this frame with the round of a surface (the ribbon's card, a dialog) that hold all of `inside`.
fn surfaces_around<S>(h: &Harness<'static, Bench<S>>, inside: Rect) -> Vec<Rect> {
    let surface = |rect: &egui::epaint::RectShape| {
        rect.fill.a() == 255 && rect.blur_width == 0.0 && rect.corner_radius.nw >= 9 && rect.rect.contains_rect(inside)
    };
    painted_rects(h).into_iter().filter(|(rect, _)| surface(rect)).map(|(rect, _)| rect.rect).collect()
}

/// A ribbon as HaloPDF looks: a large button with two label lines and one with one, three small rows and two.
fn card_ribbon(ui: &mut Ui, _: &mut ()) {
    let tabs = [RibbonTab::new(OnlyTab, "Home")];
    let icon = || IconId::new("office-look-blue");
    Ribbon::new("Tools", &tabs, Bind::given(OnlyTab)).look(halopdf_ui_egui::RIBBON_LOOK).show(ui, |row, _| {
        row.group(RibbonGroup::new("bench.large", "Large", icon().into()), |ui| {
            Button::new("Convert to Word").icon(icon()).arrangement(Arrangement::Stacked).show(ui);
            Button::new("Save").icon(icon()).arrangement(Arrangement::Stacked).show(ui);
        });
        for (key, rows, names) in [("bench.three", SmallRows::Three, &["One", "Two", "Three"][..]), ("bench.two", SmallRows::Two, &["Four", "Five"])]
        {
            row.group(RibbonGroup::new(key, key, icon().into()), |ui| {
                small_rows(ui, rows, |ui| {
                    for name in names {
                        Button::new(*name).icon(icon()).show(ui);
                    }
                });
            });
        }
    });
}

/// Every control of the ribbon stands inside its card with room above and below, and so does a large button's focus
/// ring; the large buttons share one height; the columns of small buttons stand in the middle of the card.
#[test]
fn a_ribbon_s_controls_and_their_focus_rings_stay_inside_its_card() {
    let _gpu = crate::gpu();
    let mut h = bench(ModeChoice::Light, (), card_ribbon);
    let rect = |h: &Harness<'static, Bench<()>>, name: &str| h.get_by_role_and_label(Role::Button, name).rect();
    let (large, one_line) = (rect(&h, "Convert to Word"), rect(&h, "Save"));
    assert!((large.height() - one_line.height()).abs() < 0.5, "large buttons share one height: {large:?} against {one_line:?}");
    let cards = surfaces_around(&h, large);
    let [card] = cards[..] else { panic!("one card around the large button {large:?}: {cards:?}") };
    for name in ["Convert to Word", "Save", "One", "Two", "Three", "Four", "Five"] {
        let at = rect(&h, name);
        let (above, below) = (at.top() - card.top(), card.bottom() - at.bottom());
        assert!(above >= 2.5 && below >= 2.5, "{name} keeps clear of the card's edge: {above} above, {below} below");
    }
    for (first, last) in [("One", "Three"), ("Four", "Five")] {
        let (above, below) = (rect(&h, first).top() - card.top(), card.bottom() - rect(&h, last).bottom());
        assert!((above - below).abs() <= 1.0, "the column from {first} to {last} stands in the middle: {above} above, {below} below");
    }

    // The shown tab's underline lies over the card in the accent too, so what counts is what the focus adds.
    let column = Rect::from_min_max(Pos2::new(large.left() - 4.0, card.top() - 12.0), Pos2::new(large.right() + 4.0, card.bottom() + 12.0));
    let (all, inside) = (column, column.intersect(card));
    let accents = |h: &mut Harness<'static, Bench<()>>| {
        let image = h.render().expect("the bench renders");
        (accent_pixels(&image, all), accent_pixels(&image, inside))
    };
    let rested = accents(&mut h);
    for _ in 0..8 {
        if h.get_by_role_and_label(Role::Button, "Convert to Word").is_focused() {
            break;
        }
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
    }
    assert!(h.get_by_role_and_label(Role::Button, "Convert to Word").is_focused(), "Tab reaches the large button");
    let focused = accents(&mut h);
    let ring = focused.1 - rested.1;
    assert!(ring > 100, "the ring shows, {ring} accent pixels");
    assert_eq!(focused.0 - rested.0, ring, "the ring stays inside the card");
}

thread_local! {
    /// How many times `kept_row` ran on this test's thread.
    static ROW_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(MemoProps)]
struct RowState {
    pinned: bool,
}

fn kept_row(row: &mut RibbonRow<'_>, _: &OnlyTab, state: &RowState, clicks: &mut Outbox<'_, u32>) {
    ROW_RUNS.set(ROW_RUNS.get() + 1);
    row.group(RibbonGroup::new("bench.review", "Review", IconId::new("office-look-blue").into()), |ui| {
        let pin = ToggleButton::new("Pin", Bind::given(state.pinned)).icon(IconId::new("office-look-blue")).arrangement(Arrangement::Stacked);
        if pin.show(ui).response.clicked() {
            clicks.send(1);
        }
    });
}

/// A ribbon row at rest is added again without running, its nodes with it; it runs again for a change of the state it
/// shows and for the pointer, whose click arrives once.
#[test]
fn a_ribbon_row_runs_again_only_for_a_change_or_a_click() {
    let mut h = bench(ModeChoice::Light, (false, 0u32), |ui, (pinned, clicks)| {
        let tabs = [RibbonTab::new(OnlyTab, "Home")];
        let mut sent = Vec::new();
        Ribbon::new("Tools", &tabs, Bind::given(OnlyTab)).look(halopdf_ui_egui::RIBBON_LOOK).show_kept(
            ui,
            &RowState { pinned: *pinned },
            &mut sent,
            kept_row,
        );
        *clicks += sent.iter().sum::<u32>();
    });
    let pin = |h: &Harness<'static, Bench<(bool, u32)>>| h.get_by_role_and_label(Role::Button, "Pin").accesskit_node().toggled();
    let off = pin(&h);
    // The replay audit runs what would be kept to compare the two, so the runs count only without it.
    halopdf_ui::testing::audit_replays(&h.ctx, false);
    h.run_steps(4);
    let rested = ROW_RUNS.get();
    h.run_steps(10);
    assert_eq!(ROW_RUNS.get(), rested, "nothing changed, so the row did not run");
    assert_eq!(pin(&h), off, "its button is still in the tree");

    h.state_mut().state.0 = true;
    h.run_steps(2);
    assert!(ROW_RUNS.get() > rested, "a change of its state runs it");
    assert_ne!(pin(&h), off, "and shows");

    let at = h.get_by_role_and_label(Role::Button, "Pin").rect().center();
    click_at(&mut h, at);
    assert_eq!(h.state().state.1, 1, "the click arrived once");
}

#[derive(Default)]
struct DialogState {
    open: bool,
    closed: Option<CloseReason>,
    picked: Option<usize>,
}

fn dialog(ui: &mut Ui, state: &mut DialogState) {
    let out = Dialog::new("Page size")
        .opened(Bind::bound(&mut state.open))
        .buttons([FooterButton::new("Cancel", DialogRole::Cancel), FooterButton::new("Apply", DialogRole::Accept)])
        .show(ui, |ui, _| {
            Text::new("Fit the pages to Letter.").show(ui);
        });
    state.closed = state.closed.or(out.output.closed);
    state.picked = state.picked.or(out.output.picked);
}

/// A dialog's title stands as far under the dialog's top edge as in from its side, as its buttons stand over its foot.
#[test]
fn a_dialog_s_title_stands_as_far_from_the_top_as_from_the_side() {
    let h = bench(ModeChoice::Light, DialogState { open: true, ..DialogState::default() }, dialog);
    let title = h.get_by_role_and_label(Role::Heading, "Page size").rect();
    let apply = h.get_by_role_and_label(Role::Button, "Apply").rect();
    let around = surfaces_around(&h, title.union(apply));
    let frame = around.iter().copied().reduce(|a, b| if a.area() < b.area() { a } else { b }).expect("the dialog's surface");
    let (top, side) = (title.top() - frame.top(), title.left() - frame.left());
    assert!((top - side).abs() <= 1.0, "{top} above the title, {side} beside it");
    // The title's row is its line of text and the room before the rule: no band of room above the text.
    assert!(title.height() <= 30.0, "the title's row is {} high", title.height());
}

/// A dialog's title shows in the muted grey, not in the text's own colour.
#[test]
fn a_dialog_s_title_is_muted() {
    fn colour_of(shape: &egui::Shape, text: &str) -> Option<Color32> {
        match shape {
            egui::Shape::Text(shown) if shown.galley.text() == text => {
                let section = shown.galley.job.sections.first().map(|section| section.format.color);
                Some(shown.override_text_color.or(section).filter(|color| *color != Color32::PLACEHOLDER).unwrap_or(shown.fallback_color))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| colour_of(shape, text)),
            _ => None,
        }
    }
    for mode in [ModeChoice::Light, ModeChoice::Dark] {
        let h = bench(mode, DialogState { open: true, ..DialogState::default() }, dialog);
        let colour = |text: &str| h.output().shapes.iter().find_map(|shape| colour_of(&shape.shape, text)).expect("the text shows");
        let (title, body) = (colour("Page size"), colour("Fit the pages to Letter."));
        assert_ne!(title, body, "the title is greyer than the text ({mode:?})");
    }
}

/// A dialog's own controls stand at the start of its foot and its answers at the end, however wide the content is.
#[test]
fn a_dialog_s_answers_stand_at_the_end_of_its_foot_beside_its_own_controls() {
    let h = bench(ModeChoice::Light, (), |ui, _| {
        Dialog::new("Print")
            .opened(Bind::given(true))
            .buttons([FooterButton::new("Cancel", DialogRole::Cancel), FooterButton::new("Print now", DialogRole::Accept)])
            .footer(|ui, _| {
                Button::new("Help").show(ui);
            })
            .show(ui, |ui, _| {
                Text::new("A line of text that makes the dialog wider than its foot needs to be.").show(ui);
            });
    });
    let rect = |name: &str| h.get_by_role_and_label(Role::Button, name).rect();
    let title = h.get_by_role_and_label(Role::Heading, "Print").rect();
    let (help, cancel, print) = (rect("Help"), rect("Cancel"), rect("Print now"));
    assert!((help.left() - title.left()).abs() <= 1.0, "Help stands at the start: {help:?} under {title:?}");
    assert!((print.right() - title.right()).abs() <= 1.0, "the default answer stands at the end: {print:?} under {title:?}");
    assert!(help.right() < cancel.left() && cancel.right() < print.left(), "Cancel stands before the default answer");
}

/// The shadow of a surface in the flow of its parent shows all round it, not only in the corners outside its round.
#[test]
fn an_inline_surface_casts_its_shadow_past_its_edges() {
    let h = bench(ModeChoice::Light, (), |ui, _| {
        Stack::new().pad(Pad::Regular).show(ui, |ui, _| {
            DialogFrame::new("Print").show(ui, |ui, _| {
                Text::new("Some content.").show(ui);
            });
        });
    });
    let rects = painted_rects(&h);
    let shadows: Vec<_> = rects.iter().filter(|(rect, _)| rect.blur_width > 0.0).collect();
    assert!(!shadows.is_empty(), "the frame casts a shadow");
    for (shadow, clip) in shadows {
        let frame = rects.iter().map(|(rect, _)| rect).find(|rect| rect.blur_width == 0.0 && rect.corner_radius.nw >= 9).expect("the frame");
        assert!(clip.contains_rect(frame.rect.expand(8.0)), "the shadow {:?} is cut at {clip:?} around {:?}", shadow.rect, frame.rect);
    }
}

#[test]
fn a_dialog_takes_enter_as_its_default_button_and_escape_as_cancel() {
    let mut h = bench(ModeChoice::Light, DialogState { open: true, ..DialogState::default() }, dialog);
    assert!(h.query_by_role_and_label(Role::Button, "Apply").is_some(), "the default button is named");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().state.closed, Some(CloseReason::Activated), "Enter runs the default button");
    assert_eq!(h.state().state.picked, Some(1), "Enter picks Apply");
    assert!(!h.state().state.open);

    let mut h = bench(ModeChoice::Light, DialogState { open: true, ..DialogState::default() }, dialog);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().state.closed, Some(CloseReason::Escape), "Escape cancels");
    assert_eq!(h.state().state.picked, None, "Escape picks no button");
    assert!(!h.state().state.open);
}
