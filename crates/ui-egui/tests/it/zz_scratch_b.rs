//! Scratch diagnostics for F0b (never committed): dump the accessibility tree and a screenshot of some states.
use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_ui_egui::HaloPdfApp;

const FIXTURE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Annots [9 0 R] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >> endobj
6 0 obj << /Type /Outlines /First 7 0 R /Last 8 0 R /Count 2 >> endobj
7 0 obj << /Title (Alpha section) /Parent 6 0 R /Next 8 0 R /Dest [3 0 R /Fit] >> endobj
8 0 obj << /Title (Beta section) /Parent 6 0 R /Prev 7 0 R /Dest [4 0 R /Fit] >> endobj
9 0 obj << /Type /Annot /Subtype /Text /Rect [10 370 30 390] /T (Tester) /Contents (Check the numbers) >> endobj
trailer << /Root 1 0 R >>
%%EOF";

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/scratch");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn dump(h: &mut Harness<'static, HaloPdfApp>, name: &str, shot: bool) {
    h.run_steps(3);
    let mut text = String::new();
    for n in h.query_all_by(|_| true) {
        let a = n.accesskit_node();
        if a.is_hidden() {
            continue;
        }
        let label = a.label().unwrap_or_default();
        let value = a.value().unwrap_or_default();
        if label.is_empty() && value.is_empty() {
            continue;
        }
        let Some(r) = a.bounding_box() else { continue };
        text.push_str(&format!(
            "{:?} {:?} {:?} [{:.0} {:.0} {:.0} {:.0}]{}\n",
            a.role(),
            label,
            value,
            r.x0,
            r.y0,
            r.x1 - r.x0,
            r.y1 - r.y0,
            if a.is_disabled() { " disabled" } else { "" }
        ));
    }
    std::fs::write(out_dir().join(format!("{name}.txt")), text).unwrap();
    if shot {
        let _gpu = crate::gpu();
        h.render().unwrap().save(out_dir().join(format!("{name}.png"))).unwrap();
    }
}

fn harness(bytes: Option<&'static [u8]>, setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        if let Some(bytes) = bytes {
            app.open_bytes(&egui::Context::default(), "fixture.pdf", None, bytes.to_vec()).unwrap();
        }
        setup(&mut app);
        app
    });
    h.run_steps(6);
    h
}

#[test]
fn zz_dump_states() {
    let mut h = harness(None, |_| {});
    dump(&mut h, "home", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |_| {});
    dump(&mut h, "doc_select", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app.set_option(&egui::Context::default(), "quick", "callout").unwrap();
    });
    dump(&mut h, "doc_callout", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
    });
    h.execute("sign.fill.text");
    dump(&mut h, "doc_fill_text", true);
    drop(h);

    let mut h = harness(Some(include_bytes!("../data/form.pdf")), |_| {});
    h.execute("comment.stamp");
    dump(&mut h, "doc_stamp_palette", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "mode", "edit").unwrap();
    });
    dump(&mut h, "doc_edit_mode", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "mode", "all").unwrap();
    });
    dump(&mut h, "doc_all_tools", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |_| {});
    h.execute("tools.expand");
    dump(&mut h, "doc_all_tools_expanded", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |_| {});
    h.execute("form.prepare");
    dump(&mut h, "doc_form_prepare", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "mode", "read").unwrap();
    });
    dump(&mut h, "doc_read", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        app.set_option(&egui::Context::default(), "ribbon-tab", "comments").unwrap();
    });
    dump(&mut h, "doc_ribbon_comments", false);
    drop(h);
}

#[test]
fn zz_dump_calendar() {
    let mut h = harness(Some(include_bytes!("../data/form.pdf")), |app| {
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
    });
    let ctx_h = h.ctx.clone();
    h.state_mut().apply_edit(
        &ctx_h,
        halopdf_engine::Edit::AddField { page: 0, rect: [50.0, 40.0, 200.0, 60.0], kind: halopdf_engine::NewField::Date, name: Some("due".into()) },
    );
    h.run_steps(4);
    let p = {
        let s = h.state();
        let doc = s.session.get(s.views[0].id).unwrap();
        let f = doc.form.iter().find(|f| f.name == "due").unwrap();
        halopdf_ui_egui::forms_ui::field_screen_rect(&s.views[0], &doc.info, f, 0).expect("on screen").center()
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(3);
    dump(&mut h, "calendar_open", true);
}

#[test]
fn zz_dump_stamp_place() {
    let mut h = harness(Some(include_bytes!("../data/form.pdf")), |app| {
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
    });
    h.execute("comment.stamp");
    h.run_steps(2);
    h.get_all_by_label("APPROVED").next().expect("dynamic approved").click();
    h.run_steps(2);
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let p = r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85);
    let mut text = format!("page rect {r:?} point {p:?} tool {:?}\n", h.state().quick_tool);
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    text.push_str(&format!("annots {:?} tool {:?}\n", doc.info.annotations.iter().map(|a| a.subtype.clone()).collect::<Vec<_>>(), s.quick_tool));
    std::fs::write(out_dir().join("stamp_place.txt"), text).unwrap();
    dump(&mut h, "stamp_after", true);
}

fn open_panels(app: &mut HaloPdfApp) {
    for panel in ["tools", "toolbar"] {
        halopdf_ui_egui::side_panels::command(app, false, &serde_json::json!({ "panel": panel, "open": true })).unwrap();
    }
}

#[test]
fn zz_dump_more() {
    let mut h = harness(Some(FIXTURE), open_panels);
    dump(&mut h, "m_doc_panels", true);
    drop(h);

    let mut h = harness(None, open_panels);
    dump(&mut h, "m_home_panels", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |_| {});
    h.execute("sign.fill.signature");
    h.run_steps(3);
    dump(&mut h, "m_sign_pad", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), open_panels);
    h.execute("sign.fill.text");
    h.run_steps(3);
    dump(&mut h, "m_fill_text_panels", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        open_panels(app);
        app.set_option(&egui::Context::default(), "quick", "square").unwrap();
    });
    dump(&mut h, "m_square_panels", true);
    drop(h);

    let mut h = harness(Some(FIXTURE), |_| {});
    h.set_option("dialog", "preferences").unwrap();
    h.run_steps(3);
    dump(&mut h, "m_prefs", false);
    drop(h);

    let mut h = harness(Some(FIXTURE), |app| {
        open_panels(app);
        app.set_option(&egui::Context::default(), "mode", "edit").unwrap();
        app.set_option(&egui::Context::default(), "tool", "edit").unwrap();
    });
    dump(&mut h, "m_edit_tool", true);
    drop(h);
}
