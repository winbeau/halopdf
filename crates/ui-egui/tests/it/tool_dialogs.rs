//! The dialogs the tools open, and the windows beside them: every control they had before they were laid out as Word's are,
//! by the name a screen reader gives it, and how they behave in common. The dialogs built from parameters are in
//! `dialog_options`.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_ui_egui::{DigitalIdEntry, HaloPdfApp};

type App = Harness<'static, HaloPdfApp>;
type Named = (Role, &'static str);

/// A dialog, how it opens, what is pressed in it, and the controls it then has.
pub(crate) struct Look {
    pub(crate) name: &'static str,
    open: fn(&mut App),
    press: &'static [Named],
    controls: &'static [Named],
}

use Role::{Button, CheckBox, ComboBox, MultilineTextInput, PasswordInput, RadioButton, SpinButton, Tab, TextInput};

const FIELD_TABS: [Named; 8] = [
    (Tab, "General"),
    (Tab, "Appearance"),
    (Tab, "Position"),
    (Tab, "Options"),
    (Tab, "Format"),
    (Tab, "Validate"),
    (Tab, "Calculate"),
    (Tab, "Actions"),
];

pub(crate) const LOOKS: &[Look] = &[
    Look {
        name: "Mark Page Range",
        open: |h| command(h, "redact.pages"),
        press: &[],
        controls: &[(RadioButton, "All pages"), (RadioButton, "Current page (1)"), (RadioButton, "Pages from"), (SpinButton, "to"), (Button, "Mark")],
    },
    Look {
        name: "Redaction Tool Properties",
        open: |h| command(h, "redact.properties"),
        press: &[(CheckBox, "Use overlay text"), (RadioButton, "Redaction code")],
        controls: &[
            (CheckBox, "Use overlay text"),
            (RadioButton, "Custom text"),
            (TextInput, "Custom text"),
            (RadioButton, "Redaction code"),
            (ComboBox, "Code set"),
            (CheckBox, "(b)(1)(A)"),
            (CheckBox, "(b)(1)(B)"),
            (CheckBox, "(b)(2)"),
            (CheckBox, "(b)(3)(A)"),
            (CheckBox, "(b)(3)(B)"),
            (CheckBox, "(b)(4)"),
            (CheckBox, "(b)(5)"),
            (CheckBox, "(b)(6)"),
            (CheckBox, "(b)(7)(A)"),
            (CheckBox, "(b)(7)(B)"),
            (CheckBox, "(b)(7)(C)"),
            (CheckBox, "(b)(7)(D)"),
            (CheckBox, "(b)(7)(E)"),
            (CheckBox, "(b)(7)(F)"),
            (CheckBox, "(b)(8)"),
            (CheckBox, "(b)(9)"),
            (ComboBox, "Font"),
            (CheckBox, "Auto-size text to fit redaction region"),
            (SpinButton, "Font size"),
            (RadioButton, "Left"),
            (RadioButton, "Center"),
            (RadioButton, "Right"),
            (CheckBox, "Repeat overlay text"),
            (SpinButton, "Opacity"),
            (CheckBox, "Make properties default"),
        ],
    },
    Look {
        name: "Find text and redact",
        open: |h| command(h, "redact.search"),
        press: &[],
        controls: &[
            (RadioButton, "Single word or phrase"),
            (RadioButton, "Multiple words or phrases"),
            (RadioButton, "Patterns"),
            (TextInput, "Text to find"),
            (CheckBox, "Whole words only"),
            (CheckBox, "Case-sensitive"),
            (Button, "Mark all"),
        ],
    },
    Look {
        name: "Find text and redact, words",
        open: |h| command(h, "redact.search"),
        press: &[(RadioButton, "Multiple words or phrases")],
        controls: &[(MultilineTextInput, "Words or phrases"), (Button, "Import list…")],
    },
    Look {
        name: "Find text and redact, patterns",
        open: |h| command(h, "redact.search"),
        press: &[(RadioButton, "Patterns")],
        controls: &[(ComboBox, "Pattern")],
    },
    Look {
        name: "Remove hidden information",
        open: |h| command(h, "protect.remove_hidden"),
        press: &[],
        controls: &[
            (CheckBox, "Metadata"),
            (CheckBox, "File attachments"),
            (CheckBox, "Comments and markups"),
            (CheckBox, "Form fields"),
            (CheckBox, "Hidden text"),
            (CheckBox, "Hidden layers"),
            (CheckBox, "Bookmarks"),
            (CheckBox, "Links, actions and JavaScripts"),
            (CheckBox, "Private data of other applications"),
            (Button, "Remove"),
        ],
    },
    Look { name: "Apply redactions", open: apply_marks, press: &[], controls: &[(Button, "Apply")] },
    Look { name: "Sanitize document", open: |h| command(h, "redact.sanitize"), press: &[], controls: &[(Button, "Sanitize")] },
    Look {
        name: "Configure a Digital ID, new",
        open: |h| named(h, "sign"),
        press: &[],
        controls: &[
            (RadioButton, "Use a Digital ID from a file"),
            (RadioButton, "Create a new Digital ID (self-signed, saved to a password-protected file)"),
            (TextInput, "Name"),
            (TextInput, "Organizational Unit"),
            (TextInput, "Organization Name"),
            (TextInput, "Email Address"),
            (TextInput, "Country/Region"),
            (RadioButton, "2048-bit RSA"),
            (RadioButton, "3072-bit RSA"),
            (RadioButton, "4096-bit RSA"),
            (RadioButton, "256-bit ECDSA (P-256)"),
            (PasswordInput, "Password"),
            (PasswordInput, "Confirm Password"),
            (Button, "Save"),
        ],
    },
    Look {
        name: "Configure a Digital ID, file",
        open: |h| named(h, "sign"),
        press: &[(RadioButton, "Use a Digital ID from a file")],
        controls: &[(TextInput, "File (.p12, .pfx)"), (Button, "Browse…"), (PasswordInput, "Password"), (Button, "Continue")],
    },
    Look {
        name: "Sign with a Digital ID",
        open: |h| sign(h, None),
        press: &[],
        controls: &[(Button, "Configure New Digital ID"), (Button, "Remove"), (Button, "Continue")],
    },
    Look {
        name: "Certify as",
        open: |h| sign(h, Some(2)),
        press: &[(Button, "Continue")],
        controls: &[
            (CheckBox, "Name"),
            (CheckBox, "Date"),
            (CheckBox, "Labels"),
            (CheckBox, "Reason"),
            (CheckBox, "Location"),
            (CheckBox, "Distinguished name"),
            (RadioButton, "Signer's name"),
            (RadioButton, "Fill & Sign signature"),
            (RadioButton, "Image"),
            (RadioButton, "No picture"),
            (Button, "Choose image…"),
            (RadioButton, "No changes allowed"),
            (RadioButton, "Form fill-in and digital signatures"),
            (RadioButton, "Annotations, form fill-in, and digital signatures"),
            (TextInput, "Reason"),
            (TextInput, "Location"),
            (PasswordInput, "Digital ID password"),
            (Button, "Back"),
            (Button, "Sign"),
        ],
    },
    Look {
        name: "Certificate Viewer",
        open: certificate,
        press: &[(Tab, "Trust")],
        controls: &[
            (Tab, "Summary"),
            (Tab, "Details"),
            (Tab, "Trust"),
            (Button, "Add to Trusted Certificates"),
            (Button, "Export…"),
            (Button, "Close"),
        ],
    },
    Look {
        name: "Field Properties, General",
        open: |h| named(h, "field-properties:name"),
        press: &[],
        controls: &[
            FIELD_TABS[0],
            FIELD_TABS[1],
            FIELD_TABS[2],
            FIELD_TABS[3],
            FIELD_TABS[4],
            FIELD_TABS[5],
            FIELD_TABS[6],
            FIELD_TABS[7],
            (TextInput, "Name"),
            (TextInput, "Tooltip"),
            (CheckBox, "Read Only"),
            (CheckBox, "Required"),
            (CheckBox, "Locked"),
            (Button, "Apply"),
        ],
    },
    Look {
        name: "Field Properties, Appearance",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[1]],
        controls: &[
            (ComboBox, "Font"),
            (SpinButton, "Font Size"),
            (CheckBox, "Auto"),
            (RadioButton, "Thin"),
            (RadioButton, "Medium"),
            (RadioButton, "Thick"),
            (ComboBox, "Line Style"),
        ],
    },
    Look {
        name: "Field Properties, Position",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[2]],
        controls: &[
            (SpinButton, "Left"),
            (SpinButton, "Bottom"),
            (SpinButton, "Width"),
            (SpinButton, "Height"),
            (RadioButton, "0°"),
            (RadioButton, "90°"),
            (RadioButton, "180°"),
            (RadioButton, "270°"),
        ],
    },
    Look {
        name: "Field Properties, Options",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[3]],
        controls: &[
            (RadioButton, "Left"),
            (RadioButton, "Center"),
            (RadioButton, "Right"),
            (TextInput, "Default Value"),
            (CheckBox, "Multi-line"),
            (CheckBox, "Scroll long text"),
            (CheckBox, "Allow Rich Text Formatting"),
            (CheckBox, "Limit of"),
            (SpinButton, "Limit characters"),
            (CheckBox, "Password"),
            (CheckBox, "Field is used for file selection"),
            (CheckBox, "Check spelling"),
            (CheckBox, "Comb of"),
            (SpinButton, "Comb characters"),
        ],
    },
    Look {
        name: "Field Properties, Format",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[4]],
        controls: &[(ComboBox, "Select format category")],
    },
    Look {
        name: "Field Properties, Validate",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[5], (RadioButton, "Field value is in range")],
        controls: &[
            (RadioButton, "Field value is not validated"),
            (RadioButton, "Field value is in range"),
            (CheckBox, "From"),
            (SpinButton, "From"),
            (CheckBox, "To"),
            (SpinButton, "To"),
        ],
    },
    Look {
        name: "Field Properties, Calculate",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[6], (RadioButton, "Value is the")],
        controls: &[
            (RadioButton, "Value is not calculated"),
            (RadioButton, "Value is the"),
            (RadioButton, "Simplified field notation"),
            (RadioButton, "Custom calculation script"),
            (ComboBox, "Operation"),
            (CheckBox, "agree"),
            (CheckBox, "size"),
            (CheckBox, "country"),
            (CheckBox, "city"),
        ],
    },
    Look {
        name: "Field Properties, notation",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[6], (RadioButton, "Simplified field notation")],
        controls: &[(MultilineTextInput, "Notation")],
    },
    Look {
        name: "Field Properties, script",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[6], (RadioButton, "Custom calculation script")],
        controls: &[(MultilineTextInput, "Script")],
    },
    Look {
        name: "Field Properties, Actions",
        open: |h| named(h, "field-properties:name"),
        press: &[FIELD_TABS[7]],
        controls: &[(ComboBox, "Select Trigger"), (ComboBox, "Select Action"), (MultilineTextInput, "Script"), (Button, "Add")],
    },
    Look {
        name: "Check Box Properties, Options",
        open: |h| named(h, "field-properties:agree"),
        press: &[FIELD_TABS[3]],
        controls: &[(TextInput, "Export value"), (CheckBox, "Check box is checked by default"), (ComboBox, "Check Box Style")],
    },
    Look {
        name: "Radio Button Properties, Options",
        open: |h| named(h, "field-properties:size"),
        press: &[FIELD_TABS[3]],
        controls: &[
            (TextInput, "Export value"),
            (CheckBox, "Button is checked by default"),
            (ComboBox, "Button Style"),
            (CheckBox, "Buttons with the same name and value are selected in unison"),
        ],
    },
    Look {
        name: "Dropdown Properties, Options",
        open: |h| named(h, "field-properties:country"),
        press: &[FIELD_TABS[3]],
        controls: &[
            (RadioButton, "Left"),
            (RadioButton, "Center"),
            (RadioButton, "Right"),
            (TextInput, "Item"),
            (Button, "Add"),
            (Button, "Delete Canada"),
            (Button, "Delete France"),
            (Button, "Up"),
            (ComboBox, "Default"),
            (CheckBox, "Sort items"),
            (CheckBox, "Allow user to enter custom text"),
            (CheckBox, "Check spelling"),
            (CheckBox, "Commit selected value immediately"),
        ],
    },
    Look {
        name: "Shared Field Properties, General",
        open: several,
        press: &[],
        controls: &[
            (Tab, "General"),
            (Tab, "Appearance"),
            (Tab, "Options"),
            (CheckBox, "Tooltip"),
            (TextInput, "Tooltip"),
            (CheckBox, "Read Only"),
            (CheckBox, "Required"),
            (CheckBox, "Locked"),
            (RadioButton, "Yes"),
            (RadioButton, "No"),
            (Button, "Apply"),
        ],
    },
    Look {
        name: "Shared Field Properties, Appearance",
        open: several,
        press: &[(Tab, "Appearance")],
        controls: &[
            (CheckBox, "Font Size"),
            (SpinButton, "Font Size"),
            (CheckBox, "Font"),
            (ComboBox, "Font"),
            (CheckBox, "Text Color"),
            (CheckBox, "Border Color"),
            (CheckBox, "Fill Color"),
            (CheckBox, "Line Thickness"),
            (SpinButton, "Line Thickness"),
            (CheckBox, "Line Style"),
            (ComboBox, "Line Style"),
        ],
    },
    Look {
        name: "Shared Field Properties, Options",
        open: several,
        press: &[(Tab, "Options")],
        controls: &[
            (CheckBox, "Alignment"),
            (RadioButton, "Left"),
            (RadioButton, "Center"),
            (RadioButton, "Right"),
            (CheckBox, "Multi-line"),
            (CheckBox, "Character limit"),
            (SpinButton, "Character limit"),
            (CheckBox, "Scroll long text"),
            (CheckBox, "Check spelling"),
            (CheckBox, "Password"),
            (CheckBox, "Comb of characters"),
            (CheckBox, "Field is used for file selection"),
        ],
    },
    Look {
        name: "Create Link",
        open: link,
        press: &[(RadioButton, "Visible Rectangle")],
        controls: &[
            (RadioButton, "Open a web page"),
            (RadioButton, "Go to a page view"),
            (TextInput, "Link URL"),
            (RadioButton, "Visible Rectangle"),
            (RadioButton, "Invisible Rectangle"),
            (RadioButton, "None"),
            (RadioButton, "Invert"),
            (RadioButton, "Outline"),
            (RadioButton, "Inset"),
            (RadioButton, "Thin"),
            (RadioButton, "Medium"),
            (RadioButton, "Thick"),
            (RadioButton, "Solid"),
            (RadioButton, "Dashed"),
            (RadioButton, "Underline"),
            (Button, "Create"),
        ],
    },
    Look {
        name: "Create Link, page",
        open: link,
        press: &[(RadioButton, "Go to a page view")],
        controls: &[(SpinButton, "Page"), (ComboBox, "Zoom")],
    },
    Look {
        name: "Create Custom Stamp",
        open: |h| {
            let ctx = h.ctx.clone();
            h.state_mut().start_custom_stamp(&ctx, "Received.png".into(), Vec::new());
        },
        press: &[(CheckBox, "Add a line filled in when the stamp is placed")],
        controls: &[
            (ComboBox, "Category"),
            (TextInput, "Name"),
            (CheckBox, "Add a line filled in when the stamp is placed"),
            (TextInput, "Line of text"),
            (Button, "Create"),
        ],
    },
    Look {
        name: "Create signature",
        open: |h| named(h, "signature"),
        press: &[],
        controls: &[(Tab, "Type"), (Tab, "Draw"), (Tab, "Image"), (Tab, "Scan"), (TextInput, "Type text"), (Button, "Clear"), (Button, "Apply")],
    },
    Look {
        name: "Create signature, Draw",
        open: |h| named(h, "signature"),
        press: &[(Tab, "Draw")],
        controls: &[(Button, "Undo"), (Button, "Clear")],
    },
    Look {
        name: "Create signature, Image",
        open: |h| named(h, "signature"),
        press: &[(Tab, "Image")],
        controls: &[(Button, "Browse…"), (Button, "Clear")],
    },
    Look {
        name: "Create signature, Scan",
        open: |h| named(h, "signature"),
        press: &[(Tab, "Scan")],
        controls: &[(Button, "Choose photo…"), (Button, "Clear")],
    },
    Look {
        name: "Keyboard Shortcuts",
        open: |h| named(h, "shortcuts"),
        press: &[],
        controls: &[
            (TextInput, "Search"),
            (Button, "Search by key"),
            (ComboBox, "Show"),
            (ComboBox, "Filter"),
            (Button, "Summarize…"),
            (Button, "Close"),
        ],
    },
];

