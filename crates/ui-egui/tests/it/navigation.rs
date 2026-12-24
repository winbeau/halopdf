//! Moving around the document: the wheel, zoom, the history of views, opening files into tabs and the pinned
//! folders on Home.

use crate::support::AppHarness as _;
use crate::support::apps::{app_with_manual_jobs, harness, harness_pages};
use crate::support::drive::{App, command_enabled, run_command, run_jobs};
use crate::support::fixtures::numbered_pages;
use crate::support::input::command_key;
use crate::support::{install_runtime, shown_notice};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::OpenOutcome;

fn navigation_frame(h: &mut App, events: Vec<egui::Event>) {
    h.input_mut().events.extend(events);
    h.step();
}

fn navigation_wheel(h: &mut App, pos: egui::Pos2, delta: f32, ctrl: bool) {
    let modifiers = Modifiers { ctrl, command: ctrl, ..Modifiers::NONE };
    navigation_frame(
        h,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
    );
    h.run_steps(20);
    navigation_frame(h, vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
}

#[test]
fn ctrl_wheel_anchors_visible_page_and_plain_wheel_only_scrolls() {
    for percent in [100, 200, 400] {
        for fraction in [0.1, 0.5, 0.9] {
            let mut h = harness_pages(20);
            h.set_option("zoom", &percent.to_string()).unwrap();
            h.run_steps(4);
            let viewport = h.state().views[0].viewport_rect();
            let before = h.state().views[0].page_screen_rect(0).unwrap();
            let visible = before.intersect(viewport).shrink(15.0);
            let p = egui::pos2(visible.left() + fraction * visible.width(), visible.top() + fraction * visible.height());
            let normalised = (p - before.min) / before.size();
            let old_zoom = h.state().views[0].zoom();
            navigation_wheel(&mut h, p, 20.0, true);
            let enlarged = h.state().views[0].page_screen_rect(0).unwrap();
            let anchored = enlarged.min + normalised * enlarged.size();
            assert!(h.state().views[0].zoom() > old_zoom);
            assert!((anchored.y - p.y).abs() < 2.0, "percent={percent}, fraction={fraction}");
            if before.width() > viewport.width() {
                assert!((anchored.x - p.x).abs() < 2.0);
            }
            navigation_wheel(&mut h, p, -20.0, true);
            assert!((h.state().views[0].zoom() - old_zoom).abs() < 0.01);
            let zoom = h.state().views[0].zoom();
            let top = h.state().views[0].page_screen_rect(0).unwrap().top();
            navigation_wheel(&mut h, p, -80.0, false);
            assert_eq!(h.state().views[0].zoom(), zoom);
            assert!(h.state().views[0].page_screen_rect(0).unwrap().top() < top - 20.0);
        }
    }
}

#[test]
fn wheel_zoom_is_scoped_to_the_viewport_and_respects_existing_limits() {
    let mut h = harness();
    let outside = egui::pos2(5.0, 5.0);
    let zoom = h.state().views[0].zoom();
    navigation_wheel(&mut h, outside, 40.0, true);
    assert_eq!(h.state().views[0].zoom(), zoom);
    for (percent, delta, expected) in [(6400, 80.0, 64.0), (8, -80.0, 0.08)] {
        h.set_option("zoom", &percent.to_string()).unwrap();
        h.run_steps(4);
        let p = h.state().views[0].viewport_rect().center();
        navigation_wheel(&mut h, p, delta, true);
        assert_eq!(h.state().views[0].zoom(), expected);
    }
}

#[test]
fn page_size_shows_while_the_pointer_is_in_the_bottom_left_quadrant_where_no_status_bar_says_it() {
    let mut h = harness();
    let area = h.state().views[0].viewport_rect();
    let shown = |h: &App| {
        let size = {
            let s = h.state();
            let p = &s.session.get(s.views[0].id).unwrap().info.pages[0];
            s.units.size(f64::from(p.width), f64::from(p.height))
        };
        // The status bar shows the size all the time; the hint is the one over the document.
        h.query_all_by_label(&size).any(|n| area.intersects(n.rect()))
    };
    let away = area.center() + egui::vec2(300.0, -200.0);
    h.event(egui::Event::PointerMoved(away));
    h.run_steps(3);
    assert!(!shown(&h), "top-right: hidden");
    h.event(egui::Event::PointerMoved(area.left_bottom() + egui::vec2(80.0, -80.0)));
    h.run_steps(3);
    assert!(!shown(&h), "the status bar says it");
    assert!(h.execute(halopdf_ui_egui::viewer_prefs::TOGGLE));
    h.run_steps(3);
    let area = h.state().views[0].viewport_rect();
    h.event(egui::Event::PointerMoved(area.left_bottom() + egui::vec2(80.0, -80.0)));
    h.run_steps(3);
    assert!(shown(&h), "bottom-left: shown");
    if let Ok(dir) = std::env::var("HALOPDF_SHOT_DIR") {
        let _gpu = crate::gpu();
        h.render().unwrap().save(format!("{dir}/page-size-hint.png")).unwrap();
    }
    h.event(egui::Event::PointerMoved(away));
    h.run_steps(3);
    assert!(!shown(&h), "pointer left: hidden again");
}

#[test]
fn navigation_history_commands_and_rail_are_per_tab_and_non_editing() {
    for os in [egui::os::OperatingSystem::Nix, egui::os::OperatingSystem::Mac, egui::os::OperatingSystem::Windows] {
        navigation_history_for_os(os);
    }
}

fn navigation_history_for_os(os: egui::os::OperatingSystem) {
    let mut h = harness();
    h.ctx.set_os(os);
    h.run_steps(2);
    let chord = |h: &mut App, key: Key| {
        let modifiers = command_key(h);
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
    };
    assert!(!command_enabled(&h, "view.previous_view"));
    // Empty-history shortcuts were silent before registry integration and must stay silent.
    for key in [Key::OpenBracket, Key::CloseBracket] {
        chord(&mut h, key);
        assert!(shown_notice(&h).is_none(), "an unavailable history action must not ask to open the already-open document");
    }
    let before = h.state().session.get(h.state().views[0].id).unwrap().bytes.clone();
    h.set_option("page", "4").unwrap();
    assert!(command_enabled(&h, "view.previous_view"));
    // The rail's buttons are gone with the rail; the View menu's row is accessible and invokes the same history, not
    // the adjacent page. The row queues `view.previous_view` on the command board during the click's pass; the app
    // drains fired commands in the next frame's `prepare_raw_input`.
    crate::support::open_menu(&mut h, "View");
    crate::support::menu_row(&h, "Page navigation").hover();
    h.run_steps(3);
    crate::support::menu_row(&h, "Previous view").click();
    h.run_steps(3);
    assert_eq!(h.state().views[0].current(), 0);
    assert!(command_enabled(&h, "view.next_view"));
    run_command(&mut h, "view.next_view");
    assert_eq!(h.state().views[0].current(), 3);
    h.set_option("page", "5").unwrap();
    chord(&mut h, Key::OpenBracket);
    assert_eq!(h.state().views[0].current(), 3, "shortcut traverses exactly one history entry");
    chord(&mut h, Key::CloseBracket);
    assert_eq!(h.state().views[0].current(), 4);
    run_command(&mut h, "view.previous_view");
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "other.pdf", None, numbered_pages(5)).unwrap();
    assert!(!command_enabled(&h, "view.previous_view"));
    h.set_option("page", "2").unwrap();
    run_command(&mut h, "view.previous_view");
    assert_eq!(h.state().views[1].current(), 0);
    assert_eq!(h.state().views[0].current(), 3, "other tab's history does not move this document");
    h.state_mut().active = Some(0);
    run_command(&mut h, "view.previous_view");
    assert_eq!(h.state().views[0].current(), 0);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().bytes, before);
    assert!(!h.state().session.get(h.state().views[0].id).unwrap().dirty);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "reopened.pdf", None, before.as_ref().clone()).unwrap();
    assert!(h.state().views.last().unwrap().back.is_empty());
    assert!(h.state().views.last().unwrap().forward.is_empty());
}

