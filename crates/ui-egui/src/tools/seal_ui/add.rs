//! Add a seal: a photo or a scan of one, lifted off its paper while the user looks on, with its name and its real size.

use std::sync::Arc;

use halopdf_engine::cutout::{CutoutError, DEFAULT_STRENGTH, Kind, MAX_SIDE, Picture, Prepared, Settings};
use halopdf_engine::seal::{self, SIDES_MM};
use halopdf_host::PickRequest;
use halopdf_host::queue::{JobQueue, Priority, QueueOptions};
use halopdf_ui::contract::{Bind, Show as _};
use halopdf_ui::dialog::{DialogId, DialogResult};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind, PreviewState};
use halopdf_ui::runtime::env::{Label, UnitKind};
use halopdf_ui::value_drag::SliderScale;

use super::sheet::Sheet;
use crate::HaloPdfApp;
use crate::stamps_ui::CustomStamp;

const KEY: &str = "sign.seal.add";
const NAME: &str = "name";
const PAPER: &str = "paper";
const STRENGTH: &str = "strength";
const ONE_INK: &str = "one_ink";
const WIDTH: &str = "width";
pub(super) const INK: &str = "ink";
/// The preview picture in pixels, of the shape of the dialog's preview pane.
const PREVIEW: (usize, usize) = (720, 960);

/// What a job brings back.
enum Answer {
    /// The mark found in the picture.
    Ready(Result<Arc<Prepared>, String>),
    /// The mark at these settings.
    Cut(Settings, Result<Picture, String>),
}

/// The dialog's picture while it is open.
pub(crate) struct Adding {
    dialog: DialogId,
    /// The picture as it came, for a user who keeps its paper.
    source: Picture,
    queue: JobQueue<u8, Answer>,
    ready: Option<Arc<Prepared>>,
    /// The latest result, and the settings the last job was asked for.
    cut: Option<(Settings, Picture)>,
    asked: Option<Settings>,
    problem: Option<String>,
    /// What the preview shows: `None` for the picture as it came.
    shown: Option<Option<Settings>>,
    texture: Option<egui::TextureHandle>,
    /// The width was set from the look of the seal once.
    sized: bool,
}

/// Whether a lifted seal of this many pixels is too coarse to print well: under 180 dots an inch at 42 mm.
fn coarse(width: u32, height: u32) -> bool {
    width.max(height) < 300
}

fn said(error: CutoutError) -> String {
    match error {
        CutoutError::Size => tl!("The picture is empty or too large.").to_string(),
        CutoutError::Nothing => tl!("No seal was found in the picture. Choose a clearer one, or keep the paper.").to_string(),
    }
}

fn settings(fields: &DialogFields) -> Option<Settings> {
    let strength = fields.number(STRENGTH).unwrap_or(f64::from(DEFAULT_STRENGTH)).round().clamp(0.0, 100.0) as u8;
    fields.bool(PAPER).unwrap_or(true).then(|| Settings { strength, one_ink: fields.bool(ONE_INK).unwrap_or(true) })
}

fn rows() -> Vec<Param> {
    vec![
        Param::new(NAME, tl!("Name"), ParamKind::text("")).max_chars(60),
        Param::new(PAPER, tl!("Remove the paper"), ParamKind::bool(true)),
        Param::new(STRENGTH, tl!("Paper removal strength"), ParamKind::range(0.0, 100.0, f64::from(DEFAULT_STRENGTH), SliderScale::Linear))
            .visible_when(PAPER, true),
        Param::new(ONE_INK, tl!("Leave out print of another colour"), ParamKind::bool(true)).visible_when(PAPER, true).shown(false),
        Param::number(WIDTH, tl!("Width"), 42.0, 1.0, 1)
            .bounds(Some(*SIDES_MM.start()), Some(*SIDES_MM.end()))
            .unit(UnitKind::Millimetres)
            .field_chars(6),
        ink_row(),
    ]
}

/// The switch for what is printed under the seal.
pub(super) fn ink_row() -> Param {
    Param::new(INK, tl!("Print under the seal shows through"), ParamKind::bool(true))
        .tooltip(tl!("As through real ink. Without it the seal hides what it is stamped on."))
}

