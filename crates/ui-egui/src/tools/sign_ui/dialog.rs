//! The signing dialog: Sign with a Digital ID, Configure a Digital ID for Signing and Sign as, one
//! `FormDialog` over the draft that `HaloPdfApp::sign_draft` holds.

use std::borrow::Cow;

use halopdf_behavior::{ColumnWidth, DisplayOrder, ItemSource, Selection, SelectionChange};
use halopdf_host::PickRequest;
use halopdf_review::SavedSignature;
use halopdf_theme::variant::Tone;
use halopdf_ui::buttons::Button;
use halopdf_ui::choice::{Radio, RadioGroup};
use halopdf_ui::contract::{Bind, CollectionEvent, Gap, Props as _, SelectMode, Show, ShowCollection as _, ShowContainer as _, Sizing};
use halopdf_ui::dialog::dialog_card;
use halopdf_ui::display::{Picture, PictureSize, Text};
use halopdf_ui::form::Field;
use halopdf_ui::layout_components::{Grid, Row, Stack};
use halopdf_ui::list::{List, ListRow, ThumbAspect};
use halopdf_ui::notices::{Notice, NoticeAction, NoticeLayout};
use halopdf_ui::patterns::form_dialogs::FormDialog;
use halopdf_ui::primitives::{PaintShape, StrokeWidth};
use halopdf_ui::sections::{DialogRole, FooterButton};
use halopdf_ui::style::DataColor;
use halopdf_ui::text::TextField;

use super::{
    Appearance, AppearanceLabels, DigitalIdEntry, HaloPdfApp, KEY_ALGORITHMS, NewIdDraft, SignDraft, SignGraphic, SignStep, StatusCaptions, sign,
};
use crate::FilePurpose;
use crate::dialogs::cards::{card, cards, check_beside, fault, headed, listed, note};

/// A line of explanatory text.
fn caption(text: impl Into<String>) -> impl Show {
    Text::new(text.into())
}

/// The footer index of OK.
const OK: usize = 0;
/// The footer index of Back: OK and Cancel come first.
const BACK: usize = 2;

/// The digital IDs as the rows of a list keyed by position; an unusable ID cannot take the lead.
struct IdRows<'a>(&'a [DigitalIdEntry]);

impl DisplayOrder<usize> for IdRows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn enabled(&self, at: usize) -> bool {
        self.0.get(at).is_some_and(|e| e.unusable.is_none())
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|e| Cow::Borrowed(e.name.as_str()))
    }
}

impl ItemSource<usize> for IdRows<'_> {}

/// What a pass of the body asks of the app, which the body cannot do while it borrows the draft.
#[derive(Default)]
struct Asked {
    /// Remove the digital ID at this list index (its confirmation was accepted).
    remove: Option<usize>,
    /// Configure New Digital ID.
    configure: bool,
    /// Browse… for a Digital ID file.
    browse: bool,
    /// Choose image…
    image: bool,
    /// Use my seal.
    seal: bool,
    /// Enter in the password field.
    submit: bool,
}

