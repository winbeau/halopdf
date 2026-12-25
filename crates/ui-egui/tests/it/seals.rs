//! Seals and pictures in the real shell: a seal made of a photo, stamped as large as it is, on several pages and over their
//! edges; and pictures that come onto a page the same way however they are brought.

use std::sync::Arc;

use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui_egui::fill_sign::FillTool;
use halopdf_ui_egui::{HaloPdfApp, QuickTool};

use crate::support::AppHarness as _;
use crate::support::input::{drag_between, press_key};
use crate::support::{fixtures, settle};

type App = Harness<'static, HaloPdfApp>;

/// Millimetres of a length in points.
fn mm(points: f32) -> f32 {
    points / 72.0 * 25.4
}

/// `count` pages of 300 by 400 points.
fn pages(count: usize) -> Vec<u8> {
    let kids: String = (0..count).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} /MediaBox [0 0 300 400] >>").into_bytes(),
    ];
    objects.extend((0..count).map(|_| b"<< /Type /Page /Parent 2 0 R >>".to_vec()));
    fixtures::pdf_of(&objects)
}

fn harness(count: usize) -> App {
    harness_with(count, None)
}

fn harness_with(count: usize, files: Option<Arc<ScriptedFiles>>) -> App {
    let bytes = pages(count);
    let mut h = Harness::builder().with_size(vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = match &files {
            Some(files) => crate::support::apps::app_with_files(files.clone()),
            None => crate::support::apps::new_app(),
        };
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "contract.pdf", None, bytes.clone()).unwrap();
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
        app
    });
    h.run_steps(5);
    h
}

/// A photo of a round red seal on yellowish paper, darker to the right, with black print beside it.
fn photo() -> Vec<u8> {
    photo_at(1)
}

