//! One seal on several pages: at the same place of each, or in strips over their edges. The preview is drawn by the rules
//! that place the seals.

use std::sync::Arc;

use halopdf_engine::cutout::Picture;
use halopdf_engine::seal::{Across, MM, Mark, Side, Spot, stamp_pages};
use halopdf_engine::{DocId, Document, Edit};
use halopdf_host::queue::{JobQueue, Priority, QueueOptions};
use halopdf_pages::PageRange;
use halopdf_pages::ui::range::{PageRangeChoices, PageRangeOptions};
use halopdf_render::{DocInfo, PageRenderer, RenderConfig, RenderRequest, RenderedPage};
use halopdf_ui::contract::Bind;
use halopdf_ui::dialog::{DialogId, DialogResult};
use halopdf_ui::patterns::form_dialogs::{
    DialogFields, FieldValue, HostedParamDialog, PagerStep, PagerUnit, PanePager, Param, ParamDialog, ParamKind, PreviewState,
};
use halopdf_ui::runtime::env::{Label, UnitKind};
use halopdf_ui::value_drag::SliderScale;

use super::sheet::{Area, Sheet};
use crate::HaloPdfApp;

const SEAL: &str = "seal";
const PAGES: &str = "pages";
const X: &str = "x";
const Y: &str = "y";
const SIDE: &str = "side";
const DOWN: &str = "down";
const PER: &str = "per";
/// The preview picture, in pixels, of the shape of the dialog's preview pane.
const PREVIEW: (usize, usize) = (840, 1120);
/// The most pages one seal goes over unless the user says otherwise.
const USUAL_PER_SEAL: usize = 20;

/// Which way the seal goes on the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Pages,
    Edges,
}

impl Way {
    fn key(self) -> &'static str {
        match self {
            Way::Pages => "sign.seal.pages",
            Way::Edges => "sign.seal.edges",
        }
    }
}

/// A page's raster once it is asked for: `None` while it is made.
type Shot = (u64, usize, Option<Arc<RenderedPage>>);

/// The open dialog's pictures.
pub(crate) struct Spread {
    way: Way,
    doc: DocId,
    dialog: DialogId,
    /// The seals to choose from: their places among the custom stamps, and their pictures once they are decoded.
    seals: Vec<(usize, Option<Arc<Picture>>)>,
    queue: JobQueue<(u64, usize), Option<Arc<RenderedPage>>>,
    shot: Option<Shot>,
    /// Which of the pages, or of the seals over the edges, the preview shows.
    step: usize,
    /// What the texture shows.
    shown: Option<(Plan, usize, bool)>,
    texture: Option<egui::TextureHandle>,
}

/// What the dialog's values ask for.
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    /// The seal's place among those to choose from.
    seal: usize,
    pages: Vec<usize>,
    /// The middle of the seal on the page shown when the dialog opened, in points from its top left corner.
    at: [f64; 2],
    side: Side,
    down: f64,
    per_seal: usize,
}

impl Plan {
    fn of(fields: &DialogFields, info: &DocInfo, current: usize) -> Self {
        let count = info.pages.len();
        let pages = PageRangeOptions::value(fields, PAGES).map(|r| r.pages(count, current, &[])).unwrap_or_default();
        let mm = |key: &str| fields.number(key).unwrap_or(0.0) * MM;
        let first = pages.first().and_then(|p| info.pages.get(*p));
        Self {
            seal: fields.text(SEAL).and_then(|s| s.parse().ok()).unwrap_or(0),
            at: [mm(X), mm(Y)],
            side: if fields.text(SIDE) == Some("left") { Side::Left } else { Side::Right },
            down: fields.number(DOWN).unwrap_or(50.0) / 100.0 * first.map_or(0.0, |p| f64::from(p.height)),
            per_seal: fields.int(PER).and_then(|n| usize::try_from(n).ok()).unwrap_or(USUAL_PER_SEAL),
            pages,
        }
    }

    fn across(&self, size: (f64, f64), ink: bool) -> Across {
        Across { pages: self.pages.clone(), side: self.side, down: self.down, per_seal: self.per_seal, size, ink }
    }
}

