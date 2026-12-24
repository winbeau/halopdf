//! The tab that comes with a selected object: a picture, a drawn shape, another comment, or a form field. It stands after
//! the others while the object is selected and does what the object's own menu does.

use craft::menu::RibbonRow;
use craft::theme::Srgba;
use craft::ui::contract::{MemoProps, Outbox};
use craft::ui::primitives::{ContentPainterCx, PaintShape, StrokeWidth};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::style::DataColor;
use egui::{Rect, vec2};
use halopdf_engine::{ArrangeOrder, Edit, ImageEdit};

use super::frame::{Frame, FrameChange, frame_group};
use super::items::{Item, act, large, small};
use super::samples::gallery;
use super::{RibbonAction, airy_group};
use crate::HaloPdfApp;
use crate::comments::{Composer, ComposerKind, SWATCHES, color32};
use crate::prepare::Arrange;

/// The object selected, as its tab shows it.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(super) enum Object {
    /// A picture of the page, or artwork drawn as one.
    Picture(Picture),
    /// A comment.
    Comment(Comment),
    /// A field of a form being prepared.
    Field(Field),
}

/// A selected picture.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(super) struct Picture {
    page: usize,
    index: usize,
    /// Artwork drawn as one: several texts and pictures.
    grouped: bool,
    cropped: bool,
    cropping: bool,
    frame: Frame,
    /// In percent.
    opacity: u32,
}

/// A selected comment, the first of several.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(super) struct Comment {
    page: usize,
    index: usize,
    /// A line, a box, or anything else drawn.
    shape: bool,
    /// The place of its colour among the usual ones.
    color: Option<usize>,
    /// In percent.
    opacity: u32,
    /// The thickness of its lines in tenths of a point, for one that has any.
    width: Option<u32>,
    /// The size and angle of a stamp.
    frame: Option<Frame>,
    /// Its look may be changed.
    look: bool,
    /// It may be changed at all.
    allowed: bool,
    deletable: bool,
}

/// A selected field, the one others line up with.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(super) struct Field {
    name: String,
    widget: usize,
    /// How many more are selected.
    others: usize,
    /// It can be copied into a grid.
    copyable: bool,
    allowed: bool,
}

impl Object {
    /// The object selected in the document at the front.
    pub(super) fn of(app: &HaloPdfApp) -> Option<Self> {
        let (view, id) = app.active_ids()?;
        let session = &app.views.get(view)?.session;
        let doc = app.session.get(id)?;
        if let Some(selected) = &session.image_selection {
            let (page, index) = (selected.page, selected.index);
            let images = doc.page_images(page);
            let image = images.get(index)?;
            let (grouped, cropped, cropping) = (image.is_form, image.has_editor_crop(), selected.crop.is_some());
            let frame = Frame::of_picture(image, doc.info.pages.get(page)?, app.units, !app.free_proportions);
            let opacity = (image.opacity * 100.0).round().clamp(0.0, 100.0) as u32;
            return Some(Object::Picture(Picture { page, index, grouped, cropped, cropping, frame, opacity }));
        }
        let allowed = doc.allows_modification();
        if let Some((name, widget)) = &session.prepare.selected {
            let field = doc.form.iter().find(|field| field.name == *name)?;
            let copyable = halopdf_engine::field_table::copyable(field, *widget);
            return Some(Object::Field(Field { name: name.clone(), widget: *widget, others: session.prepare.also.len(), copyable, allowed }));
        }
        let (page, index) = session.comments.primary()?;
        let props = doc.comment_props(page, index)?;
        // A mark for redaction is no comment to format: what is done with it, Apply above all, is on the Review tab.
        if props.subtype == "Redact" {
            return None;
        }
        let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
        Some(Object::Comment(Comment {
            page,
            index,
            shape: matches!(props.subtype.as_str(), "Square" | "Circle" | "Line" | "Polygon" | "PolyLine" | "Ink"),
            color: props.color.and_then(|color| SWATCHES.iter().position(|(_, swatch)| near(swatch, &color))),
            opacity: (props.opacity * 100.0).round().clamp(0.0, 100.0) as u32,
            width: props.width.map(|width| (width * 10.0).round().clamp(0.0, 10_000.0) as u32),
            frame: doc.stamp_shape(page, index).zip(doc.info.pages.get(page)).map(|(s, p)| Frame::of_stamp(s, p, app.units, !app.free_proportions)),
            look: props.restylable && !props.locked && doc.allows_annotation(),
            allowed: doc.allows_annotation(),
            deletable: doc.allows_annotation() && session.comments.selection().iter().all(|&(page, index)| doc.annotation_deletable(page, index)),
        }))
    }