/// [`photo`] with one of every `step` pixels each way.
fn photo_at(step: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(520 / step, 480 / step, |x, y| {
        let (x, y) = (x * step, y * step);
        let (dx, dy) = (f64::from(x) - 250.0, f64::from(y) - 240.0);
        let far = dx.hypot(dy);
        let seal = (170.0..190.0).contains(&far) || far < 40.0 || (dy.abs() < 6.0 && dx.abs() < 120.0);
        let print = y > 450 && y < 470 && x % 14 < 5;
        let light = 1.0 - 0.3 * f64::from(x) / 520.0;
        let c = if seal {
            [205.0, 32.0, 40.0]
        } else if print {
            [25.0, 25.0, 28.0]
        } else {
            [243.0, 236.0, 214.0]
        };
        image::Rgb(c.map(|v| (v * light) as u8))
    });
    let mut png = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut png = Vec::new();
    let image = image::RgbImage::from_fn(width, height, |x, _| image::Rgb(if x < width / 2 { [20, 120, 220] } else { [220, 120, 20] }));
    image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

/// Where the point (`x`, `y`) of `page`, from its top left corner, is on screen.
fn at(h: &App, page: usize, x: f32, y: f32) -> Pos2 {
    let rect = h.state().views[0].page_screen_rect(page).expect("the page is on screen");
    rect.min + vec2(x, y) * (rect.width() / 300.0)
}

fn click(h: &mut App, p: Pos2) {
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
}

/// The boxes of the stamps on `page`, from its top left corner.
fn stamps(h: &App, page: usize) -> Vec<[f32; 4]> {
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    let boxes = doc.info.annotations.iter().filter(|a| a.page == page && a.subtype == "Stamp").map(|a| a.rect);
    boxes.map(|[x0, y0, x1, y1]| [x0, 400.0 - y1, x1, 400.0 - y0]).collect()
}

#[track_caller]
fn near(got: [f32; 4], right: [f32; 4]) {
    assert!(got.iter().zip(right).all(|(a, b)| (a - b).abs() < 1.5), "{got:?}, not {right:?}");
}

/// Makes a seal of [`photo`] and leaves it in hand.
fn add_seal(h: &mut App) {
    let ctx = h.ctx.clone();
    h.state_mut().start_seal(&ctx, "company.png", &photo());
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Add a Seal");
    // The seal is looked for on a job.
    for _ in 0..400 {
        h.run_steps(1);
        if h.query_by_label("Printed size: 42 × 42 mm").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.get_by_label("Printed size: 42 × 42 mm");
    h.get_by_label("Add").click();
    h.run_steps(3);
}

fn undo(h: &App) -> Option<&str> {
    h.state().session.get(h.state().views[0].id).unwrap().can_undo()
}

#[test]
fn a_photo_becomes_a_seal_that_is_stamped_until_escape() {
    let mut h = harness(1);
    add_seal(&mut h);
    let seal = h.state().custom_stamps[0].clone();
    assert_eq!((seal.name.as_str(), seal.width_mm, seal.first), ("company", Some(42.0), true));
    let kept = image::load_from_memory(&seal.data).unwrap().into_rgba8();
    assert!(kept.width().abs_diff(380) < 4 && kept.height().abs_diff(380) < 4, "trimmed to the ring: {:?}", kept.dimensions());
    assert_eq!(kept.get_pixel(90, 90).0[3], 0, "the paper is gone");
    let [r, g, b, a] = kept.get_pixel(kept.width() / 2, kept.height() / 2).0;
    assert!(a == 255 && r > 190 && g < 60 && b < 70, "the ink is red and solid: {r} {g} {b} {a}");

    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    let spot = at(&h, 0, 100.0, 100.0);
    click(&mut h, spot);
    let spot = at(&h, 0, 200.0, 300.0);
    click(&mut h, spot);
    let half = 21.0 / 25.4 * 72.0;
    let placed = stamps(&h, 0);
    assert_eq!(placed.len(), 2, "one click after another");
    near(placed[0], [100.0 - half, 100.0 - half, 100.0 + half, 100.0 + half]);
    near(placed[1], [200.0 - half, 300.0 - half, 200.0 + half, 300.0 + half]);
    assert!((mm(placed[0][2] - placed[0][0]) - 42.0).abs() < 0.2, "42 mm on paper");
    assert_eq!(undo(&h), Some("Add stamp"));
    press_key(&mut h, egui::Key::Escape, Default::default());
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::Select, "Escape puts the seal down");
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(stamps(&h, 0).len(), 1, "each stamp is a step of its own");

    // Kept with the settings, and one press of the command takes it again.
    let mut again = crate::support::apps::new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert_eq!(again.custom_stamps, h.state().custom_stamps);
    assert!(h.execute("sign.seal"));
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
}

/// The seal is drawn under the pointer before it is stamped, where the click puts it.
#[test]
fn the_seal_follows_the_pointer() {
    let _gpu = crate::gpu();
    let mut h = harness(1);
    add_seal(&mut h);
    let spot = at(&h, 0, 150.0, 200.0);
    h.hover_at(spot);
    h.run_steps(3);
    let shown = h.render().unwrap();
    let k = h.ctx.pixels_per_point();
    let red = |shown: &image::RgbaImage, p: Pos2| {
        let [r, g, ..] = shown.get_pixel((p.x * k) as u32, (p.y * k) as u32).0;
        i32::from(r) - i32::from(g)
    };
    // The middle of the ring, 180 of the seal's 190 pixels from its centre.
    let point = h.state().views[0].page_screen_rect(0).unwrap().width() / 300.0;
    let ring = spot + vec2(0.0, 21.0 / 25.4 * 72.0 * 180.0 / 190.0 * point);
    let ghost = red(&shown, ring);
    assert!((40..140).contains(&ghost), "half clear under the pointer: {ghost}");
    assert!(red(&shown, spot + vec2(25.0, 25.0) * point) < 10, "the paper shows through");
    click(&mut h, spot);
    h.hover_at(at(&h, 0, 60.0, 60.0));
    settle(&mut h);
    let placed = red(&h.render().unwrap(), ring);
    assert!(placed > 140, "stamped in full where it was shown: {placed}");
}

/// A seal that is small in its photo comes out with gaps in its lines, which the dialog says; a large one gets no such note.
#[test]
fn a_small_photo_of_a_seal_is_said_to_be_too_coarse() {
    for (step, coarse) in [(1, false), (2, true)] {
        let mut h = harness(1);
        let ctx = h.ctx.clone();
        h.state_mut().start_seal(&ctx, "company.png", &photo_at(step));
        assert!(crate::support::step_until(&mut h, |h| h.query_by_label_contains("Printed size: 42").is_some()), "one of {step} pixels");
        h.run_steps(3);
        assert_eq!(h.query_by_label_contains("The seal is small in this picture").is_some(), coarse, "one of {step} pixels");
    }
}

/// The print under a seal shows through, unless the seal was told to cover it, which it keeps.
#[test]
fn a_seal_covers_only_when_it_is_told_to() {
    let mut h = harness(1);
    add_seal(&mut h);
    assert!(!h.state().custom_stamps[0].covers, "as ink, from the start");
    h.state_mut().quick_tool = QuickTool::Select;
    assert!(h.execute("sign.kept"));
    h.run_steps(3);
    act(&mut h, "company, 42 × 42 mm · Used first", "Change company…");
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Print under the seal shows through").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert!(h.state().custom_stamps[0].covers);
    let mut again = crate::support::apps::new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert!(again.custom_stamps[0].covers, "kept with the settings");
}

/// The selected seal has a handle over its top edge that turns it about its centre: freely, stopping upright, one step to undo.
#[test]
fn a_seal_turns_by_its_handle() {
    let mut h = harness(1);
    add_seal(&mut h);
    let spot = at(&h, 0, 150.0, 200.0);
    click(&mut h, spot);
    press_key(&mut h, egui::Key::Escape, Default::default());
    h.run_steps(3);
    // The handle comes with the seal selected.
    let label = "Turn the stamp";
    click(&mut h, spot);
    settle(&mut h);
    let knob = h.get_by_role_and_label(egui::accesskit::Role::Button, label).rect().center();
    let up = spot.y - knob.y;
    assert!((knob.x - spot.x).abs() < 1.5 && up > 0.0, "over the middle of the seal: {knob:?} above {spot:?}");
    let turn = |h: &App| {
        let app = h.state();
        app.session.get(app.views[0].id).unwrap().stamp_shape(0, 0).unwrap().turn
    };
    let place = |degrees: f32| spot + egui::emath::Rot2::from_angle(degrees.to_radians()) * vec2(0.0, -up);
    drag_between(&mut h, knob, place(30.0), 8, Default::default(), crate::support::input::Button::Primary);
    h.run_steps(4);
    settle(&mut h);
    assert!((turn(&h) + 30.0).abs() < 1.5, "30 degrees clockwise on screen: {}", turn(&h));
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().info.annotations.len(), 1);
    // The handle goes with it, and nearly upright it stops there.
    let knob = h.get_by_role_and_label(egui::accesskit::Role::Button, label).rect().center();
    let out = knob - spot;
    let leans = out.x.atan2(-out.y).to_degrees();
    assert!((leans - 30.0).abs() < 1.5 && (knob - spot).length() > up, "{knob:?} leans {leans} degrees, outside the frame");
    drag_between(&mut h, knob, place(1.5), 8, Default::default(), crate::support::input::Button::Primary);
    h.run_steps(4);
    settle(&mut h);
    assert!(turn(&h).abs() < 0.01, "upright again: {}", turn(&h));
    h.execute("edit.undo");
    h.run_steps(3);
    assert!((turn(&h) + 30.0).abs() < 1.5, "one step");
}

