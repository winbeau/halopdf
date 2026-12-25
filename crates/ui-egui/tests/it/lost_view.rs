//! Scrolling and fitting: what a wheel and a touchpad do in single-page and continuous view, how the zoom holds over
//! pages of different sizes, the tiles of a deep zoom, and the split window's divider.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, MouseWheelUnit, Rect, TouchPhase};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_pages::Fit;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::fixtures::pdf_of;

type App = Harness<'static, HaloPdfApp>;

/// Blank pages of `sizes`, in points.
fn pages(sizes: &[(u32, u32)]) -> Vec<u8> {
    let kids: Vec<String> = (0..sizes.len()).map(|i| format!("{} 0 R", 3 + i)).collect();
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), sizes.len()).into_bytes(),
    ];
    objs.extend(sizes.iter().map(|(w, h)| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >>").into_bytes()));
    pdf_of(&objs)
}

/// `bytes` in a window of 1400 x 900 with `options` set, frames a sixtieth of a second apart, the pointer over the page.
fn harness(bytes: Vec<u8>, options: &'static [(&'static str, &'static str)]) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "pages.pdf", None, bytes).expect("opens");
        for (key, value) in [("left", "closed"), ("panel", "none")].iter().chain(options) {
            app.set_option(&ctx, key, value).unwrap();
        }
        app
    });
    h.run_steps(8);
    let at = h.state().views[0].viewport_rect().center();
    h.hover_at(at);
    h.run_steps(20);
    h
}

fn rect(h: &App, page: usize) -> Option<Rect> {
    h.state().views[0].page_screen_rect(page)
}

fn current(h: &App) -> usize {
    h.state().views[0].current()
}

fn zoom(h: &App) -> f64 {
    h.state().views[0].zoom()
}

fn viewport(h: &App) -> Rect {
    h.state().views[0].viewport_rect()
}

/// One wheel or touchpad event; a negative `dy` scrolls down.
fn wheel(h: &mut App, unit: MouseWheelUnit, dy: f32, phase: TouchPhase) {
    h.event(Event::MouseWheel { unit, delta: egui::vec2(0.0, dy), phase, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Unknown });
    h.step();
}

/// A wheel notch, and the time it takes to be over.
fn notch(h: &mut App, dy: f32) {
    wheel(h, MouseWheelUnit::Line, dy, TouchPhase::Move);
    h.run_steps(40);
}

/// A touchpad swipe of `steps` events of `dy` points each, and the lift of the fingers.
fn swipe(h: &mut App, steps: usize, dy: f32) {
    wheel(h, MouseWheelUnit::Point, 0.0, TouchPhase::Start);
    for _ in 0..steps {
        wheel(h, MouseWheelUnit::Point, dy, TouchPhase::Move);
    }
    wheel(h, MouseWheelUnit::Point, 0.0, TouchPhase::End);
}

const EQUAL: [(u32, u32); 4] = [(300, 400); 4];
const MIXED: [(u32, u32); 6] = [(300, 400), (600, 300), (200, 700), (842, 1191), (300, 400), (500, 500)];

/// Scrolling continuously, Fit page and Fit height fit the largest page: the zoom is one for all of them, whichever is in
/// view.
#[test]
fn fit_page_and_height_hold_still_while_mixed_page_sizes_scroll_past() {
    for (command, fit) in [("fit page", Fit::Page), ("fit height", Fit::Height)] {
        let mut h = harness(pages(&MIXED), &[("layout", "continuous")]);
        h.state_mut().views[0].view.fit = fit;
        h.run_steps(20);
        let held = zoom(&h);
        let (largest, view) = (1191.0 * 96.0 / 72.0 * held, f64::from(viewport(&h).height()));
        assert!(largest <= view && largest > view * 0.8, "{command}: the largest page is {largest} high in {view}");
        let mut seen = vec![current(&h)];
        for _ in 0..80 {
            wheel(&mut h, MouseWheelUnit::Point, -60.0, TouchPhase::Move);
            assert_eq!(zoom(&h), held, "{command}: at page {}", current(&h));
            if seen.last() != Some(&current(&h)) {
                seen.push(current(&h));
            }
        }
        assert!(seen.len() >= 4, "{command}: the pages scrolled past: {seen:?}");
    }
}

