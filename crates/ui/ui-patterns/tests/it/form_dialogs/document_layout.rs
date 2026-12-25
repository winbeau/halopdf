//! A document dialog (`ParamLayout::Document`) lays its rows out as Word for Mac's dialogs do: captions that end in one
//! column with the controls lined up after it, option groups on cards, the buttons across the foot.

use egui::{Rect, vec2};
use halopdf_ui::contract::{Bind, Role};
use halopdf_ui::patterns::form_dialogs::{DialogFields, DialogLayout, Param, ParamDialog, ParamLayout};
use halopdf_ui::testing::snapshot::layer_rects;
use halopdf_ui::testing::{Fixture, trial};

/// A dialog of two number rows, with a preview pane, in `layout`.
fn dialog(layout: ParamLayout) -> Fixture {
    let mut fixture = Fixture::new(move |ui| {
        let mut fields = DialogFields::new();
        let rows = vec![Param::number("pages", "Size", 1.0, 1.0, 0), Param::number("margin", "Corner radius", 2.0, 1.0, 0)];
        ParamDialog::new("document", "Split document", rows).layout(layout).previews(true).values(Bind::bound(&mut fields)).show(ui);
    });
    fixture.room(vec2(900.0, 700.0));
    fixture.settle();
    fixture
}

fn rect_of(fixture: &Fixture, name: &str) -> Rect {
    fixture.by_label(name).unwrap_or_else(|| panic!("{name:?} is shown")).rect
}

fn caption(fixture: &Fixture, text: &str) -> Rect {
    fixture.texts().iter().find(|run| run.text.trim_end_matches(':') == text).map(|run| run.rect).unwrap_or_else(|| panic!("{text:?} is painted"))
}

#[trial]
fn a_document_dialog_lines_its_controls_up_after_one_column_of_captions_over_the_buttons() {
    let beside = dialog(ParamLayout::Beside);
    let document = dialog(ParamLayout::Document);
    let (short, long) = (rect_of(&document, "Size"), rect_of(&document, "Corner radius"));
    assert!((short.min.x - long.min.x).abs() < 0.5, "the controls start in one line: {short:?} {long:?}");
    let ends = [caption(&document, "Size").max.x, caption(&document, "Corner radius").max.x];
    assert!((ends[0] - ends[1]).abs() < 1.0, "the captions end together: {ends:?}");
    let gap = short.min.x - ends[0];
    assert!((0.0..24.0).contains(&gap), "the control follows its caption closely: {gap}");
    let ok = rect_of(&document, "OK");
    assert!(ok.min.y > long.max.y, "the buttons sit under the rows: {ok:?} {long:?}");
    let ok_beside = rect_of(&beside, "OK");
    assert!(ok_beside.min.y < rect_of(&beside, "Corner radius").max.y, "the other layouts keep the buttons beside the rows");
}

/// The section of a document dialog sits on a card, its heading inset from the dialog's title; elsewhere it is not.
#[trial]
fn a_document_dialog_shades_its_option_groups() {
    let start = |layout: ParamLayout| {
        let mut fixture = Fixture::new(move |ui| {
            let mut fields = DialogFields::new();
            let rows = vec![Param::number("size", "Size", 1.0, 1.0, 0), Param::section("Marks"), Param::number("weight", "Weight", 2.0, 1.0, 0)];
            ParamDialog::new("shaded", "Add marks", rows).layout(layout).values(Bind::bound(&mut fields)).show(ui);
        });
        fixture.room(vec2(900.0, 700.0));
        fixture.settle();
        (caption(&fixture, "Add marks").min.x, caption(&fixture, "Marks").min.x)
    };
    let (outer, inner) = start(ParamLayout::Document);
    assert!(inner > outer + 2.0, "the group is inset on its card: {outer} {inner}");
    let (outer, inner) = start(ParamLayout::Beside);
    assert!((inner - outer).abs() < 2.0, "a plain dialog's group starts with its title: {outer} {inner}");
}

/// An app sets the layout of every dialog once, on the root's values; a dialog that names a layout keeps its own.
#[trial]
fn the_roots_dialog_layout_is_the_default_of_every_dialog() {
    let mut fixture = Fixture::new(|ui| {
        let mut fields = DialogFields::new();
        let rows = vec![Param::number("size", "Size", 1.0, 1.0, 0), Param::number("radius", "Corner radius", 2.0, 1.0, 0)];
        ParamDialog::new("default", "Marks", rows).values(Bind::bound(&mut fields)).show(ui);
    });
    fixture.root_value(DialogLayout(ParamLayout::Document));
    fixture.room(vec2(900.0, 700.0));
    fixture.settle();
    let (ok, last) = (rect_of(&fixture, "OK"), rect_of(&fixture, "Corner radius"));
    assert!(ok.min.y > last.max.y, "the root's layout applies, with the buttons under the rows: {ok:?} {last:?}");
}

