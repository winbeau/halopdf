//! Middle-button scrolling. Linux latches an auto-scroll on a middle click; elsewhere the middle
//! button pans the view while it is held.

#[cfg(target_os = "linux")]
mod linux {
    use crate::support::AppHarness as _;
    use crate::support::apps::{harness, harness_pages, harness_pages_at};
    use crate::support::drive::{App, dirty};
    use crate::support::fixtures::numbered_pages;
    use crate::support::input::{Button, click_at, drag_between, move_to};
    use egui::Modifiers;
    use egui_kittest::kittest::Queryable as _;

    fn top(h: &App) -> f32 {
        h.state().views[0].page_screen_rect(0).unwrap().top()
    }

    fn start_autoscroll(h: &mut App) -> egui::Pos2 {
        let p = h.state().views[0].viewport_rect().center();
        click_at(h, p, Button::Middle);
        assert!(h.state().views[0].auto_scrolling());
        p
    }

    /// Measure document movement from rendered geometry without requiring an offscreen grid
    /// cell to remain instantiated. Learn the grid's column count and row pitch before scrolling;
    /// any currently rendered cell then identifies the same content origin. This tests actual
    /// layout displacement, independently of the autoscroll velocity calculation.
    struct CanvasPosition {
        grid: Option<(usize, f32)>,
    }

    impl CanvasPosition {
        fn new(h: &App) -> Self {
            let grid = h.state().views[0].organize.then(|| {
                let first = h.get_by_label("Page 1").rect().top();
                let (page, next_row) = Self::grid_cells(h).into_iter().find(|(_, top)| *top > first + 1.0).expect("a second grid row");
                (page - 1, next_row - first)
            });
            Self { grid }
        }

        fn grid_cells(h: &App) -> Vec<(usize, f32)> {
            use egui_kittest::kittest::NodeT;
            let mut cells: Vec<_> = h
                .query_all_by_label_contains("Page ")
                .filter_map(|node| {
                    let page = node.accesskit_node().label()?.strip_prefix("Page ")?.parse::<usize>().ok()?;
                    Some((page, node.rect().top()))
                })
                .collect();
            cells.sort_unstable_by_key(|(page, _)| *page);
            cells
        }

        fn top(&self, h: &App) -> f32 {
            match self.grid {
                Some((columns, row_pitch)) => {
                    let (page, top) = Self::grid_cells(h).into_iter().next().expect("a rendered grid cell");
                    top - ((page - 1) / columns) as f32 * row_pitch
                }
                None => h.state().views[0].page_screen_rect(0).expect("the zoomed viewer page remains visible").top(),
            }
        }
    }

    #[test]
    fn middle_click_autoscroll_latches_has_a_dead_zone_and_scrolls_both_directions() {
        let mut h = harness();
        // Keep the tracked page visible through the downward leg and reversal.
        h.set_option("zoom", "400").unwrap();
        h.run_steps(3);
        h.state_mut().views[0].go_to_page(0);
        h.run_steps(2);
        let p = start_autoscroll(&mut h);
        let start = top(&h);
        move_to(&mut h, egui::pos2(p.x + 100.0, p.y + 8.0));
        h.run_steps(8);
        assert_eq!(top(&h), start, "horizontal motion and the dead zone do not scroll");
        move_to(&mut h, egui::pos2(p.x, p.y + 90.0));
        h.run_steps(8);
        let down = top(&h);
        assert!(down < start - 30.0, "moving below the anchor scrolls down: {start} -> {down}");
        move_to(&mut h, egui::pos2(p.x, p.y - 50.0));
        // The previous downward motion continues for a frame; measure the reversal once the scroll
        // area's layout has caught up.
        h.run_steps(2);
        let reversing = top(&h);
        h.run_steps(8);
        let up = top(&h);
        assert!(up > reversing + 15.0, "moving above the anchor scrolls up: {reversing} -> {up}");
        click_at(&mut h, p, Button::Middle);
        assert!(!h.state().views[0].auto_scrolling(), "a second wheel click stops");
        h.run_steps(2);
        let stopped = top(&h);
        h.run_steps(8);
        assert_eq!(top(&h), stopped, "no drift after cancellation");
        assert!(!dirty(&h), "scrolling never edits the PDF");
    }

