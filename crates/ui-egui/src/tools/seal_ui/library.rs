//! Signatures and Seals: everything kept for signing and stamping, to use, name, size, put first or throw away.

use egui::{Color32, Ui};
use halopdf_behavior::IconId;
use halopdf_behavior::keyed;
use halopdf_behavior::selection::Selection;
use halopdf_engine::seal::SIDES_MM;
use halopdf_keymap::CommandRef;
use halopdf_review::SavedSignature;
use halopdf_review::ui::signature::paint_signature;
use halopdf_ui::contract::{ActivateOn, Bind, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing};
use halopdf_ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::layout_components::Stack;
use halopdf_ui::list::ThumbAspect;
use halopdf_ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use halopdf_ui::runtime::env::UnitKind;
use halopdf_ui::sections::{DialogRole, FooterButton, Section};
use halopdf_ui::style::DataColor;
use halopdf_ui::tile_grid::{Tile, TileActionPlace, TileGrid, TilePartEvent};
use serde::{Deserialize, Serialize};

use super::add::{INK, ink_row};
use crate::HaloPdfApp;
use crate::fill_sign::FillTool;

/// A signature kept under a name. The one in use is [`HaloPdfApp::signature`] too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptSignature {
    pub name: String,
    pub signature: SavedSignature,
}

/// The most signatures kept.
const MOST: usize = 50;

pub(crate) fn encode(kept: &[KeptSignature]) -> serde_json::Value {
    serde_json::to_value(kept).unwrap_or_default()
}

/// Reads signatures back; one that can't be read is dropped.
pub(crate) fn decode(v: &serde_json::Value) -> Vec<KeptSignature> {
    v.as_array().map(|a| a.iter().filter_map(|x| serde_json::from_value(x.clone()).ok()).take(MOST).collect()).unwrap_or_default()
}

/// Something kept: a signature or a seal, by its place in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kept {
    Signature(usize),
    Seal(usize),
}

/// What was pressed in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Use(Kept),
    First(Kept),
    Change(Kept),
    Delete(Kept),
    AddSignature,
    AddSeal,
}

/// A tile: what it is, its name, what stands under it, and its picture.
struct Shown {
    key: Kept,
    name: String,
    detail: String,
    first: bool,
    picture: SavedSignature,
}

/// The dialog on the host. It can't see the app: what is pressed waits in `asked` for [`HaloPdfApp::library_pass`], which
/// carries it out and gives the dialog the new lists.
pub(crate) struct Library {
    seals: Vec<Shown>,
    signatures: Vec<Shown>,
    asked: Option<Asked>,
    /// Closed by what was pressed.
    done: bool,
}

fn id() -> DialogId {
    dialog_id("sign.kept")
}

const CHANGE: &str = "sign.kept.change";
const NAME: &str = "name";
const WIDTH: &str = "width";

/// The commands the tiles' buttons are named by. They run in the dialog's own pass.
const FIRST: usize = 0;
const EDIT: usize = 1;

impl Library {
    fn grid(ui: &mut Ui, label: &'static str, shown: &[Shown]) -> Option<Asked> {
        let keys: Vec<Kept> = shown.iter().map(|s| s.key).collect();
        let source = keyed(&keys, |k: &Kept| *k);
        let mut selection = shown.iter().find(|s| s.first).map_or_else(Selection::default, |s| Selection::single(s.key));
        let say = |template: &str, name: &str| crate::i18n::fmt(tl!(template), &[("name", name)]);
        let out = TileGrid::new(label)
            .sizing(Sizing::Content)
            .natural_height(true)
            .card_columns(shown.len().clamp(3, 5))
            .detail_line()
            .aspect(if shown.iter().any(|s| matches!(s.key, Kept::Signature(_))) { 1.5 } else { 1.0 })
            .select(SelectMode::Single)
            .activate(ActivateOn::Click)
            .action_place(TileActionPlace::Band)
            .selection(Bind::bound(&mut selection))
            .show_items(ui, &source, &mut |key, _| {
                let Some(s) = shown.iter().find(|s| s.key == *key) else { return Tile::new("") };
                let aspect = if matches!(s.key, Kept::Seal(_)) { ThumbAspect::new(1, 1) } else { ThumbAspect::new(3, 2) };
                let mut tile = Tile::new(s.name.clone());
                if !s.detail.is_empty() {
                    tile = tile.detail(s.detail.clone());
                }
                tile.thumb(aspect, move |cx, rect| {
                    cx.with_draw(|draw| {
                        // On the page's paper, as it will print.
                        let paper = halopdf_ui::primitives::PaintShape::Rect(rect, egui::CornerRadius::same(4));
                        draw.data_fill(&paper, DataColor::new(Color32::WHITE));
                        paint_signature(cx.painter.ctx(), draw, rect.shrink(rect.width() * 0.06), &s.picture, DataColor::new(Color32::BLACK));
                    });
                })
                .action_named(
                    IconId::new(if s.first { "fluent-star-filled" } else { "fluent-star" }),
                    CommandRef::new("sign.kept"),
                    say("Use {name} first", &s.name),
                )
                .action_named(IconId::new("pencil"), CommandRef::new("sign.kept"), say("Change {name}…", &s.name))
                .action_named(IconId::new("close"), CommandRef::new("sign.kept"), say("Delete {name}", &s.name))
            });
        let mut asked = None;
        for event in out.response.events {
            asked = match event {
                CollectionEvent::Activate(key) => Some(Asked::Use(key)),
                CollectionEvent::Item(key, TilePartEvent::Action(at)) => Some(match at {
                    FIRST => Asked::First(key),
                    EDIT => Asked::Change(key),
                    _ => Asked::Delete(key),
                }),
                _ => asked,
            };
        }
        asked
    }
}