fn command(h: &mut App, id: &str) {
    assert!(h.execute(id), "{id} is there");
}

fn named(h: &mut App, name: &str) {
    h.set_option("dialog", name).unwrap_or_else(|e| panic!("{name}: {e}"));
}

/// Marks the page, fields and all, and asks to apply the mark.
fn apply_marks(h: &mut App) {
    let ctx = h.ctx.clone();
    h.state_mut().redact_pages(&ctx, &[0]);
    h.run_steps(4);
    command(h, "redact.apply");
    for _ in 0..400 {
        h.run_steps(1);
        if h.state().knows_redaction_losses() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("what the marks remove isn't known");
}

/// Starts a signature in a rectangle, with two digital IDs to choose from.
fn sign(h: &mut App, certify: Option<u8>) {
    let id = |name: &str| DigitalIdEntry {
        path: format!("{name}.p12"),
        name: name.into(),
        issuer: name.into(),
        email: String::new(),
        expires: "2031.12.23".into(),
        unusable: None,
    };
    let app = h.state_mut();
    app.digital_ids = vec![id("Ada Lovelace"), id("Grace Hopper")];
    app.start_signing(0, Some([100.0, 100.0, 280.0, 160.0]), None, certify);
}

/// Shows the Signatures pane of a signed file with its signature open.
fn signature(h: &mut App) {
    let ctx = h.ctx.clone();
    let signed = include_bytes!("../../../sign/tests/data/openssl-signed.pdf").to_vec();
    h.state_mut().open_bytes(&ctx, "signed.pdf", None, signed).unwrap();
    h.set_option("panel", "signatures").unwrap();
    h.run_steps(6);
    h.query_all_by_label_contains("Test Signer")
        .find(|node| matches!(node.accesskit_node().role(), Role::ListItem | Role::TreeItem | Role::Row))
        .expect("the signature's row")
        .click();
    h.run_steps(4);
}

/// Opens the Certificate Viewer from the Signatures pane of a signed document.
fn certificate(h: &mut App) {
    signature(h);
    // The words of the link depend on the language the test looks at it in.
    let shows =
        |node: &egui_kittest::Node<'_>| node.accesskit_node().label().is_some_and(|name| name == halopdf_ui_egui::i18n::t("Show certificate…"));
    // It is the last but one line of the pane, which may be longer than the window.
    h.query_all_by_role(Role::Link).find(shows).expect("the link to the certificate").scroll_to_me();
    h.run_steps(6);
    h.query_all_by_role(Role::Link).find(shows).expect("the link to the certificate").click();
}

/// Opens the properties of two text fields together.
fn several(h: &mut App) {
    command(h, "form.prepare");
    h.run_steps(4);
    let prepare = &mut h.state_mut().views[0].session.prepare;
    prepare.selected = Some(("name".into(), 0));
    prepare.also = vec![("city".into(), 0)];
    command(h, "form.field.properties");
}

/// Opens Create Link, as the Link tool does once a rectangle is drawn.
fn link(h: &mut App) {
    h.state_mut().views[0].session.links.open_new = Some((0, [100.0, 100.0, 260.0, 130.0]));
}

fn harness(language: &'static str, size: egui::Vec2) -> App {
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", language).unwrap();
        app.set_option(&egui::Context::default(), "author", "Ada").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app
    });
    h.run_steps(4);
    h
}