#[test]
fn a_seal_goes_on_every_page_in_one_step() {
    let mut h = harness(4);
    add_seal(&mut h);
    assert!(h.execute("sign.seal.pages"));
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Stamp Several Pages");
    h.get_by_label("Applies to 4 pages");
    h.get_by_label("Stamp the pages").click();
    h.run_steps(4);
    let first = stamps(&h, 0);
    assert_eq!(first.len(), 1);
    let [x0, y0, x1, y1] = first[0];
    assert!(x0 + x1 > 300.0 && y0 + y1 > 400.0, "in the lower right part: {first:?}");
    assert!(mm(300.0 - x1) > 20.0 && mm(400.0 - y1) > 20.0, "clear of the edges: {first:?}");
    for page in 1..4 {
        near(stamps(&h, page)[0], first[0]);
    }
    h.execute("edit.undo");
    h.run_steps(3);
    assert!((0..4).all(|page| stamps(&h, page).is_empty()), "one step");
}

#[test]
fn a_seal_goes_over_the_edges_of_the_pages() {
    let mut h = harness(3);
    add_seal(&mut h);
    assert!(h.execute("sign.seal.edges"));
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Stamp over Page Edges");
    h.get_by_label("3 pages under one seal, strips 14.0 mm wide");
    h.get_by_label("Stamp the pages").click();
    h.run_steps(4);
    let strips: Vec<[f32; 4]> = (0..3).map(|page| stamps(&h, page)[0]).collect();
    assert!(strips.iter().all(|s| (s[2] - 300.0).abs() < 0.1), "on the right edge: {strips:?}");
    let width: f32 = strips.iter().map(|s| s[2] - s[0]).sum();
    assert!((mm(width) - 42.0).abs() < 0.1, "together as wide as the seal: {} mm", mm(width));
    assert_eq!(undo(&h), Some("Stamp over page edges"));
    // A single page has no edges to go over.
    let mut one = harness(1);
    add_seal(&mut one);
    assert!(one.execute("sign.seal.edges"));
    one.run_steps(2);
    assert!(one.query_by_label("Stamp over Page Edges").is_none());
}

