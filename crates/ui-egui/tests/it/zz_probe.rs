//! TEMPORARY geometry probes (never committed): `cargo test --test it zz_probe -- --nocapture`.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_ui_egui::{FilePurpose, HaloPdfApp};

fn pages(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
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

#[test]
fn probe_chrome_and_viewport() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app
    });
    h.run_steps(8);
    let v = &h.state().views[0];
    eprintln!("PROBE viewport {:?} page0 {:?} content {:?} zoom {}", v.viewport_rect(), v.page_screen_rect(0), h.ctx.content_rect(), v.zoom());
    for n in h.query_all_by(|n| matches!(n.role(), Role::Toolbar | Role::TabList | Role::MenuBar | Role::Status | Role::Canvas | Role::Group | Role::ScrollBar)) {
        eprintln!("PROBE band {:?} {:?} {:?}", n.role(), n.label(), n.rect());
    }
}

#[test]
fn probe_dialog_chrome_field() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "zoom", "300").unwrap();
        app
    });
    for _ in 0..30 {
        h.run_steps(2);
    }
    let v = &h.state().views[0];
    let page = v.page_screen_rect(0).expect("on screen");
    eprintln!("PROBE dc viewport {:?} page {:?}", v.viewport_rect(), page);
    let k = page.width() / 300.0;
    let field = page.min + egui::vec2(110.0 * k, (400.0 - 230.0) * k);
    for dy in [-60.0, -30.0, 0.0, 30.0, 60.0] {
        let p = field + egui::vec2(0.0, dy);
        h.hover_at(p);
        h.run_steps(2);
        eprintln!("PROBE dc cursor at {p:?}: {:?}", h.output().platform_output.cursor_icon);
    }
    h.set_option("dialog", "security").unwrap();
    h.run_steps(4);
    eprintln!("PROBE dc dialog {:?}", h.get_by_role(Role::Dialog).rect());
}

#[test]
fn probe_combine_tiles() {
    let files: Vec<(String, Vec<u8>)> = vec![("one.pdf".into(), pages(2)), ("two.pdf".into(), pages(3))];
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.use_files(&egui::Context::default(), FilePurpose::Combine, files);
        app
    });
    h.run_steps(4);
    for name in ["one.pdf", "two.pdf"] {
        let at = h.get_by_label(name).rect();
        eprintln!("PROBE tile {name} rect {at:?}");
        h.hover_at(at.center());
        h.run_steps(2);
        for n in h.query_all_by(|n| !n.is_hidden()).filter(|n| n.rect().intersects(at)) {
            eprintln!("PROBE   in {name}: {:?} {:?} {:?}", n.role(), n.label(), n.rect());
        }
        let found = h.query_all_by_label("Expand").map(|n| (n.rect(), n.accesskit_node().is_hidden(), n.role())).collect::<Vec<_>>();
        eprintln!("PROBE   Expand nodes: {found:?}");
        if let Some(n) = h.query_all_by_label("Expand").find(|n| at.contains(n.rect().center())) {
            n.click();
            h.run_steps(3);
            eprintln!("PROBE   expanded after click: {:?}", h.state().combine_expanded());
        }
    }
}

#[test]
fn probe_combine_pages() {
    let files: Vec<(String, Vec<u8>)> = vec![("a.pdf".into(), pages(1)), ("b.pdf".into(), pages(3))];
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.use_files(&egui::Context::default(), FilePurpose::Combine, files);
        app
    });
    h.run_steps(4);
    let at = h.get_by_label("b.pdf").rect();
    h.hover_at(at.center());
    h.run_steps(2);
    eprintln!("PROBE pages tile b rect {at:?}");
    if let Some(n) = h.query_all_by_label("Expand").find(|n| at.contains(n.rect().center())) {
        n.click();
        h.run_steps(2);
    }
    eprintln!("PROBE pages expanded {:?}", h.state().combine_expanded());
    for n in h.query_all_by(|n| n.role() == Role::ListItem) {
        eprintln!("PROBE   item {:?} {:?} hidden {}", n.label(), n.rect(), n.accesskit_node().is_hidden());
    }
    if let Some(n) = h.query_by_label("Page 2 · b.pdf") {
        let r = n.rect();
        eprintln!("PROBE page card rect {r:?} content {:?}", h.ctx.content_rect());
        n.click();
        h.run_steps(2);
        eprintln!("PROBE pages picked {:?}", h.state().combine_selected_pages());
    }
    for n in h.query_all_by(|n| matches!(n.role(), Role::Button) && n.label().is_some_and(|l| l == "Combine" || l == "Undo")) {
        eprintln!("PROBE   button {:?} {:?}", n.label(), n.rect());
    }
}