    /// The name of its tab.
    pub(super) fn title(&self) -> &'static str {
        match self {
            Object::Picture(_) => tl!("Picture Format"),
            Object::Comment(comment) if comment.shape => tl!("Shape Format"),
            Object::Comment(_) => tl!("Comment Format"),
            Object::Field(_) => tl!("Field Format"),
        }
    }
}

/// What a button of the tab does to the object.
#[derive(Clone, Debug, PartialEq, MemoProps)]
pub(super) enum Change {
    Picture(PictureChange),
    Comment(CommentChange),
    Field(FieldChange),
}

/// What is done to a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(super) enum PictureChange {
    Replace,
    Save,
    Crop,
    RemoveCrop,
    TurnLeft,
    TurnRight,
    FlipAcross,
    FlipDown,
    ToFront,
    ToBack,
    Forward,
    Backward,
    Ungroup,
    Link,
    Redact,
    /// In percent.
    Opacity(u32),
    Frame(FrameChange),
}

/// What is done to the selected comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(super) enum CommentChange {
    /// One of the usual colours.
    Color(usize),
    OtherColor,
    /// In tenths of a point.
    Width(u32),
    /// In percent.
    Opacity(u32),
    Frame(FrameChange),
    Text,
    Reply,
    Properties,
    Default,
    Delete,
}

/// What is done to the selected fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq, MemoProps)]
pub(super) enum FieldChange {
    Properties,
    Duplicate,
    Copies,
    /// One of [`ARRANGEMENTS`].
    Arrange(usize),
    Delete,
}

/// How several fields are lined up, spread and sized, in the order of their menus.
const ARRANGEMENTS: [(Arrange, &str); 11] = [
    (Arrange::AlignLeft, "Left"),
    (Arrange::AlignRight, "Right"),
    (Arrange::AlignTop, "Top"),
    (Arrange::AlignBottom, "Bottom"),
    (Arrange::AlignCenterV, "Center vertically"),
    (Arrange::AlignCenterH, "Center horizontally"),
    (Arrange::DistributeH, "Horizontally"),
    (Arrange::DistributeV, "Vertically"),
    (Arrange::SameHeight, "Height"),
    (Arrange::SameWidth, "Width"),
    (Arrange::SameSize, "Both"),
];

/// The thicknesses offered, in tenths of a point.
const WIDTHS: [u32; 8] = [5, 10, 15, 20, 30, 40, 60, 80];
const OPACITIES: [u32; 5] = [100, 80, 60, 40, 20];
const OPACITY: (&str, &str) = ("fluent-transparency-square", "fluent-transparency-square");

/// The rows that choose an opacity, `now` marked.
fn opacities(now: u32, does: impl Fn(u32) -> RibbonAction) -> Vec<super::items::Choice> {
    OPACITIES.iter().map(|opacity| act(does(*opacity), format!("{opacity}%")).chosen(now == *opacity)).collect()
}

pub(super) fn object_tab(row: &mut RibbonRow<'_>, object: &Object, actions: &mut Outbox<'_, RibbonAction>) {
    match object {
        Object::Picture(picture) => picture_tab(row, picture, actions),
        Object::Comment(comment) => comment_tab(row, comment, actions),
        Object::Field(field) => field_tab(row, field, actions),
    }
}