/// A document dialog writes every decimal place a number row asks for ("0.50"); other dialogs trim the zeros.
#[trial]
fn a_document_dialog_keeps_the_decimals_of_its_number_rows() {
    let shown = |layout: ParamLayout| {
        let mut fixture = Fixture::new(move |ui| {
            let mut fields = DialogFields::new();
            ParamDialog::new("decimals", "Margins", vec![Param::number("top", "Top", 0.5, 0.01, 2)])
                .layout(layout)
                .values(Bind::bound(&mut fields))
                .show(ui);
        });
        fixture.room(vec2(900.0, 700.0));
        fixture.settle();
        fixture.texts().iter().map(|run| run.text.clone()).collect::<Vec<_>>()
    };
    assert!(shown(ParamLayout::Document).iter().any(|text| text == "0.50"), "the document layout writes both places");
    assert!(!shown(ParamLayout::Beside).iter().any(|text| text == "0.50"), "the plain layout trims the zero");
}

/// A dialog that closes when unchanged shows Close in place of OK and Cancel until a value differs from the opening one.
#[trial]
fn an_unchanged_dialog_shows_close_until_a_field_changes() {
    let fields = std::rc::Rc::new(std::cell::RefCell::new(DialogFields::new()));
    let shared = fields.clone();
    let mut fixture = Fixture::new(move |ui| {
        let rows = vec![Param::number("size", "Size", 1.0, 1.0, 0)];
        let mut fields = shared.borrow_mut();
        ParamDialog::new("close", "Properties", rows).close_unchanged(true).values(Bind::bound(&mut *fields)).show(ui);
    });
    fixture.room(vec2(900.0, 700.0));
    fixture.settle();
    assert!(fixture.by_label("OK").is_none() && fixture.by_label("Cancel").is_none(), "unchanged: no OK or Cancel");
    fields.borrow_mut().set("size", 5.0_f64);
    fixture.settle();
    assert!(fixture.by_label("OK").is_some() && fixture.by_label("Cancel").is_some(), "after an edit: OK and Cancel");
}

/// A document dialog shows its preview as a readable picture of the page beside the rows, not as a well across the dialog,
/// with the pager captioned "Preview: page 2 of 3" under it.
#[trial]
fn a_document_dialog_shows_a_page_picture_beside_its_rows_over_its_pager() {
    use halopdf_ui::patterns::form_dialogs::{PanePager, PreviewState};
    let mut fixture = Fixture::new(|ui| {
        let mut fields = DialogFields::new();
        let rows = vec![Param::number("size", "Size", 1.0, 1.0, 0)];
        let texture = egui::load::SizedTexture::new(egui::TextureId::default(), vec2(210.0, 297.0));
        let pager = PanePager { shown: 2, count: 3, back: true, next: true, ..PanePager::default() };

        ParamDialog::new("thumb", "Add watermark", rows)
            .layout(ParamLayout::Document)
            .previews(true)
            .preview(PreviewState::Ready(texture))
            .preview_pager(pager)
            .values(Bind::bound(&mut fields))
            .show(ui);
    });
    fixture.room(vec2(900.0, 700.0));
    fixture.settle();
    let pane = fixture.by_label("Preview").expect("the pane is shown").rect;
    let [dialog] = layer_rects(fixture.ctx())[..] else { panic!("one dialog") };
    assert!((pane.width() - 210.0).abs() < 1.0, "a picture whose large text can be read: {pane:?}");
    assert!((pane.height() / pane.width() - 4.0 / 3.0).abs() < 0.01, "in a page's proportion: {pane:?}");
    assert!(pane.width() < dialog.width() * 0.6, "not a well across the dialog: {pane:?} in {dialog:?}");
    let caption = caption(&fixture, "Preview: page 2 of 3");
    assert!(caption.min.y >= pane.max.y && pane.x_range().contains(caption.center().x), "the pager under it: {caption:?} {pane:?}");
    let row = rect_of(&fixture, "Size");
    assert!(!row.x_range().intersects(pane.x_range()) && row.min.y < pane.max.y, "the rows beside it: {row:?} {pane:?}");
}