#[test]
fn routine_continuous_scrolling_does_not_add_navigation_history() {
    let mut h = harness_pages(20);
    h.set_option("animation_effects", "off").unwrap();
    h.hover_at(egui::pos2(700.0, 450.0));
    // Two page heights: the pages fill the window's width, so one is taller than the window.
    let scroll = -2.0 * h.state().views[0].page_screen_rect(0).unwrap().height();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, scroll),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(8);
    assert!(h.state().views[0].current() > 0, "the wheel really moved to a later page");
    assert!(h.state().views[0].back.is_empty());
    assert!(h.state().views[0].forward.is_empty());
}

/// A document that changes in the same frame as a jump, as when the text of a scanned page has been recognized in the
/// background, doesn't lose the jump: the view shows the page the page box names.
#[test]
fn a_change_of_the_document_does_not_lose_a_jump_asked_for_just_before() {
    use halopdf_engine::Edit;
    let mut h = harness_pages(6);
    let ctx = h.ctx.clone();
    let shown = |h: &App, page: usize| {
        let view = &h.state().views[0];
        assert_eq!(view.current(), page, "the page box names page {}", page + 1);
        let rect = view.page_screen_rect(page).unwrap_or_else(|| panic!("page {} is not on screen", page + 1));
        let top = view.viewport_rect().top();
        assert!((top..top + 40.0).contains(&rect.top()), "page {} is at the top of the view: {rect:?}", page + 1);
    };
    h.state_mut().views[0].go_to_page(4);
    h.run_steps(3);
    shown(&h, 4);

    h.state_mut().views[0].go_to_page(1);
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![5], degrees: 180 }));
    h.run_steps(3);
    shown(&h, 1);

    // The page it went to is deleted: the last page left is the current one, and shown.
    h.state_mut().views[0].go_to_page(5);
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![3, 4, 5] }));
    h.run_steps(3);
    assert_eq!(h.state().views[0].current(), 2);
    assert!(h.state().views[0].page_screen_rect(2).is_some(), "page 3 is on screen");
}

