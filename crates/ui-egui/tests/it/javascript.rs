//! Scripts and form data in the shell (egui_kittest): the Document JavaScripts dialog, merging data
//! files into a spreadsheet and field detection.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_theme::variant::Tone;
use halopdf_ui::runtime::{env::WindowKey, toast};
use halopdf_ui_egui::HaloPdfApp;

/// A form with a text field and a push button whose Mouse Up script fills it in.
fn form() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 6 0 R >> >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] >>",
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (greeting) /Rect [20 250 280 270] /P 3 0 R /F 4 >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (hello) /Rect [20 200 120 230] /P 3 0 R /F 4 /A << /S /JavaScript /JS (getField\\('greeting'\\).value = 'Hello from JavaScript'; app.alert\\('Filled in'\\);) >> >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    ];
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

fn harness() -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, form()).unwrap();
            app
        }
    });
    h.run_steps(4);
    h
}

/// A card as the window shows it: its title, its text and its tone.
type Shown = (Option<String>, String, Tone);

/// The cards on screen, oldest first. A notice with no message puts its one line in the text.
fn cards(h: &Harness<'static, HaloPdfApp>) -> Vec<Shown> {
    toast::cards(&h.ctx, &WindowKey::main())
        .into_iter()
        .map(|card| {
            let title = card.toast.title.as_ref().map(|t| t.as_str().to_owned());
            let message = card.toast.message.as_str().to_owned();
            if message.is_empty() { (None, title.unwrap_or_default(), card.toast.tone) } else { (title, message, card.toast.tone) }
        })
        .collect()
}

fn texts(h: &Harness<'static, HaloPdfApp>) -> Vec<String> {
    cards(h).into_iter().map(|c| c.1).collect()
}

/// The user's close action on every card, then the passes that act on it.
fn dismiss_all(h: &mut Harness<'static, HaloPdfApp>) {
    // Programmatic removal emits no close event; use the user's dismiss control. The cards shown now, one at a
    // time: cards are as wide as their text, so the next card's control moves once one closes.
    let shown = h.query_all_by(|node| !node.is_hidden() && node.label().as_deref() == Some("Dismiss")).count();
    for _ in 0..shown {
        if let Some(button) = h.query_all_by(|node| !node.is_hidden() && node.label().as_deref() == Some("Dismiss")).next() {
            button.click();
        }
        h.run_steps(3);
    }
}

#[test]
fn document_scripts_are_shown_and_edited() {
    let mut h = harness();
    assert!(h.execute("tools.document_js"));
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Document JavaScripts");
    h.get_by_label_contains("HaloPDF keeps these scripts in the file but doesn't run them.");
    let draft = h.state_mut().js_dialog.as_mut().expect("the Document JavaScripts dialog is open");
    draft.name = "init".into();
    draft.script = "function hi() { return 'hi'; }".into();
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Document JavaScripts").get_by_label("Save").click();
    h.run_steps(2);
    let id = h.state().active_ids().unwrap().1;
    assert_eq!(h.state().session.get(id).unwrap().document_scripts()[0].0, "init");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().js_dialog.is_none(), "Escape closes the dialog");
}

#[test]
fn merge_data_files_into_a_spreadsheet() {
    let dir = std::env::temp_dir().join(format!("halopdf-merge-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("report.csv");
    // PLAN: assumed `crate::support::host_with_files(ScriptedFiles) -> Arc<Host>` (pdf-chrome-w9) and `HaloPdfApp::with_host`
    let files = std::sync::Arc::new(halopdf_host::ScriptedFiles::answering([halopdf_host::Picked::Paths(vec![out.clone()])]));
    let host = crate::support::host_with_files(files.clone());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::test_app(host);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        }
    });
    h.run_steps(2);
    h.state_mut().merge_data_files(vec![("form.pdf".into(), form())]);
    h.run_steps(4);
    assert_eq!(files.file(&out).unwrap(), b"greeting\n\n");
    assert!(texts(&h).iter().any(|t| t.starts_with("Merged 1 file")), "{:?}", texts(&h));
    dismiss_all(&mut h);
    h.state_mut().merge_data_files(vec![("x.fdf".into(), b"junk".to_vec())]);
    h.run_steps(4);
    assert!(texts(&h).iter().any(|t| t.starts_with("x.fdf:")), "{:?}", texts(&h));
}