/// Shows the signing dialog while a signing draft is open, and carries out what it asks.
pub(crate) fn show(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    let Some(step) = app.sign_draft.as_ref().map(|d| d.step) else { return };
    // The time as the signature will show it (signing takes the session clock then).
    let date = sign::pdf::display_date(&app.session.signing_date());
    let title = match (step, app.sign_draft.as_ref()) {
        (SignStep::Choose, _) => tl!("Sign with a Digital ID").to_string(),
        (SignStep::Configure, _) => tl!("Configure a Digital ID for Signing").to_string(),
        (SignStep::SignAs, Some(d)) => {
            let name = d.selected.and_then(|i| app.digital_ids.get(i)).map(|e| e.name.as_str()).unwrap_or_default();
            let verb = if d.certify.is_some() { tl!("Certify") } else { tl!("Sign") };
            crate::i18n::fmt(tl!("{verb} as \"{name}\""), &[("verb", verb), ("name", name)])
        }
        (SignStep::SignAs, None) => return,
    };
    let configure_creates = app.sign_draft.as_ref().is_some_and(|d| d.new_id.create);
    let ok_label = match step {
        SignStep::Choose => tl!("Continue"),
        SignStep::Configure if configure_creates => tl!("Save"),
        SignStep::Configure => tl!("Continue"),
        SignStep::SignAs => tl!("Sign"),
    };

    app.draw_sign_shot(ui.ctx());
    let mut asked = Asked::default();
    let mut open = true;
    let seal = !app.seals().is_empty();
    let out = {
        let HaloPdfApp { sign_draft, digital_ids, signature, sign_shot, .. } = &mut *app;
        let Some(draft) = sign_draft.as_mut() else { return };
        let note = match step {
            SignStep::Choose => None,
            SignStep::Configure => {
                draft.new_id.create.then(|| tl!("Valid for 5 years, for digital signatures. Self-signed IDs are usually not trusted by others."))
            }
            SignStep::SignAs => (draft.rect.is_none() && draft.field.is_none()).then(|| tl!("The signature will be invisible.")),
        };
        let ids: &[DigitalIdEntry] = digital_ids;
        let back =
            (step == SignStep::SignAs || step == SignStep::Configure && !ids.is_empty()).then(|| FooterButton::new(tl!("Back"), DialogRole::Other));
        let ok_enabled = step != SignStep::Choose || draft.selected.is_some();
        let mut form = FormDialog::new(title, Bind::bound(&mut *draft))
            .opened(Bind::bound(&mut open))
            .ok_label(ok_label)
            .ok_enabled(ok_enabled)
            .ok_reason(tl!("Choose a digital ID first."))
            .accept_stays_open(true)
            .extra_buttons(back);
        if let Some(note) = note {
            form = form.note(note);
        }
        form.show(ui, |ui, _, d| {
            match d.step {
                SignStep::Choose => choose(ui, d, ids, &mut asked),
                SignStep::Configure => configure(ui, d, &mut asked),
                SignStep::SignAs => sign_as(ui, d, ids, (signature.as_ref(), seal), sign_shot.as_ref(), &date, &mut asked),
            }
            true
        })
    };
    if out.closed.is_some() {
        // Escape and Cancel; the draft's `Drop` clears the passwords.
        app.sign_draft = None;
        return;
    }
    run(ui.ctx(), app, step, out.picked, asked);
}

/// The selected list entry when it is a file the app may take off the list (the OS key stores' IDs stay).
fn removable(d: &SignDraft, ids: &[DigitalIdEntry]) -> Option<usize> {
    d.selected.filter(|&i| ids.get(i).is_some_and(|e| !e.path.starts_with("keychain:") && !e.path.starts_with("windows:")))
}

/// Carries out the footer button picked this pass and what the body asked.
fn run(ctx: &egui::Context, app: &mut HaloPdfApp, step: SignStep, picked: Option<usize>, asked: Asked) {
    if let Some(i) = asked.remove {
        app.remove_digital_id(i);
    }
    if asked.browse {
        app.pick_first(
            PickRequest::open(FilePurpose::DigitalId.key()).filter(tl!("Digital ID"), &["p12", "pfx"]),
            None,
            |app: &mut HaloPdfApp, _: &egui::Context, path: std::path::PathBuf| {
                // The answer belongs to the dialog that asked: none open now, nothing to fill.
                if let Some(d) = app.sign_draft.as_mut() {
                    d.new_id.file = path.to_string_lossy().into_owned();
                }
            },
        );
    }
    if asked.image {
        app.pick_sign_graphic_image();
    }
    if asked.seal {
        app.sign_with_seal();
    }
    let has_ids = !app.digital_ids.is_empty();
    let mut sign_now = asked.submit && step == SignStep::SignAs;
    let Some(d) = app.sign_draft.as_mut() else { return };
    match (step, picked) {
        (SignStep::Choose, Some(OK)) => {
            d.step = SignStep::SignAs;
            d.error = None;
        }
        (SignStep::Choose, _) if asked.configure => {
            d.step = SignStep::Configure;
            d.error = None;
        }
        (SignStep::Configure, Some(OK)) => {
            let result = if d.new_id.create { app.create_digital_id() } else { app.import_digital_id() };
            let Some(d) = app.sign_draft.as_mut() else { return };
            match result {
                Ok(i) => {
                    d.selected = Some(i);
                    d.step = SignStep::Choose;
                    d.error = None;
                    d.new_id = NewIdDraft::default();
                }
                Err(e) => d.error = Some(e),
            }
        }
        (SignStep::Configure, Some(BACK)) if has_ids => {
            d.new_id = NewIdDraft::default();
            d.step = SignStep::Choose;
            d.error = None;
        }
        (SignStep::SignAs, Some(BACK)) => {
            zeroize::Zeroize::zeroize(&mut d.password);
            d.step = SignStep::Choose;
            d.error = None;
        }
        (SignStep::SignAs, Some(OK)) => sign_now = true,
        _ => {}
    }
    if sign_now {
        match app.finish_signing(ctx) {
            Ok(()) => app.sign_draft = None,
            Err(e) => {
                if let Some(d) = app.sign_draft.as_mut() {
                    d.error = Some(e);
                }
            }
        }
    }
}