fn rows(way: Way, names: &[String], count: usize, current: usize) -> Vec<Param> {
    let mut rows = Vec::new();
    if names.len() > 1 {
        let options = names.iter().enumerate().map(|(i, name)| (i.to_string(), Label::from(name.clone()))).collect();
        rows.push(Param::new(SEAL, tl!("Seal"), ParamKind::choice(options, Some("0".into()))));
    }
    match way {
        Way::Pages => {
            rows.push(PageRangeOptions::param(PAGES, tl!("Pages"), count, current, PageRangeChoices::CurrentFromTo));
            for (key, label) in [(X, tl!("From the left")), (Y, tl!("From the top"))] {
                let row = Param::number(key, label, 0.0, 1.0, 1).bounds(Some(0.0), Some(5000.0)).unit(UnitKind::Millimetres).field_chars(6);
                rows.push(row.tooltip(tl!("To the middle of the seal, on the page shown first.")));
            }
        }
        Way::Edges => {
            rows.push(PageRangeOptions::param(PAGES, tl!("Pages"), count, current, PageRangeChoices::FromTo));
            let sides = vec![("right".to_owned(), tl!("Right edge").into()), ("left".to_owned(), tl!("Left edge").into())];
            rows.push(Param::new(SIDE, tl!("Side"), ParamKind::radio(sides, Some("right".into()))).options_in_row());
            rows.push(Param::new(DOWN, tl!("Height on the page"), ParamKind::range(0.0, 100.0, 50.0, SliderScale::Linear)).unit(UnitKind::Percent));
            rows.push(
                Param::new(PER, tl!("Pages under one seal"), ParamKind::int(Some(2), Some(200), USUAL_PER_SEAL as i64))
                    .field_chars(4)
                    .tooltip(tl!("With more pages than this another seal is used for the next ones.")),
            );
        }
    }
    rows
}

