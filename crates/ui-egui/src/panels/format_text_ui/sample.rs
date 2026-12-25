//! The picture at the foot of the Font and Paragraph dialogs: the text being formatted, as its page will show it with what is
//! picked. It is made on a copy of the document in the background, which knows nothing of it.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Pos2, Rect, Vec2};
use halopdf_engine::{AddedText, Edit, FontSource, FormatPreview, LetterFonts, PictureOf, TextPaint, TextPlace};
use halopdf_host::queue::{JobQueue, Priority, QueueOptions};
use halopdf_render::RenderedPage;
use halopdf_ui::contract::Show as _;
use halopdf_ui::display::{Picture, PictureSize};
use halopdf_ui::list::ThumbAspect;
use halopdf_ui::primitives::{PaintShape, StrokeWidth};
use halopdf_ui::style::DataColor;

use super::change::{Font, Letters, Paragraph, dressed, font_of, place_of, with_position};
use super::{Current, Target, current, painter};
use crate::HaloPdfApp;
use crate::edit_text_ui::LineEditor;

/// The size of the picture on screen, in points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pane {
    pub(crate) width: u16,
    pub(crate) height: u16,
}

/// What is picked so far.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picked {
    Letters(Box<Letters>),
    Paragraph(Paragraph),
}

/// What a job brings back: its number, and the picture if there is one.
type Answer = (u64, Option<RenderedPage>);

/// The picture of a dialog.
pub(crate) struct Sample {
    pane: Pane,
    queue: JobQueue<u8, Answer>,
    /// What the last picture was asked for, how many pixels a point had, and its number.
    asked: Option<(Picked, f32)>,
    ticket: u64,
    texture: Option<egui::TextureHandle>,
    density: f32,
}

/// The change of a copy of the document, once the font is read.
type Change = Box<dyn FnOnce(&mut FormatPreview, Option<FontSource>) -> Vec<Edit> + Send>;

/// A picture to be made.
struct Work {
    copy: FormatPreview,
    font: Option<Font>,
    change: Change,
    of: PictureOf,
}

impl Work {
    fn picture(self, pane: [f32; 2], density: f32) -> Option<RenderedPage> {
        let Work { mut copy, font, change, of } = self;
        let source = match font {
            Some(Font::Ready(source)) => Some(source),
            #[cfg(not(target_arch = "wasm32"))]
            Some(Font::File(path, face)) => crate::files::read_face(&path, face).ok().map(|bytes| FontSource::File(Arc::new(bytes))),
            None => None,
        };
        let edits = change(&mut copy, source);
        copy.picture(&edits, &of, pane, density).ok()
    }
}

/// What is shown of text that isn't on a page yet, and of a box with none in it.
const WORDS: &str = "AaBbCc 永字八法";

/// The text to show for a change of letters at a caret, where there are none yet: the word it is in.
fn near_caret(ed: &LineEditor) -> std::ops::Range<usize> {
    let word = painter::stretch(ed, false);
    let blank = ed.text.get(word.clone()).is_none_or(|word| word.trim().is_empty());
    if blank { 0..ed.text.len() } else { word }
}

/// The work of showing `picked` for the text being formatted.
fn work(app: &mut HaloPdfApp, picked: &Picked) -> Option<Work> {
    let Current { view, target, format, .. } = current(app)?;
    let id = app.views.get(view)?.id;
    // Of several paragraphs the first one shows what is picked.
    let target = match target {
        Target::Several(all) => Target::Paragraph(Box::new(all.into_iter().next()?)),
        target => target,
    };
    let (font, page) = match (&target, picked) {
        (Target::Paragraph(ed), _) => (picked.font(app, ed.page, format.weight()), ed.page),
        (Target::Draft(draft), _) => (picked.font(app, draft.page, format.weight()), draft.page),
        (Target::Added { page, .. }, _) => (picked.font(app, *page, format.weight()), *page),
        (Target::Several(_) | Target::Armed(_), _) => {
            let page = app.views.get(view)?.current();
            (picked.font(app, page, format.weight()), page)
        }
    };
    let copy = app.session.get(id)?.format_preview(page)?;
    let ed = match target {
        Target::Paragraph(ed) => ed,
        target => {
            let (text, picked) = (target.look().clone(), picked.clone());
            let area = [40.0, 400.0, 440.0, 400.0 + 1.6 * text.size.max(1.0)];
            let change: Change = Box::new(move |copy, source| {
                let source = match source {
                    Some(FontSource::File(bytes)) => copy.font_name(&bytes).map(FontSource::Page),
                    source => source,
                };
                vec![Edit::AddText { page, text: AddedText { rect: area, ..picked.added(&text, source.as_ref()) } }]
            });
            return Some(Work { copy: copy.blank(), font, change, of: PictureOf::Area(area) });
        }
    };
    if let (Picked::Paragraph(paragraph), true) = (picked, ed.over_scan()) {
        let ed = paragraph.of(&ed);
        let of = PictureOf::Paragraph(TextPlace { page, block: ed.block, text: ed.text.clone(), range: 0..0 });
        let edits = ed.has_changes().then(|| Edit::EditTextBlock { page, block: ed.block, text: ed.text.clone(), style: ed.style() });
        return Some(Work { copy, font, change: Box::new(move |_, _| edits.into_iter().collect()), of });
    }
    // Text typed since goes on the page with it.
    let typed = ed.has_changes().then(|| Edit::EditTextBlock { page, block: ed.block, text: ed.text.clone(), style: ed.as_was_typed().style() });
    let (place, paint) = match picked {
        Picked::Letters(letters) if ed.at_caret() => {
            let (text, range) = match letters.position {
                Some(position) => with_position(&ed.text, near_caret(&ed), position),
                None => (ed.text.clone(), near_caret(&ed)),
            };
            let before = ed.typing().map(|typing| typing.look.paint.clone()).unwrap_or_default();
            let picked = crate::edit_text_ui::Look { paint: letters.paint.clone(), font: None };
            let own = crate::edit_text_ui::Look { paint: before, font: None };
            (TextPlace { page, block: ed.block, text, range }, own.with(&picked).paint)
        }
        Picked::Letters(letters) => (place_of(&ed, letters.position), letters.paint.clone()),
        Picked::Paragraph(paragraph) => (TextPlace { page, block: ed.block, text: ed.text.clone(), range: 0..ed.text.len() }, paragraph.paint()),
    };
    let of = match picked {
        Picked::Letters(_) => PictureOf::Letters(place.clone()),
        Picked::Paragraph(_) => PictureOf::Paragraph(place.clone()),
    };
    let same = place.text == ed.text;
    let change: Change = Box::new(move |_, source| {
        let fonts = source.map_or(paint.fonts.clone(), LetterFonts::all);
        let paint = TextPaint { fonts, picked: true, ..paint };
        let nothing = same && paint == TextPaint { picked: true, ..TextPaint::default() };
        let paint = (!nothing).then(|| Edit::PaintText { place, paint: Box::new(paint) });
        typed.into_iter().chain(paint).collect()
    });
    Some(Work { copy, font, change, of })
}