/// The dialog on top.
fn top(h: &App) -> Option<egui_kittest::Node<'_>> {
    h.query_all_by_role(Role::Dialog).chain(h.query_all_by_role(Role::AlertDialog)).last()
}

/// The control of the dialog on top with this role and name, given in English; captions end in a colon, names need not.
fn control<'h>(h: &'h App, (role, name): Named) -> Option<egui_kittest::Node<'h>> {
    let plain = |text: &str| text.trim_end_matches([':', '：']).to_owned();
    // The words a component brings of its own have their colon in the catalog or not, so either is looked up.
    let said = [halopdf_ui_egui::i18n::t(name).to_owned(), halopdf_ui_egui::i18n::t(&format!("{name}:")).to_owned()].map(|text| plain(&text));
    let found = |node: &egui_kittest::Node<'_>| node.accesskit_node().label().is_some_and(|label| said.contains(&plain(&label)));
    top(h)?.query_all_by_role(role).find(found)
}

/// Opens `look` and presses what it asks for.
pub(crate) fn show(h: &mut App, look: &Look) {
    (look.open)(h);
    h.run_steps(6);
    assert!(top(h).is_some(), "{} opens", look.name);
    for press in look.press {
        control(h, *press).unwrap_or_else(|| panic!("{} has {press:?}", look.name)).click();
        h.run_steps(6);
    }
}

