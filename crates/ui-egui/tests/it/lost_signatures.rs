//! Drawing a signature in its window and taking strokes back, leaving the window without changing the saved one, and the
//! shapes a placed one takes.

use egui::accesskit::Role;
use egui::{Key, Modifiers, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_behavior::kurbo;
use halopdf_review::annotate::{corner_aspect, resized};
use halopdf_review::ui::signature::SignaturePadDialog;
use halopdf_review::{Annotation, AnnotationId, AnnotationKind, HandleRule, SavedSignature, SignatureDraft};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::fixtures::numbered_pages;
use crate::support::input::{Button, drag_between};

type App = Harness<'static, HaloPdfApp>;

/// A page with the saved signature `saved`.
fn harness(saved: Option<SavedSignature>) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.set_option(&ctx, "theme", "light").unwrap();
        app.set_option(&ctx, "author", "Ada").unwrap();
        app.open_bytes(&ctx, "doc.pdf", None, numbered_pages(1)).unwrap();
        app.signature = saved;
        app
    });
    h.run_steps(5);
    h
}

fn pad_open(h: &App) -> bool {
    h.state().dialogs.is_open::<SignaturePadDialog>()
}

/// The paper the signature is drawn on.
fn paper(h: &App) -> Rect {
    h.query_all_by_role(Role::Image).map(|n| n.rect()).max_by(|a, b| a.area().total_cmp(&b.area())).expect("the window shows its paper")
}

fn press_button(h: &mut App, label: &str) {
    let button = h.get_by_role(Role::Dialog).query_all_by_role_and_label(Role::Button, label).last().unwrap_or_else(|| panic!("no button {label}"));
    button.click();
    h.run_steps(3);
}

/// Draws a stroke across the paper at the height `y`, a share of the paper's.
fn stroke(h: &mut App, y: f32) {
    let paper = paper(h);
    let from = paper.min + paper.size() * vec2(0.2, y);
    drag_between(h, from, from + paper.size() * vec2(0.5, 0.1), 6, Modifiers::NONE, Button::Primary);
}

/// How many strokes the window would save, taken with Apply. It is closed then.
fn applied(h: &mut App) -> Option<usize> {
    press_button(h, "Apply");
    assert!(!pad_open(h));
    match &h.state().signature {
        Some(SavedSignature::Drawn(strokes)) => Some(strokes.len()),
        _ => None,
    }
}

fn undo_enabled(h: &App) -> bool {
    let undo = h.get_by_role(Role::Dialog).query_all_by_role_and_label(Role::Button, "Undo").last().expect("the Draw page has Undo");
    !undo.accesskit_node().is_disabled()
}

/// The window opened on its Draw page.
fn drawing() -> App {
    let mut h = harness(None);
    assert!(h.execute("sign.fill.signature"));
    h.run_steps(3);
    assert!(pad_open(&h));
    h.get_all_by_label("Draw").last().unwrap().click();
    h.run_steps(3);
    h
}

/// Each press of the Undo button, and each Ctrl+Z, takes back the stroke drawn last; the document's own steps are not
/// touched by it.
#[test]
fn undo_button_and_ctrl_z_take_back_one_drawn_stroke_at_a_time() {
    let mut h = drawing();
    let ctx = h.ctx.clone();
    assert!(!undo_enabled(&h), "nothing is drawn yet");
    assert!(h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
    for y in [0.1, 0.3, 0.5, 0.7] {
        stroke(&mut h, y);
    }
    press_button(&mut h, "Undo");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    let app = h.state();
    assert!(app.session.get(app.views[0].id).unwrap().can_undo().is_some(), "the page is still turned");
    assert_eq!(applied(&mut h), Some(2), "one stroke each");

    let mut h = drawing();
    stroke(&mut h, 0.2);
    stroke(&mut h, 0.5);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(undo_enabled(&h), "one is left");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(!undo_enabled(&h), "none is");
    assert!(pad_open(&h));
}

/// The last stroke that shows goes, with the empty ones after it, which the user can't see and would press Undo for in
/// vain.
#[test]
fn undo_removes_the_last_stroke_and_skips_empty_ones() {
    let mut draft = SignatureDraft::new(false, "Ada");
    let line = |y: f32| vec![[0.1, y], [0.9, y]];
    draft.strokes = vec![line(0.2), line(0.5), Vec::new(), vec![[0.4, 0.4]], Vec::new()];
    assert!(draft.undo_stroke());
    assert_eq!(draft.strokes, [line(0.2)]);
    assert!(draft.undo_stroke());
    assert!(draft.strokes.is_empty());
    assert!(!draft.undo_stroke(), "nothing is left to take back");
    draft.strokes = vec![Vec::new(), vec![[0.4, 0.4]]];
    assert!(!draft.undo_stroke(), "nothing that shows was drawn");
}

/// The window opened to change a drawn signature shows it. Cancel and Escape keep the one saved, whatever was drawn
/// meanwhile; a name typed instead takes its place.
#[test]
fn changing_drawn_signatures_can_be_cancelled_or_switched_to_type() {
    let saved = SavedSignature::Drawn(vec![vec![[0.1, 0.2], [0.5, 0.6], [0.9, 0.3]]]);
    for escape in [false, true] {
        let mut h = harness(Some(saved.clone()));
        assert!(h.execute("sign.fill.signature.change"));
        h.run_steps(3);
        assert!(pad_open(&h) && undo_enabled(&h), "it opens on the drawing");
        stroke(&mut h, 0.6);
        if escape {
            h.key_press(Key::Escape);
            h.run_steps(3);
        } else {
            press_button(&mut h, "Cancel");
        }
        assert!(!pad_open(&h));
        assert_eq!(h.state().signature.as_ref(), Some(&saved), "escape: {escape}");
    }
    let mut h = harness(Some(saved));
    assert!(h.execute("sign.fill.signature.change"));
    h.run_steps(3);
    h.get_all_by_label("Type").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label("Type text").click();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("Grace Hopper".into()));
    h.run_steps(3);
    press_button(&mut h, "Apply");
    assert_eq!(h.state().signature, Some(SavedSignature::Typed("Grace Hopper".into())));
}

