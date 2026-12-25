//! The measure tools through the pointer: the page scale, live readings, calibration and the CSV export.

use std::sync::Arc;

use crate::support::AppHarness as _;
use crate::support::apps::{harness_pages, harness_with_files};
use crate::support::drive::{App, run_command};
use crate::support::input::{Button, click_at};
use egui::{Key, accesskit::Role};
use egui_kittest::kittest::Queryable as _;
use halopdf_engine::measure::{self, Kind};
use halopdf_host::{Picked, ScriptedFiles};

/// Clicks the page point `(x, y)` (in points of the 200 x 300 page) with the pointer.
fn click_page(h: &mut App, x: f32, y: f32) {
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    click_at(h, egui::pos2(r.left() + x * r.width() / 200.0, r.top() + y * r.height() / 300.0), Button::Primary);
}

/// The viewport a scale is applied to is named in the interface's language until the user names it.
#[test]
fn a_new_viewport_is_named_in_the_language_of_the_interface() {
    if crate::support::skip_without_catalogs("a_new_viewport_is_named_in_the_language_of_the_interface") {
        return;
    }
    let mut h = crate::support::apps::harness_pages(1);
    h.set_option("language", "zh-hans").unwrap();
    h.run_steps(4);
    let ctx = h.ctx.clone();
    let page = h.state().session.save_bytes(h.state().views[0].id).unwrap().as_ref().clone();
    h.state_mut().open_bytes(&ctx, "plan.pdf", None, page).unwrap();
    assert_eq!(h.state().views[1].session.measure.name, "图面比例");
}

/// In the smallest window the end of the Measure pane, with Apply scale and the export, comes into view by scrolling.
#[test]
fn the_end_of_the_measure_pane_can_be_reached_in_a_small_window() {
    let mut h = crate::support::apps::harness_pages(1);
    h.set_size(egui::vec2(1100.0, 700.0));
    run_command(&mut h, "measure.scale");
    h.run_steps(6);
    for button in ["Apply scale", "Export measurements as CSV"] {
        h.get_by_role_and_label(Role::Button, button).scroll_to_me();
        h.run_steps(8);
        let rect = h.get_by_role_and_label(Role::Button, button).rect();
        // The status bar is at the foot of the window.
        assert!(rect.bottom() < 690.0, "{button} at {rect:?}");
    }
}