/// Fit page keeps one zoom as the pages are gone to one by one, too.
#[test]
fn fit_page_holds_zoom_across_mixed_page_sizes() {
    let mut h = harness(pages(&MIXED), &[("layout", "continuous")]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    h.run_steps(20);
    let held = zoom(&h);
    for page in 0..MIXED.len() {
        h.state_mut().views[0].go_to_page(page);
        h.run_steps(6);
        assert_eq!((current(&h), zoom(&h)), (page, held));
        let shown = rect(&h, page).expect("the page is shown");
        assert!(shown.height() <= viewport(&h).height() && shown.width() <= viewport(&h).width(), "page {page} fits: {shown:?}");
    }
}

/// With the page taller than the window the wheel moves it, and turns no page before its end is reached.
#[test]
fn single_page_wheel_pans_instead_when_zoomed_in() {
    let mut h = harness(pages(&EQUAL), &[("layout", "single"), ("zoom", "400")]);
    let before = rect(&h, 0).unwrap();
    assert!(before.height() > viewport(&h).height() * 1.5);
    notch(&mut h, -1.0);
    let after = rect(&h, 0).expect("still page 1");
    assert!(after.top() < before.top() - 20.0, "{before:?} -> {after:?}");
    assert_eq!(current(&h), 0);
    notch(&mut h, 1.0);
    assert!((rect(&h, 0).unwrap().top() - before.top()).abs() < 1.0, "and back");
    // A page that fits turns with each notch.
    let mut h = harness(pages(&EQUAL), &[("layout", "single"), ("zoom", "50")]);
    for want in [1, 2] {
        notch(&mut h, -1.0);
        assert_eq!(current(&h), want);
    }
}

/// At the bottom edge the next notch shows the next page from its top; at the top edge one back shows the page before at
/// its bottom.
#[test]
fn single_page_wheel_at_the_bottom_edge_turns_to_the_next_page_top_and_back() {
    let mut h = harness(pages(&EQUAL), &[("layout", "single"), ("zoom", "250")]);
    let view = viewport(&h);
    let mut last = rect(&h, 0).unwrap();
    for _ in 0..40 {
        notch(&mut h, -1.0);
        if current(&h) == 1 {
            break;
        }
        last = rect(&h, 0).unwrap();
    }
    assert_eq!(current(&h), 1, "it turned");
    assert!(last.bottom() <= view.bottom() + 1.0, "only once the end of page 1 was in view: {last:?} in {view:?}");
    let next = rect(&h, 1).unwrap();
    assert!(next.top() >= view.top() - 1.0 && next.top() < view.top() + 60.0, "page 2 from its top: {next:?}");
    // Back up to the edge, which is the margin over the page, and one notch more.
    for _ in 0..3 {
        let top = rect(&h, 1).unwrap().top();
        notch(&mut h, 1.0);
        if current(&h) == 0 {
            break;
        }
        assert!(rect(&h, 1).unwrap().top() > top + 1.0, "a notch at the edge turns");
    }
    assert_eq!(current(&h), 0);
    let back = rect(&h, 0).unwrap();
    assert!(back.bottom() <= view.bottom() + 1.0 && back.bottom() > view.bottom() - 60.0, "page 1 at its bottom: {back:?}");
}

/// A swipe that pans to the edge stops there, however long it goes on; the next one turns the page, once.
#[test]
fn single_page_swipe_that_reaches_the_edge_does_not_turn_but_a_fresh_one_does() {
    let mut h = harness(pages(&EQUAL), &[("layout", "single"), ("zoom", "250")]);
    let view = viewport(&h);
    swipe(&mut h, 60, -40.0);
    h.run_steps(30);
    let end = rect(&h, 0).expect("still page 1");
    assert_eq!(current(&h), 0, "the swipe that reached the edge turns nothing");
    assert!(end.bottom() <= view.bottom() + 1.0, "it is at its end: {end:?} in {view:?}");
    h.run_steps(60);
    swipe(&mut h, 12, -40.0);
    h.run_steps(30);
    assert_eq!(current(&h), 1, "a fresh one turns one page");
}

/// The rows of View ▸ Page display are the commands of the same names.
#[test]
fn view_menu_page_display_uses_the_same_commands() {
    let shown = |h: &App| (h.state().views[0].view.display, h.state().views[0].view.continuous);
    for (row, command, from) in [
        ("Single page", "view.layout.single", "two-up"),
        ("Two-page view", "view.layout.two_up", "single"),
        ("Continuous scrolling", "view.continuous", "single"),
    ] {
        let mut menu = harness(pages(&EQUAL), &[]);
        menu.set_option("layout", from).unwrap();
        menu.run_steps(8);
        let start = shown(&menu);
        let mut by_command = harness(pages(&EQUAL), &[]);
        by_command.set_option("layout", from).unwrap();
        by_command.run_steps(8);
        crate::support::open_menu(&mut menu, "View");
        crate::support::menu_row(&menu, "Page display").hover();
        menu.run_steps(30);
        let is_row = |role: Role| matches!(role, Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio);
        let rows: Vec<String> =
            menu.query_all_by(|n| is_row(n.role())).filter_map(|n| egui_kittest::kittest::NodeT::accesskit_node(&n).label()).collect();
        menu.query_all_by(|n| is_row(n.role()) && n.label().as_deref() == Some(row))
            .next()
            .unwrap_or_else(|| panic!("no row {row:?} in {rows:?}"))
            .click();
        menu.run_steps(20);
        assert!(by_command.execute(command));
        by_command.run_steps(20);
        assert_eq!(shown(&menu), shown(&by_command), "{row}");
        assert_ne!(shown(&menu), start, "{row} changes the display");
    }
}

/// Notches in quick succession go as far as as many one by one, none of them lost to the one before; and the page follows
/// a touchpad point for point.
#[test]
fn quick_wheel_notches_lose_none_and_the_page_follows_a_touchpad() {
    let mut h = harness(pages(&[(300, 30000)]), &[("layout", "continuous"), ("zoom", "100")]);
    let go = |h: &mut App, gap: usize| {
        let before = rect(h, 0).unwrap().top();
        for _ in 0..8 {
            wheel(h, MouseWheelUnit::Line, -1.0, TouchPhase::Move);
            h.run_steps(gap);
        }
        h.run_steps(60);
        before - rect(h, 0).unwrap().top()
    };
    let (slow, quick) = (go(&mut h, 40), go(&mut h, 1));
    let line = halopdf_ui_egui::scroll_speed::ScrollSpeed::default().wheel_line();
    assert!((slow - 8.0 * line).abs() < 2.0, "eight notches of {line} go {slow}");
    assert!(quick >= slow - 2.0, "eight quick ones go {quick}, not less");
    let before = rect(&h, 0).unwrap().top();
    let gain = halopdf_ui_egui::scroll_speed::ScrollSpeed::default().touchpad_gain();
    for step in 1..=20 {
        wheel(&mut h, MouseWheelUnit::Point, -10.0, TouchPhase::Move);
        let gone = before - rect(&h, 0).unwrap().top();
        assert!((gone - 10.0 * step as f32 * gain).abs() < 11.0 * gain, "after {step} times ten points the page is {gone} on");
    }
}

/// Zoomed in past what one picture of the page holds, the part in view is drawn on its own. While that of another zoom
/// is being drawn the one before stands in for it, also on the way back: the page is never blank.
#[test]
fn zooming_a_tiled_page_shows_its_earlier_tiles_until_new_ones_arrive() {
    let _gpu = crate::gpu();
    let ink = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R >>".to_vec(),
        crate::support::fixtures::stream("", b"0 0.4 0 rg 0 0 600 800 re f"),
    ]);
    let jobs = std::sync::Arc::new(halopdf_host::ManualJobs::new());
    let held = jobs.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::held_app(held);
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "ink.pdf", None, ink).expect("opens");
        app.set_option(&ctx, "zoom", "100").unwrap();
        app
    });
    crate::support::settle_held(&mut h, &jobs);
    // The page's own colour at the middle of the view.
    let inked = |h: &mut App| {
        let at = rect(h, 0).unwrap().intersect(viewport(h)).center();
        let [r, g, b, _] = h.render().expect("renders").get_pixel(at.x as u32, at.y as u32).0;
        g > r.saturating_add(40) && g > b.saturating_add(40)
    };
    assert!(inked(&mut h));
    for zoom in ["800", "1600", "800", "3200", "100"] {
        h.set_option("zoom", zoom).unwrap();
        h.run_steps(3);
        assert!(inked(&mut h), "at {zoom} % before its picture is there");
        crate::support::settle_held(&mut h, &jobs);
        assert!(inked(&mut h), "at {zoom} %");
    }
}