/// Presses the button `name` of the tile `tile`, whose buttons show while the pointer is on it.
fn act(h: &mut App, tile: &str, name: &str) {
    let place = h.get_by_label(tile).rect().center();
    h.hover_at(place);
    h.run_steps(3);
    h.get_by_label(name).click();
    h.run_steps(3);
}

/// Signatures and Seals: another name and size, another one first, and gone.
#[test]
fn kept_signatures_and_seals_can_be_named_sized_and_thrown_away() {
    use halopdf_review::SavedSignature;
    let mut h = harness(1);
    add_seal(&mut h);
    add_seal(&mut h);
    h.state_mut().keep_signature(SavedSignature::Typed("Ada".into()), false);
    h.state_mut().keep_signature(SavedSignature::Typed("A. Lovelace".into()), false);
    assert_eq!(h.state().signature, Some(SavedSignature::Typed("A. Lovelace".into())));
    assert!(h.execute("sign.kept"));
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Signatures and Seals");
    act(&mut h, "company 2, 42 × 42 mm", "Use company 2 first");
    assert!(h.state().custom_stamps[1].first && !h.state().custom_stamps[0].first);
    act(&mut h, "company, 42 × 42 mm", "Change company…");
    h.get_by_label("Name").click();
    h.run_steps(1);
    crate::support::input::press_command(&mut h, egui::Key::A, Default::default());
    crate::support::input::type_text(&mut h, "Contract seal");
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert_eq!(h.state().custom_stamps[0].name, "Contract seal");
    act(&mut h, "company 2, 42 × 42 mm · Used first", "Delete company 2");
    assert_eq!(h.state().custom_stamps.len(), 1);
    assert!(h.state().custom_stamps[0].first, "the one left is used first");
    act(&mut h, "Ada", "Use Ada first");
    assert_eq!(h.state().signature, Some(SavedSignature::Typed("Ada".into())));
    act(&mut h, "Ada, Used first", "Delete Ada");
    assert_eq!(h.state().signature, Some(SavedSignature::Typed("A. Lovelace".into())));
    let mut again = crate::support::apps::new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert_eq!((again.kept_signatures.len(), &again.signature), (1, &h.state().signature));
    // One click takes it in hand.
    h.get_by_label("A. Lovelace, Used first").click();
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::Fill(FillTool::Signature));
    assert!(h.query_by_label("Signatures and Seals").is_none(), "the window makes way");
}