impl StackDialog for Library {
    type Result = ();

    fn id(&self) -> DialogId {
        id()
    }

    fn key(&self) -> Option<&str> {
        Some("sign.kept")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        if self.done {
            return Some(DialogResult::Ok(()));
        }
        let Self { seals, signatures, asked, .. } = self;
        let buttons = [
            FooterButton::new(tl!("Done"), DialogRole::Accept),
            FooterButton::new(tl!("Add a seal…"), DialogRole::Other),
            FooterButton::new(tl!("Add a signature…"), DialogRole::Other),
        ];
        let shown = Dialog::new(tl!("Signatures and Seals")).buttons(buttons).show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| {
                for (title, empty, tiles) in [
                    (tl!("Seals"), tl!("No seals yet. Add one from a photo or a scan: its paper is taken away."), &*seals),
                    (tl!("Signatures"), tl!("No signatures yet. Draw, type or choose a picture of yours."), &*signatures),
                ] {
                    Section::fixed(title).show(ui, |ui, _| {
                        if tiles.is_empty() {
                            Text::new(empty).shade(Shade::Muted).show(ui);
                        } else if let Some(pressed) = Self::grid(ui, title, tiles) {
                            *asked = Some(pressed);
                        }
                    });
                }
                Text::new(tl!("Click one to use it. They are kept on this computer only, in a file no other user can read."))
                    .shade(Shade::Muted)
                    .show(ui);
            });
        });
        match shown.output.picked {
            Some(1) => self.asked = Some(Asked::AddSeal),
            Some(2) => self.asked = Some(Asked::AddSignature),
            _ => return shown.output.result(|| ()),
        }
        None
    }
}

impl HaloPdfApp {
    /// Opens Signatures and Seals.
    pub(crate) fn open_library(&mut self) {
        let (seals, signatures) = self.kept_tiles();
        crate::dialogs::host::open(self, Library { seals, signatures, asked: None, done: false });
    }

    fn kept_tiles(&mut self) -> (Vec<Shown>, Vec<Shown>) {
        let first = |on: bool, detail: String| match (on, detail.is_empty()) {
            (true, true) => tl!("Used first").to_owned(),
            (true, false) => format!("{detail} · {}", tl!("Used first")),
            (false, _) => detail,
        };
        let seals = self.seals();
        let seals = seals
            .iter()
            .filter_map(|i| {
                let stamp = self.custom_stamps.get(*i)?;
                let picture = stamp.picture()?;
                let image = halopdf_review::SignatureImage::new(picture.width(), picture.height(), picture.into_rgba());
                Some(Shown {
                    key: Kept::Seal(*i),
                    name: stamp.name.clone(),
                    detail: first(stamp.first, stamp.seal_size_text().unwrap_or_default()),
                    first: stamp.first,
                    picture: SavedSignature::Image(image),
                })
            })
            .collect();
        let signatures = self
            .kept_signatures
            .iter()
            .enumerate()
            .map(|(i, kept)| {
                let used = self.signature.as_ref() == Some(&kept.signature);
                Shown {
                    key: Kept::Signature(i),
                    name: kept.name.clone(),
                    detail: first(used, String::new()),
                    first: used,
                    picture: kept.signature.clone(),
                }
            })
            .collect();
        (seals, signatures)
    }