#[test]
fn measurement_tools_draw_live_calibrate_save_and_export() {
    let dir = std::env::temp_dir().join(format!("halopdf-measure-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("measurements.csv");
    // The CSV's Save pick is the only picker the test meets; the script answers it.
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![csv.clone()])]));
    let mut h = harness_with_files(1, files.clone());
    let doc = h.state().views[0].id;
    h.set_option("zoom", "100").unwrap();
    run_command(&mut h, "measure.scale");
    h.run_steps(3);
    h.state_mut().views[0].session.measure.drawing_points = 10.0;
    h.state_mut().views[0].session.measure.page_unit = Some(measure::PageUnit::Pt);
    h.state_mut().views[0].session.measure.real_distance = 1.0;
    h.state_mut().views[0].session.measure.unit = "m".into();
    h.get_by_label("Apply scale").click_accesskit();
    h.run_steps(3);
    let scale = h.state().session.get(doc).unwrap().measurement_scale(0, [20.0, 20.0]).unwrap();
    assert!((scale.x - 0.1).abs() < 1e-10);
    for (command, points) in [
        ("measure.distance", vec![(20.0, 30.0), (80.0, 110.0)]),
        ("measure.perimeter", vec![(20.0, 130.0), (80.0, 130.0), (80.0, 210.0)]),
        ("measure.area", vec![(100.0, 130.0), (160.0, 130.0), (160.0, 210.0), (100.0, 210.0)]),
    ] {
        run_command(&mut h, command);
        for (x, y) in points {
            click_page(&mut h, x, y);
        }
        if command != "measure.distance" {
            h.key_press(Key::Enter);
            h.run_steps(3);
        }
    }
    let measurements = h.state().session.get(doc).unwrap().measurements().unwrap().measurements;
    assert_eq!(measurements.len(), 3);
    for (m, value) in measurements.iter().zip([10.0, 14.0, 48.0]) {
        assert!((m.reading.value - value).abs() < 0.01, "{m:?}");
    }
    run_command(&mut h, "edit.undo");
    assert_eq!(h.state().session.get(doc).unwrap().measurements().unwrap().measurements.len(), 2);
    run_command(&mut h, "edit.redo");
    run_command(&mut h, "measure.export");
    assert_eq!(files.requests().len(), 1, "the export asked where to save once");
    // The file service keeps what it is given in memory; a writer that went to the disk instead
    // left the file in the folder.
    let written = files.file(&csv).or_else(|| std::fs::read(&csv).ok()).expect("the CSV was written where the pick said");
    assert!(String::from_utf8(written).unwrap().contains("m^2"));
    h.set_option("quick", "measure-calibrate").unwrap();
    click_page(&mut h, 30.0, 50.0);
    click_page(&mut h, 130.0, 50.0);
    assert!((h.state().views[0].session.measure.drawing_points - 100.0).abs() < 0.01);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_1_to_50_scale_in_millimetres_measures_a_10_mm_line_as_500_mm() {
    // #2752: a plan drawn at 1:50 is "1 mm = 50 mm". The page side of the scale was fixed in
    // points, so this stored 1 pt = 50 mm, 72 / 25.4 = 2.835 times too big.
    let mut h = harness_pages(1);
    let doc = h.state().views[0].id;
    h.set_option("zoom", "100").unwrap();
    run_command(&mut h, "measure.scale");
    h.run_steps(3);
    let m = &mut h.state_mut().views[0].session.measure;
    (m.drawing_points, m.real_distance, m.unit) = (1.0, 50.0, "mm".into());
    h.get_by_label("Apply scale").click_accesskit();
    h.run_steps(3);
    let mm = 72.0 / 25.4;
    let line = [[20.0, 30.0], [20.0 + 10.0 * mm, 30.0]];
    let stored = |h: &App| {
        let scale = h.state().session.get(doc).unwrap().measurement_scale(0, line[0]).unwrap();
        (measure::reading(Kind::Distance, &line, &scale).unwrap().value, scale.ratio)
    };
    let (value, ratio) = stored(&h);
    assert!((value - 500.0).abs() < 1e-9, "a 10 mm line at 1:50 reads {value} ({ratio})");
    assert_eq!(ratio, "1 mm = 50 mm");
    // The scale is one undoable edit.
    run_command(&mut h, "edit.undo");
    assert!((stored(&h).0 - 500.0).abs() > 1.0);
    run_command(&mut h, "edit.redo");
    assert_eq!(stored(&h), (value, ratio));
    // Measuring the line on the page with the Distance tool reads the same.
    run_command(&mut h, "measure.distance");
    for [x, y] in line {
        click_page(&mut h, x as f32, y as f32);
    }
    let measurements = h.state().session.get(doc).unwrap().measurements().unwrap().measurements;
    assert_eq!(measurements.len(), 1);
    assert!((measurements[0].reading.value - 500.0).abs() < 0.05, "{:?}", measurements[0].reading);
    assert_eq!(measurements[0].reading.unit, "mm");
}

#[test]
fn a_plan_scale_picked_or_typed_applies_at_once() {
    let mut h = harness_pages(1);
    let doc = h.state().views[0].id;
    run_command(&mut h, "measure.scale");
    h.run_steps(1);
    h.state_mut().views[0].session.measure.unit = "m".into();
    h.run_steps(2);
    // 60 mm of paper.
    let line = [[20.0, 20.0], [20.0 + 60.0 / 25.4 * 72.0, 20.0]];
    let read = |h: &App| {
        let scale = h.state().session.get(doc).unwrap().measurement_scale(0, line[0]).unwrap();
        (measure::reading(Kind::Distance, &line, &scale).unwrap().label, scale.ratio)
    };
    // Picked from the common scales: no Apply click.
    h.get_by_role_and_label(Role::ComboBox, "Common scales").click();
    h.run_steps(2);
    h.get_by_label("1:200").click_accesskit();
    h.run_steps(3);
    assert_eq!(read(&h), ("12.00 m".to_string(), "1 mm = 0.2 m".to_string()));
    // Typed, in the other notations; leaving the field applies.
    fn field(h: &App) -> egui_kittest::Node<'_> {
        h.get_by_role_and_label(Role::TextInput, "Drawing scale")
    }
    for (typed, label) in [("1/50", "3.00 m"), ("1:100", "6.00 m")] {
        field(&h).click();
        h.run_steps(1);
        h.state_mut().views[0].session.measure.ratio_text.clear();
        field(&h).type_text(typed);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(read(&h).0, label, "{typed}");
    }
    // Nonsense is refused with a message and leaves the page scale alone.
    let before = read(&h);
    field(&h).click();
    h.run_steps(1);
    h.state_mut().views[0].session.measure.ratio_text.clear();
    field(&h).type_text("1:0");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(read(&h), before);
    assert!(h.state().views[0].session.measure.error.is_some());
    // The scale is one undoable edit.
    run_command(&mut h, "edit.undo");
    assert_ne!(read(&h), before);
}