fn picture_tab(row: &mut RibbonRow<'_>, picture: &Picture, actions: &mut Outbox<'_, RibbonAction>) {
    use PictureChange as P;
    let does = |change, label, icons| Item::act(RibbonAction::Change(Change::Picture(change)), label, icons);
    let artwork = picture.grouped.then(|| tl!("This is a drawing of several parts, not one picture. Ungroup it first."));
    let uncropped = artwork.or((!picture.cropped).then(|| tl!("The picture isn't cropped.")));
    airy_group(row, "picture.content", tl!("Picture"), "fluent-image-24", |ui| {
        let content = [
            does(P::Replace, tl!("Replace"), ("fluent-image-arrow-forward", "fluent-image-arrow-forward-24"))
                .full(tl!("Replace image"))
                .about(tl!("Puts another picture in the same place."))
                .unless(artwork),
            does(P::Save, tl!("Save as"), ("fluent-save", "fluent-save-24"))
                .full(tl!("Save Image As…"))
                .about(tl!("Writes the picture to a file."))
                .unless(artwork),
        ];
        send(actions, large(ui, &content));
        if picture.grouped {
            send(
                actions,
                small(
                    ui,
                    &[does(P::Ungroup, tl!("Ungroup"), ("fluent-group-dismiss", "fluent-group-dismiss"))
                        .about(tl!("Makes each part a picture of its own."))],
                ),
            );
        }
    });
    if let Some(change) = frame_group(row, "picture.size", &picture.frame, picture.cropping.then(|| tl!("The picture is being cropped."))) {
        actions.send(RibbonAction::Change(Change::Picture(P::Frame(change))));
    }
    airy_group(row, "picture.crop", tl!("Crop"), "fluent-crop-24", |ui| {
        let crop = does(P::Crop, tl!("Crop"), ("fluent-crop", "fluent-crop-24"))
            .about(tl!("Drag the handles to the part to keep; Enter finishes."))
            .unless(artwork.or(picture.cropping.then(|| tl!("The picture is being cropped."))));
        send(actions, large(ui, &[crop]));
        let whole = does(P::RemoveCrop, tl!("Remove crop"), ("fluent-dismiss", "fluent-dismiss"))
            .about(tl!("Shows the whole picture again."))
            .unless(uncropped);
        send(actions, small(ui, &[whole]));
    });
    airy_group(row, "picture.turn", tl!("Rotate"), "fluent-arrow-rotate-clockwise-24", |ui| {
        let turns = [
            does(P::TurnLeft, tl!("Rotate left"), ("fluent-arrow-rotate-counterclockwise", "fluent-arrow-rotate-counterclockwise"))
                .about(tl!("Turns the picture a quarter turn to the left.")),
            does(P::TurnRight, tl!("Rotate right"), ("fluent-arrow-rotate-clockwise", "fluent-arrow-rotate-clockwise-24"))
                .about(tl!("Turns the picture a quarter turn to the right.")),
            does(P::FlipAcross, tl!("Flip horizontal"), ("fluent-flip-horizontal", "fluent-flip-horizontal")).about(tl!("Swaps left and right.")),
            does(P::FlipDown, tl!("Flip vertical"), ("fluent-flip-vertical", "fluent-flip-vertical")).about(tl!("Swaps top and bottom.")),
        ];
        send(actions, small(ui, &turns));
    });
    airy_group(row, "picture.arrange", tl!("Arrange"), "fluent-position-to-front-24", |ui| {
        let layers = [
            does(P::ToFront, tl!("Bring to front"), ("fluent-position-to-front", "fluent-position-to-front-24"))
                .about(tl!("Puts it over everything else.")),
            does(P::ToBack, tl!("Send to back"), ("fluent-position-to-back", "fluent-position-to-back")).about(tl!("Puts it under everything else.")),
            does(P::Forward, tl!("Bring forward"), ("fluent-position-forward", "fluent-position-forward"))
                .about(tl!("Puts it over the next thing above it.")),
            does(P::Backward, tl!("Send backward"), ("fluent-position-backward", "fluent-position-backward"))
                .about(tl!("Puts it under the next thing below it.")),
        ];
        send(actions, small(ui, &layers));
    });
    airy_group(row, "picture.more", tl!("More"), "fluent-link-24", |ui| {
        let more = [
            does(P::Link, tl!("Link"), ("fluent-link", "fluent-link-24"))
                .full(tl!("Add Link"))
                .about(tl!("Makes the picture a link to a page or a website.")),
            does(P::Redact, tl!("Redact"), ("own-redact", "own-redact")).full(tl!("Redact Image")).about(tl!("Marks the picture to be blacked out.")),
            Item::menu(opacities(picture.opacity, |v| RibbonAction::Change(Change::Picture(P::Opacity(v)))), tl!("Opacity"), OPACITY)
                .about(tl!("How much of the page shows through.")),
        ];
        send(actions, small(ui, &more));
    });
}