    #[test]
    fn moving_before_middle_button_release_keeps_scrolling_without_starting_page_tools() {
        let mut h = harness();
        // Keep the tracked page on screen while the faster gesture continues after release.
        h.set_option("zoom", "400").unwrap();
        h.run_steps(3);
        h.state_mut().views[0].go_to_page(0);
        h.run_steps(2);
        // A middle drag must not also draw with a selected tool (egui accepts any drag button).
        h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Crop;
        let p = h.state().views[0].viewport_rect().center();
        let start = top(&h);
        drag_between(&mut h, p, p + egui::vec2(0.0, 60.0), 12, Modifiers::NONE, Button::Middle);
        h.run_steps(2);
        assert!(top(&h) < start - 20.0);
        assert!(!h.state().views[0].auto_scrolling(), "releasing after holding and scrolling turns auto-scroll off");
        let released = top(&h);
        h.run_steps(8);
        assert_eq!(top(&h), released, "no drift after releasing a held middle drag");
        // A drag the Crop tool received ends in a crop edit or opens Set Page Boxes.
        assert!(!crate::support::dialog_open(&h), "the Crop tool must not receive a wheel drag");
        assert!(!dirty(&h), "the Crop tool must not receive a wheel drag");

        // Small movement within the dead zone before release still latches auto-scroll on.
        drag_between(&mut h, p, p + egui::vec2(0.0, 10.0), 4, Modifiers::NONE, Button::Middle);
        assert!(h.state().views[0].auto_scrolling(), "release within the dead zone keeps scrolling toggled on");
        move_to(&mut h, p + egui::vec2(0.0, 60.0));
        h.run_steps(8);
        assert!(top(&h) < released - 30.0, "scrolling continues with no button held");
        click_at(&mut h, p + egui::vec2(0.0, 60.0), Button::Middle);
        assert!(!h.state().views[0].auto_scrolling(), "the next middle click toggles scrolling off");
        h.run_steps(2);
        assert!(!crate::support::dialog_open(&h), "the Crop tool must not receive the latched gesture");
        assert!(!dirty(&h), "the Crop tool must not receive the latched gesture");
    }

    #[test]
    fn autoscroll_uses_the_initial_click_position_when_input_arrives_in_one_frame() {
        let mut h = harness();
        let p = h.state().views[0].viewport_rect().center();
        let moved = p + egui::vec2(0.0, 60.0);
        let start = top(&h);
        // The harness runs each queued `event` in a separate frame; raw input keeps this batch together.
        h.input_mut().events.extend([
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton { pos: p, button: egui::PointerButton::Middle, pressed: true, modifiers: Modifiers::NONE },
            egui::Event::PointerMoved(moved),
            egui::Event::PointerButton { pos: moved, button: egui::PointerButton::Middle, pressed: false, modifiers: Modifiers::NONE },
        ]);
        h.run_steps(8);
        assert!(h.state().views[0].auto_scrolling());
        assert!(top(&h) < start - 20.0, "distance is measured from the click, not the last mouse event");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
    }

