//! Seals: pictures of a company's or a person's seal kept with the custom stamps, taken off their paper when they are added,
//! and stamped as large as they are: one after another where the user clicks, on several pages at once, or over the edges of
//! several pages.

use std::sync::Arc;

use halopdf_behavior::IconId;
use halopdf_engine::cutout::Picture;
use halopdf_engine::seal::MM;
use halopdf_engine::{DocId, MarkFile};
use halopdf_ui::dialog::{DialogId, PromptAnswer, PromptChoice, StandardPrompt};

use crate::stamps_ui::CustomStamp;
use crate::{HaloPdfApp, QuickTool};

pub(crate) mod add;
pub(crate) mod import;
pub(crate) mod library;
mod sheet;
pub(crate) mod spread;

/// What the app keeps for seals besides the seals, which are custom stamps.
#[derive(Default)]
pub struct SealState {
    /// The user was told once that a seal is a picture and no digital signature.
    pub told: bool,
    pub(crate) adding: Option<add::Adding>,
    pub(crate) spread: Option<spread::Spread>,
    /// The kept signature or seal whose name and size are being changed.
    changing: Option<library::Kept>,
    /// The signature pad was opened to change the signature in use rather than to add one.
    pub(crate) changes_signature: bool,
    /// The question about a signed document, and what to do when it is answered.
    asking: Option<(DialogId, DocId, Task)>,
    /// The signed documents the user stamps knowingly.
    accepted: Vec<DocId>,
}

/// What the user wants to do with a seal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    /// Take the custom stamp at this place in hand.
    Take(usize),
    /// Stamp several pages at once.
    Pages,
    /// Stamp over the edges of several pages.
    Edges,
}

impl CustomStamp {
    /// Its size in points when it is a seal, which has one.
    pub fn seal_size(&self) -> Option<(f64, f64)> {
        let width = self.width_mm? * MM;
        let (w, h) = halopdf_engine::image_dimensions(&self.data)?;
        (w > 0 && h > 0).then(|| (width, width * f64::from(h) / f64::from(w)))
    }

    /// Its size in millimetres, as the user reads it: "42 × 42 mm".
    pub fn seal_size_text(&self) -> Option<String> {
        self.seal_size().map(|(w, h)| size_text(w / MM, h / MM))
    }

    pub(crate) fn mark_file(&self) -> MarkFile {
        MarkFile { name: self.file.clone(), bytes: self.data.clone(), page: self.page }
    }

    /// Its picture, decoded.
    pub(crate) fn picture(&self) -> Option<Picture> {
        halopdf_engine::seal::read_picture(&self.file, &self.data).ok()
    }
}

/// A size in millimetres, to a tenth where it isn't whole.
pub(crate) fn size_text(width: f64, height: f64) -> String {
    let number = |v: f64| {
        let v = (v * 10.0).round() / 10.0;
        if v.fract().abs() < 1e-9 { format!("{v:.0}") } else { format!("{v:.1}") }
    };
    crate::i18n::fmt(tl!("{w} × {h} mm"), &[("w", &number(width)), ("h", &number(height))])
}