impl HaloPdfApp {
    /// Opens Stamp Several Pages or Stamp over Page Edges for the document in front.
    pub(super) fn open_spread(&mut self, ctx: &egui::Context, way: Way) {
        let Some((index, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        let info = &doc.info;
        let count = info.pages.len();
        if way == Way::Edges && count < 2 {
            return self.notify_tr("A seal goes over the edges of at least two pages.");
        }
        let current = self.views.get(index).map_or(0, |v| v.current());
        let Some(page) = info.pages.get(current) else { return };
        let order = self.seals();
        // The seal in hand is offered first.
        let held = match self.quick_tool {
            crate::QuickTool::CustomStamp(held) => order.iter().position(|i| *i == held),
            _ => None,
        };
        let names: Vec<String> = order.iter().filter_map(|i| self.custom_stamps.get(*i)).map(|s| s.name.clone()).collect();
        let size =
            order.get(held.unwrap_or(0)).and_then(|i| self.custom_stamps.get(*i)).and_then(|s| s.seal_size()).unwrap_or((42.0 * MM, 42.0 * MM));
        // Where a stamp is selected, or else in the lower right part of the page, clear of its edges.
        let selected = self.views.get(index).and_then(|v| v.session.comments.primary()).filter(|(p, _)| *p == current);
        let selected = selected.and_then(|key| info.annotations.iter().find(|a| (a.page, a.index) == key && a.subtype == "Stamp"));
        let [x, y] = match selected {
            Some(a) => {
                let middle = |i: usize| f64::from(a.rect[i] + a.rect[i + 2]) / 2.0;
                page.user_to_view_f64(middle(0), middle(1))
            }
            None => {
                let margin = 25.0 * MM;
                let spot = Spot { right: true, bottom: true, across: margin + size.0 / 2.0, down: margin + size.1 / 2.0 };
                spot.on(page, size)
            }
        };
        let round = |v: f64| (v / MM * 10.0).round() / 10.0;
        let mut fields = DialogFields::from_pairs([(X, round(x)), (Y, round(y))]);
        fields.set(SEAL, held.unwrap_or(0).to_string());
        fields.set(PAGES, PageRangeOptions::field_value(&PageRange::default()));
        let info = Arc::new(info.clone());
        let title = if way == Way::Pages { tl!("Stamp Several Pages") } else { tl!("Stamp over Page Edges") };
        let pages_of = info.clone();
        let mut dialog = HostedParamDialog::new(ctx, way.key(), fields, move |fields| {
            let plan = Plan::of(fields, &pages_of, current);
            let enough = plan.pages.len() > usize::from(way == Way::Edges);
            ParamDialog::new(way.key(), title, rows(way, &names, count, current))
                .previews(true)
                .ok_label(tl!("Stamp the pages").into())
                .ok_enabled(enough)
                .values(Bind::bound(fields))
        });
        dialog.set_preview(Some(PreviewState::Pending(None)));
        dialog.set_preview_pager(Some(PanePager { shown: 1, count, shown_label: None, back: false, next: false, unit: PagerUnit::Page }));
        let options = QueueOptions { name: "seal-pages", ..QueueOptions::default() };
        let queue = JobQueue::new(self.host.jobs_shared().clone(), self.wake.clone(), options);
        let dialog = crate::dialogs::host::open(self, dialog);
        let seals = order.into_iter().map(|i| (i, None)).collect();
        self.seal_state.spread = Some(Spread { way, doc: id, dialog, seals, queue, shot: None, step: 0, shown: None, texture: None });
    }

    /// Feeds the open dialog's preview and carries out its answer.
    pub(super) fn spread_pass(&mut self, ctx: &egui::Context) {
        let Some(mut spread) = self.seal_state.spread.take() else { return };
        let Some((index, doc)) = self.active_ids().filter(|(_, id)| *id == spread.doc).and_then(|(i, id)| Some((i, self.session.get(id)?))) else {
            self.dialogs.cancel_by_id(ctx, spread.dialog);
            return;
        };
        let current = self.views.get(index).map_or(0, |v| v.current());
        if let Some(result) = self.dialogs.take_by_id::<HostedParamDialog>(spread.dialog) {
            if let DialogResult::Ok(answer) = result {
                let plan = Plan::of(&answer.fields, &doc.info, current);
                let edit = spread.edit(&self.custom_stamps, &plan, &doc.info, current, &self.comment_prefs.author);
                self.stamp_spread(ctx, spread.way, edit, plan.pages.len());
            }
            return;
        }
        let Some(dialog) = self.dialogs.get_mut_by_id::<HostedParamDialog>(spread.dialog) else { return };
        let mut plan = Plan::of(dialog.fields(), &doc.info, current);
        // The preview shows the page the dialog opened on first, as the places are on it.
        match dialog.take_preview_step() {
            Some(PagerStep::Next) => spread.step += 1,
            Some(PagerStep::Back) => spread.step = spread.step.saturating_sub(1),
            _ => {}
        }
        if let Some(click) = dialog.take_preview_click()
            && spread.way == Way::Pages
            && let Some(at) = spread.clicked(click, &plan, &doc.info, current)
        {
            for (key, v) in [(X, at[0]), (Y, at[1])] {
                dialog.set_field(key, FieldValue::Number((v / MM * 10.0).round() / 10.0));
            }
            plan.at = at;
        }
        spread.show(ctx, dialog, &self.custom_stamps, doc, &plan, current);
        self.seal_state.spread = Some(spread);
    }

    fn stamp_spread(&mut self, ctx: &egui::Context, way: Way, edit: Result<Edit, String>, pages: usize) {
        match edit {
            Ok(edit) => {
                if self.apply_edit(ctx, edit) {
                    self.quick_tool = crate::QuickTool::Select;
                    self.tell_about_seals();
                    let told = if way == Way::Pages { "Stamped {n} pages" } else { "The seal is over the edges of {n} pages" };
                    self.notify_fmt(told, &[("n", &pages.to_string())]);
                }
            }
            Err(e) => self.notify(tl!(e.as_str()).to_owned()),
        }
    }
}

/// The page the places of the dialog are on.
fn first_page(pages: &[usize], current: usize) -> usize {
    if pages.contains(&current) { current } else { pages.first().copied().unwrap_or(current) }
}

/// Where the page `width` by `height` points large goes in the preview, and its pixels a point.
fn fitted(width: f64, height: f64) -> (Area, f64) {
    let (w, h) = (PREVIEW.0 as f64, PREVIEW.1 as f64);
    let k = ((w - 24.0) / width).min((h - 24.0) / height);
    let (x, y) = ((w - width * k) / 2.0, (h - height * k) / 2.0);
    ([x, y, x + width * k, y + height * k], k)
}

impl Spread {
    fn picture(&mut self, stamps: &[crate::stamps_ui::CustomStamp], seal: usize) -> Option<(Arc<Picture>, (f64, f64))> {
        let (at, picture) = self.seals.get_mut(seal)?;
        let stamp = stamps.get(*at)?;
        if picture.is_none() {
            *picture = stamp.picture().map(Arc::new);
        }
        Some((picture.clone()?, stamp.seal_size()?))
    }

    fn edit(&mut self, stamps: &[crate::stamps_ui::CustomStamp], plan: &Plan, info: &DocInfo, current: usize, author: &str) -> Result<Edit, String> {
        let gone = || tl!("The seal can't be read any more. Add it again.").to_owned();
        let (picture, size) = self.picture(stamps, plan.seal).ok_or_else(gone)?;
        let stamp = self.seals.get(plan.seal).and_then(|(i, _)| stamps.get(*i)).ok_or_else(gone)?;
        match self.way {
            Way::Pages => {
                let file = stamp.mark_file();
                let page = info.pages.get(first_page(&plan.pages, current)).ok_or_else(gone)?;
                let mark = Mark { name: &stamp.name, file: &file, author, ink: !stamp.covers };
                stamp_pages(info, &plan.pages, Spot::of(page, plan.at), size, mark).ok_or_else(|| tl!("Choose the pages to stamp.").to_owned())
            }
            Way::Edges => plan.across(size, !stamp.covers).edit(info, &picture, &stamp.name, author),
        }
    }

    /// The page the preview shows, among those to be stamped.
    fn page(&self, plan: &Plan, current: usize) -> Option<usize> {
        let from = plan.pages.iter().position(|p| *p == first_page(&plan.pages, current))?;
        plan.pages.get((from + self.step) % plan.pages.len()).copied()
    }

    /// The place a click on the preview names, on the page the dialog's places are on.
    fn clicked(&self, click: egui::Pos2, plan: &Plan, info: &DocInfo, current: usize) -> Option<[f64; 2]> {
        let shown = info.pages.get(self.page(plan, current)?)?;
        let (area, k) = fitted(f64::from(shown.width), f64::from(shown.height));
        let at = [(f64::from(click.x) - area[0]) / k, (f64::from(click.y) - area[1]) / k];
        let first = info.pages.get(first_page(&plan.pages, current))?;
        Some(Spot::of(shown, at).on(first, (0.0, 0.0)))
    }

    fn show(
        &mut self,
        ctx: &egui::Context,
        dialog: &mut HostedParamDialog,
        stamps: &[crate::stamps_ui::CustomStamp],
        doc: &Document,
        plan: &Plan,
        current: usize,
    ) {
        let info = &doc.info;
        let Some((picture, size)) = self.picture(stamps, plan.seal) else {
            dialog.set_preview(Some(PreviewState::Failed(tl!("The seal can't be read any more. Add it again.").into())));
            return;
        };
        let ink = self.seals.get(plan.seal).and_then(|(at, _)| stamps.get(*at)).is_some_and(|stamp| !stamp.covers);
        let strips = match self.way {
            Way::Pages => Ok(Vec::new()),
            Way::Edges => plan.across(size, ink).strips(info, picture.width()),
        };
        let strips = match strips {
            Ok(strips) => strips,
            Err(why) => {
                let why = tl!(why.to_string().as_str()).to_owned();
                dialog.set_ready(Err(why.clone().into()));
                dialog.set_preview(Some(PreviewState::Failed(why.into())));
                self.shown = None;
                return;
            }
        };
        dialog.set_ready(Ok(()));
        // What the preview steps through, and the page on top.
        let count = if self.way == Way::Pages { plan.pages.len() } else { strips.last().map_or(1, |s| s.seal + 1) };
        self.step = self.step.min(count.saturating_sub(1));
        let top = match self.way {
            Way::Pages => self.page(plan, current),
            Way::Edges => strips.iter().find(|s| s.seal == self.step).map(|s| s.page),
        };
        let Some((top, page)) = top.and_then(|p| Some((p, info.pages.get(p)?))) else {
            dialog.set_preview(Some(PreviewState::Failed(tl!("Choose the pages to stamp.").into())));
            self.shown = None;
            return;
        };
        let raster = self.raster(doc, top);
        let state = (plan.clone(), self.step, raster.is_some());
        if self.shown.as_ref() != Some(&state) {
            let mut sheet = Sheet::new(PREVIEW.0, PREVIEW.1);
            match self.way {
                Way::Pages => {
                    let (area, k) = fitted(f64::from(page.width), f64::from(page.height));
                    sheet.page(area, raster.as_deref());
                    if let Some(first) = info.pages.get(first_page(&plan.pages, current)) {
                        let [x, y] = Spot::of(first, plan.at).on(page, size);
                        let (x, y) = (area[0] + x * k, area[1] + y * k);
                        let (w, h) = (size.0 * k / 2.0, size.1 * k / 2.0);
                        sheet.mark([x - w, y - h, x + w, y + h], &picture, (0, picture.width()), ink);
                    }
                }
                Way::Edges => {
                    let own: Vec<_> = strips.iter().filter(|s| s.seal == self.step).copied().collect();
                    fan(&mut sheet, info, &own, plan.side, (&picture, ink), raster.as_deref());
                }
            }
            self.texture = Some(ctx.load_texture("seal-pages-preview", sheet.into_image(), egui::TextureOptions::LINEAR));
            self.shown = Some(state);
        }
        if let Some(texture) = &self.texture {
            dialog.set_preview(Some(PreviewState::Ready(egui::load::SizedTexture::from_handle(texture))));
        }
        let (back, next) = (self.step > 0, self.step + 1 < count);
        let label = match self.way {
            Way::Pages => page.label.clone(),
            Way::Edges => String::new(),
        };
        let shown_label = (!label.is_empty()).then(|| label.into());
        let pager = match self.way {
            Way::Pages => PanePager { shown: top + 1, count: info.pages.len(), shown_label, back, next, unit: PagerUnit::Page },
            Way::Edges => PanePager { shown: self.step + 1, count, shown_label, back, next, unit: PagerUnit::Sheet },
        };
        dialog.set_preview_pager((self.way == Way::Pages || count > 1).then_some(pager));
        dialog.set_notes(self.notes(plan, &strips, count, size, info));
    }

    fn notes(&self, plan: &Plan, strips: &[halopdf_engine::seal::Strip], count: usize, size: (f64, f64), info: &DocInfo) -> Vec<Label> {
        let say = |template: &str, args: &[(&str, &str)]| Label::from(crate::i18n::fmt(tl!(template), args));
        let n = plan.pages.len().to_string();
        match self.way {
            Way::Pages => {
                let mut notes = vec![say("Click the page to move the seal.", &[])];
                let differ = plan.pages.windows(2).any(|p| match (info.pages.get(p[0]), info.pages.get(p[1])) {
                    (Some(a), Some(b)) => (a.width - b.width).abs() > 1.0 || (a.height - b.height).abs() > 1.0,
                    _ => false,
                });
                if differ {
                    notes.push(say("Pages of another size have it as far from the same corner.", &[]));
                }
                notes.push(if plan.pages.len() == 1 { say("Applies to 1 page", &[]) } else { say("Applies to {n} pages", &[("n", &n)]) });
                notes
            }
            Way::Edges => {
                let widest = strips.iter().map(|s| size.0 / s.parts as f64 / MM).fold(0.0, f64::max);
                let width = format!("{widest:.1}");
                let mut notes = vec![say("Laid like a fan, the pages show the whole seal.", &[])];
                notes.push(if count > 1 {
                    say("{n} pages under {k} seals, strips up to {w} mm wide", &[("n", &n), ("k", &count.to_string()), ("w", &width)])
                } else {
                    say("{n} pages under one seal, strips {w} mm wide", &[("n", &n), ("w", &width)])
                });
                if size.1 > strips.iter().filter_map(|s| info.pages.get(s.page)).map(|p| f64::from(p.height)).fold(f64::MAX, f64::min) {
                    notes.push(say("The seal is higher than the page.", &[]));
                }
                notes
            }
        }
    }

    /// The raster of `page`, asked for when it isn't there.
    fn raster(&mut self, doc: &Document, page: usize) -> Option<Arc<RenderedPage>> {
        let generation = doc.edit_generation();
        while let Some(done) = self.queue.try_recv() {
            if self.shot.as_ref().is_some_and(|(g, p, _)| (*g, *p) == done.key) {
                self.shot = Some((done.key.0, done.key.1, done.result));
            }
        }
        if self.shot.as_ref().is_none_or(|(g, p, _)| (*g, *p) != (generation, page)) {
            self.shot = Some((generation, page, None));
            let bytes = doc.display.clone();
            let config = RenderConfig { password: doc.password.as_deref().map(Arc::from), ..RenderConfig::default() };
            let scale = doc.info.pages.get(page).map_or(1.0, |p| fitted(f64::from(p.width), f64::from(p.height)).1 as f32);
            self.queue.submit((generation, page), Priority::VISIBLE, move |_| {
                let render = || PageRenderer::new(bytes, config).render(RenderRequest { page, scale, ..RenderRequest::default() });
                halopdf_engine::guard(render).ok().filter(|r| r.error.is_none()).map(Arc::new)
            });
        }
        self.shot.as_ref().and_then(|(.., raster)| raster.clone())
    }
}

/// The pages of one seal laid on each other like a fan, the first on top, each a strip further out: their strips are the
/// seal.
fn fan(
    sheet: &mut Sheet,
    info: &DocInfo,
    strips: &[halopdf_engine::seal::Strip],
    side: Side,
    (seal, ink): (&Picture, bool),
    top: Option<&RenderedPage>,
) {
    let sizes: Vec<(f64, f64)> =
        strips.iter().map(|s| info.pages.get(s.page).map_or((0.0, 0.0), |p| (f64::from(p.width), f64::from(p.height)))).collect();
    // How far each page's outer edge is from the first one's.
    let mut out = Vec::with_capacity(strips.len());
    let mut far = 0.0;
    for (i, s) in strips.iter().enumerate() {
        if i > 0 {
            far += s.place[2] - s.place[0];
        }
        out.push(far);
    }
    let first = sizes.first().copied().unwrap_or((1.0, 1.0));
    let (wide, high) = (first.0 + far, sizes.iter().map(|s| s.1).fold(1.0, f64::max));
    let (area, k) = fitted(wide, high);
    let edge = if side == Side::Right { area[0] + first.0 * k } else { area[2] - first.0 * k };
    let outs = || out.iter().map(|out| out * k);
    for (i, ((w, h), out)) in sizes.iter().copied().zip(outs()).enumerate().rev() {
        let page = match side {
            Side::Right => [edge + out - w * k, area[1], edge + out, area[1] + h * k],
            Side::Left => [edge - out, area[1], edge - out + w * k, area[1] + h * k],
        };
        // The part of a page that would stick out on the other side lies under the first one.
        let page = [page[0].max(area[0]), page[1], page[2].min(area[2]), page[3]];
        sheet.page(page, top.filter(|_| i == 0));
    }
    // Over all the pages, so that the edge of one takes nothing from the strip on the next.
    for (strip, out) in strips.iter().zip(outs()) {
        let [x0, y0, x1, y1] = strip.place.map(|v| v * k);
        let left = if side == Side::Right { edge + out - (x1 - x0) } else { edge - out };
        sheet.mark([left, area[1] + y0, left + x1 - x0, area[1] + y1], seal, strip.columns, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strips of the fan meet: the seal in the preview is the seal drawn whole.
    #[test]
    fn the_fan_shows_the_whole_seal() {
        let page = |w: f32, h: f32| halopdf_render::PageInfo { width: w, height: h, label: String::new(), crop: [0.0, 0.0, w, h], rotation: 0 };
        let info = DocInfo { pages: vec![page(595.0, 842.0), page(595.0, 842.0), page(612.0, 792.0)], ..DocInfo::default() };
        let rgba = (0..120u32 * 120).flat_map(|i| [200, (i % 120) as u8, (i / 120) as u8, 255]).collect();
        let seal = Picture::new(120, 120, rgba).unwrap();
        for side in [Side::Right, Side::Left] {
            let across = Across { pages: vec![0, 1, 2], side, down: 300.0, per_seal: 9, size: (119.0, 119.0), ink: true };
            let strips = across.strips(&info, 120).unwrap();
            let mut sheet = Sheet::new(PREVIEW.0, PREVIEW.1);
            // Covering, or the edges of the pages under it would show through.
            fan(&mut sheet, &info, &strips, side, (&seal, false), None);
            let image = sheet.into_image();
            let red = |i: &usize| image.pixels[*i].r() == 200 && image.pixels[*i].g() < 140;
            let marked: Vec<usize> = (0..image.pixels.len()).filter(red).collect();
            let (x0, x1) = (marked.iter().map(|i| i % PREVIEW.0).min().unwrap(), marked.iter().map(|i| i % PREVIEW.0).max().unwrap());
            let row = marked[marked.len() / 2] / PREVIEW.0;
            let greens: Vec<u8> = (x0..=x1).map(|x| image.pixels[row * PREVIEW.0 + x].g()).collect();
            assert!(greens.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] <= 3), "{side:?}: the seal runs on across the strips: {greens:?}");
            assert!(greens[0] < 4 && greens[greens.len() - 1] > 115, "{side:?}: from its left to its right");
        }
    }
}