/// A tabbed document dialog (Document Properties) is an aligned form: the captions share a column, and the text fields
/// have the length they have in any other document dialog, to one right edge.
#[trial]
fn a_tabbed_document_dialog_aligns_its_fields_and_keeps_their_length() {
    use halopdf_ui::patterns::form_dialogs::{ParamKind, ParamTab};
    let mut fixture = Fixture::new(|ui| {
        let mut fields = DialogFields::new();
        let tabs = vec![ParamTab::new(
            "Description",
            vec![
                Param::new("title", "Title", ParamKind::text("")),
                Param::new("author", "Author", ParamKind::text("")),
                Param::new("keywords", "Keywords", ParamKind::text("")),
            ],
        )];
        ParamDialog::new("props", "Document Properties", Vec::<Param>::new())
            .layout(ParamLayout::Document)
            .tabs(tabs)
            .values(Bind::bound(&mut fields))
            .show(ui);
    });
    fixture.room(vec2(900.0, 700.0));
    fixture.settle();
    let (title, author, keywords) = (rect_of(&fixture, "Title"), rect_of(&fixture, "Author"), rect_of(&fixture, "Keywords"));
    assert!(
        (title.min.x - author.min.x).abs() < 0.5 && (author.min.x - keywords.min.x).abs() < 0.5,
        "the fields start at one column: {title:?} {author:?} {keywords:?}"
    );
    assert!(
        (title.max.x - author.max.x).abs() < 0.5 && (author.max.x - keywords.max.x).abs() < 0.5,
        "the fields end at one edge: {title:?} {author:?} {keywords:?}"
    );
    let mut plain = Fixture::new(|ui| {
        let mut fields = DialogFields::new();
        let rows = vec![Param::new("title", "Title", ParamKind::text(""))];
        ParamDialog::new("plain", "Title", rows).layout(ParamLayout::Document).values(Bind::bound(&mut fields)).show(ui);
    });
    plain.room(vec2(900.0, 700.0));
    plain.settle();
    let alone = plain.by_role(Role::TEXT_INPUT).first().expect("the field shows").rect;
    assert!((title.width() - alone.width()).abs() < 0.5, "a field is as long with tabs as without: {title:?} {alone:?}");
}

/// A tabbed document dialog is as large on one tab as on another, whatever its rows are.
#[trial]
fn a_tabbed_document_dialog_keeps_its_size_from_tab_to_tab() {
    use halopdf_ui::patterns::form_dialogs::{ParamKind, ParamTab};
    let ways = || vec![("file".to_owned(), "File name".into()), ("title".to_owned(), "Document title".into())];
    type Make = fn(&str) -> Param;
    let kinds: [(&str, Make); 4] = [
        ("captioned", |key| Param::new(key, "Resize the window", ParamKind::bool(false)).captioned("Window options")),
        ("helped", |key| Param::new(key, "Resize the window", ParamKind::bool(false)).help("What it does")),
        ("choice", |key| Param::new(key, "Page layout", ParamKind::choice(vec![("one".to_owned(), "One".into())], None))),
        ("number", |key| Param::number(key, "Open to page", 1.0, 1.0, 0)),
    ];
    let mut moved = Vec::new();
    for (name, row) in kinds.into_iter().map(|(name, row)| (name, Some(row))).chain([("radio", None)]) {
        let mut fixture = Fixture::new(move |ui| {
            let mut fields = DialogFields::new();
            let rows = |of: fn(&str) -> Param| ["a", "b", "c"].map(of).to_vec();
            let radio = || Param::new("show", "Show", ParamKind::radio(ways(), Some("file".to_owned()))).options_in_row();
            let second = row.map_or_else(|| vec![radio()], rows);
            let tabs = vec![
                ParamTab::new("First", vec![Param::new("title", "A much longer caption than those", ParamKind::text(""))]),
                ParamTab::new("Second", second),
            ];
            ParamDialog::new("sized", "Tabs", Vec::<Param>::new()).layout(ParamLayout::Document).tabs(tabs).values(Bind::bound(&mut fields)).show(ui);
        });
        fixture.room(vec2(1400.0, 900.0));
        fixture.settle();
        let first = layer_rects(fixture.ctx())[0].size();
        let tab = fixture.by_label("Second").expect("the tab shows");
        fixture.click(&tab);
        fixture.settle();
        let second = layer_rects(fixture.ctx())[0].size();
        if (first - second).length() > 1.0 {
            moved.push(format!("{name}: {first:?} on the first tab, {second:?} on the second"));
        }
    }
    assert!(moved.is_empty(), "{}", moved.join("\n"));
}