/// The error line of the draft.
fn error(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error.as_ref().filter(|e| !e.is_empty()) {
        fault(ui, crate::i18n::engine_text(e));
    }
}

/// A row's second line: the store the ID lives in, then why it can't sign, or its email, issuer and expiry.
fn details(e: &DigitalIdEntry) -> String {
    let store = if e.path.starts_with("keychain:") {
        tl!("Keychain  ·  ").to_string()
    } else if e.path.starts_with("windows:") {
        tl!("Windows store  ·  ").to_string()
    } else {
        String::new()
    };
    match &e.unusable {
        Some(reason) => format!("{store}{reason}"),
        None => format!(
            "{store}{email}{issued}{issuer}{expires}{date}",
            email = if e.email.is_empty() { String::new() } else { format!("{}  ·  ", e.email) },
            issued = tl!("Issued by: "),
            issuer = e.issuer,
            expires = tl!(", Expires: "),
            date = e.expires,
        ),
    }
}

/// Sign with a Digital ID: the list of IDs, unusable ones with their reason, the removal question, and what adds and removes.
fn choose(ui: &mut egui::Ui, d: &mut SignDraft, ids: &[DigitalIdEntry], asked: &mut Asked) {
    caption(tl!("Choose the digital ID that you want to use for signing:")).show(ui);
    dialog_card(ui, |ui, _| {
        listed(ui, ids.is_empty().then(|| tl!("No digital IDs yet.")), |ui| id_list(ui, d, ids));
        if let Some(i) = d.confirm_remove
            && let Some(e) = ids.get(i)
        {
            let question = crate::i18n::fmt(tl!("Remove \"{name}\" from this list? The file itself is not deleted."), &[("name", &e.name)]);
            let out = Notice::new(Tone::Warn, question).action(NoticeAction::new(tl!("Remove"))).action(NoticeAction::new(tl!("Cancel"))).show(ui);
            match out.action {
                Some(0) => asked.remove = Some(i),
                Some(_) => d.confirm_remove = None,
                None => {}
            }
        }
        Row::new().show(ui, |ui, _| {
            asked.configure |= Button::new(tl!("Configure New Digital ID")).show(ui).clicked();
            let can_remove = removable(d, ids).filter(|_| d.confirm_remove.is_none());
            if Button::new(tl!("Remove")).enabled(can_remove.is_some()).show(ui).clicked() {
                d.confirm_remove = can_remove;
            }
        });
    });
}

