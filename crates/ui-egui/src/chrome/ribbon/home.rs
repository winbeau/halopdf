//! The Home tab, as Word's: the clipboard, the font, the paragraph, ready-made markup, the tools in hand, and finding.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ribbon::{SmallRows, small_rows};
use craft::menu::{RibbonGroup, RibbonRow};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Gap, MemoProps, Outbox, Pad, PadEdges, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::layout_components::Row;
use craft::ui::primitives::{ContentPainterCx, DocRun, DocText, PaintShape, StrokeWidth, TextLayout};
use craft::ui::style::DataColor;
use egui::{Color32, Rect, vec2};
use halopdf_engine::{StampKind, StampWords};

use super::items::{Item, choice, columns, large, small};
use super::samples::{gallery, highlighter, on_card};
use super::{RibbonAction, RibbonState, airy, airy_group};
use crate::HaloPdfApp;
use crate::commands::catalog::{TEXT_FONT, TEXT_PARAGRAPH};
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

    /// The sample: a word marked so, or the stamp.
    fn paint(self, words: StampWords, cx: &ContentPainterCx<'_>, rect: Rect) {
        match self {
            Markup::Text(mark, color) => {
                let size = rect.height() * 0.44;
                // On a highlighter's light band the word is as black as on a page, whatever the card.
                let ink = if mark == TextMark::Highlight { Color32::from_gray(34) } else { on_card(cx, [34, 34, 34]) };
                let word = Word::new(cx, rect, "Abc", size, ink);
                let line = |y: f32| Rect::from_center_size(egui::pos2(word.rect.center().x, y), vec2(word.rect.width(), (size * 0.1).max(1.5)));
                let fill = |shape: Rect, round: f32, color: Color32| {
                    let shape = PaintShape::Rect(shape, egui::CornerRadius::same(round.round() as u8));
                    cx.with_draw(|draw| draw.data_fill(&shape, DataColor::new(color)));
                };
                match mark {
                    TextMark::Highlight => {
                        fill(word.rect.expand2(vec2(size * 0.28, size * 0.24)), 3.0, highlighter(color));
                        word.paint(cx);
                    }
                    TextMark::Underline => {
                        word.paint(cx);
                        fill(line(word.rect.bottom() + size * 0.2), 0.0, on_card(cx, color));
                    }
                    // Through the middle of the small letters.
                    TextMark::StrikeOut => {
                        word.paint(cx);
                        fill(line(word.rect.bottom() - size * 0.27), 0.0, on_card(cx, color));
                    }
                }
            }
            Markup::Stamp(stamp) => {
                let color = on_card(cx, stamp.kind().color().map(|v| (v * 255.0).round() as u8));
                let frame = PaintShape::Rect(rect.shrink2(vec2(0.0, rect.height() * 0.2)), egui::CornerRadius::same(3));
                cx.with_draw(|draw| {
                    draw.data_fill(&frame, DataColor::new(color.gamma_multiply(0.1)));
                    draw.stroke(&frame, StrokeWidth::Thin, DataColor::new(color));
                });
                Word::new(cx, rect, stamp.kind().text(words), rect.height() * 0.32, color).paint(cx);
            }
        }
    }
}

/// A word in the middle of a sample.
struct Word {
    laid: TextLayout,
    at: egui::Pos2,
    /// From the top of its capitals to its baseline, which is what stands in the middle.
    rect: Rect,
}

impl Word {
    /// How high the interface font's capitals are, as a share of its size.
    const CAPITALS: f32 = 0.73;

    /// `text` in the middle of `rect`, `size` high, or smaller where it would not fit.
    fn new(cx: &ContentPainterCx<'_>, rect: Rect, text: &str, size: f32, color: Color32) -> Self {
        let lay = |size: f32| {
            let runs = [DocRun::new(text, craft::ui::fonts::FontRef::proportional(), size, DataColor::new(color))];
            cx.layout(&DocText::new(&runs))
        };
        let (mut laid, mut size) = (lay(size), size);
        let room = rect.width() - 8.0;
        if laid.galley.size().x > room {
            size *= room / laid.galley.size().x;
            laid = lay(size);
        }
        let placed = Rect::from_center_size(rect.center(), vec2(laid.galley.size().x, size * Self::CAPITALS));
        Word { at: egui::pos2(placed.left(), placed.bottom() - laid.first_baseline), rect: placed, laid }
    }

    fn paint(&self, cx: &ContentPainterCx<'_>) {
        cx.with_draw(|draw| draw.galley(self.at, &self.laid));
    }
}

pub(super) fn home_tab(row: &mut RibbonRow<'_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    let none = state.format.is_none().then(format::Shown::off);
    let Some(shown) = state.format.as_ref().or(none.as_ref()) else { return };
    airy_group(row, "home.clipboard", tl!("Clipboard"), "fluent-clipboard-paste-24", |ui| {
        let more = ["page.paste", "comment.paste", "create.clipboard"].map(choice).into_iter().collect();
        large(ui, &[Item::split(crate::menus::PASTE, more, tl!("Paste"), ("fluent-clipboard-paste", "fluent-clipboard-paste-24"))]);
        let nothing = tl!("Select the text whose format you want to copy, or click in it, first");
        let painter = Item::act(RibbonAction::Format(format::Pick::Painter), tl!("Format painter"), ("fluent-paint-brush", "fluent-paint-brush"))
            .keyed(shown.tip(ui, tl!("Format painter"), Some(format::FormatKey::CopyFormat)))
            .about(tl!("Copies the format of the text to the text you drag over or the word you click. Double-click to use it more than once."))
            .unless((!shown.painting && !shown.can_copy).then_some(shown.not.unwrap_or(nothing)))
            .on(shown.painting);
        let done = columns(
            ui,
            &[
                Item::run(crate::menus::CUT, tl!("Cut"), ("fluent-cut", "fluent-cut")),
                Item::run("edit.copy", tl!("Copy"), ("fluent-copy", "fluent-copy")),
                painter,
            ],
            3,
        );
        done.into_iter().for_each(|action| actions.send(action));
    });

    // The dialogs have all there is to set, and show what it does.
    let with_dialog = |key: &'static str, title: &'static str, icon: &'static str, dialog: &'static str| {
        RibbonGroup::new(key, title, IconId::new(icon).into()).launcher(CommandRef::new(dialog))
    };
    airy(row, with_dialog("home.font", tl!("Font"), "fluent-text-color-24", TEXT_FONT), |ui| {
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

    airy(row, with_dialog("home.paragraph", tl!("Paragraph"), "fluent-text-paragraph-24", TEXT_PARAGRAPH), |ui| {
        let mut picks = Vec::new();
        small_rows(ui, SmallRows::Two, |ui| {
            picks.extend(format::align_buttons(ui, shown));
            picks.extend(format::spacing_menus(ui, shown));
        });
        picks.into_iter().for_each(|pick| actions.send(RibbonAction::Format(pick)));
    });

    let markups = RibbonGroup::new("home.markup", tl!("Comments"), IconId::new("fluent-highlight-24").into()).first_to_shrink();
    row.group(markups, |ui| {
        ui.add_space(6.0);
        Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).sizing(Sizing::FillHeight).show(ui, |ui, _| {
            let words = if state.chinese_stamps { StampWords::Chinese } else { StampWords::English };
            if let Some(markup) =
                gallery(ui, tl!("Ready-made comments"), &Markup::all(), state.markup, |markup, cx, rect| markup.paint(words, cx, rect))
            {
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