impl Picked {
    fn font(&self, app: &mut HaloPdfApp, page: usize, weight: (bool, bool)) -> Option<Font> {
        let Picked::Letters(letters) = self else { return None };
        let weight = (letters.paint.bold.unwrap_or(weight.0), letters.paint.italic.unwrap_or(weight.1));
        font_of(app, page, letters.font.as_ref()?, weight).map(|(font, _)| font)
    }

    /// Added text `text` with it, or some words where that has none.
    fn added(&self, text: &AddedText, font: Option<&FontSource>) -> AddedText {
        let mut out = match self {
            Picked::Letters(letters) => dressed(text, letters, font),
            Picked::Paragraph(paragraph) => {
                let align = paragraph.align.unwrap_or(text.align);
                AddedText { align, char_spacing: paragraph.char_spacing.unwrap_or(text.char_spacing), ..text.clone() }
            }
        };
        let first = out.text.lines().find(|line| !line.trim().is_empty()).map(str::to_owned);
        (out.text, out.aligns) = (first.unwrap_or_else(|| WORDS.to_owned()), Vec::new());
        if let Picked::Letters(letters) = self
            && let Some(position) = &letters.position
        {
            out.text = with_position(&out.text, 0..out.text.len(), *position).0;
        }
        out
    }
}

impl Sample {
    pub(crate) fn new(app: &HaloPdfApp, pane: Pane) -> Self {
        let options = QueueOptions { name: "format-sample", ..QueueOptions::default() };
        let queue = JobQueue::new(app.host.jobs_shared().clone(), app.wake.clone(), options);
        Sample { pane, queue, asked: None, ticket: 0, texture: None, density: 1.0 }
    }

    /// Asks for the picture of `picked` when that is new, and takes the one that is done.
    pub(crate) fn update(&mut self, app: &mut HaloPdfApp, ctx: &egui::Context, picked: Picked) {
        let density = ctx.pixels_per_point();
        let wanted = Some((picked, density));
        if self.asked != wanted {
            self.asked = wanted;
            let work = self.asked.as_ref().and_then(|(picked, _)| work(app, picked));
            if let Some(work) = work {
                self.ticket += 1;
                let (ticket, pane) = (self.ticket, [f32::from(self.pane.width), f32::from(self.pane.height)]);
                self.queue.submit(0, Priority::VISIBLE, move |_| (ticket, halopdf_engine::guard(move || work.picture(pane, density)).ok().flatten()));
            }
        }
        while let Some(done) = self.queue.try_recv() {
            let (ticket, picture) = done.result;
            // The last picture stays until the one asked for is there.
            if let Some(picture) = picture.filter(|_| ticket == self.ticket) {
                let image = crate::canvas::texture_image([picture.width as usize, picture.height as usize], picture.rgba);
                self.texture = Some(ctx.load_texture("format-sample", image, egui::TextureOptions::LINEAR));
                self.density = density;
                ctx.request_repaint();
            }
        }
    }

    /// Whether there is a picture.
    pub(crate) fn is_shown(&self) -> bool {
        self.texture.is_some()
    }

    /// Shows the picture on a sheet of paper.
    pub(crate) fn show(&self, ui: &mut egui::Ui) {
        /// The edge of the paper, the same on a light and a dark dialog.
        const EDGE: Color32 = Color32::from_gray(200);
        let Pane { width, height } = self.pane;
        let shown = self.texture.as_ref().map(|texture| (texture.id(), texture.size_vec2() / self.density));
        let paint = move |cx: &halopdf_ui::primitives::ContentPainterCx<'_>, rect: Rect| {
            cx.with_draw(|draw| {
                let paper = PaintShape::Rect(rect, CornerRadius::same(4));
                draw.data_fill(&paper, DataColor::new(Color32::WHITE));
                if let Some((id, size)) = shown {
                    let size = Vec2::new(size.x.min(rect.width()), size.y.min(rect.height()));
                    draw.texture(Rect::from_center_size(rect.center(), size), id, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
                }
                draw.stroke(&paper, StrokeWidth::Thin, DataColor::new(EDGE));
            });
        };
        let aspect = ThumbAspect::new(width, height);
        Picture::painter(tl!("Preview"), aspect, paint).extent(PictureSize::Width(width)).show(ui);
    }
}