    #[test]
    fn autoscroll_uses_elapsed_frame_time_and_preserves_fractional_motion_in_both_views() {
        for (organize, scale, zoom) in [(false, 1.0, "100"), (false, 2.0, "100"), (false, 1.0, "400"), (true, 1.0, "100"), (true, 2.0, "100")] {
            for frames in [30, 60, 120, 144] {
                let mut h = harness_pages_at(40, 1400.0, scale);
                h.set_option("zoom", zoom).unwrap();
                h.state_mut().views[0].organize = organize;
                h.run_steps(3);
                assert_eq!(h.ctx.pixels_per_point(), scale);
                let position = CanvasPosition::new(&h);
                let top = |h: &App| position.top(h);
                let step = |h: &mut App| {
                    // Deliberately differ from the harness's predicted frame interval: scrolling
                    // must follow the elapsed time rather than the display's predicted rate.
                    h.input_mut().time = Some(h.ctx.input(|i| i.time) + 1.0 / f64::from(frames));
                    h.step();
                };
                let p = start_autoscroll(&mut h);
                for (distance, expected) in [(16.0, 17.83), (50.0, 218.67)] {
                    move_to(&mut h, egui::pos2(p.x, p.y + distance));
                    step(&mut h);
                    step(&mut h);
                    let before = top(&h);
                    for _ in 0..frames {
                        step(&mut h);
                    }
                    let travelled = before - top(&h);
                    assert!(
                        (travelled - expected).abs() < 1.0,
                        "organize={organize}, scale={scale}, zoom={zoom}, fps={frames}, distance={distance}, travelled={travelled}"
                    );
                    assert_eq!(
                        h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay,
                        std::time::Duration::ZERO,
                        "motion schedules the next display frame"
                    );
                }
                move_to(&mut h, egui::pos2(p.x, p.y + 15.0));
                step(&mut h);
                let paused = top(&h);
                for _ in 0..frames {
                    step(&mut h);
                }
                assert_eq!(top(&h), paused, "the dead zone pauses immediately, without coasting");
                assert!(h.state().views[0].auto_scrolling());
                move_to(&mut h, egui::pos2(p.x, p.y - 50.0));
                step(&mut h);
                step(&mut h);
                let before = top(&h);
                for _ in 0..frames {
                    step(&mut h);
                }
                assert!((top(&h) - before - 218.67).abs() < 1.0, "resuming above the anchor reverses direction");
                h.key_press(egui::Key::Escape);
                h.run_steps(2);
            }
        }
    }

    #[test]
    fn escape_stops_autoscroll_without_closing_find() {
        let mut h = harness();
        h.state_mut().views[0].open_find();
        h.run_steps(3);
        // Focus the canvas so the text field no longer owns keyboard input.
        let p = h.state().views[0].viewport_rect().center();
        click_at(&mut h, p, Button::Primary);
        h.run_steps(2);
        start_autoscroll(&mut h);
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling());
        assert!(h.state().views[0].find.is_some(), "Escape cancels the scrolling gesture first");
    }

    #[test]
    fn autoscroll_cancels_on_click_wheel_focus_loss_and_pointer_exit() {
        let mut h = harness();
        let p = start_autoscroll(&mut h);
        click_at(&mut h, p, Button::Primary);
        assert!(!h.state().views[0].auto_scrolling());
        start_autoscroll(&mut h);
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -20.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling());
        start_autoscroll(&mut h);
        h.input_mut().focused = false;
        h.event(egui::Event::WindowFocused(false));
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling());
        h.input_mut().focused = true;
        h.event(egui::Event::WindowFocused(true));
        h.run_steps(2);
        start_autoscroll(&mut h);
        h.event(egui::Event::PointerGone);
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling());
    }

    #[test]
    fn autoscroll_is_scoped_to_the_active_view_and_cannot_start_under_a_dialog() {
        let mut h = harness();
        let p = start_autoscroll(&mut h);
        let ctx = h.ctx.clone();
        h.state_mut().open_bytes(&ctx, "other.pdf", None, numbered_pages(2)).unwrap();
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling());
        h.state_mut().active = Some(0);
        h.run_steps(2);
        assert!(!h.state().views[0].auto_scrolling(), "returning to the tab must not resume");
        start_autoscroll(&mut h);
        h.set_option("dialog", "about").unwrap();
        h.run_steps(3);
        assert!(!h.state().views[0].auto_scrolling());
        click_at(&mut h, p, Button::Middle);
        assert!(!h.state().views[0].auto_scrolling(), "a modal owns its input");
    }

    #[test]
    fn the_click_that_stops_autoscroll_preserves_the_page_selection() {
        let mut h = harness_pages(40);
        h.execute("page.organize");
        h.state_mut().views[0].select_pages(&[0]);
        h.run_steps(3);
        let page_two = h.get_by_label("Page 2").rect().center();
        start_autoscroll(&mut h);
        click_at(&mut h, page_two, Button::Primary);
        assert!(!h.state().views[0].auto_scrolling());
        assert_eq!(h.state().views[0].target_pages(), vec![0], "the cancelling press and release belong to autoscroll");
        // The next ordinary click still selects normally.
        click_at(&mut h, page_two, Button::Primary);
        assert_eq!(h.state().views[0].target_pages(), vec![1]);
    }
}

