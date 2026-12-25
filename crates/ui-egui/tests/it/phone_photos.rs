//! The photos of a phone (HEIC) and WebP pictures become PDF pages, stamps, watermarks and parts of a combined file, upright as
//! they were taken; one that can't be read says why.

use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_host::ScriptedFiles;
use halopdf_ui_egui::{FilePurpose, HaloPdfApp, QuickTool};

use crate::support::{AppHarness as _, install_runtime, shown_notice, wait_until};

type App = Harness<'static, HaloPdfApp>;

/// A picture 200 pixels wide and 120 high, red to the left and blue to the right, taken with the camera turned: it is shown a
/// quarter turn clockwise, 120 wide, with the red at the top.
fn jpeg() -> Vec<u8> {
    let picture = halopdf_image_codecs::Image::from_u8(
        200,
        120,
        halopdf_image_codecs::ChannelLayout::Rgb,
        (0..200 * 120).flat_map(|i| if i % 200 < 100 { [200, 30, 30] } else { [30, 40, 200] }).collect(),
    );
    let plain =
        halopdf_image_codecs::encode(&picture.unwrap(), halopdf_image_codecs::Format::Jpeg, &halopdf_image_codecs::EncodeOptions::default()).unwrap();
    let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend_from_slice(&[6, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = plain[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&plain[2..]);
    out
}

/// The same as a phone stores it.
#[cfg(target_os = "macos")]
fn heic() -> Vec<u8> {
    static MADE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let make = || {
        let folder = std::env::temp_dir().join(format!("halopdf-phone-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (jpg, heic) = (folder.join("a.jpg"), folder.join("a.heic"));
        std::fs::write(&jpg, jpeg()).unwrap();
        let made = std::process::Command::new("/usr/bin/sips").args(["-s", "format", "heic"]).arg(&jpg).arg("--out").arg(&heic).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        let bytes = std::fs::read(&heic).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        bytes
    };
    MADE.get_or_init(make).clone()
}

fn webp() -> Vec<u8> {
    let picture = halopdf_image_codecs::Image::from_u8(30, 20, halopdf_image_codecs::ChannelLayout::Rgb, vec![120; 30 * 20 * 3]).unwrap();
    halopdf_image_codecs::encode(&picture, halopdf_image_codecs::Format::WebP, &halopdf_image_codecs::EncodeOptions::default()).unwrap()
}

/// Bytes that say they are a HEIC picture and aren't one.
#[cfg(target_os = "macos")]
fn broken() -> Vec<u8> {
    [b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".as_slice(), &[7; 400]].concat()
}

fn opened(files: Arc<ScriptedFiles>, document: bool) -> App {
    let host = crate::support::host_with_files(files);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        install_runtime(&cc.egui_ctx);
        let mut app = crate::support::test_app(host);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        if document {
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        }
        app
    });
    h.run_steps(4);
    h
}

fn app(document: bool) -> App {
    opened(Arc::new(ScriptedFiles::new()), document)
}

/// The sizes of the pages of the document opened last.
fn pages(h: &App) -> Vec<(f32, f32)> {
    h.state().session.docs().last().unwrap().info.pages.iter().map(|p| (p.width, p.height)).collect()
}

/// Whether the first page of the document opened last is red at its top and blue at its bottom.
fn upright(h: &App) -> bool {
    let doc = h.state().session.docs().last().unwrap();
    let request = halopdf_render::RenderRequest { page: 0, scale: 1.0, ..Default::default() };
    let page = halopdf_render::PageRenderer::new(doc.bytes.clone(), Default::default()).render(request);
    let at = |x: usize, y: usize| page.rgba.as_chunks::<4>().0[y * page.width as usize + x];
    let (x, high) = (page.width as usize / 2, page.height as usize);
    let (top, bottom) = (at(x, high / 8), at(x, high * 7 / 8));
    top[0] > 150 && top[2] < 90 && bottom[2] > 150 && bottom[0] < 90
}

/// Every place that asks for a picture to make a PDF of offers the same kinds.
#[test]
fn the_file_panels_offer_the_photos_of_a_phone() {
    let kinds = |asked: &ScriptedFiles| -> Vec<String> {
        asked.requests().last().expect("a file panel").filters.iter().flat_map(|filter| filter.extensions.clone()).collect()
    };
    for command in ["create.images", "create.multiple", "page.combine", "file.open"] {
        let files = Arc::new(ScriptedFiles::new());
        let mut h = opened(files.clone(), true);
        assert!(h.execute(command), "{command}");
        h.run_steps(3);
        if files.requests().is_empty() {
            // Combine shows its tab first.
            h.query_all_by_label_contains("Add files").next().expect("a button").click();
            h.run_steps(3);
        }
        let kinds = kinds(&files);
        for kind in halopdf_engine::PICTURE_EXTENSIONS {
            assert!(kinds.iter().any(|own| own == kind), "{command} leaves {kind} out: {kinds:?}");
        }
    }
    let files = Arc::new(ScriptedFiles::new());
    let mut h = opened(files.clone(), true);
    assert!(h.execute("comment.stamp"));
    h.run_steps(3);
    let create = h.get_by_label("Create custom stamp…");
    create.scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Create custom stamp…").click();
    h.run_steps(3);
    assert!(kinds(&files).contains(&"heic".into()) && kinds(&files).contains(&"webp".into()), "a stamp: {:?}", kinds(&files));
    let files = Arc::new(ScriptedFiles::new());
    let mut h = opened(files.clone(), true);
    assert!(h.execute("edit.watermark"));
    h.run_steps(3);
    h.get_by_role_and_label(Role::RadioButton, "File").click();
    h.run_steps(3);
    h.get_by_label("Browse…").click();
    h.run_steps(3);
    assert!(kinds(&files).contains(&"heic".into()) && kinds(&files).contains(&"webp".into()), "a watermark: {:?}", kinds(&files));
}

#[cfg(target_os = "macos")]
#[test]
fn photos_become_pages_upright() {
    let mut h = app(false);
    h.state_mut().create_from_images(vec![("a.heic".into(), heic()), ("b.webp".into(), webp())]);
    h.run_steps(3);
    assert_eq!(pages(&h).len(), 2, "{:?}", shown_notice(&h));
    assert!(pages(&h)[0].0 < pages(&h)[0].1 && upright(&h), "{:?}", pages(&h));
}

#[cfg(target_os = "macos")]
#[test]
fn a_photo_opens_as_a_new_pdf() {
    let mut h = app(false);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "IMG_0001.HEIC", None, heic()).unwrap();
    h.run_steps(3);
    assert_eq!((h.state().session.docs()[0].name.as_str(), pages(&h).len()), ("IMG_0001.pdf", 1));
    assert!(upright(&h));
    // As the window hands over a dropped file.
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
    let mut h = app(false);
    crate::support::input::drop_files(&mut h, [Arc::new(Dropped("dropped.heic", heic())) as egui::DroppedFileHandle]);
    wait_until(&mut h, "the dropped photo", |app| !app.session.docs().is_empty());
    assert_eq!(h.state().session.docs()[0].name, "dropped.pdf");
    assert!(upright(&h));
}

/// A stamp keeps the photo as any computer can read it, so its library can go to one that is no Mac.
#[cfg(target_os = "macos")]
#[test]
fn a_photo_becomes_a_stamp() {
    let mut h = app(true);
    assert!(h.execute("comment.stamp"));
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "seal.heic".into(), heic());
    h.run_steps(3);
    h.get_by_label("Create").click();
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    assert!(h.state().custom_stamps[0].data.starts_with(&[0xff, 0xd8]), "stored as a JPEG");
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let at = page.min + egui::vec2(page.width() * 0.5, page.height() * 0.4);
    crate::support::input::click_at(&mut h, at, crate::support::input::Button::Primary);
    h.run_steps(4);
    let doc = &h.state().session.docs()[0];
    let stamp = doc.info.annotations.iter().find(|a| a.subtype == "Stamp").unwrap_or_else(|| panic!("{:?}", shown_notice(&h)));
    assert!(stamp.rect[3] - stamp.rect[1] > stamp.rect[2] - stamp.rect[0], "it stands upright: {:?}", stamp.rect);
}

#[cfg(target_os = "macos")]
#[test]
fn a_photo_becomes_a_watermark_and_a_background() {
    for command in ["edit.watermark", "edit.background"] {
        let picked = halopdf_host::Picked::Contents(vec![("photo.heic".into(), heic())]);
        let mut h = opened(Arc::new(ScriptedFiles::answering([picked])), true);
        assert!(h.execute(command));
        h.run_steps(3);
        h.get_by_role_and_label(Role::RadioButton, "File").click();
        h.run_steps(3);
        h.get_by_label("Browse…").click();
        h.run_steps(4);
        assert_eq!(h.get_by_role_and_label(Role::TextInput, "File").value().as_deref(), Some("photo.heic"));
        h.get_by_role(Role::Dialog).get_by_label("Add").click();
        h.run_steps(4);
        let doc = &h.state().session.docs()[0];
        assert!(doc.can_undo().is_some_and(|label| label.starts_with("Add ")), "{command}: {:?}", shown_notice(&h));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn photos_are_combined_with_other_files() {
    let mut h = app(false);
    let ctx = h.ctx.clone();
    let files = vec![("form.pdf".into(), include_bytes!("../data/form.pdf").to_vec()), ("a.heic".into(), heic()), ("b.webp".into(), webp())];
    h.state_mut().use_files(&ctx, FilePurpose::Combine, files);
    h.run_steps(4);
    assert_eq!(h.state().combine_draft.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["form.pdf", "a.heic", "b.webp"]);
    // In a folder that is added, too.
    let folder = std::env::temp_dir().join(format!("halopdf-phone-folder-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("IMG_2.HEIC"), heic()).unwrap();
    let mut h = opened(Arc::new(ScriptedFiles::answering([halopdf_host::Picked::Paths(vec![folder.clone()])])), false);
    h.state_mut().combine_add_folder(false);
    h.run_steps(6);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(h.state().combine_draft.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["IMG_2.HEIC"]);
}

/// A file that only calls itself a photo is refused with a reason, wherever it is taken.
#[cfg(target_os = "macos")]
#[test]
fn a_broken_photo_says_why() {
    let mut h = app(true);
    let ctx = h.ctx.clone();
    let why = h.state_mut().open_bytes(&ctx, "broken.heic", None, broken()).unwrap_err().to_string();
    assert!(why.contains("HEIC") && why.contains("broken.heic"), "{why}");
    h.state_mut().create_from_images(vec![("broken.heic".into(), broken())]);
    h.run_steps(3);
    let said = shown_notice(&h).unwrap_or_default();
    assert!(said.contains("HEIC") && said.contains("broken.heic"), "{said}");
    h.state_mut().start_custom_stamp(&ctx, "stamp.heic".into(), broken());
    h.run_steps(3);
    let said = shown_notice(&h).unwrap_or_default();
    assert!(said.contains("HEIC") && said.contains("stamp.heic"), "{said}");
    assert!(h.query_by_role_and_label(Role::Dialog, "Create Custom Stamp").is_none());
    assert_eq!(h.state().session.docs().len(), 1);
}