const ROOMY: egui::Vec2 = egui::vec2(1400.0, 900.0);

#[test]
fn every_control_is_still_there() {
    let mut lost = Vec::new();
    for look in LOOKS {
        let mut h = harness("en", ROOMY);
        show(&mut h, look);
        lost.extend(look.controls.iter().filter(|named| control(&h, **named).is_none()).map(|named| format!("{}: {named:?}", look.name)));
    }
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));
}

/// The default button says what it does.
#[test]
fn no_tool_dialog_answers_with_ok() {
    for look in LOOKS {
        let mut h = harness("en", ROOMY);
        show(&mut h, look);
        assert!(control(&h, (Button, "OK")).is_none(), "{} has a button that only says OK", look.name);
    }
}

/// A colour is one well, which opens the palette: no dialog shows the palette's rows of swatches in it.
#[test]
fn a_colour_is_one_well_that_opens_the_palette() {
    let wells = |h: &App| top(h).expect("a dialog").query_all_by_role(Role::ColorWell).count();
    for (name, count) in
        [("Redaction Tool Properties", 4), ("Field Properties, Appearance", 3), ("Shared Field Properties, Appearance", 3), ("Create Link", 1)]
    {
        let mut h = harness("en", ROOMY);
        show(&mut h, LOOKS.iter().find(|look| look.name == name).expect("a look"));
        assert_eq!(wells(&h), count, "{name}");
    }
    // The well of the border's colour opens the palette; a pick closes it and is what the dialog holds.
    let mut h = harness("en", ROOMY);
    show(&mut h, LOOKS.iter().find(|look| look.name == "Field Properties, Appearance").expect("a look"));
    let held = |h: &App| {
        use halopdf_ui::dialog::StackDialog as _;
        h.state().dialogs.get::<halopdf_ui_egui::prepare::FieldPropsDialog>().and_then(|d| d.json_fields()).expect("open")["border"].clone()
    };
    let before = held(&h);
    assert!(h.query_by_label("Red").is_none(), "no swatch shows before the well is pressed");
    control(&h, (Role::ColorWell, "Border Color")).expect("the well").click();
    h.run_steps(6);
    h.get_by_role_and_label(Button, "No color");
    h.get_by_label("Red").click();
    h.run_steps(6);
    assert_ne!(held(&h), before);
    assert!(h.query_by_label("Red").is_none(), "the palette is closed");
}