/// The digital IDs, each with where it is kept, who issued it and until when it is valid, or why it can't sign.
fn id_list(ui: &mut egui::Ui, d: &mut SignDraft, ids: &[DigitalIdEntry]) {
    let source = IdRows(ids);
    let mut selection = d.selected.map_or_else(Selection::default, Selection::single);
    let out = List::<usize>::new(tl!("Digital IDs"))
        .select(SelectMode::Single)
        .sizing(Sizing::FillWidth)
        .max_rows(5)
        .selection(Bind::bound(&mut selection))
        .show_items(ui, &source, &mut |_, icx| match ids.get(icx.at) {
            Some(e) => {
                let sub = details(e);
                // Names are as long as their owners made them: the row cuts them and the tip says them whole.
                ListRow::new(e.name.clone()).tooltip(format!("{}\n{sub}", e.name)).below(caption(sub), |_| {})
            }
            None => ListRow::new(String::new()),
        });
    for event in out.events {
        match event {
            CollectionEvent::Selection(SelectionChange::Set(keys)) => {
                d.selected = keys.last().copied().filter(|&i| ids.get(i).is_some_and(|e| e.unusable.is_none()));
                d.confirm_remove = None;
            }
            CollectionEvent::Selection(SelectionChange::Toggle(key)) => {
                d.selected = (d.selected != Some(key)).then_some(key);
                d.confirm_remove = None;
            }
            CollectionEvent::Selection(SelectionChange::Clear) => d.selected = None,
            CollectionEvent::Activate(key) if ids.get(key).is_some_and(|e| e.unusable.is_none()) => {
                d.selected = Some(key);
                d.step = SignStep::SignAs;
            }
            _ => {}
        }
    }
}

/// A labelled text field row.
fn text_row(ui: &mut egui::Ui, label: &'static str, value: &mut String) {
    Field::new(label).show(ui, |ui, _| {
        TextField::new(label, Bind::bound(&mut *value)).show(ui);
    });
}

/// A labelled password row.
fn password_row(ui: &mut egui::Ui, label: &'static str, value: &mut String) {
    Field::new(label).show(ui, |ui, _| {
        TextField::new(label, Bind::bound(&mut *value)).masked().show(ui);
    });
}

/// Configure a Digital ID for Signing: from a file, or a new self-signed one.
fn configure(ui: &mut egui::Ui, d: &mut SignDraft, asked: &mut Asked) {
    let n = &mut d.new_id;
    cards(ui, tl!("Configure a Digital ID for Signing"), |ui| {
        card(ui, tl!("Digital ID"), |ui| {
            RadioGroup::new(tl!("Digital ID"), Bind::bound(&mut n.create)).show(ui, |ui, _| {
                Radio::new(false).label(tl!("Use a Digital ID from a file")).show(ui);
                Radio::new(true).label(tl!("Create a new Digital ID (self-signed, saved to a password-protected file)")).show(ui);
            });
        });
        if !n.create {
            card(ui, tl!("Use a Digital ID from a file"), |ui| {
                Field::new(tl!("File (.p12, .pfx)")).show(ui, |ui, _| {
                    Row::new().show(ui, |ui, _| {
                        TextField::new(tl!("File (.p12, .pfx)"), Bind::bound(&mut n.file)).show(ui);
                        asked.browse |= Button::new(tl!("Browse…")).show(ui).clicked();
                    });
                });
                password_row(ui, tl!("Password"), &mut n.file_password);
            });
            return;
        }
        card(ui, tl!("Name"), |ui| {
            text_row(ui, tl!("Name"), &mut n.name);
            text_row(ui, tl!("Organizational Unit"), &mut n.unit);
            text_row(ui, tl!("Organization Name"), &mut n.organization);
            text_row(ui, tl!("Email Address"), &mut n.email);
            Field::new(tl!("Country/Region")).show(ui, |ui, _| {
                TextField::new(tl!("Country/Region"), Bind::bound(&mut n.country)).placeholder("US").limit(2).width_chars(6).show(ui);
            });
        });
        card(ui, tl!("Password"), |ui| {
            Field::new(tl!("Key Algorithm")).show(ui, |ui, _| {
                RadioGroup::new(tl!("Key Algorithm"), Bind::bound(&mut n.key)).show(ui, |ui, _| {
                    for (i, (label, _)) in KEY_ALGORITHMS.iter().enumerate() {
                        Radio::new(i).label(tl!(*label)).show(ui);
                    }
                });
            });
            password_row(ui, tl!("Password"), &mut n.password);
            password_row(ui, tl!("Confirm Password"), &mut n.confirm);
        });
    });
    error(ui, &d.error);
}

