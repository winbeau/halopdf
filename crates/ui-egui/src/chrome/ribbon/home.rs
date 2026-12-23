//! The Home tab, as Word's: the clipboard, the font, the paragraph, ready-made markup, the tools in hand, and finding.

use craft::behavior::{DisplayOrder, IconId, ItemSource, Selection, SelectionChange};
use craft::menu::ribbon::{Gallery, GalleryFace, GalleryItem, GalleryMore, SmallRows, small_rows};
use craft::menu::{RibbonGroup, RibbonRow};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{
    Bind, CollectionEvent, Gap, MemoProps, Outbox, Pad, PadEdges, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
};
use craft::ui::layout_components::Row;
use craft::ui::list::{ThumbAspect, ThumbSize};
use craft::ui::primitives::{ContentPainterCx, DocRun, DocText, PaintShape};
use craft::ui::style::DataColor;
use craft::ui::tile_grid::{CaptionPlace, GridZoom, Tile, TileGrid};
use egui::{Color32, Rect, Ui, vec2};
use halopdf_engine::StampKind;

use super::items::{Item, choice, large, small};
use super::{RibbonAction, RibbonState, airy_group};
use crate::HaloPdfApp;
use crate::comments::CommentTool;
use crate::format_text_ui::ribbon as format;

/// Markup ready to use: a comment tool in one of the usual colours, or a stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, MemoProps)]
pub(crate) enum Markup {
    /// A highlight, underline or strikethrough, and its colour in sRGB bytes.
    Text(TextMark, [u8; 3]),
    /// A built-in stamp.
    Stamp(Stamp),
}

/// The marks on text the gallery has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, MemoProps)]
pub(crate) enum TextMark {
    Highlight,
    Underline,
    StrikeOut,
}

/// The stamps the gallery has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, MemoProps)]
pub(crate) enum Stamp {
    Approved,
    Draft,
    Confidential,
    Final,
    NotApproved,
    Void,
}

const YELLOW: [u8; 3] = [255, 235, 59];
const GREEN: [u8; 3] = [118, 214, 122];
const BLUE: [u8; 3] = [110, 190, 255];
const PINK: [u8; 3] = [255, 138, 180];
const RED: [u8; 3] = [214, 40, 40];
const DARK_GREEN: [u8; 3] = [30, 130, 60];

impl TextMark {
    fn tool(self) -> CommentTool {
        match self {
            TextMark::Highlight => CommentTool::Highlight,
            TextMark::Underline => CommentTool::Underline,
            TextMark::StrikeOut => CommentTool::StrikeOut,
        }
    }

    fn command(self) -> &'static str {
        match self {
            TextMark::Highlight => "comment.highlight",
            TextMark::Underline => "comment.underline",
            TextMark::StrikeOut => "comment.strikeout",
        }
    }
}

impl Stamp {
    fn kind(self) -> StampKind {
        match self {
            Stamp::Approved => StampKind::Approved,
            Stamp::Draft => StampKind::Draft,
            Stamp::Confidential => StampKind::Confidential,
            Stamp::Final => StampKind::Final,
            Stamp::NotApproved => StampKind::NotApproved,
            Stamp::Void => StampKind::Void,
        }
    }
}

impl Markup {
    /// The gallery, most used first.
    fn all() -> [(Markup, &'static str); 14] {
        use Markup::Text;
        use TextMark::{Highlight, StrikeOut, Underline};
        [
            (Text(Highlight, YELLOW), tl!("Yellow highlight")),
            (Text(Highlight, GREEN), tl!("Green highlight")),
            (Text(Highlight, BLUE), tl!("Blue highlight")),
            (Text(Highlight, PINK), tl!("Pink highlight")),
            (Text(Underline, RED), tl!("Red underline")),
            (Text(Underline, DARK_GREEN), tl!("Green underline")),
            (Text(StrikeOut, RED), tl!("Red strikethrough")),
            (Text(StrikeOut, DARK_GREEN), tl!("Green strikethrough")),
            (Markup::Stamp(Stamp::Approved), tl!("Approved stamp")),
            (Markup::Stamp(Stamp::Draft), tl!("Draft stamp")),
            (Markup::Stamp(Stamp::Confidential), tl!("Confidential stamp")),
            (Markup::Stamp(Stamp::Final), tl!("Final stamp")),
            (Markup::Stamp(Stamp::NotApproved), tl!("Not approved stamp")),
            (Markup::Stamp(Stamp::Void), tl!("Void stamp")),
        ]
    }

    /// Takes the tool in hand, in its colour.
    pub(super) fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        match self {
            Markup::Text(mark, color) => {
                app.comment_prefs.set_color(mark.tool(), color.map(|v| f64::from(v) / 255.0));
                app.run_command(ctx, mark.command());
            }
            Markup::Stamp(stamp) => app.quick_tool = crate::QuickTool::Stamp(stamp.kind()),
        }
    }