/// A text painted this frame.
#[derive(Debug)]
struct Painted {
    said: String,
    rect: egui::Rect,
    /// The part of the window it shows in.
    clip: egui::Rect,
    /// It ends in … for want of room.
    elided: bool,
}

/// The texts painted this frame.
fn painted(h: &App) -> Vec<Painted> {
    fn texts(shape: &egui::Shape, clip: egui::Rect, found: &mut Vec<Painted>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, clip, found)),
            egui::Shape::Text(text) => {
                found.push(Painted { said: text.galley.text().to_owned(), rect: text.visual_bounding_rect(), clip, elided: text.galley.elided })
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    h.output().shapes.iter().for_each(|shape| texts(&shape.shape, shape.clip_rect, &mut found));
    found
}

/// The texts of the dialog on top that do not show whole: cut by what they stand in, or ending in … for want of room.
/// What the user typed or scrolls is left out, as is the body of a dialog that is as high as the window lets it be.
fn cut_texts(h: &App) -> Vec<Painted> {
    let dialog = top(h).expect("open");
    let title = dialog.accesskit_node().label().expect("a dialog has a title");
    let rects = |roles: &[Role]| -> Vec<egui::Rect> {
        roles.iter().flat_map(|role| dialog.query_all_by_role(*role).map(|node| node.rect()).collect::<Vec<_>>()).collect()
    };
    let mut typed = rects(&[TextInput, MultilineTextInput, PasswordInput, SpinButton]);
    // A table is built a row past its edge.
    typed.extend(rects(&[Role::Table, Role::TreeGrid, Role::Grid, Role::Tree, Role::ListBox]).into_iter().map(|rect| rect.expand(24.0)));
    let frame = dialog.rect();
    let scrolls = frame.height() > h.ctx.content_rect().height() * 0.85;
    let mut texts = painted(h);
    // What is painted before the title is behind the dialog.
    let from = texts.iter().position(|text| text.said == title && frame.contains_rect(text.rect)).expect("the title is painted");
    texts.drain(..from);
    texts.retain(|text| {
        let seen = text.clip.expand(1.5);
        let whole = seen.x_range().contains(text.rect.left())
            && seen.x_range().contains(text.rect.right())
            && (scrolls || seen.y_range().contains(text.rect.top()) && seen.y_range().contains(text.rect.bottom()));
        frame.contains_rect(text.rect) && (!whole || text.elided) && !typed.iter().any(|rect| rect.contains(text.rect.center()))
    });
    texts
}