/// The saved signature or image `g` stands for, given the saved Fill & Sign `signature`.
pub(super) fn graphic_of(signature: Option<&SavedSignature>, g: &SignGraphic) -> Option<SavedSignature> {
    match g {
        SignGraphic::Name | SignGraphic::Nothing => None,
        SignGraphic::FillSign => signature.cloned(),
        SignGraphic::Image(image) => Some(SavedSignature::Image(image.clone())),
    }
}

/// The words of a visible signature's labels in `lang`, and whether they fell back to English.
///
/// The labels are stamped into the document, so they are all in `lang` or all in English, never a
/// mix. English when `lang` is English; when it is written right to left (its catalog is kept in
/// display order, not the order a PDF stores text in); when one label has no translation; or when
/// the signature's font can't draw one (Chinese, Japanese, Cyrillic, Greek in Helvetica), which
/// signing would refuse. The English words are the sign crate's own, so they can't drift apart.
pub(crate) fn appearance_labels(lang: crate::i18n::Lang) -> (AppearanceLabels, bool) {
    let english = AppearanceLabels::default();
    if lang == crate::i18n::Lang::EN {
        return (english, false);
    }
    let said = |s: &str| (!lang.rtl() && crate::i18n::has(lang, s)).then(|| crate::i18n::tr(lang, s).to_string());
    let translated = (|| {
        Some(AppearanceLabels {
            signed_by: said(&english.signed_by)?,
            distinguished_name: said(&english.distinguished_name)?,
            reason: said(&english.reason)?,
            location: said(&english.location)?,
            date: said(&english.date)?,
        })
    })();
    match translated.filter(|l| l.first_undrawable().is_none()) {
        Some(labels) => (labels, false),
        None => (english, true),
    }
}

/// The words a named-layer signature appearance's status caption is drawn with: all three in
/// `lang`, or all three in English when `lang` misses one of them. The sign crate picks the
/// face and shapes right-to-left words itself, so they go in the catalogue's logical order.
pub(crate) fn status_captions(lang: crate::i18n::Lang) -> StatusCaptions {
    let english = StatusCaptions::default();
    if lang == crate::i18n::Lang::EN {
        return english;
    }
    let said = |s: &str| crate::i18n::has(lang, s).then(|| crate::i18n::tr(lang, s).to_owned());
    (|| Some(StatusCaptions { valid: said(&english.valid)?, unknown: said(&english.unknown)?, invalid: said(&english.invalid)? }))()
        .unwrap_or(english)
}