fn comment_tab(row: &mut RibbonRow<'_>, comment: &Comment, actions: &mut Outbox<'_, RibbonAction>) {
    use CommentChange as C;
    let does = |change, label, icons| Item::act(RibbonAction::Change(Change::Comment(change)), label, icons);
    let fixed = (!comment.look).then(|| tl!("A comment of this kind can't change its look, or the document doesn't allow it."));
    let locked = (!comment.allowed).then(|| tl!("The document doesn't allow changes to its comments."));
    let row_of = |change, label: String| act(RibbonAction::Change(Change::Comment(change)), label);
    if comment.look {
        let colors = craft::menu::RibbonGroup::new("comment.color", tl!("Colour"), craft::behavior::IconId::new("fluent-color-24").into());
        row.group(colors.first_to_shrink(), |ui| {
            use craft::ui::contract::{Pad, PadEdges, Props as _, ShowContainer as _, Sizing};
            ui.add_space(6.0);
            craft::ui::layout_components::Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).sizing(Sizing::FillHeight).show(ui, |ui, _| {
                let all: Vec<(usize, &'static str)> = SWATCHES.iter().enumerate().map(|(at, (name, _))| (at, tl!(name))).collect();
                if let Some(at) = gallery(ui, tl!("Colours"), &all, comment.color, swatch) {
                    actions.send(RibbonAction::Change(Change::Comment(C::Color(at))));
                }
            });
            ui.add_space(6.0);
        });
    }
    airy_group(row, "comment.look", tl!("Appearance"), "fluent-line-thickness-24", |ui| {
        let widths = WIDTHS.map(|width| {
            let label = crate::i18n::fmt(tl!("{n} pt"), &[("n", &(f64::from(width) / 10.0).to_string())]);
            row_of(C::Width(width), label).chosen(comment.width == Some(width))
        });
        let opacities = opacities(comment.opacity, |v| RibbonAction::Change(Change::Comment(C::Opacity(v))));
        let look = [
            does(C::OtherColor, tl!("Other colour…"), ("fluent-color", "fluent-color")).about(tl!("Chooses any colour.")).unless(fixed),
            Item::menu(widths.into(), tl!("Line thickness"), ("fluent-line-thickness", "fluent-line-thickness"))
                .about(tl!("How thick its lines are."))
                .unless(fixed.or(comment.width.is_none().then(|| tl!("A comment of this kind has no lines.")))),
            Item::menu(opacities, tl!("Opacity"), OPACITY).about(tl!("How much of the page shows through.")).unless(fixed),
            does(C::Default, tl!("Use as default"), ("fluent-pin", "fluent-pin"))
                .full(tl!("Make Current Properties Default"))
                .about(tl!("New comments of this kind look like this one."))
                .unless(fixed),
        ];
        send(actions, small(ui, &look));
    });
    if let Some(frame) = &comment.frame
        && let Some(change) = frame_group(row, "comment.size", frame, fixed)
    {
        actions.send(RibbonAction::Change(Change::Comment(C::Frame(change))));
    }
    airy_group(row, "comment.text", tl!("Comment"), "fluent-comment-text-24", |ui| {
        let text = [
            does(C::Text, tl!("Edit text"), ("fluent-comment-text", "fluent-comment-text-24"))
                .full(tl!("Edit text…"))
                .about(tl!("Changes what the comment says."))
                .unless(locked),
            does(C::Reply, tl!("Reply"), ("fluent-arrow-reply", "fluent-arrow-reply-24")).about(tl!("Answers the comment.")).unless(locked),
            does(C::Properties, tl!("Properties"), ("fluent-options", "fluent-options-24"))
                .full(tl!("Properties…"))
                .about(tl!("Shows its author, date and look."))
                .unless(locked),
            does(C::Delete, tl!("Delete"), ("fluent-delete", "fluent-delete-24"))
                .about(tl!("Takes the comment and the replies to it away."))
                .unless((!comment.deletable).then(|| tl!("This comment can't be deleted."))),
        ];
        send(actions, large(ui, &text));
    });
}