impl HaloPdfApp {
    /// The places of the seals among the custom stamps, the one used first at the front.
    pub fn seals(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.custom_stamps.len()).filter(|i| self.custom_stamps[*i].width_mm.is_some()).collect();
        all.sort_by_key(|i| !self.custom_stamps[*i].first);
        all
    }

    /// The seal commands (`sign.seal…`).
    pub(crate) fn run_seal_command(&mut self, ctx: &egui::Context, id: &str) {
        match id {
            "sign.seal.add" => self.pick_seal(),
            "sign.seal.pages" => self.start_seal_task(ctx, Task::Pages),
            "sign.seal.edges" => self.start_seal_task(ctx, Task::Edges),
            _ => match self.seals().first() {
                Some(seal) => self.start_seal_task(ctx, Task::Take(*seal)),
                None => self.pick_seal(),
            },
        }
    }

    /// Does `task`, unless the document can't be stamped or there is no seal yet. Of a signed document the user is asked first:
    /// the stamp is a change after the signature.
    pub(crate) fn start_seal_task(&mut self, ctx: &egui::Context, task: Task) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        if !doc.allows_annotation() {
            self.notify_error(tl!("The document's security settings don't allow this change"));
            return;
        }
        if task != Task::Pages && task != Task::Edges || !self.seals().is_empty() {
            if doc.is_signed() && !self.seal_state.accepted.contains(&id) {
                let prompt = StandardPrompt::custom(
                    tl!("Stamping changes the document after it was signed: the signature may then be shown as invalid. To keep it valid, stamp first and sign after that.")
                        .to_string(),
                )
                .title(tl!("Stamp a signed document?").to_string())
                .icon(IconId::new("lock"))
                .button(PromptChoice::Proceed, tl!("Stamp anyway").to_string())
                .button(PromptChoice::Cancel, tl!("Cancel").to_string())
                .instance("seal-signed");
                let dialog = crate::dialogs::host::open(self, prompt);
                self.seal_state.asking = Some((dialog, id, task));
                return;
            }
            self.do_seal_task(ctx, task);
        } else {
            self.pick_seal();
        }
    }

    fn do_seal_task(&mut self, ctx: &egui::Context, task: Task) {
        match task {
            Task::Take(at) => {
                if at < self.custom_stamps.len() {
                    self.quick_tool = QuickTool::CustomStamp(at);
                    self.tell_about_seals();
                }
            }
            Task::Pages => self.open_spread(ctx, spread::Way::Pages),
            Task::Edges => self.open_spread(ctx, spread::Way::Edges),
        }
    }

    /// Says once, when the first seal is used, what a seal is not.
    pub(crate) fn tell_about_seals(&mut self) {
        if !std::mem::replace(&mut self.seal_state.told, true) {
            self.notify_tr("A seal is a picture on the page, not a digital signature. To prove who signed, use Digitally sign.");
        }
    }

    /// Makes the seal at `at` the one the Seal button takes.
    pub(crate) fn use_seal_first(&mut self, at: usize) {
        if at < self.custom_stamps.len() {
            for (i, stamp) in self.custom_stamps.iter_mut().enumerate() {
                stamp.first = i == at;
            }
        }
    }

    /// Takes a custom stamp out of the library; the tool that held it is put down and one that held another keeps it.
    pub(crate) fn remove_custom_stamp(&mut self, at: usize) {
        if at >= self.custom_stamps.len() {
            return;
        }
        let was_first = self.custom_stamps.remove(at).first;
        if was_first && let Some(next) = self.seals().first().copied() {
            self.use_seal_first(next);
        }
        self.quick_tool = match self.quick_tool {
            QuickTool::CustomStamp(held) if held == at => QuickTool::Select,
            QuickTool::CustomStamp(held) if held > at => QuickTool::CustomStamp(held - 1),
            other => other,
        };
    }

    /// Takes the answers of the seal dialogs and feeds their previews.
    pub(crate) fn seal_pass(&mut self, ctx: &egui::Context) {
        if let Some((dialog, id, task)) = self.seal_state.asking
            && let Some(answer) = self.dialogs.take_by_id::<StandardPrompt>(dialog)
        {
            self.seal_state.asking = None;
            if matches!(answer.ok(), Some(PromptAnswer { choice: PromptChoice::Proceed, .. })) && self.active_ids().is_some_and(|(_, now)| now == id)
            {
                self.seal_state.accepted.push(id);
                self.do_seal_task(ctx, task);
            }
        }
        self.library_pass(ctx);
        self.add_seal_pass(ctx);
        self.spread_pass(ctx);
    }
}

/// The pixels of `picture` for a texture.
pub(crate) fn color_image(picture: &Picture) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture.rgba())
}

/// What names the picture of `data` in a texture store: a seal's bytes never change once it is kept.
pub(crate) fn picture_key(data: &Arc<Vec<u8>>) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::hash::DefaultHasher::new();
    (data.len(), data.get(..4096.min(data.len())), data.get(data.len().saturating_sub(4096)..)).hash(&mut hasher);
    hasher.finish()
}