    /// The markup in hand.
    pub(super) fn in_hand(app: &HaloPdfApp) -> Option<Self> {
        Self::all().into_iter().map(|(markup, _)| markup).find(|markup| match markup {
            Markup::Stamp(stamp) => app.quick_tool == crate::QuickTool::Stamp(stamp.kind()),
            Markup::Text(mark, color) => {
                app.quick_tool == crate::QuickTool::Comment(mark.tool())
                    && app.comment_prefs.style(mark.tool()).color.map(|v| (v * 255.0).round() as u8) == *color
            }
        })
    }

    /// The sample on its tile: a word marked so, on a page's white, or the stamp.
    fn paint(self, cx: &ContentPainterCx<'_>, rect: Rect) {
        let page = PaintShape::Rect(rect, egui::CornerRadius::same(2));
        cx.with_draw(|draw| draw.data_fill(&page, DataColor::new(Color32::WHITE)));
        match self {
            Markup::Text(mark, [r, g, b]) => {
                let color = Color32::from_rgb(r, g, b);
                let (size, ink) = (rect.height() * 0.4, Color32::from_gray(40));
                let text = Rect::from_center_size(rect.center(), layout(cx, "Abc", size, ink).galley.size() + vec2(4.0, 0.0));
                if mark == TextMark::Highlight {
                    cx.with_draw(|draw| draw.data_fill(&PaintShape::Rect(text, egui::CornerRadius::ZERO), DataColor::new(color)));
                }
                word(cx, rect, "Abc", size, ink);
                let y = match mark {
                    TextMark::Highlight => return,
                    TextMark::Underline => text.bottom(),
                    TextMark::StrikeOut => rect.center().y,
                };
                let stroke = Rect::from_center_size(egui::pos2(rect.center().x, y), vec2(text.width(), 1.5));
                cx.with_draw(|draw| draw.data_fill(&PaintShape::Rect(stroke, egui::CornerRadius::ZERO), DataColor::new(color)));
            }
            Markup::Stamp(stamp) => {
                let [r, g, b] = stamp.kind().color().map(|v| (v * 255.0).round() as u8);
                let color = Color32::from_rgb(r, g, b);
                let frame = PaintShape::Rect(rect.shrink2(vec2(3.0, rect.height() * 0.2)), egui::CornerRadius::same(2));
                cx.with_draw(|draw| draw.stroke(&frame, craft::ui::primitives::StrokeWidth::Thin, DataColor::new(color)));
                word(cx, rect, stamp.kind().label(), rect.height() * 0.3, color);
            }
        }
    }
}

/// `text` in the middle of `rect`, `size` high, or smaller where it would not fit.
fn word(cx: &ContentPainterCx<'_>, rect: Rect, text: &str, size: f32, color: Color32) {
    let mut laid = layout(cx, text, size, color);
    let room = rect.width() - 10.0;
    if laid.galley.size().x > room {
        laid = layout(cx, text, size * room / laid.galley.size().x, color);
    }
    let at = rect.center() - laid.galley.size() / 2.0;
    cx.with_draw(|draw| draw.galley(at, &laid));
}

fn layout(cx: &ContentPainterCx<'_>, text: &str, size: f32, color: Color32) -> craft::ui::primitives::TextLayout {
    let runs = [DocRun::new(text, craft::ui::fonts::FontRef::proportional(), size, DataColor::new(color))];
    cx.layout(&DocText::new(&runs))
}