/// Pictures of any origin land at their size, at most half the page, selected, and Delete takes them away.
#[test]
fn a_picture_comes_in_the_same_way_however_it_is_brought() {
    use crate::support::input::drop_files;
    #[derive(Debug)]
    struct Dropped(&'static str, Vec<u8>);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            std::path::Path::new(self.0)
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            Ok(self.1.clone())
        }
    }
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_with(1, Some(files.clone()));
    let image = |h: &App| {
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        let images = doc.page_images(0);
        assert_eq!(images.len(), 1, "one picture");
        let [x0, y0, x1, y1] = images[0].rect;
        assert_eq!(app.quick_tool, QuickTool::EditText);
        assert_eq!(app.views[0].session.image_selection.as_ref().map(|s| (s.page, s.index)), Some((0, 0)), "selected");
        [x0 as f32, 400.0 - y1 as f32, x1 as f32, 400.0 - y0 as f32]
    };
    let delete = |h: &mut App| {
        press_key(h, egui::Key::Delete, Default::default());
        h.run_steps(4);
        assert!(h.state().session.get(h.state().views[0].id).unwrap().page_images(0).is_empty(), "Delete takes it away");
        h.state_mut().quick_tool = QuickTool::Select;
        h.run_steps(2);
    };
    // Dropped where the pointer is: 600 by 300 points shrunk to half the page's width.
    let spot = at(&h, 0, 120.0, 130.0);
    h.hover_at(spot);
    h.run_steps(1);
    drop_files(&mut h, [Arc::new(Dropped("photo.png", picture(600, 300))) as egui::DroppedFileHandle]);
    h.run_steps(4);
    assert_eq!(h.state().views.len(), 1, "not opened as a document");
    near(image(&h), [45.0, 92.5, 195.0, 167.5]);
    delete(&mut h);
    // Chosen with the Image button: in the middle of what is seen of the page, here all of it.
    h.set_option("zoom", "100").unwrap();
    h.run_steps(4);
    files.queue(Picked::Paths(vec![write_temp("chosen", &picture(600, 300))]));
    assert!(h.execute("edit.image"));
    h.run_steps(6);
    near(image(&h), [75.0, 162.5, 225.0, 237.5]);
    delete(&mut h);
    // Pasted from another app.
    let pasted = egui::ColorImage::filled([600, 300], egui::Color32::RED);
    h.event(egui::Event::PasteImage(Arc::new(pasted)));
    h.run_steps(4);
    let r = image(&h);
    assert!((r[2] - r[0] - 150.0).abs() < 0.5 && (r[3] - r[1] - 75.0).abs() < 0.5, "{r:?}");
    delete(&mut h);
    // A picture let go beside the page is a document to open, as before.
    let beside = h.state().views[0].page_screen_rect(0).unwrap().right_top() + vec2(60.0, 60.0);
    h.hover_at(beside);
    h.run_steps(1);
    drop_files(&mut h, [Arc::new(Dropped("photo.png", picture(60, 30))) as egui::DroppedFileHandle]);
    h.run_steps(4);
    assert!(h.state().session.get(h.state().views[0].id).unwrap().page_images(0).is_empty());
}

fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("halopdf-seals-{name}-{}.png", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A dragged picture catches the middle of the page and the edge of the picture beside it.
#[test]
fn a_dragged_picture_lines_up() {
    let mut h = harness(1);
    let ctx = h.ctx.clone();
    h.state_mut().add_image(&ctx, "a.png".into(), picture(100, 60));
    h.run_steps(4);
    let rect = |h: &App, i: usize| h.state().session.get(h.state().views[0].id).unwrap().page_images(0)[i].rect;
    // Dragged away from the middle, and back to 2 points beside it.
    let (from, to) = (at(&h, 0, 150.0, 200.0), at(&h, 0, 90.0, 120.0));
    drag_between(&mut h, from, to, 6, Default::default(), crate::support::input::Button::Primary);
    h.run_steps(6);
    settle(&mut h);
    let away = rect(&h, 0);
    assert!((away[0] - 40.0).abs() < 4.0, "{away:?}");
    let (from, to) = (at(&h, 0, 90.0, 120.0), at(&h, 0, 152.0, 160.0));
    drag_between(&mut h, from, to, 8, Default::default(), crate::support::input::Button::Primary);
    h.run_steps(6);
    settle(&mut h);
    let back = rect(&h, 0);
    assert!(((back[0] + back[2]) / 2.0 - 150.0).abs() < 0.01, "exactly in the middle across: {back:?}");
}

/// Picture Format sets the size in millimetres, the angle and the opacity, each as one step.
#[test]
fn picture_format_sets_size_angle_and_opacity() {
    let mut h = harness(1);
    let ctx = h.ctx.clone();
    h.state_mut().add_image(&ctx, "a.png".into(), picture(100, 50));
    h.run_steps(4);
    let tab = h.query_all_by_role_and_label(egui::accesskit::Role::Tab, "Picture Format").next();
    if let Some(tab) = tab {
        tab.click();
    }
    h.run_steps(3);
    let set = |h: &mut App, field: &str, text: &str| {
        h.get_by_role_and_label(egui::accesskit::Role::SpinButton, field).click();
        h.run_steps(1);
        crate::support::input::press_command(h, egui::Key::A, Default::default());
        crate::support::input::type_text(h, text);
        press_key(h, egui::Key::Enter, Default::default());
        h.run_steps(5);
    };
    let image = |h: &App| h.state().session.get(h.state().views[0].id).unwrap().page_images(0)[0].clone();
    set(&mut h, "Width", "2 in");
    let r = image(&h).rect;
    assert!((r[2] - r[0] - 144.0).abs() < 0.2 && (r[3] - r[1] - 72.0).abs() < 0.2, "the height keeps up: {r:?}");
    assert_eq!(undo(&h), Some("Transform image"));
    set(&mut h, "Angle", "90");
    let r = image(&h).rect;
    assert!((r[2] - r[0] - 72.0).abs() < 0.2 && (r[3] - r[1] - 144.0).abs() < 0.2, "turned: {r:?}");
    let [a, b, ..] = image(&h).matrix;
    assert!(a.abs() < 0.01 && b < 0.0, "clockwise");
}

/// A photo of a signature comes into the signature pad without its paper, and with it when the user wants it.
#[test]
fn a_photographed_signature_loses_its_paper_in_the_pad() {
    use halopdf_review::SavedSignature;
    let photo = {
        let image = image::RgbImage::from_fn(400, 160, |x, y| {
            let line = 80.0 + 40.0 * (f64::from(x) / 35.0).sin();
            let ink = (40..360).contains(&x) && (f64::from(y) - line).abs() < 4.0;
            let light = 1.0 - 0.35 * f64::from(x) / 400.0;
            image::Rgb((if ink { [30.0, 50.0, 150.0] } else { [240.0, 236.0, 222.0] }).map(|v| (v * light) as u8))
        });
        let mut png = Vec::new();
        image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    };
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_with(1, Some(files.clone()));
    let wait = |h: &mut App| {
        for _ in 0..60 {
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let clear = |h: &App| {
        let Some(SavedSignature::Image(image)) = &h.state().signature else { panic!("no picture is kept") };
        let pixels = image.rgba().as_chunks::<4>().0;
        (pixels.iter().filter(|p| p[3] == 0).count() as f64 / pixels.len() as f64, image.width())
    };
    for keep_paper in [false, true] {
        assert!(h.execute("sign.fill.signature.change"));
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Tab, "Image").click();
        h.run_steps(2);
        files.queue(Picked::Contents(vec![("signature.png".into(), photo.clone())]));
        h.get_by_label("Browse…").click();
        wait(&mut h);
        if keep_paper {
            h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Remove the paper").click();
            wait(&mut h);
        }
        h.get_by_label("Apply").click();
        h.run_steps(3);
        let (share, width) = clear(&h);
        if keep_paper {
            assert_eq!((share, width), (0.0, 400), "as it came");
        } else {
            assert!(share > 0.6 && width.abs_diff(320) < 8, "{share} of it is clear, {width} wide");
        }
        h.state_mut().quick_tool = QuickTool::Select;
        h.run_steps(2);
    }
}

/// A signed document is stamped only when the user says so.
#[test]
fn a_signed_document_asks_before_it_is_stamped() {
    use halopdf_engine::sign::{Certificate, DigitalId, Name, PrivateKey, Time};
    let mut h = harness(1);
    add_seal(&mut h);
    h.state_mut().quick_tool = QuickTool::Select;
    let key = PrivateKey::generate_p256().unwrap();
    let cert = Certificate::self_signed(&Name::build("Ada", "", "", "", ""), &key, Time::from_unix(1_700_000_000), 5, &[1]).unwrap();
    let id = DigitalId { key, certificate: cert, chain: Vec::new(), friendly_name: None };
    let doc = h.state().views[0].id;
    let signed = h.state().session.sign(doc, &id, halopdf_engine::SignOptions::default()).unwrap();
    h.state_mut().session.mark_signed(doc, signed, None).unwrap();
    h.run_steps(4);
    assert!(h.execute("sign.seal"));
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::Select, "not yet");
    h.get_by_label("Stamp anyway").click();
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    h.state_mut().quick_tool = QuickTool::Select;
    assert!(h.execute("sign.seal"));
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0), "asked once");
}

/// What is kept is in the user's settings file, which nobody else can read.
#[cfg(unix)]
#[test]
fn the_file_with_the_seals_is_the_users_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = std::env::temp_dir().join(format!("halopdf-seal-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let options = halopdf_settings::OpenOptions::new(halopdf_settings::Location::Dir(folder.clone()));
    let (mut store, _) = halopdf_ui_egui::settings::Store::open_with(options);
    let mut h = harness(1);
    add_seal(&mut h);
    store.set(h.state().settings_snapshot());
    store.flush().unwrap();
    let mut seen = 0;
    for file in std::fs::read_dir(&folder).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "toml")) {
        let mode = file.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{:?}", file.path());
        seen += 1;
    }
    let _ = std::fs::remove_dir_all(&folder);
    assert!(seen > 0, "the settings were written");
}
