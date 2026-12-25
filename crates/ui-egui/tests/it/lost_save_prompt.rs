//! The question about unsaved changes: its buttons by the keyboard alone, and how it reaches a user who is in another
//! program when it opens.

use std::path::Path;
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Key, Modifiers, UserAttentionType, ViewportCommand, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Edit;
use halopdf_host::ScriptedFiles;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::fire_menu;

type App = Harness<'static, HaloPdfApp>;

const FILE: &str = "/docs/doc.pdf";

/// Two pages opened from [`FILE`], one of them turned and not saved.
fn changed() -> (App, Arc<ScriptedFiles>) {
    let bytes = crate::support::fixtures::numbered_pages(2);
    let files = Arc::new(ScriptedFiles::answering(Vec::new()).with_file(Path::new(FILE), bytes.clone()));
    let of_app = files.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::app_with_files(of_app);
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "doc.pdf", Some(FILE.into()), bytes).unwrap();
        app
    });
    h.run_steps(4);
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    h.run_steps(2);
    (h, files)
}

fn asking(h: &App) -> bool {
    h.query_by(|n| n.role() == Role::AlertDialog && n.label().is_some_and(|l| l.starts_with("Save changes to “doc.pdf”"))).is_some()
}

/// The button of the question that has the keyboard.
fn chosen(h: &App) -> Option<String> {
    let question = h.get_by_role(Role::AlertDialog);
    let name = question.query_all_by_role(Role::Button).find(|button| button.accesskit_node().is_focused()).and_then(|button| button.label());
    name
}

/// What the answer did: whether the document closed, and whether its file was written.
fn outcome(h: &App, files: &ScriptedFiles) -> (bool, bool) {
    let original = crate::support::fixtures::numbered_pages(2);
    let written = files.file(Path::new(FILE)).is_some_and(|bytes| bytes.as_slice() != original.as_slice());
    (h.state().views.is_empty(), written)
}

/// Save has the keyboard as the question opens. The arrows and Tab move over the three buttons, and Enter and Space
/// press the one they are on.
#[test]
fn the_save_prompt_moves_between_buttons_with_the_keyboard() {
    const TAB: (Modifiers, Key) = (Modifiers::NONE, Key::Tab);
    const BACK: (Modifiers, Key) = (Modifiers::SHIFT, Key::Tab);
    const LEFT: (Modifiers, Key) = (Modifiers::NONE, Key::ArrowLeft);
    const RIGHT: (Modifiers, Key) = (Modifiers::NONE, Key::ArrowRight);
    let (saved, kept, thrown) = ((true, true), (false, false), (true, false));
    type Case<'a> = (&'a [(Modifiers, Key)], &'a str, (bool, bool));
    let cases: [Case; 7] = [
        (&[], "Save", saved),
        (&[LEFT], "Cancel", kept),
        (&[LEFT, LEFT], "Don't save", thrown),
        (&[LEFT, RIGHT], "Save", saved),
        (&[BACK], "Cancel", kept),
        (&[BACK, BACK], "Don't save", thrown),
        (&[BACK, BACK, TAB, TAB], "Save", saved),
    ];
    for press in [Key::Enter, Key::Space] {
        for (keys, button, expected) in cases {
            let (mut h, files) = changed();
            h.key_press_modifiers(Modifiers::COMMAND, Key::W);
            h.run_steps(3);
            assert!(asking(&h));
            for (modifiers, key) in keys {
                h.key_press_modifiers(*modifiers, *key);
                h.run_steps(2);
            }
            assert_eq!(chosen(&h).as_deref(), Some(button), "after {keys:?}");
            h.key_press(press);
            h.run_steps(4);
            assert!(!asking(&h), "{press:?} on {button} answers");
            assert_eq!(outcome(&h, &files), expected, "{press:?} on {button}");
        }
    }
}

/// Says to the app whether its window is the one in front.
fn in_front(h: &mut App, focused: bool) {
    h.input_mut().focused = focused;
    h.input_mut().viewports.entry(ViewportId::ROOT).or_default().focused = Some(focused);
}

/// Runs `frames` frames and returns the requests for the user's attention they made.
fn requests(h: &mut App, frames: usize) -> Vec<UserAttentionType> {
    let mut made = Vec::new();
    for _ in 0..frames {
        h.step();
        made.extend(h.output().viewport_output.values().flat_map(|out| &out.commands).filter_map(|command| match command {
            ViewportCommand::RequestUserAttention(kind) => Some(*kind),
            _ => None,
        }));
    }
    made
}

/// Quit chosen from the Dock while the user is in another program: the question asks for attention, once, until the
/// user comes back or answers. One that opens in front of the user asks for none.
#[test]
fn a_save_prompt_opened_in_the_background_asks_for_attention_until_the_user_returns() {
    let (mut h, _files) = changed();
    in_front(&mut h, true);
    h.run_steps(2);
    fire_menu(&mut h, "app.quit");
    assert_eq!(requests(&mut h, 4), [], "the user sees it open");
    assert!(asking(&h));

    let (mut h, _files) = changed();
    in_front(&mut h, false);
    h.run_steps(2);
    halopdf_ui::runtime::commands::fire(&h.ctx, "app.quit".into(), halopdf_ui::runtime::commands::FireSource::Menu);
    assert_eq!(requests(&mut h, 6), [UserAttentionType::Critical], "asked for once");
    assert!(asking(&h));
    in_front(&mut h, true);
    assert_eq!(requests(&mut h, 4), [UserAttentionType::Reset], "the user is back");
    assert!(asking(&h), "the question is still there to answer");
}