/// The detail lines of a visible signature, as `sign::pdf` stamps them (the distinguished name
/// aside, which the dialog doesn't know before the ID is opened): the label above the name, then
/// the reason, location and date, each after its label. `reason` and `location` are as typed.
pub(super) fn detail_lines(a: &Appearance, labels: &AppearanceLabels, name: &str, reason: &str, location: &str, date: &str) -> Vec<String> {
    let label = |l: &str, v: &str| if a.labels { format!("{l}{v}") } else { v.to_string() };
    let mut lines = Vec::new();
    if a.name {
        if a.labels {
            lines.push(labels.signed_by.clone());
        }
        lines.push(name.to_string());
    }
    if a.reason && !reason.trim().is_empty() {
        lines.push(label(&labels.reason, reason.trim()));
    }
    if a.location && !location.trim().is_empty() {
        lines.push(label(&labels.location, location.trim()));
    }
    if a.date {
        lines.push(label(&labels.date, date));
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// The signature as it will be stamped, drawn by what stamps it.
pub struct SignShot {
    /// What it was drawn of.
    key: String,
    /// Its picture, and its width and height in points; or why it can't be drawn.
    picture: Result<(egui::TextureHandle, [f64; 2]), String>,
}

/// The pixels across the preview.
const PREVIEW_PIXELS: f64 = 900.0;

/// The words and pictures of the signature `draft` makes, as they are stamped.
pub(super) fn stamped(draft: &SignDraft, saved: Option<&SavedSignature>, date: String) -> Result<halopdf_engine::SignOptions, String> {
    let some = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
    // Only a visible signature shows its graphic.
    let graphic = match graphic_of(saved, &draft.graphic) {
        Some(saved) if draft.rect.is_some() || draft.field.is_some() => {
            Some(crate::fill_sign::graphic(&saved).ok_or("The saved signature has nothing to draw.")?)
        }
        _ => None,
    };
    Ok(halopdf_engine::SignOptions {
        field: draft.field.clone(),
        page: draft.page,
        rect: draft.rect,
        reason: some(&draft.reason),
        location: some(&draft.location),
        certify: draft.certify,
        date,
        appearance: draft.appearance.clone(),
        // The labels the preview shows: in the interface language, or all in English.
        appearance_labels: appearance_labels(crate::i18n::current()).0,
        graphic,
        graphic_covers: draft.covers && matches!(draft.graphic, SignGraphic::Image(_)),
        details_only: draft.graphic == SignGraphic::Nothing,
        ..halopdf_engine::SignOptions::default()
    })
}

impl HaloPdfApp {
    /// Draws the visible signature of the open Sign as step again when what it shows changed.
    fn draw_sign_shot(&mut self, ctx: &egui::Context) {
        let Some(d) = self.sign_draft.as_ref().filter(|d| d.step == SignStep::SignAs && (d.rect.is_some() || d.field.is_some())) else {
            self.sign_shot = None;
            return;
        };
        let Some(entry) = d.selected.and_then(|i| self.digital_ids.get(i)) else { return };
        let doc = self.active_ids().and_then(|(_, id)| self.session.get(id));
        let field = d.field.as_ref().and_then(|name| doc?.signatures.iter().find(|s| s.field == *name)?.rect);
        let box_of = d.rect.or_else(|| field.map(|r| r.map(f64::from)));
        let quarter = doc.and_then(|doc| doc.info.pages.get(d.page)).is_some_and(|p| p.rotation % 180 == 90);
        let (w, h) = box_of.map_or((200.0, 70.0), |r| ((r[2] - r[0]).abs().max(2.0), (r[3] - r[1]).abs().max(2.0)));
        let (w, h) = if quarter { (h, w) } else { (w, h) };
        // The clock runs on while the dialog is open: to the minute is near enough.
        let date = self.session.signing_date();
        let minute = date.get(..14).unwrap_or(&date);
        let picture = match &d.graphic {
            SignGraphic::Image(image) => image.key(),
            _ => 0,
        };
        let kind = match d.graphic {
            SignGraphic::Name => 0,
            SignGraphic::FillSign => 1,
            SignGraphic::Image(_) => 2,
            SignGraphic::Nothing => 3,
        };
        let key = format!(
            "{w:.1} {h:.1} {minute} {} {kind} {picture} {:?} {:?} {:?} {}",
            entry.name,
            d.appearance,
            d.reason,
            d.location,
            crate::i18n::current().code()
        );
        if self.sign_shot.as_ref().is_some_and(|shot| shot.key == key) {
            return;
        }
        let drawn = stamped(d, self.signature.as_ref(), date.clone()).and_then(|opts| {
            // The certificate's whole subject is read only once its password is given.
            let subject = if entry.email.is_empty() { format!("CN={}", entry.name) } else { format!("CN={}, E={}", entry.name, entry.email) };
            let page = sign::pdf::appearance_page(w, h, &entry.name, &subject, &opts).map_err(|e| e.to_string())?;
            halopdf_engine::guard(|| {
                let mut renderer = halopdf_render::PageRenderer::new(std::sync::Arc::new(page), halopdf_render::RenderConfig::default());
                let scale = (PREVIEW_PIXELS / w).min(PREVIEW_PIXELS / h).min(12.0) as f32;
                renderer.render(halopdf_render::RenderRequest { page: 0, scale, ..Default::default() })
            })
        });
        let picture = drawn.and_then(|page| match page.error {
            Some(e) => Err(e),
            None => {
                let image = crate::canvas::texture_image([page.width as usize, page.height as usize], page.rgba);
                Ok((ctx.load_texture("signature-preview", image, egui::TextureOptions::LINEAR), [w, h]))
            }
        });
        self.sign_shot = Some(SignShot { key, picture });
    }
}

/// The width of the preview in points: a wide signature takes the whole of it, a tall one less, to stay as tall as the rows
/// beside it.
fn preview_width(w: f64, h: f64) -> u16 {
    const WIDEST: f64 = 240.0;
    const TALLEST: f64 = 300.0;
    let width = (TALLEST * w / h.max(1.0)).min(WIDEST);
    // Between 1 and `WIDEST`, so the cast keeps it.
    width.round().max(1.0) as u16
}

/// The signature as it will look, on the page's paper, said in words by `lines`, from [`detail_lines`].
fn preview(ui: &mut egui::Ui, shot: Option<&SignShot>, lines: &[String]) {
    let Some(shot) = shot else { return };
    match &shot.picture {
        Ok((texture, [w, h])) => {
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            let side = |v: f64| (v * 4.0).round().clamp(1.0, 60_000.0) as u16;
            let (id, label) = (texture.id(), format!("{}: {}", tl!("Signature preview"), lines.join(", ")));
            Picture::painter(label, ThumbAspect::new(side(*w), side(*h)), move |pcx, rect| {
                pcx.with_draw(|draw| {
                    // The page's paper, not a theme colour: the signature shows as it will print.
                    draw.data_fill(&PaintShape::Rect(rect, egui::CornerRadius::ZERO), DataColor::new(egui::Color32::WHITE));
                    draw.texture(rect, id, whole);
                    // The edge of the box it is stamped in, which is not stamped.
                    draw.stroke(&PaintShape::Rect(rect, egui::CornerRadius::ZERO), StrokeWidth::Thin, DataColor::new(egui::Color32::LIGHT_GRAY));
                });
            })
            .extent(PictureSize::Width(preview_width(*w, *h)))
            .show(ui);
        }
        Err(e) => {
            Notice::new(Tone::Warn, tl!(e.as_str()).to_owned()).show(ui);
        }
    }
}

/// Sign as: appearance, graphic, permissions, reason, location and the ID's password, beside the signature as it will look.
fn sign_as(
    ui: &mut egui::Ui,
    d: &mut SignDraft,
    ids: &[DigitalIdEntry],
    (saved, seal): (Option<&SavedSignature>, bool),
    shot: Option<&SignShot>,
    date: &str,
    asked: &mut Asked,
) {
    let Some(entry) = d.selected.and_then(|i| ids.get(i)) else {
        d.step = SignStep::Choose;
        return;
    };
    if d.rect.is_some() || d.field.is_some() {
        Row::new().gap(Gap::Section).show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| sign_rows(ui, d, entry, Some((saved, seal)), asked));
            Stack::new().show(ui, |ui, _| {
                let (labels, in_english) = appearance_labels(crate::i18n::current());
                let lines = detail_lines(&d.appearance, &labels, &entry.name, &d.reason, &d.location, date);
                preview(ui, shot, &lines);
                if in_english && d.appearance.labels {
                    note(ui, tl!("The labels are in English: the signature's font can't draw them in this language."));
                }
            });
        });
    } else {
        sign_rows(ui, d, entry, None, asked);
    }
}

