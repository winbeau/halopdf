//! Scratch (never committed): dump the accessibility tree.
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_ui_egui::HaloPdfApp;

pub fn dump(h: &Harness<'static, HaloPdfApp>, filter: &str) {
    for n in h.query_all_by(|_| true) {
        let a = n.accesskit_node();
        let label = a.label().unwrap_or_default();
        let role = format!("{:?}", a.role());
        let bb = a.bounding_box().map(|r| format!("[{:.0} {:.0} {:.0} {:.0}]", r.x0, r.y0, r.x1, r.y1)).unwrap_or_default();
        let line = format!("{role:14} {label:50.50} {bb} v={:?}", a.value());
        if filter.is_empty() || line.to_lowercase().contains(&filter.to_lowercase()) {
            eprintln!("DUMP {line}");
        }
    }
}

fn fixture(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

pub fn harness(pages: usize, opts: &[(&str, &str)]) -> Harness<'static, HaloPdfApp> {
    harness_h(pages, opts, 900.0)
}

pub fn harness_h(pages: usize, opts: &[(&str, &str)], height: f32) -> Harness<'static, HaloPdfApp> {
    let opts: Vec<(String, String)> = opts.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, height)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, fixture(pages)).expect("fixture opens");
        for (k, v) in &opts {
            app.set_option(&egui::Context::default(), k, v).unwrap();
        }
        app
    });
    h.run_steps(4);
    h
}

#[test]
fn zz_organize() {
    let h = harness(3, &[("organize", "on")]);
    eprintln!("left={:?} mode={:?}", h.state().left, h.state().mode);
    dump(&h, "");
}

#[test]
fn zz_plain() {
    let h = harness(3, &[]);
    eprintln!("left={:?} mode={:?}", h.state().left, h.state().mode);
    dump(&h, "");
}

use crate::support::AppHarness as _;

#[test]
fn zz_viewport() {
    let mut h = harness(1, &[("zoom", "150")]);
    let v = &h.state().views[0];
    eprintln!("DUMP viewport={:?} page0={:?}", v.viewport_rect(), v.page_screen_rect(0));
    assert!(h.execute("edit.text"));
    h.run_steps(3);
    let v = &h.state().views[0];
    eprintln!("DUMP edit.text viewport={:?} page0={:?} left={:?}", v.viewport_rect(), v.page_screen_rect(0), h.state().left);
    dump(&h, "");
}

#[test]
fn zz_palette() {
    let mut h = harness(1, &[]);
    h.state_mut().palette_open = true;
    h.run_steps(4);
    dump(&h, "");
}

#[test]
fn zz_edit_text() {
    let mut h = harness(2, &[]);
    assert!(h.execute("edit.edit_text"));
    h.run_steps(3);
    eprintln!("DUMP quick={:?} left={:?} mode={:?}", h.state().quick_tool, h.state().left, h.state().mode);
    dump(&h, "");
}

#[test]
fn zz_context_menu() {
    let mut h = harness(2, &[]);
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let p = r.center();
    h.hover_at(p);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(3);
    dump(&h, "");
}

#[test]
fn zz_properties() {
    let mut h = harness(1, &[]);
    h.set_option("dialog", "properties").unwrap();
    h.run_steps(3);
    dump(&h, "");
}

#[test]
fn zz_combine() {
    let mut h = harness(1, &[("combine-view", "list")]);
    let ctx = h.ctx.clone();
    h.state_mut().use_files(&ctx, halopdf_ui_egui::FilePurpose::Combine, vec![("one.pdf".into(), fixture(1))]);
    h.run_steps(3);
    dump(&h, "");
}

#[test]
fn zz_content() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
        app
    });
    crate::support::settle(&mut h);
    assert!(h.execute("edit.text"));
    h.run_steps(3);
    let v = &h.state().views[0];
    let r = v.page_screen_rect(0).unwrap();
    let k = r.width() / 300.0;
    let p = r.min + egui::vec2(40.0 * k, 300.0 * k);
    eprintln!("DUMP viewport={:?} page0={:?} point={:?}", v.viewport_rect(), r, p);
    dump(&h, "");
}

#[test]
fn zz_organize_panel() {
    let h = harness(3, &[("organize", "on"), ("left", "open")]);
    eprintln!("DUMP left={:?}", h.state().left);
    dump(&h, "");
}

#[test]
fn zz_find() {
    let mut h = harness(2, &[]);
    assert!(h.execute("edit.replace"));
    h.run_steps(4);
    dump(&h, "");
}

#[test]
fn zz_menu_tall() {
    let mut h = harness_h(2, &[("zoom", "100")], 1100.0);
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let p = r.center();
    eprintln!("DUMP viewport={:?} page0={:?}", h.state().views[0].viewport_rect(), r);
    h.hover_at(p);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(3);
    dump(&h, "");
}