/// A dialog takes the width of its widest control beside its widest caption, though they stand on different lines: the
/// field is not narrowed and no caption goes over its control. It is so on a card and on a tab, hidden or shown.
#[trial]
fn a_document_dialog_has_room_for_its_widest_control_beside_its_widest_caption() {
    use halopdf_ui::patterns::form_dialogs::{ParamKind, ParamTab};
    let field = || Param::new("field", "Field", ParamKind::text("")).field_chars(40);
    let long = || Param::new("last", "Box", ParamKind::bool(false)).captioned("A very long caption that takes a lot of the room here");
    let shown = move |how: &'static str, with_long: bool| {
        let mut fixture = Fixture::new(move |ui| {
            let mut fields = DialogFields::new();
            let rows = || if with_long { vec![field(), long()] } else { vec![field()] };
            let short = || ParamTab::new("First", vec![Param::new("title", "Title", ParamKind::text(""))]);
            let dialog = |rows: Vec<Param>| ParamDialog::new("wide", "Wide", rows).layout(ParamLayout::Document);
            let dialog = match how {
                "plain" => dialog(rows()),
                "card" => dialog([vec![Param::section("Card")], rows()].concat()),
                "tab" => dialog(Vec::new()).tabs(vec![ParamTab::new("Second", rows()), short()]),
                _ => dialog(Vec::new()).tabs(vec![short(), ParamTab::new("Second", rows())]),
            };
            dialog.values(Bind::bound(&mut fields)).show(ui);
        });
        fixture.room(vec2(1400.0, 900.0));
        fixture.settle();
        fixture
    };
    for how in ["plain", "card", "tab"] {
        let (alone, both) = (shown(how, false), shown(how, true));
        let (own, beside) = (rect_of(&alone, "Field"), rect_of(&both, "Field"));
        assert!((own.width() - beside.width()).abs() < 1.0, "{how}: the field is {} wide alone, {} here", own.width(), beside.width());
        let caption = caption(&both, "A very long caption that takes a lot of the room here");
        assert!(caption.max.x < rect_of(&both, "Box").min.x, "{how}: the caption stands beside its box: {caption:?}");
        assert!((rect_of(&both, "Box").min.x - beside.min.x).abs() < 1.0, "{how}: the controls start in one line");
    }
    let (tab, hidden) = (layer_rects(shown("tab", true).ctx())[0], layer_rects(shown("hidden", true).ctx())[0]);
    assert!((tab.size() - hidden.size()).length() < 1.0, "the dialog keeps its size with the tab hidden: {tab:?} {hidden:?}");
}

/// Two fields on one line stay on it, each whole: though a caption further down widens the column of the captions, and
/// though the line is longer than a paragraph of the dialog. It is so for both ways to pair rows.
#[trial]
fn two_fields_of_a_document_dialog_keep_their_line_and_their_length() {
    let number = |key: &str, name: &str| Param::number(key, name.to_owned(), 1.0, 1.0, 1);
    let shown = |rows: Vec<Param>| {
        let mut fixture = Fixture::new(move |ui| {
            let mut fields = DialogFields::new();
            ParamDialog::new("pair", "Pair", rows.clone()).layout(ParamLayout::Document).values(Bind::bound(&mut fields)).show(ui);
        });
        fixture.room(vec2(1400.0, 900.0));
        fixture.settle();
        fixture
    };
    let length = rect_of(&shown(vec![number("top", "Top")]), "Top").width();
    let names = [("Top", "Bottom"), ("Top margin of the page", "Bottom margin of the whole page")];
    let mut wrong = Vec::new();
    for (first, second) in names {
        let pairs = [
            ("beside_previous", vec![number("top", first), number("bottom", second).beside_previous()]),
            ("beside_next", vec![number("top", first).beside_next(), number("bottom", second)]),
        ];
        for (how, pair) in pairs {
            for last in ["Last", "Wider", "A caption wider than all the others"] {
                let fixture = shown([vec![Param::card("one")], pair.clone(), vec![Param::card("two"), number("last", last)]].concat());
                let (top, bottom, caption) = (rect_of(&fixture, first), rect_of(&fixture, second), caption(&fixture, second));
                let one_line = (top.min.y - bottom.min.y).abs() < 1.0;
                let whole = (top.width() - length).abs() < 1.0 && (bottom.width() - length).abs() < 1.0;
                if !(one_line && whole && top.max.x < caption.min.x && caption.max.x < bottom.min.x) {
                    wrong.push(format!("{how}, {first:?}, then {last:?}: {top:?} {caption:?} {bottom:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "each field {length} long and in one line:\n{}", wrong.join("\n"));
}