/// The rows of Sign as. `visible` is there for a signature that shows on the page: the saved Fill & Sign signature, and
/// whether there is a seal.
fn sign_rows(ui: &mut egui::Ui, d: &mut SignDraft, entry: &DigitalIdEntry, visible: Option<(Option<&SavedSignature>, bool)>, asked: &mut Asked) {
    let in_os_key_store = entry.path.starts_with("keychain:") || entry.path.starts_with("windows:");
    cards(ui, tl!("Signature"), |ui| {
        if let Some((saved, seal)) = visible {
            card(ui, tl!("Appearance"), |ui| appearance_rows(ui, d, saved, seal, asked));
        }
        if let Some(permitted) = d.certify.as_mut() {
            headed(ui, tl!("Permitted actions after certifying"), |ui| {
                RadioGroup::new(tl!("Permitted actions after certifying"), Bind::bound(&mut *permitted)).show(ui, |ui, _| {
                    Radio::new(1u8).label(tl!("No changes allowed")).show(ui);
                    Radio::new(2u8).label(tl!("Form fill-in and digital signatures")).show(ui);
                    Radio::new(3u8).label(tl!("Annotations, form fill-in, and digital signatures")).show(ui);
                });
            });
        }
        card(ui, tl!("Details"), |ui| {
            for (label, value) in [(tl!("Reason"), &mut d.reason), (tl!("Location"), &mut d.location)] {
                Field::new(label).show(ui, |ui, _| {
                    TextField::new(label, Bind::bound(&mut *value)).placeholder(tl!("Optional")).show(ui);
                });
            }
            if in_os_key_store {
                return;
            }
            Field::new(tl!("Digital ID password")).show(ui, |ui, _| {
                // PLAN: `submits()` is assumed to make Enter report `EditResponse::submitted`.
                let out = TextField::new(tl!("Digital ID password"), Bind::bound(&mut d.password)).masked().submits().show(ui);
                asked.submit |= out.submitted;
            });
        });
        if in_os_key_store {
            let note = if entry.path.starts_with("windows:") {
                tl!("The key is in the Windows certificate store, which may ask to allow HaloPDF to use it.")
            } else {
                tl!("The key is in the macOS Keychain, which may ask to allow HaloPDF to use it.")
            };
            Notice::new(Tone::Info, note).layout(NoticeLayout::Inline).show(ui);
        }
    });
    error(ui, &d.error);
}