fn field_tab(row: &mut RibbonRow<'_>, field: &Field, actions: &mut Outbox<'_, RibbonAction>) {
    use FieldChange as F;
    let does = |change, label, icons| Item::act(RibbonAction::Change(Change::Field(change)), label, icons);
    let arrange = |from: usize, to: usize| {
        let rows = ARRANGEMENTS.iter().enumerate().take(to).skip(from);
        rows.map(|(at, (_, label))| act(RibbonAction::Change(Change::Field(F::Arrange(at))), tl!(label))).collect::<Vec<_>>()
    };
    let locked = (!field.allowed).then(|| tl!("The document doesn't allow changes to its form."));
    let alone = |least: usize| locked.or((field.others < least).then(|| tl!("Select several fields first: hold Shift and click them.")));
    let single = (field.others > 0 || !field.copyable).then(|| tl!("Only one text field or check box can be copied into a grid."));
    airy_group(row, "field.properties", tl!("Field"), "fluent-options-24", |ui| {
        let field = [
            does(F::Properties, tl!("Properties"), ("fluent-options", "fluent-options-24"))
                .full(tl!("Properties…"))
                .about(tl!("Sets its name, look and what it accepts.")),
            does(F::Duplicate, tl!("Duplicate"), ("fluent-copy", "fluent-copy-24"))
                .full(tl!("Duplicate…"))
                .about(tl!("Puts the field on other pages too."))
                .unless(locked),
            does(F::Copies, tl!("Copy into Grid"), ("fluent-table-simple", "fluent-table-simple-24"))
                .full(tl!("Copy into Grid…"))
                .about(tl!("Makes rows and columns of the field."))
                .unless(locked.or(single)),
            does(F::Delete, tl!("Delete"), ("fluent-delete", "fluent-delete-24")).about(tl!("Takes the field away.")).unless(locked),
        ];
        send(actions, large(ui, &field));
    });
    airy_group(row, "field.arrange", tl!("Arrange"), "fluent-align-left-24", |ui| {
        let several = [
            Item::menu(arrange(0, 6), tl!("Align"), ("fluent-align-left", "fluent-align-left-24"))
                .about(tl!("Lines the fields up with the one selected first."))
                .unless(alone(1)),
            Item::menu(arrange(6, 8), tl!("Distribute"), ("fluent-align-space-evenly-horizontal", "fluent-align-space-evenly-horizontal"))
                .about(tl!("Puts the same space between the fields."))
                .unless(alone(2)),
            Item::menu(arrange(8, 11), tl!("Same size"), ("fluent-square-multiple", "fluent-square-multiple"))
                .full(tl!("Set Fields to Same Size"))
                .about(tl!("Makes the fields as large as the one selected first."))
                .unless(alone(1)),
        ];
        send(actions, small(ui, &several));
    });
}

fn send(actions: &mut Outbox<'_, RibbonAction>, action: Option<RibbonAction>) {
    if let Some(action) = action {
        actions.send(action);
    }
}

/// A usual colour, as a filled box.
fn swatch(at: usize, cx: &ContentPainterCx<'_>, rect: Rect) {
    let Some((_, color)) = SWATCHES.get(at) else { return };
    let side = rect.height() * 0.62;
    let shape = PaintShape::Rect(Rect::from_center_size(rect.center(), vec2(side * 1.4, side)), egui::CornerRadius::same(3));
    cx.with_draw(|draw| {
        draw.data_fill(&shape, DataColor::new(color32(*color)));
        // Black on a dark card and white on a light one keep their edge.
        draw.stroke(&shape, StrokeWidth::Thin, cx.style_cx().color(cx.style_cx().tokens.color.line.control_edge));
    });
}