impl HaloPdfApp {
    /// Add a seal… ▸ choose its picture.
    pub(crate) fn pick_seal(&mut self) {
        let mut kinds = halopdf_engine::PICTURE_EXTENSIONS.to_vec();
        kinds.push("pdf");
        let request = PickRequest::open("seal").title(tl!("Choose a picture of the seal")).filter(tl!("Images"), &kinds);
        self.pick_file(request, None, |app, ctx, picked| match app.read_picked(picked).map(|files| files.into_iter().next()) {
            Ok(Some((name, bytes))) => app.start_seal(ctx, &name, &bytes),
            Ok(None) => {}
            Err((name, e)) => app.notify_fmt("Couldn't read {name}: {e}", &[("name", &name), ("e", &e)]),
        });
    }

    /// Opens Add a Seal for the picture `bytes` of the file `name`.
    pub fn start_seal(&mut self, ctx: &egui::Context, name: &str, bytes: &[u8]) {
        let source = match seal::read_picture(name, bytes) {
            Ok(picture) => picture,
            Err(e) => return self.notify_error(e),
        };
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem).trim();
        let taken = |name: &str| self.custom_stamps.iter().any(|s| s.name == name);
        let own = if stem.is_empty() { tl!("Seal") } else { stem };
        let free = (1..).map(|i| if i == 1 { own.to_owned() } else { format!("{own} {i}") }).find(|name| !taken(name)).unwrap_or_default();
        let fields = DialogFields::from_pairs([(NAME, free)]);
        let mut dialog = HostedParamDialog::new(ctx, KEY, fields, |fields| {
            let named = fields.text(NAME).is_some_and(|n| !n.trim().is_empty());
            ParamDialog::new(KEY, tl!("Add a Seal"), rows())
                .previews(true)
                .ok_label(tl!("Add").into())
                .ok_enabled(named)
                .values(Bind::bound(fields))
                .below(|ui, _| {
                    Text::new(tl!("Kept on this computer only, in a file no other user can read.")).shade(Shade::Muted).show(ui);
                })
        });
        dialog.set_preview(Some(PreviewState::Pending(None)));
        dialog.set_ready(Err(tl!("Looking for the seal…").into()));
        let queue = JobQueue::new(self.host.jobs_shared().clone(), self.wake.clone(), QueueOptions { name: "seal", ..QueueOptions::default() });
        let picture = source.clone();
        queue.submit(0, Priority::VISIBLE, move |_| {
            let found = halopdf_engine::guard(|| Prepared::new(&picture, Kind::Seal).map(Arc::new).map_err(said));
            Answer::Ready(found.unwrap_or_else(Err))
        });
        let dialog = crate::dialogs::host::open(self, dialog);
        self.seal_state.adding =
            Some(Adding { dialog, source, queue, ready: None, cut: None, asked: None, problem: None, shown: None, texture: None, sized: false });
    }

    /// Feeds the dialog's preview and takes its answer.
    pub(super) fn add_seal_pass(&mut self, ctx: &egui::Context) {
        let Some(mut adding) = self.seal_state.adding.take() else { return };
        if let Some(result) = self.dialogs.take_by_id::<HostedParamDialog>(adding.dialog) {
            if let DialogResult::Ok(answer) = result {
                self.keep_seal(ctx, &adding, &answer.fields);
            }
            return;
        }
        let Some(dialog) = self.dialogs.get_mut_by_id::<HostedParamDialog>(adding.dialog) else { return };
        while let Some(done) = adding.queue.try_recv() {
            match done.result {
                Answer::Ready(Ok(ready)) => {
                    dialog.set_param_shown(ONE_INK, ready.has_other_ink());
                    // Nothing to take away from a picture that is clear already.
                    for key in [PAPER, STRENGTH] {
                        dialog.set_param_shown(key, !ready.was_clear());
                    }
                    adding.ready = Some(ready);
                }
                Answer::Ready(Err(e)) => adding.problem = Some(e),
                Answer::Cut(at, Ok(picture)) => {
                    if !std::mem::replace(&mut adding.sized, true) {
                        dialog.set_field(WIDTH, FieldValue::Number(seal::usual_width(&picture)));
                    }
                    adding.cut = Some((at, picture));
                    adding.problem = None;
                }
                Answer::Cut(_, Err(e)) => adding.problem = Some(e),
            }
        }
        let wanted = settings(dialog.fields());
        if let (Some(at), Some(ready)) = (wanted, &adding.ready)
            && adding.asked != Some(at)
        {
            adding.asked = Some(at);
            let ready = ready.clone();
            adding
                .queue
                .submit(0, Priority::VISIBLE, move |_| Answer::Cut(at, halopdf_engine::guard(|| ready.cut(at).map_err(said)).unwrap_or_else(Err)));
        }
        adding.show(ctx, dialog, wanted);
        self.seal_state.adding = Some(adding);
    }

    /// Keeps the seal the dialog made and takes it in hand.
    fn keep_seal(&mut self, ctx: &egui::Context, adding: &Adding, fields: &DialogFields) {
        let picture = match settings(fields) {
            Some(at) => match adding.cut.as_ref().filter(|(cut, _)| *cut == at) {
                Some((_, picture)) => Ok(picture.clone()),
                // Pressed before the last change was worked out.
                None => adding.ready.as_ref().ok_or_else(|| said(CutoutError::Nothing)).and_then(|r| r.cut(at).map_err(said)),
            },
            None => Ok(adding.source.fitted(MAX_SIDE)),
        };
        let data = match picture.and_then(|p| seal::png_of(&p)) {
            Ok(data) if data.len() <= seal::MAX_SEAL_BYTES => data,
            Ok(_) => return self.notify_tr("The seal's picture is too large to keep. Choose a smaller one."),
            Err(e) => return self.notify_error(e),
        };
        let width = fields.number(WIDTH).unwrap_or(42.0).clamp(*SIDES_MM.start(), *SIDES_MM.end());
        let first = self.seals().is_empty();
        self.custom_stamps.push(CustomStamp {
            category: tl!("Seals").into(),
            name: fields.text(NAME).unwrap_or_default().trim().to_owned(),
            file: "seal.png".into(),
            page: 0,
            data: Arc::new(data),
            line: None,
            width_mm: Some(width),
            covers: !fields.bool(INK).unwrap_or(true),
            first,
        });
        let at = self.custom_stamps.len() - 1;
        if self.active_ids().is_some() {
            self.start_seal_task(ctx, super::Task::Take(at));
        }
    }
}