/// Every box, radio button and tab has its name written beside it, not only in what a screen reader is told.
#[test]
fn every_box_has_its_name_beside_it() {
    let mut nameless = Vec::new();
    for look in LOOKS {
        let mut h = harness("en", ROOMY);
        show(&mut h, look);
        let texts = painted(&h);
        for role in [CheckBox, RadioButton, Tab] {
            for node in top(&h).expect("open").query_all_by_role(role) {
                let (name, rect) = (node.accesskit_node().label().unwrap_or_default(), node.rect());
                let plain = |text: &str| text.trim_end_matches(':').to_owned();
                let beside = |text: &Painted| plain(&text.said) == plain(&name) && text.rect.y_range().intersects(rect.y_range());
                if name.is_empty() || !texts.iter().any(beside) {
                    nameless.push(format!("{}: {role:?} {name:?} {rect:?}", look.name));
                }
            }
        }
    }
    assert!(nameless.is_empty(), "{}", nameless.join("\n"));
}

/// What a choice on a tab brings into it is drawn, although the card keeps its size.
#[test]
fn rows_that_come_into_a_tab_are_drawn() {
    for (name, text) in [
        ("Field Properties, Validate", "From"),
        ("Field Properties, Calculate", "Operation"),
        ("Field Properties, script", "HaloPDF keeps this script in the file but doesn't run it."),
    ] {
        let mut h = harness("en", ROOMY);
        show(&mut h, LOOKS.iter().find(|look| look.name == name).expect("a look"));
        let frame = top(&h).expect("open").rect();
        let shown = painted(&h);
        let drawn = shown.iter().any(|found| found.said.trim_end_matches(':').trim_end_matches('：') == text && frame.contains_rect(found.rect));
        let dialog: Vec<_> = shown.iter().filter(|found| frame.intersects(found.rect)).collect();
        assert!(drawn, "{name} draws {text}: {dialog:#?}");
        let cut = cut_texts(&h);
        assert!(cut.is_empty(), "{name}: {cut:#?}");
    }
}

