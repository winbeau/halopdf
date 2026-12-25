//! A drop-down of a form chosen from with the keyboard alone.

use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_engine::{Edit, FieldProps};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::input::{Button, click_at};

type App = Harness<'static, HaloPdfApp>;

/// The form with the drop-down "country", given the options `options`.
fn form(options: &[String]) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1250.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&ctx, "left", "closed").unwrap();
        app.set_option(&ctx, "zoom", "150").unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    let props = Box::new(FieldProps { options: Some(options.to_vec()), ..Default::default() });
    assert!(h.state_mut().apply_edit(&ctx, Edit::SetFieldProps { name: "country".into(), props }));
    crate::support::settle(&mut h);
    h
}

fn value(h: &App) -> Vec<String> {
    let app = h.state();
    app.session.get(app.views[0].id).unwrap().form.iter().find(|f| f.name == "country").unwrap().value.clone()
}

/// Opens the list with a click on the field.
fn open(h: &mut App) {
    let at = {
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        let field = doc.form.iter().find(|f| f.name == "country").unwrap();
        halopdf_ui_egui::forms_ui::field_screen_rect(&app.views[0], &doc.info, field, 0).expect("on screen").center()
    };
    click_at(h, at, Button::Primary);
    h.run_steps(2);
}

/// The arrow keys, Page Up and Down, Home and End move through the open list, which scrolls to what they reach, and
/// Enter chooses it and closes the list. Until then the field keeps its value.
#[test]
fn the_arrow_keys_move_through_a_drop_downs_list_and_enter_chooses() {
    let options: Vec<String> = (0..30).map(|i| format!("Option {i:02}")).collect();
    let cases: [(&[Key], usize); 5] = [
        (&[Key::Home, Key::ArrowDown, Key::ArrowDown], 2),
        (&[Key::Home, Key::ArrowDown, Key::ArrowDown, Key::ArrowUp], 1),
        (&[Key::End], 29),
        (&[Key::End, Key::ArrowUp], 28),
        (&[Key::End, Key::ArrowDown], 29),
    ];
    for (keys, reached) in cases {
        let mut h = form(&options);
        let before = value(&h);
        open(&mut h);
        assert!(h.query_by_label("Option 00").is_some(), "the list is open");
        for key in keys {
            h.key_press(*key);
            h.run_steps(2);
        }
        assert_eq!(value(&h), before, "{keys:?}: moving chooses nothing yet");
        assert!(h.query_by_label(&options[reached]).is_some(), "{keys:?}: the list shows {}", options[reached]);
        h.key_press(Key::Enter);
        h.run_steps(4);
        assert_eq!(value(&h), [options[reached].clone()], "{keys:?}");
        assert!(h.query_by_label(&options[reached]).is_none(), "{keys:?}: the list is closed");
    }
    // Page Down goes on by more than a row, and Page Up as far back.
    let mut h = form(&options);
    open(&mut h);
    let rows = options.iter().filter(|option| h.query_by_label(option.as_str()).is_some()).count();
    for key in [Key::Home, Key::PageDown, Key::PageDown, Key::PageUp, Key::Enter] {
        h.key_press(key);
        h.run_steps(3);
    }
    let one = options.iter().position(|o| [o.clone()] == value(&h)[..]).expect("an option is chosen");
    assert!((2..=rows).contains(&one), "one page down is {one} rows, of {rows}");
}