/// A long typed name is shown whole on the paper, clear of its edges on every side.
#[test]
fn long_signature_previews_have_clear_margins() {
    let _gpu = crate::gpu();
    for name in ["Ada", "Wolfeschlegelsteinhausenbergerdorff-Montgomery of Philadelphia", "gyjgyjgyj"] {
        let mut h = harness(Some(SavedSignature::Typed(name.into())));
        assert!(h.execute("sign.fill.signature.change"));
        h.run_steps(4);
        let paper = paper(&h);
        let picture = h.render().expect("renders");
        // The paper's own colour, near its corner: what differs from it is ink.
        let pixel = |p: Pos2| picture.get_pixel(p.x as u32, p.y as u32).0;
        let ground = pixel(paper.min + vec2(8.0, 8.0));
        let ink = |p: Pos2| pixel(p).iter().zip(ground).any(|(a, b)| a.abs_diff(b) > 60);
        let inside = paper.shrink(3.0);
        let mut drawn = Rect::NOTHING;
        for y in inside.top() as i32..inside.bottom() as i32 {
            for x in inside.left() as i32..inside.right() as i32 {
                let p = egui::pos2(x as f32, y as f32);
                if ink(p) {
                    drawn.extend_with(p);
                }
            }
        }
        assert!(drawn.width() > 40.0, "{name} is drawn: {drawn:?}");
        let gaps = [drawn.left() - paper.left(), paper.right() - drawn.right(), drawn.top() - paper.top(), paper.bottom() - drawn.bottom()];
        assert!(gaps.iter().all(|gap| *gap >= 4.0), "{name}: {gaps:?} between the ink and the edges of {paper:?}");
    }
}

/// With a shape to keep, a corner scales the box from the opposite corner; the middle of an edge moves that edge alone.
#[test]
fn proportional_corners_keep_the_opposite_anchor_and_edges_stretch_one_axis() {
    let from = kurbo::Rect::new(100.0, 200.0, 180.0, 240.0);
    let ratio = 2.0;
    for (hx, hy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let anchor = |r: kurbo::Rect| (if hx > 0 { r.x0 } else { r.x1 }, if hy > 0 { r.y0 } else { r.y1 });
        for (dx, dy) in [(30.0, 0.0), (0.0, 25.0), (-20.0, -10.0), (60.0, 5.0), (-500.0, -500.0)] {
            let delta = kurbo::Vec2::new(dx * f64::from(hx), dy * f64::from(hy));
            let to = resized(from, (hx, hy), delta, Some(ratio));
            assert_eq!(anchor(to), anchor(from), "corner ({hx}, {hy}) by {delta:?}");
            assert!((to.width() / to.height() - ratio).abs() < 1e-9, "corner ({hx}, {hy}) by {delta:?}: {to:?}");
            assert!(to.width() > 0.0 && to.height() > 0.0);
        }
    }
    let by = kurbo::Vec2::new(10.0, 7.0);
    for (handle, want) in [
        ((-1, 0), kurbo::Rect::new(110.0, 200.0, 180.0, 240.0)),
        ((1, 0), kurbo::Rect::new(100.0, 200.0, 190.0, 240.0)),
        ((0, -1), kurbo::Rect::new(100.0, 207.0, 180.0, 240.0)),
        ((0, 1), kurbo::Rect::new(100.0, 200.0, 180.0, 247.0)),
    ] {
        assert_eq!(resized(from, handle, by, Some(ratio)), want, "the edge {handle:?}");
    }
}

/// Shift on a corner keeps the box as wide for its height as it is now. A picture has its own proportions and goes back
/// to those, Shift or not; without either a corner is free.
#[test]
fn shift_keeps_the_current_proportions_unless_the_box_has_its_own() {
    let now = kurbo::Rect::new(0.0, 0.0, 90.0, 30.0);
    let mut mark = Annotation {
        id: AnnotationId(1),
        page: 0,
        kind: AnnotationKind::Rectangle,
        rect: now,
        points: Vec::new(),
        strokes: Vec::new(),
        color: [0; 3],
        opacity: 1.0,
        stroke_width: 1.0,
        text: String::new(),
        locked: false,
        aspect: None,
        handle_rule: HandleRule::Free,
    };
    assert_eq!(corner_aspect(&mark, now, true), Some(3.0));
    assert_eq!(corner_aspect(&mark, now, false), None);
    assert_eq!(corner_aspect(&mark, kurbo::Rect::new(0.0, 0.0, 90.0, 0.0), true), None, "a flat box has none to keep");
    mark.aspect = Some(1.5);
    for shift in [false, true] {
        assert_eq!(corner_aspect(&mark, now, shift), Some(1.5), "shift: {shift}");
    }
}