/// Escape closes each dialog and changes nothing.
#[test]
fn escape_closes_each_tool_dialog() {
    for look in LOOKS.iter().filter(|look| look.press.is_empty()) {
        let mut h = harness("en", ROOMY);
        (look.open)(&mut h);
        h.run_steps(6);
        let edits = |h: &App| h.state().session.get(h.state().views[0].id).unwrap().edit_generation();
        let before = edits(&h);
        // The first press may only leave a field or a search.
        for _ in 0..3 {
            h.key_press(egui::Key::Escape);
            h.run_steps(4);
        }
        assert!(top(&h).is_none(), "Escape closes {}", look.name);
        assert_eq!(edits(&h), before, "{} changed the document", look.name);
    }
}

/// Once a dialog has opened it stays as it is until something is done to it.
#[test]
fn an_open_tool_dialog_stands_still() {
    let mut moving = Vec::new();
    for look in LOOKS {
        let mut h = harness("en", ROOMY);
        show(&mut h, look);
        h.run_steps(8);
        let mut rects = Vec::new();
        for _ in 0..6 {
            rects.push(top(&h).expect("open").rect());
            h.run_steps(1);
        }
        rects.dedup();
        if rects.len() > 1 {
            moving.push(format!("{}: {rects:?}", look.name));
        }
    }
    assert!(moving.is_empty(), "{}", moving.join("\n"));
}