/// The columns of what a visible signature says.
const SHOWN: [ColumnWidth; 3] = [ColumnWidth::Content; 3];

/// What a visible signature shows. Acrobat: Configure Signature Appearance, Text, Draw or Image.
fn appearance_rows(ui: &mut egui::Ui, d: &mut SignDraft, saved: Option<&SavedSignature>, seal: bool, asked: &mut Asked) {
    let mut choice = match d.graphic {
        SignGraphic::Name => 0u8,
        SignGraphic::FillSign => 1,
        SignGraphic::Image(_) => 2,
        SignGraphic::Nothing => 3,
    };
    Field::new(tl!("Graphic")).show(ui, |ui, _| {
        RadioGroup::new(tl!("Graphic"), Bind::bound(&mut choice)).show(ui, |ui, _| {
            Radio::new(0u8).label(tl!("Signer's name")).show(ui);
            Radio::new(1u8).label(tl!("Fill & Sign signature")).enabled(saved.is_some()).show(ui);
            Row::new().show(ui, |ui, _| {
                Radio::new(2u8).label(tl!("Image")).enabled(d.image.is_some()).show(ui);
                asked.image |= Button::new(tl!("Choose image…")).show(ui).clicked();
                if seal {
                    asked.seal |= Button::new(tl!("Use my seal")).show(ui).clicked();
                }
            });
            Radio::new(3u8).label(tl!("No picture")).show(ui);
        });
    });
    d.graphic = match (choice, &d.image, &d.graphic) {
        (0, _, _) => SignGraphic::Name,
        (3, _, _) => SignGraphic::Nothing,
        (1, _, _) if saved.is_some() => SignGraphic::FillSign,
        (2, _, SignGraphic::Image(current)) => SignGraphic::Image(current.clone()),
        (2, Some(image), _) => SignGraphic::Image(image.clone()),
        (_, _, current) => current.clone(),
    };
    let a = &mut d.appearance;
    Field::new(tl!("Show")).show(ui, |ui, _| {
        Grid::new(&SHOWN).show(ui, |ui, cx| {
            for (label, value) in [
                (tl!("Name"), &mut a.name),
                (tl!("Date"), &mut a.date),
                (tl!("Labels"), &mut a.labels),
                (tl!("Reason"), &mut a.reason),
                (tl!("Location"), &mut a.location),
                (tl!("Distinguished name"), &mut a.distinguished_name),
            ] {
                check_beside(ui, cx, label, value);
            }
        });
    });
}
