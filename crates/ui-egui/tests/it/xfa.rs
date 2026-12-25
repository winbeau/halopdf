//! XFA forms and scripts: HaloPDF supports neither, and says so instead of silently showing a
//! placeholder page, dropping data or leaving a button without an answer.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_ui::runtime::{env::WindowKey, toast};
use halopdf_ui_egui::HaloPdfApp;

/// A one-page PDF with a proper xref; `acroform` is the catalog's /AcroForm (or empty), `extra`
/// more catalog entries, `objects` extra objects numbered from 5; the widgets among them are the
/// page's annotations.
fn pdf(acroform: &str, extra: &str, objects: &[&str]) -> Vec<u8> {
    let annots: Vec<String> = (5..).zip(objects).filter(|(_, o)| o.contains("/Widget")).map(|(n, _)| format!("{n} 0 R")).collect();
    let mut objs: Vec<String> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {acroform} {extra} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Annots [{}] >>", annots.join(" ")),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ];
    objs.extend(objects.iter().map(ToString::to_string));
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

const XFA_PACKET: &str = "<< /Length 52 >>\nstream\n<xdp:xdp xmlns:xdp=\"http://ns.adobe.com/xdp/\"></xdp:xdp>\nendstream";

fn open(bytes: Vec<u8>) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, bytes).expect("opens");
            app
        }
    });
    h.run_steps(4);
    h
}

fn xfa(h: &Harness<'static, HaloPdfApp>) -> Option<halopdf_render::Xfa> {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap().info.xfa
}

#[test]
fn a_dynamic_xfa_form_says_its_page_is_a_placeholder() {
    // No fields, the form lives in the XFA packets (an array of name/stream pairs here), but
    // the packets hold no template: the placeholder page stays, with a notice.
    let h = open(pdf("/AcroForm << /Fields [] /XFA [(template) 5 0 R] >>", "/NeedsRendering true", &[XFA_PACKET]));
    assert_eq!(xfa(&h), Some(halopdf_render::Xfa::Dynamic));
    h.get_by_label_contains("dynamic XFA form");
    // And without /NeedsRendering, no fields still means nothing to fill but the placeholder.
    let h = open(pdf("/AcroForm << /Fields [] /XFA 5 0 R >>", "", &[XFA_PACKET]));
    assert_eq!(xfa(&h), Some(halopdf_render::Xfa::Dynamic));
}

#[test]
fn a_hybrid_xfa_form_is_filled_in_as_an_ordinary_form_and_says_what_goes() {
    let mut h = open(halopdf_testkit::hybrid_xfa_form("<name>Ada</name><note>only here</note>"));
    assert_eq!(xfa(&h), Some(halopdf_render::Xfa::Static));
    h.get_by_label_contains("This form also holds XFA data, which HaloPDF doesn't support.");
    // Opening it changes nothing, and the highlight toggle (on by default) is still offered.
    assert!(!document(&h).dirty);
    h.get_by_label("Hide field highlights");

    click_field(&mut h, "form1[0].name[0]");
    h.event(egui::Event::Text("X".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    assert_eq!(xfa(&h), None, "changing a field removes the XFA part");
    let said = notices(&h);
    assert!(said.iter().any(|t| t.contains("XFA data was removed") && t.contains("note")), "{said:?}");
    assert!(!said.iter().any(|t| t.contains("only here")), "a lost value is named, not shown: {said:?}");
    assert!(h.query_by_label_contains("This form also holds XFA data").is_none(), "the bar goes with the XFA");
}

#[test]
fn a_document_with_scripts_says_they_are_not_run() {
    let form = "/AcroForm << /Fields [5 0 R] >> /OpenAction << /S /JavaScript /JS (app.alert\\('hi'\\);) >>";
    let button = "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /Rect [20 140 200 180] /P 3 0 R /F 4 /A << /S /JavaScript /JS (var a = 1;) >> >>";
    let mut h = open(pdf(form, "", &[button]));
    h.get_by_label_contains("This document has scripts. HaloPDF doesn't run them; they stay in the file unchanged.");
    click_field(&mut h, "go");
    let said = notices(&h);
    assert!(said.iter().any(|t| t == "go has a script or action that HaloPDF doesn't run."), "{said:?}");
    assert!(!document(&h).dirty, "pressing it changes nothing");
}

#[test]
fn ordinary_forms_and_documents_have_no_xfa_notice() {
    let field = "<< /FT /Tx /T (name) /Rect [20 20 200 40] /Type /Annot /Subtype /Widget /P 3 0 R >>";
    let h = open(pdf("/AcroForm << /Fields [5 0 R] >>", "", &[field]));
    assert_eq!(xfa(&h), None);
    assert!(h.query_by_label_contains("XFA").is_none());
    h.get_by_label_contains("interactive form fields");
    // A malformed /XFA (a number) still counts as XFA; it never crashes the open.
    let h = open(pdf("/AcroForm << /Fields [] /XFA 42 >>", "", &[]));
    assert_eq!(xfa(&h), Some(halopdf_render::Xfa::Dynamic));
}

/// Click the centre of a field's widget.
fn click_field(h: &mut Harness<'static, HaloPdfApp>, name: &str) {
    let p = {
        let s = h.state();
        let doc = s.session.get(s.views[0].id).unwrap();
        let f = doc.form.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}"));
        halopdf_ui_egui::forms_ui::field_screen_rect(&s.views[0], &doc.info, f, 0).expect("on screen").center()
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
}

fn document<'h>(h: &'h Harness<'static, HaloPdfApp>) -> &'h halopdf_engine::Document {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap()
}

/// The texts of the notices on screen.
fn notices(h: &Harness<'static, HaloPdfApp>) -> Vec<String> {
    toast::cards(&h.ctx, &WindowKey::main())
        .into_iter()
        .map(|card| {
            let title = card.toast.title.as_ref().map(|t| t.as_str().to_owned()).unwrap_or_default();
            format!("{title}{}", card.toast.message.as_str())
        })
        .collect()
}