#[cfg(not(target_os = "linux"))]
mod elsewhere {
    use crate::support::AppHarness as _;
    use crate::support::apps::{harness, harness_pages};
    use crate::support::drive::dirty;
    use crate::support::input::{Button, click_at, drag_between, move_to};
    use egui::Modifiers;

    #[test]
    fn middle_button_pans_while_held_outside_linux() {
        for organize in [false, true] {
            let mut h = harness_pages(40);
            h.state_mut().views[0].organize = organize;
            h.run_steps(3);
            let p = h.state().views[0].viewport_rect().center();
            click_at(&mut h, p, Button::Middle);
            move_to(&mut h, p + egui::vec2(0.0, 50.0));
            h.run_steps(8);
            assert!(!h.state().views[0].auto_scrolling(), "a click does not latch auto-scroll outside Linux: organize={organize}");
            assert!(!h.state().views[0].middle_panning(), "a released click leaves nothing to pan: organize={organize}");
        }
        // A drag pans while the button is held, and the Crop tool never sees it.
        let mut h = harness();
        h.set_option("zoom", "400").unwrap();
        h.run_steps(3);
        h.state_mut().views[0].go_to_page(1);
        h.run_steps(2);
        h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Crop;
        let p = h.state().views[0].viewport_rect().center();
        let top = h.state().views[0].page_screen_rect(1).unwrap().top();
        // Both axes span a real crop, so misrouting cannot pass as an undersized selection.
        drag_between(&mut h, p, p + egui::vec2(60.0, -60.0), 12, Modifiers::NONE, Button::Middle);
        h.run_steps(2);
        let moved = h.state().views[0].page_screen_rect(1).unwrap().top();
        assert!((moved - (top - 60.0)).abs() < 1.0, "the page follows the pointer 1:1: {top} -> {moved}");
        h.run_steps(8);
        assert_eq!(h.state().views[0].page_screen_rect(1).unwrap().top(), moved, "no drift after release");
        assert!(!crate::support::dialog_open(&h), "the Crop tool must not receive a wheel drag");
        assert!(!dirty(&h));
    }

    /// With Invert middle-button drag on, a held middle drag moves the view the way the pointer goes.
    #[test]
    fn inverted_middle_drag_moves_the_view_the_way_the_pointer_goes() {
        let mut h = harness();
        h.set_option("zoom", "400").unwrap();
        h.set_option("invert_middle_drag", "true").unwrap();
        h.run_steps(3);
        h.state_mut().views[0].go_to_page(1);
        h.run_steps(2);
        let p = h.state().views[0].viewport_rect().center();
        let top = h.state().views[0].page_screen_rect(1).unwrap().top();
        drag_between(&mut h, p, p + egui::vec2(0.0, -60.0), 12, Modifiers::NONE, Button::Middle);
        h.run_steps(2);
        let moved = h.state().views[0].page_screen_rect(1).unwrap().top();
        assert!((moved - (top + 60.0)).abs() < 1.0, "dragging up scrolls up, so the page moves down: {top} -> {moved}");
        assert!(!dirty(&h));
    }
}