impl Change {
    pub(super) fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        match self {
            Change::Picture(change) => change.run(app, ctx),
            Change::Comment(change) => change.run(app, ctx),
            Change::Field(change) => change.run(app, ctx),
        }
    }
}

impl PictureChange {
    fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        let Some((at, id)) = app.active_ids() else { return };
        let Some(view) = app.views.get_mut(at) else { return };
        let Some((page, index)) = view.session.image_selection.as_ref().map(|selected| (selected.page, selected.index)) else { return };
        let Some(doc) = app.session.get(id) else { return };
        // Flipped as it is seen, however the page and the view are turned.
        let turned = (view.view.rotation + doc.info.pages.get(page).map_or(0, |page| page.rotation)) % 180 == 90;
        let change = match self {
            PictureChange::Replace => return app.replace_page_image_dialog(page, index),
            PictureChange::Save => return app.save_page_image(page, index),
            PictureChange::Link => return app.link_page_image(page, index),
            PictureChange::Redact => return app.redact_page_image(ctx, page, index),
            PictureChange::Crop => {
                let images = doc.page_images(page);
                if let (Some(image), Some(selected)) = (images.get(index), view.session.image_selection.as_mut()) {
                    selected.crop = Some(crate::edit_text_ui::CropMode::new(image.visible_rect.unwrap_or(image.rect)));
                }
                return;
            }
            PictureChange::Opacity(percent) => ImageEdit::Fade(f64::from(percent) / 100.0),
            PictureChange::Frame(FrameChange::Link(on)) => {
                app.free_proportions = !on;
                return;
            }
            PictureChange::Frame(change) => {
                let images = doc.page_images(page);
                let (Some(image), Some(info)) = (images.get(index), doc.info.pages.get(page)) else { return };
                match Frame::of_picture(image, info, app.units, !app.free_proportions).change_picture(change, image, info) {
                    Some(edit) => edit,
                    None => return,
                }
            }
            PictureChange::RemoveCrop => ImageEdit::RemoveCrop,
            PictureChange::TurnLeft => ImageEdit::Rotate(3),
            PictureChange::TurnRight => ImageEdit::Rotate(1),
            PictureChange::FlipAcross => ImageEdit::Flip { horizontal: !turned },
            PictureChange::FlipDown => ImageEdit::Flip { horizontal: turned },
            PictureChange::ToFront => ImageEdit::Arrange(ArrangeOrder::BringToFront),
            PictureChange::ToBack => ImageEdit::Arrange(ArrangeOrder::SendToBack),
            PictureChange::Forward => ImageEdit::Arrange(ArrangeOrder::BringForward),
            PictureChange::Backward => ImageEdit::Arrange(ArrangeOrder::SendBackward),
            PictureChange::Ungroup => {
                view.session.image_selection = None;
                ImageEdit::Ungroup
            }
        };
        app.apply_edit(ctx, Edit::EditPageImage { page, index, change });
    }
}