/// In the smallest window the app is laid out for, in English and in Chinese, each dialog is whole: it stands in the window,
/// no control of it reaches over its edge and no text of it is cut.
#[test]
fn every_tool_dialog_fits_a_small_window() {
    let mut cut = Vec::new();
    let languages: &[&'static str] =
        if crate::support::skip_without_catalogs("every_tool_dialog_fits_a_small_window") { &["en"] } else { &["en", "zh-hans"] };
    for language in languages {
        for look in LOOKS {
            let mut h = harness(language, egui::vec2(1100.0, 700.0));
            show(&mut h, look);
            let dialog = top(&h).expect("open");
            let (frame, screen) = (dialog.rect(), egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0)));
            if !screen.contains_rect(frame) {
                cut.push(format!("{language} {}: {frame:?}", look.name));
            }
            cut.extend(cut_texts(&h).into_iter().map(|text| format!("{language} {}: {text:?}", look.name)));
            for role in [Button, CheckBox, ComboBox, MultilineTextInput, PasswordInput, RadioButton, SpinButton, Tab, TextInput] {
                for node in dialog.query_all_by_role(role) {
                    let rect = node.rect();
                    if rect.left() < frame.left() + 8.0 || rect.right() > frame.right() - 8.0 {
                        cut.push(format!("{language} {}: {role:?} {:?} {rect:?} of {frame:?}", look.name, node.accesskit_node().label()));
                    }
                }
            }
        }
    }
    assert!(cut.is_empty(), "{}", cut.join("\n"));
}

/// In the narrowest pane the lines under a signature show whole, and the last of them comes into view by scrolling.
#[test]
fn the_lines_under_a_signature_show_whole() {
    let mut h = harness("en", egui::vec2(1100.0, 700.0));
    signature(&mut h);
    for text in ["Signature validity unknown:", "Signing time", "Algorithm", "Signer", "Issued by"] {
        let found: Vec<_> = painted(&h).into_iter().filter(|found| found.said == text).collect();
        assert!(!found.is_empty() && found.iter().all(|found| !found.elided), "{text}: {found:?}");
    }
    h.get_by_label("Export certificate…").scroll_to_me();
    h.run_steps(8);
    let last = painted(&h).into_iter().find(|text| text.said == "Export certificate…").expect("the last link is painted");
    assert!(last.clip.expand(1.5).contains_rect(last.rect) && last.rect.bottom() < 700.0, "{last:?}");
}

/// `dialog none` closes the windows beside the dialog host too.
#[test]
fn dialog_none_closes_the_shortcuts_window() {
    let mut h = harness("en", ROOMY);
    named(&mut h, "shortcuts");
    h.run_steps(4);
    assert!(top(&h).is_some());
    named(&mut h, "none");
    h.run_steps(4);
    assert!(top(&h).is_none());
}

/// Summarize… of the shortcuts window saves its page where the user says.
#[test]
fn the_summary_of_shortcuts_is_saved() {
    let folder = std::env::temp_dir().join(format!("halopdf-shortcut-summary-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("keys.html");
    let files = std::sync::Arc::new(halopdf_host::ScriptedFiles::answering([halopdf_host::Picked::Paths(vec![path.clone()])]));
    let mut h = Harness::builder().with_size(ROOMY).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::app_with_files(files);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    named(&mut h, "shortcuts");
    h.run_steps(4);
    control(&h, (Button, "Summarize…")).expect("the button").click();
    h.run_steps(6);
    let page = std::fs::read_to_string(&path).expect("the summary is saved");
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(page.contains("Save") && page.contains("Ctrl+S"), "{page}");
}

/// Why the default button is off is said over the buttons, in the dialogs that can say it.
#[test]
fn tool_dialogs_say_why_their_default_button_is_off() {
    for (name, button, why) in [
        ("Find text and redact", "Mark all", "Type the text to find."),
        ("Create Link", "Create", "Type the web address."),
        ("Create signature, Draw", "Apply", "Draw your signature."),
    ] {
        let mut h = harness("en", ROOMY);
        show(&mut h, LOOKS.iter().find(|look| look.name == name).expect("a look"));
        assert!(control(&h, (Button, button)).expect("the button").accesskit_node().is_disabled(), "{name}");
        let said = top(&h).expect("open").query_by_label(why).unwrap_or_else(|| panic!("{name} says: {why}")).rect();
        let buttons = control(&h, (Button, button)).expect("the button").rect();
        assert!(said.bottom() + 8.0 < buttons.top(), "{name}: the line {said:?} stands clear of the buttons {buttons:?}");
    }
}