pub(super) fn home_tab(row: &mut RibbonRow<'_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "home.clipboard", tl!("Clipboard"), "fluent-clipboard-paste-24", |ui| {
        let more = ["page.paste", "comment.paste", "create.clipboard"].map(choice).into_iter().collect();
        large(ui, &[Item::split(crate::menus::PASTE, more, tl!("Paste"), ("fluent-clipboard-paste", "fluent-clipboard-paste-24"))]);
        small(
            ui,
            &[
                Item::run(crate::menus::CUT, tl!("Cut"), ("fluent-cut", "fluent-cut")),
                Item::run("edit.copy", tl!("Copy"), ("fluent-copy", "fluent-copy")),
            ],
        );
    });

    let none = state.format.is_none().then(format::Shown::off);
    let Some(shown) = state.format.as_ref().or(none.as_ref()) else { return };
    airy_group(row, "home.font", tl!("Font"), "fluent-text-color-24", |ui| {
        let mut picks = Vec::new();
        small_rows(ui, SmallRows::Two, |ui| {
            picks.extend(format::font_row(ui, shown, true));
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                picks.extend(format::style_buttons(ui, shown));
                IconButton::command(IconId::new("fluent-highlight"), "comment.highlight").label(tl!("Highlight")).show(ui);
                picks.extend(format::color_button(ui, shown));
            });
        });
        picks.into_iter().for_each(|pick| actions.send(RibbonAction::Format(pick)));
    });

    airy_group(row, "home.paragraph", tl!("Paragraph"), "fluent-text-paragraph-24", |ui| {
        let mut picks = Vec::new();
        small_rows(ui, SmallRows::Two, |ui| {
            picks.extend(format::align_buttons(ui, shown));
            picks.extend(format::spacing_menus(ui, shown));
        });
        picks.into_iter().for_each(|pick| actions.send(RibbonAction::Format(pick)));
    });

    let gallery = RibbonGroup::new("home.markup", tl!("Comments"), IconId::new("fluent-highlight-24").into()).first_to_shrink();
    row.group(gallery, |ui| {
        ui.add_space(6.0);
        Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).sizing(Sizing::FillHeight).show(ui, |ui, _| {
            if let Some(markup) = markup_gallery(ui, state.markup) {
                actions.send(RibbonAction::TakeMarkup(markup));
            }
        });
        ui.add_space(6.0);
    });

    airy_group(row, "home.tools", tl!("Tools"), "fluent-text-edit-style-24", |ui| {
        let edit = ("fluent-text-edit-style", "fluent-text-edit-style-24");
        large(ui, &[Item::tool("edit.edit_text", state.edit_text, tl!("Edit text"), edit).full(tl!("Edit text & images"))]);
        small(
            ui,
            &[
                Item::tool("view.select_tool", state.select, tl!("Select"), ("fluent-cursor", "fluent-cursor")),
                Item::tool("view.hand_tool", state.hand, tl!("Hand"), ("fluent-hand-left", "fluent-hand-left")),
            ],
        );
    });

    airy_group(row, "home.find", tl!("Find"), "fluent-search-24", |ui| {
        small(
            ui,
            &[
                Item::run("edit.find", tl!("Find"), ("fluent-search", "fluent-search")),
                Item::run("edit.replace", tl!("Replace"), ("fluent-arrow-swap", "fluent-arrow-swap")),
            ],
        );
    });
}

/// The gallery of ready-made markup, four to a row, and all of it under More; the one picked.
fn markup_gallery(ui: &mut Ui, in_hand: Option<Markup>) -> Option<Markup> {
    let all = Markup::all();
    let paints: Vec<_> = all.iter().map(|(markup, _)| move |cx: &ContentPainterCx<'_>, rect: Rect| markup.paint(cx, rect)).collect();
    let items: Vec<GalleryItem<'_, Markup>> = all
        .iter()
        .zip(&paints)
        .map(|((markup, name), paint)| GalleryItem { key: *markup, label: (*name).into(), face: GalleryFace::Paint(paint) })
        .collect();
    let shape = ThumbAspect::new(3, 2);
    let mut from_more = None;
    let mut more = |ui: &mut Ui| {
        let current: Selection<usize> = all.iter().position(|(markup, _)| Some(*markup) == in_hand).map(Selection::single).unwrap_or_default();
        let grid = TileGrid::<usize>::new(tl!("Ready-made comments"))
            .natural_height(true)
            .zoom(GridZoom::Fixed(MORE_ZOOM))
            .card_columns(4)
            .sizing(Sizing::Content);
        let grid = grid.caption(CaptionPlace::Below).select(SelectMode::Single).selection(Bind::given(current));
        let out = grid.show_items(ui, &Samples(all.len()), &mut |at, _| match all.get(*at) {
            Some(&(markup, name)) => Tile::new(name).thumb(shape, move |cx, rect| markup.paint(cx, rect)),
            None => Tile::new(""),
        });
        for event in out.response.events {
            let at = match event {
                CollectionEvent::Activate(at) => Some(at),
                CollectionEvent::Selection(SelectionChange::Set(at)) => at.last().copied(),
                _ => None,
            };
            if let Some((markup, _)) = at.and_then(|at| all.get(at)) {
                from_more = Some(*markup);
                craft::ui::runtime::overlay::close_popups(ui.ctx());
            }
        }
    };
    let gallery = Gallery::new(tl!("Ready-made comments"), &items, in_hand.as_ref()).tiles(4, 2).more(GalleryMore::Body(&mut more));
    let picked = gallery.framed().aspect(shape).thumb(ThumbSize::Medium).show(ui).picked;
    picked.or(from_more)
}

/// The size of the samples in the drop-down that holds all of the gallery: about those of the ribbon, with room for
/// their names.
const MORE_ZOOM: f64 = 0.42;

/// The samples by their place.
struct Samples(usize);

impl DisplayOrder<usize> for Samples {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Samples {}