impl Adding {
    /// Puts the seal, or the picture as it came, in the preview.
    fn show(&mut self, ctx: &egui::Context, dialog: &mut HostedParamDialog, wanted: Option<Settings>) {
        let (picture, at) = match (wanted, &self.cut) {
            (None, _) => (Some(&self.source), Some(None)),
            // The last result stays in view until the next one is there.
            (Some(_), Some((at, picture))) => (Some(picture), Some(Some(*at))),
            (Some(_), None) => (None, None),
        };
        let problem = self.problem.clone().filter(|_| wanted.is_some());
        dialog.set_ready(match &problem {
            Some(why) => Err(why.clone().into()),
            None if picture.is_none() => Err(tl!("Looking for the seal…").into()),
            None => Ok(()),
        });
        if let Some(why) = problem {
            dialog.set_preview(Some(PreviewState::Failed(why.into())));
            self.shown = None;
            return;
        }
        let Some(picture) = picture else { return };
        let width = dialog.fields().number(WIDTH).unwrap_or(42.0);
        let height = width * f64::from(picture.height()) / f64::from(picture.width());
        let mut notes: Vec<Label> = vec![crate::i18n::fmt(tl!("Printed size: {size}"), &[("size", &super::size_text(width, height))]).into()];
        if self.ready.as_ref().is_some_and(|r| r.was_clear()) {
            notes.push(tl!("The picture has no paper: it is used as it is.").into());
        }
        if wanted.is_some() && !self.ready.as_ref().is_some_and(|r| r.was_clear()) && coarse(picture.width(), picture.height()) {
            notes.push(tl!("The seal is small in this picture and its lines may have gaps. A clear photo taken closer gives a better one.").into());
        }
        dialog.set_notes(notes);
        if self.shown != at {
            self.shown = at;
            let mut sheet = Sheet::new(PREVIEW.0, PREVIEW.1);
            sheet.squares(24);
            let (across, down) = (PREVIEW.0 as f64, PREVIEW.1 as f64);
            let k = ((across - 40.0) / f64::from(picture.width())).min((down - 40.0) / f64::from(picture.height()));
            let (w, h) = (f64::from(picture.width()) * k, f64::from(picture.height()) * k);
            let (x, y) = ((across - w) / 2.0, (down - h) / 2.0);
            sheet.mark([x, y, x + w, y + h], picture, (0, picture.width()), false);
            self.texture = Some(ctx.load_texture("seal-preview", sheet.into_image(), egui::TextureOptions::LINEAR));
        }
        if let Some(texture) = &self.texture {
            dialog.set_preview(Some(PreviewState::Ready(egui::load::SizedTexture::from_handle(texture))));
        }
    }
}