impl CommentChange {
    fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        let Some((at, id)) = app.active_ids() else { return };
        let Some((page, index)) = app.views.get(at).and_then(|view| view.session.comments.primary()) else { return };
        match self {
            CommentChange::Color(at) => {
                if let Some((_, color)) = SWATCHES.get(at) {
                    app.colour_selected_comments(ctx, *color);
                }
            }
            CommentChange::OtherColor => {
                let now = app.session.get(id).and_then(|doc| doc.comment_props(page, index)).and_then(|props| props.color).unwrap_or_default();
                let [r, g, b] = now.map(|v| v as f32);
                let request = ColorRequest::new("ribbon.comment.colour", Srgba::rgb(r, g, b)).title(tl!("Colour"));
                app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app: &mut HaloPdfApp, ctx: &egui::Context, color| {
                    app.colour_selected_comments(ctx, crate::comments::to_rgb(color));
                });
            }
            CommentChange::Width(tenths) => restyle(app, ctx, None, Some(f64::from(tenths) / 10.0)),
            CommentChange::Opacity(percent) => restyle(app, ctx, Some(f64::from(percent) / 100.0), None),
            CommentChange::Frame(FrameChange::Link(on)) => app.free_proportions = !on,
            CommentChange::Frame(change) => {
                let Some((doc, shape)) = app.session.get(id).and_then(|doc| Some((doc, doc.stamp_shape(page, index)?))) else { return };
                let Some(info) = doc.info.pages.get(page) else { return };
                let frame = Frame::of_stamp(shape, info, app.units, !app.free_proportions);
                if let Some(edit) = frame.change_stamp(change, (page, index), info) {
                    app.apply_edit(ctx, edit);
                }
            }
            CommentChange::Text => {
                let Some(doc) = app.session.get(id) else { return };
                let Some(comment) = doc.info.annotations.iter().find(|a| (a.page, a.index) == (page, index)) else { return };
                let (at_comment, text) = (crate::comments::edit_anchor(&doc.info, comment), comment.contents.clone().unwrap_or_default());
                if let Some(view) = app.views.get_mut(at) {
                    let kind = ComposerKind::Edit(index);
                    view.session.comments.composer = Some(Composer { page, at: at_comment, kind, text, focus: true });
                }
            }
            CommentChange::Reply => {
                if let Some(view) = app.views.get_mut(at) {
                    view.session.comments.reveal = true;
                }
                app.run_command(ctx, "comment.list");
            }
            CommentChange::Properties => app.open_comment_props(ctx, page, index),
            CommentChange::Default => app.make_comment_default(page, index),
            CommentChange::Delete => {
                let Some(doc) = app.session.get(id) else { return };
                let edit = app.views.get_mut(at).and_then(|view| crate::comments::delete_selected(&mut view.session.comments, &doc.info));
                if let Some(edit) = edit {
                    app.apply_edit(ctx, edit);
                }
            }
        }
    }
}

/// Gives the selected comments whose look can change another opacity or thickness, as one step.
fn restyle(app: &mut HaloPdfApp, ctx: &egui::Context, opacity: Option<f64>, width: Option<f64>) {
    let Some((at, id)) = app.active_ids() else { return };
    let (Some(view), Some(doc)) = (app.views.get(at), app.session.get(id)) else { return };
    let can = |page, index| {
        doc.comment_props(page, index).is_some_and(|props| props.restylable && !props.locked && (width.is_none() || props.width.is_some()))
    };
    let selected = view.session.comments.selection().into_iter().filter(|&(page, index)| can(page, index));
    let mut edits: Vec<Edit> =
        selected.map(|(page, index)| Edit::StyleAnnotation { page, index, color: None, opacity, width, endings: None }).collect();
    let edit = match edits.len() {
        0 => return,
        1 => edits.remove(0),
        _ => Edit::Batch { label: "Change comment properties".into(), edits },
    };
    app.apply_edit(ctx, edit);
}

impl FieldChange {
    fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        let Some((at, id)) = app.active_ids() else { return };
        let Some(view) = app.views.get_mut(at) else { return };
        let Some((name, widget)) = view.session.prepare.selected.clone() else { return };
        let Some((form, generation)) = app.session.get(id).map(|doc| (doc.form.clone(), doc.edit_generation())) else { return };
        let edit = match self {
            FieldChange::Properties => return crate::prepare::dialog::open(app, &name, widget, crate::prepare::FieldTab::General),
            FieldChange::Duplicate => return crate::dialogs::duplicate_field::open(app, ctx, name),
            FieldChange::Copies => {
                if crate::field_table_ui::open_copies(app, id, name, widget, &form, generation) {
                    app.left = crate::LeftPanel::Tool("form");
                    app.reveal_tools();
                }
                return;
            }
            FieldChange::Arrange(how) => {
                let others = view.session.prepare.also.clone();
                ARRANGEMENTS.get(how).and_then(|(how, _)| crate::prepare::arrange(&form, &(name, widget), &others, *how))
            }
            FieldChange::Delete => crate::prepare::delete_selected(&mut view.session),
        };
        if let Some(edit) = edit {
            app.apply_edit(ctx, edit);
        }
    }
}