    /// Carries out what was pressed in the library.
    pub(super) fn library_pass(&mut self, ctx: &egui::Context) {
        if let Some(DialogResult::Ok(answer)) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(CHANGE))
            && let Some(key) = self.seal_state.changing.take()
        {
            self.change_kept(key, &answer.fields);
        }
        let Some(asked) = self.dialogs.get_mut::<Library>().and_then(|d| d.asked.take()) else {
            let _ = self.dialogs.take::<Library>();
            return;
        };
        let mut done = false;
        match asked {
            Asked::Use(Kept::Seal(i)) => {
                self.start_seal_task(ctx, super::Task::Take(i));
                done = true;
            }
            Asked::Use(key @ Kept::Signature(_)) => {
                self.use_kept_first(key);
                (self.fill_tool, self.quick_tool) = (FillTool::Signature, crate::QuickTool::Fill(FillTool::Signature));
                done = true;
            }
            Asked::First(key) => self.use_kept_first(key),
            Asked::Change(key) => self.open_change(ctx, key),
            Asked::Delete(Kept::Seal(i)) => self.remove_custom_stamp(i),
            Asked::Delete(Kept::Signature(i)) => self.remove_kept_signature(i),
            Asked::AddSeal => {
                self.pick_seal();
                done = true;
            }
            Asked::AddSignature => {
                crate::dialogs::signature::open(self, false, false);
                done = true;
            }
        }
        let (seals, signatures) = self.kept_tiles();
        if let Some(dialog) = self.dialogs.get_mut::<Library>() {
            (dialog.seals, dialog.signatures) = (seals, signatures);
            dialog.done |= done;
        }
    }

    fn use_kept_first(&mut self, key: Kept) {
        match key {
            Kept::Seal(i) => self.use_seal_first(i),
            Kept::Signature(i) => {
                if let Some(kept) = self.kept_signatures.get(i) {
                    self.signature = Some(kept.signature.clone());
                }
            }
        }
    }

    /// Asks for another name, and of a seal another width.
    fn open_change(&mut self, ctx: &egui::Context, key: Kept) {
        let (name, width, ink) = match key {
            Kept::Seal(i) => match self.custom_stamps.get(i) {
                Some(stamp) => (stamp.name.clone(), stamp.width_mm, !stamp.covers),
                None => return,
            },
            Kept::Signature(i) => match self.kept_signatures.get(i) {
                Some(kept) => (kept.name.clone(), None, false),
                None => return,
            },
        };
        let mut fields = DialogFields::from_pairs([(NAME, name.clone())]);
        if let Some(width) = width {
            fields.set(WIDTH, width);
            fields.set(INK, ink);
        }
        let title = crate::i18n::fmt(tl!("Change {name}"), &[("name", &name)]);
        let dialog = HostedParamDialog::new(ctx, CHANGE, fields, move |fields| {
            let mut rows = vec![Param::new(NAME, tl!("Name"), ParamKind::text("")).max_chars(60)];
            if width.is_some() {
                let row = Param::number(WIDTH, tl!("Width"), 42.0, 1.0, 1).bounds(Some(*SIDES_MM.start()), Some(*SIDES_MM.end()));
                rows.push(row.unit(UnitKind::Millimetres).field_chars(6));
                rows.push(ink_row());
            }
            let named = fields.text(NAME).is_some_and(|n| !n.trim().is_empty());
            ParamDialog::new(CHANGE, title.clone(), rows).ok_label(tl!("Apply").into()).ok_enabled(named).values(Bind::bound(fields))
        });
        self.seal_state.changing = Some(key);
        crate::dialogs::host::open_over(self, dialog);
    }

    fn change_kept(&mut self, key: Kept, fields: &DialogFields) {
        let name = fields.text(NAME).unwrap_or_default().trim().to_owned();
        match key {
            Kept::Seal(i) => {
                if let Some(stamp) = self.custom_stamps.get_mut(i) {
                    stamp.name = name;
                    if let Some(width) = fields.number(WIDTH) {
                        stamp.width_mm = Some(width.clamp(*SIDES_MM.start(), *SIDES_MM.end()));
                        stamp.covers = !fields.bool(INK).unwrap_or(true);
                    }
                }
            }
            Kept::Signature(i) => {
                if let Some(kept) = self.kept_signatures.get_mut(i) {
                    kept.name = name;
                }
            }
        }
        let (seals, signatures) = self.kept_tiles();
        if let Some(dialog) = self.dialogs.get_mut::<Library>() {
            (dialog.seals, dialog.signatures) = (seals, signatures);
        }
    }

    /// Keeps `signature` and uses it: in place of the one used until now when that one was opened to be changed.
    pub fn keep_signature(&mut self, signature: SavedSignature, changes: bool) {
        let used = self.signature.as_ref().and_then(|used| self.kept_signatures.iter().position(|k| k.signature == *used));
        if let Some(kept) = used.filter(|_| changes).and_then(|i| self.kept_signatures.get_mut(i)) {
            kept.signature = signature.clone();
        } else if self.kept_signatures.iter().all(|k| k.signature != signature) {
            let name = match &signature {
                SavedSignature::Typed(text) => text.trim().to_owned(),
                _ => crate::i18n::fmt(tl!("Signature {n}"), &[("n", &(self.kept_signatures.len() + 1).to_string())]),
            };
            self.kept_signatures.push(KeptSignature { name, signature: signature.clone() });
            if self.kept_signatures.len() > MOST {
                self.kept_signatures.remove(0);
            }
        }
        self.signature = Some(signature);
    }

    /// Throws a kept signature away; the next one is used in its place.
    pub(crate) fn remove_kept_signature(&mut self, at: usize) {
        if at >= self.kept_signatures.len() {
            return;
        }
        let gone = self.kept_signatures.remove(at);
        if self.signature.as_ref() == Some(&gone.signature) {
            self.signature = self.kept_signatures.first().map(|k| k.signature.clone());
        }
    }

    /// Throws the signature in use away.
    pub(crate) fn remove_used_signature(&mut self) {
        let at = self.signature.as_ref().and_then(|used| self.kept_signatures.iter().position(|k| k.signature == *used));
        match at {
            Some(at) => self.remove_kept_signature(at),
            None => self.signature = None,
        }
    }
}