fn tmp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("halopdf-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window on an app whose background jobs wait for the test, with the interface in English.
fn held_harness(prepare: impl FnOnce(&mut halopdf_ui_egui::HaloPdfApp) + 'static, jobs_app: halopdf_ui_egui::HaloPdfApp) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        install_runtime(&cc.egui_ctx);
        let mut app = jobs_app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        prepare(&mut app);
        app
    });
    h.run_steps(4);
    h
}

#[test]
fn opening_an_already_open_file_focuses_its_tab() {
    let dir = tmp_dir("open");
    let a = dir.join("a.pdf").to_string_lossy().into_owned();
    let b = dir.join("b.pdf").to_string_lossy().into_owned();
    std::fs::write(&a, numbered_pages(2)).unwrap();
    std::fs::write(&b, numbered_pages(3)).unwrap();
    let (app, jobs) = app_with_manual_jobs();
    let mut h = held_harness(|_| {}, app);
    // Opens go through the open queue: they are accepted, then open once their jobs run (#1620).
    assert!(matches!(h.state_mut().open_path(&a), OpenOutcome::Pending));
    assert!(matches!(h.state_mut().open_path(&b), OpenOutcome::Pending));
    run_jobs(&mut h, &jobs);
    assert_eq!(h.state().views.len(), 2, "both files are open");
    // The file is already open: the tab focuses, and the answer is Focused, not a failure.
    assert!(matches!(h.state_mut().open_path(&a), OpenOutcome::Focused));
    h.run_steps(2);
    assert_eq!(h.state().views.len(), 2, "opening an open file adds no tab");
    let a_tab = h.state().views.iter().position(|v| h.state().session.get(v.id).and_then(|d| d.path.clone()).as_deref() == Some(a.as_str()));
    assert_eq!(h.state().active, a_tab, "the already-open tab is in front");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fresh open is scheduled on the background worker and answered as pending, the tab appears once
/// the open completes, and opening the file again then focuses that tab.
#[test]
fn a_fresh_open_is_pending_while_the_worker_opens_and_focuses_once_it_has() {
    let dir = tmp_dir("open-pending");
    let a = dir.join("pending.pdf").to_string_lossy().into_owned();
    std::fs::write(&a, numbered_pages(2)).unwrap();
    let (app, jobs) = app_with_manual_jobs();
    let mut h = held_harness(|_| {}, app);
    // The host holds the open job back, so the answer can only be pending.
    assert!(matches!(h.state_mut().open_path(&a), OpenOutcome::Pending));
    h.run_steps(2);
    assert_eq!(h.state().views.len(), 0, "nothing opens until the job runs");
    // The job completes the open on later frames; the tab shows, and only then does a repeated open focus it.
    run_jobs(&mut h, &jobs);
    assert_eq!(h.state().views.len(), 1, "the pending open completed into a tab");
    assert!(matches!(h.state_mut().open_path(&a), OpenOutcome::Focused));
    assert_eq!(h.state().views.len(), 1, "focusing the completed open adds no tab");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pinned_folder_folds_down_to_its_heading_and_opens_again() {
    let dir = tmp_dir("fold");
    std::fs::write(dir.join("inside.pdf"), numbered_pages(1)).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let (app, jobs) = app_with_manual_jobs();
    let pin = folder.clone();
    let mut h = held_harness(
        move |app| {
            app.pin_folder(&pin);
        },
        app,
    );
    // The listing of the pinned folder is a job; the test runs it between frames.
    run_jobs(&mut h, &jobs);
    let folded = |h: &App| h.state().pinned.collapsed.contains(&folder);
    assert_eq!(h.state().pinned.folders, vec![folder.clone()]);
    assert!(!folded(&h));
    // A file's row is named by the file, then when it changed and its size.
    h.get_by_label_contains("inside.pdf");
    h.set_option("folder-collapsed", &format!("{folder}=on")).unwrap();
    run_jobs(&mut h, &jobs);
    assert!(folded(&h));
    assert!(h.query_by_label_contains("inside.pdf").is_none(), "a collapsed folder lists nothing");
    let unpinned = h.set_option("folder-collapsed", "/not/pinned=on").unwrap_err();
    assert!(unpinned.contains("not a pinned folder"), "{unpinned}");
    let bad = h.set_option("folder-collapsed", &format!("{folder}=yes")).unwrap_err();
    assert!(bad.contains("=on or"), "{bad}");
    assert!(folded(&h), "refusals change nothing");
    h.set_option("folder-collapsed", &format!("{folder}=off")).unwrap();
    run_jobs(&mut h, &jobs);
    assert!(!folded(&h));
    h.get_by_label_contains("inside.pdf");
    let _ = std::fs::remove_dir_all(&dir);
}