/// The panes of a split window fill the page area side by side or one over the other, and the divider between them can be
/// dragged to neither end.
#[test]
fn the_panes_share_the_area_and_the_divider_stays_inside() {
    let mut h = harness(pages(&EQUAL), &[]);
    let whole = viewport(&h);
    assert!(h.execute("view.split"));
    h.run_steps(20);
    let panes = |h: &App| {
        let views = &h.state().views;
        assert_eq!(views.len(), 2);
        [views[0].viewport_rect(), views[1].viewport_rect()]
    };
    let check = |h: &App| {
        let [left, right] = panes(h);
        let (left, right) = if left.left() < right.left() { (left, right) } else { (right, left) };
        assert!(left.width() >= 40.0 && right.width() >= 40.0, "both can be used: {left:?} {right:?}");
        assert!(left.right() <= right.left(), "they do not overlap: {left:?} {right:?}");
        assert!(right.left() - left.right() < 24.0, "with only the divider between them: {left:?} {right:?}");
        assert!((left.left() - whole.left()).abs() < 2.0 && (right.right() - whole.right()).abs() < 24.0, "{left:?} {right:?} in {whole:?}");
        left.right()
    };
    let middle = check(&h);
    assert!((middle - whole.center().x).abs() < 30.0, "halves to begin with");
    for to in [whole.left() - 200.0, whole.right() + 200.0, whole.center().x - 150.0] {
        let edge = check(&h);
        let [a, b] = panes(&h);
        let gap = (a.right().min(b.right()) + a.left().max(b.left())) / 2.0;
        assert!((gap - edge).abs() < 24.0);
        let y = whole.center().y;
        crate::support::input::drag_between(
            &mut h,
            egui::pos2(gap, y),
            egui::pos2(to, y),
            10,
            Modifiers::NONE,
            crate::support::input::Button::Primary,
        );
        h.run_steps(10);
        let now = check(&h);
        assert!((now - edge).abs() > 40.0, "the divider moved from {edge} toward {to}: {now}");
    }
}