#[test]
fn prepare_a_form_detects_fields_on_a_paper_form() {
    let paper = halopdf_engine::Session::new().create_from_text("t", "Name: ____________________\n\nPhone: ____________________").unwrap().to_vec();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "paper.pdf", None, paper.clone()).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("form.prepare"));
    h.run_steps(3);
    let app = h.state();
    let id = app.active_ids().unwrap().1;
    let names: Vec<String> = app.session.get(id).unwrap().form.iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, ["Name", "Phone"]);
    assert!(texts(&h).iter().any(|t| t == "Detected 2 form fields"), "{:?}", texts(&h));
}

/// A click on an image field asks for a picture and puts it in the field clicked, though another
/// field has the same name; undo and redo take it out and back.
#[test]
fn clicking_duplicate_image_buttons_imports_only_into_the_clicked_field() {
    let _gpu = crate::gpu();
    let mut session = halopdf_engine::Session::new();
    let bytes = session.create_blank(300.0, 300.0, 1).unwrap();
    let id = session.open("images.pdf", None, bytes, None).unwrap();
    for (name, x) in [("first", 20.0), ("second", 160.0)] {
        session
            .apply(
                id,
                halopdf_engine::Edit::AddField {
                    page: 0,
                    rect: [x, 200.0, x + 100.0, 230.0],
                    kind: halopdf_engine::NewField::Image,
                    name: Some(name.into()),
                },
            )
            .unwrap();
    }
    let mut cos = halopdf_cos::Document::open(session.save_bytes(id).unwrap()).unwrap();
    for field in session.get(id).unwrap().form.iter() {
        cos.update_dict(field.obj, |d| d.set(b"T".to_vec(), halopdf_cos::PdfString::text("same"))).unwrap();
    }
    let bytes = halopdf_cos::write_full(&cos, &Default::default()).unwrap();
    let dir = std::env::temp_dir().join(format!("halopdf-exact-image-click-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("synthetic.png");
    let img = halopdf_image_codecs::Image::from_u8(2, 2, halopdf_image_codecs::ChannelLayout::Rgb, vec![120u8; 12]).unwrap();
    let png = halopdf_image_codecs::encode(&img, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default()).unwrap();
    std::fs::write(&path, png).unwrap();
    // The image picker answers with the PNG.
    let files = std::sync::Arc::new(halopdf_host::ScriptedFiles::answering([halopdf_host::Picked::Paths(vec![path.clone()])]));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::app_with_files(files);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "images.pdf", None, bytes).unwrap();
            app
        }
    });
    h.run_steps(6);
    let rect = h.state().views[0].page_screen_rect(0).unwrap();
    let at = rect.min + egui::vec2(rect.width() * 210.0 / 300.0, rect.height() * 85.0 / 300.0);
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(3);
    let icons = |h: &mut Harness<'_, HaloPdfApp>| {
        let id = h.state().active_ids().unwrap().1;
        let cos = halopdf_cos::Document::open(h.state_mut().session.save_bytes(id).unwrap()).unwrap();
        let root = cos.root().unwrap();
        let form = cos.get(root).as_dict().unwrap().get(b"AcroForm").map(|v| cos.resolve(v)).unwrap();
        form.as_dict()
            .unwrap()
            .get(b"Fields")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                cos.resolve(r)
                    .as_dict()
                    .and_then(|d| d.get(b"MK").map(|v| cos.resolve(v)))
                    .is_some_and(|m| m.as_dict().is_some_and(|d| d.contains(b"I")))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(icons(&mut h), [false, true]);
    assert!(h.execute("edit.undo"));
    h.run_steps(2);
    assert_eq!(icons(&mut h), [false, false]);
    assert!(h.execute("edit.redo"));
    h.run_steps(2);
    assert_eq!(icons(&mut h), [false, true]);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
