use halopdf_behavior::{IconId, Selection};
use halopdf_ui::buttons::IconButton;
use halopdf_ui::choice::Segmented;
use halopdf_ui::contract::{
    Bind, Entry, Gap, Outcome as _, Pad, Props as _, Scroll, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing, Trigger, clicked,
};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::layout_components::{Row, Stack};
use halopdf_ui::list::{ListRow, ThumbAspect};
use halopdf_ui::menu::Menu;
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::env::Label;
use halopdf_ui::sections::{HeaderAction, Panel, Section};
use halopdf_ui::tile_grid::{CaptionPlace, Tile, TileGrid, TileGroup};

use super::tools::item_row;
use super::{HaloPdfApp, ToolGroup, ToolItem, catalog};

/// The page operations Edit shows as a row of icon buttons, as Acrobat's Edit panel does.
const EDIT_PAGE_BUTTONS: [&str; 4] = ["page.rotate", "page.insert", "page.delete", "page.extract"];

/// Add content items shown before More.
const EDIT_CONTENT_SHOWN: usize = 5;

/// Other options: the tools Acrobat's Edit panel links to.
const EDIT_OTHER_TOOLS: [&str; 3] = ["combine", "redact", "form"];

/// Edit a PDF, laid out as Acrobat's Edit panel under the dock's header (its title, Back and Close): Spacing and scale
/// while text is being edited or added; Modify page as a row of icon buttons and Organize pages;
/// Add content with the rarer items under More; and Other options, the neighbouring tools.
/// Edit text & images itself is on the floating toolbar, and on from the moment Edit opens.
/// Every item comes from the catalogue, so its label, icon and availability have one source.
pub(super) fn edit_panel(app: &mut HaloPdfApp, ui: &mut egui::Ui, g: &'static ToolGroup) {
    let items = || g.sections.iter().flat_map(|s| s.items.iter());
    let item = |command: &str| items().find(|i| i.command == command);
    let mut run = None;
    let mut tool = None;
    // The pane pads its body: a panel in it that padded again would set its sections in from the pane's title.
    Panel::new(tl!(g.label).to_string()).pad(Pad::None).show(ui, |ui, _| {
        // Several objects selected: how many, and how to move them. Acrobat's panel has no idle hint.
        let count =
            app.active_ids().filter(|_| app.quick_tool == crate::QuickTool::EditText).map_or(0, |(i, _)| app.views[i].session.objects.count());
        if count > 0 {
            Text::new(crate::i18n::trn(crate::i18n::current(), count as u64, "{n} object selected", "{n} objects selected")).show(ui);
            Text::new(tl!("Drag the selection to move it. Esc clears the selection.").to_string()).show(ui);
        }
        // Its spacing at the top while text is selected or being added; the rest of its format is in the ribbon.
        let formatting = format_section(app, ui);

        // The first section under the header needs no rule above it: the header already ends there.
        let modify = Section::fixed(tl!("Modify page").to_string());
        let modify = if formatting { modify } else { modify.quiet_header() };
        modify.show(ui, |ui, _| {
            Row::new().show(ui, |ui, _| {
                for i in EDIT_PAGE_BUTTONS.iter().filter_map(|c| item(c)) {
                    // Enabled as the command itself is: a document that forbids page assembly refuses these.
                    IconButton::command(IconSpec::svg(IconId::new(i.icon)), i.command).label(crate::commands::control_label(i.command)).show(ui);
                }
            });
            // Organize pages is a workspace of its own: its panel replaces this one, with the grid.
            if let Some(i) = item("page.organize")
                && clicked(&item_row(app, i, false).show(ui).response)
            {
                // With no document there is no grid to open: the command asks for a file first.
                if app.active.is_some() {
                    tool = Some("organize");
                } else {
                    run = Some("page.organize");
                }
            }
        });

        Section::fixed(tl!("Add content").to_string()).show(ui, |ui, _| {
            let content: Vec<_> = g
                .sections
                .iter()
                .filter(|s| s.title == "Add content")
                .flat_map(|s| s.items.iter())
                .filter(|i| i.command != "edit.edit_text")
                .collect();
            let shown = if app.edit_more { content.len() } else { EDIT_CONTENT_SHOWN.min(content.len()) };
            Stack::new().gap(Gap::None).show(ui, |ui, _| {
                for i in content.iter().take(shown) {
                    let resp = item_row(app, i, !i.actions.is_empty()).show(ui).response;
                    // Header and footer, Watermark and Background open their Add / Update / Remove menu.
                    if i.actions.is_empty() {
                        if clicked(&resp) {
                            run = Some(i.command);
                        }
                    } else if let Some(cmd) = actions_menu(app, ui, &resp, i) {
                        run = Some(cmd);
                    }
                }
            });
            if content.len() > EDIT_CONTENT_SHOWN {
                let label = if app.edit_more { tl!("Less") } else { tl!("More") };
                if clicked(halopdf_ui::buttons::Link::new(label.to_string()).show(ui).response()) {
                    app.edit_more = !app.edit_more;
                }
            }
        });

        Section::fixed(tl!("Other options").to_string()).show(ui, |ui, _| {
            Stack::new().gap(Gap::None).show(ui, |ui, _| {
                for other in EDIT_OTHER_TOOLS.iter().filter_map(|id| catalog::group(id)) {
                    if clicked(&link_row(other).show(ui).response) {
                        tool = Some(other.id);
                    }
                }
            });
        });
    });
    if let Some(id) = tool {
        app.select_tool(ui.ctx(), id);
    }
    if let Some(cmd) = run {
        app.run_command(&ui.ctx().clone(), cmd);
    }
}

/// A tool entry with further commands (Add / Update / Remove): pressing the row `opener` opens a
/// menu (a click or the activation key), and each command is enabled by its own needs. Returns the command chosen.
pub(super) fn actions_menu(app: &HaloPdfApp, ui: &mut egui::Ui, opener: &egui::Response, item: &ToolItem) -> Option<&'static str> {
    let entries: Vec<Entry<usize>> = item
        .actions
        .iter()
        .enumerate()
        .filter_map(|(n, id)| {
            let spec = halopdf_engine::commands::command(id)?;
            // Add stays usable with no document open: it asks for a file first.
            let enabled = (n == 0 && app.active.is_none()) || app.command_enabled(spec);
            Some(Entry::new(n, Label::from(crate::i18n::menu_label(spec.id, spec.label))).enabled(enabled))
        })
        .collect();
    let picked = Menu::new(tl!(item.label).to_string()).opened_by(opener, Trigger::Click).pick(ui, &entries).picked?;
    item.actions.get(picked).and_then(|id| halopdf_engine::commands::command(id)).map(|spec| spec.id)
}

/// A row that opens another tool.
fn link_row(group: &ToolGroup) -> ListRow<'static> {
    ListRow::new(tl!(group.label)).icon(IconSpec::svg(IconId::new(group.icon))).sizing(Sizing::FillWidth)
}

/// Every stamp is a wide strip, as production draws them: six parts wide to one high.
const STRIP_ASPECT: f32 = 6.0;

/// The stamps a [`TileGrid`] lists: one tile per kind, in the order of their groups.
struct Stamps(usize);

impl halopdf_behavior::DisplayOrder<usize> for Stamps {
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

impl halopdf_behavior::ItemSource<usize> for Stamps {
    fn size_hint(&self, _at: usize) -> halopdf_behavior::SizeHint {
        halopdf_behavior::SizeHint::Aspect(STRIP_ASPECT)
    }
}

/// Add a stamp: Dynamic, Sign Here and Standard Business stamps; click one, then click on the
/// page to place it.
pub(super) fn stamp_palette(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    use halopdf_engine::{StampGroup, StampKind, StampWords};
    // A strip's height that makes it as wide as the panel: every strip then has one size, the last of a group included.
    // A tile keeps 20 points of its width around its picture, and the panel's scroll bar 5.
    let card = halopdf_ui::runtime::env::Env::of(ui).tokens.size.thumb.card;
    let zoom = f64::from((ui.available_width() - 25.0).max(60.0) / STRIP_ASPECT / card);
    // The dock's group header already names the tool and closes it; a second title here showed "Add a stamp" twice.
    let shown = Panel::new(tl!("Add a stamp").to_string()).pad(Pad::None).show(ui, |ui, _| {
        Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
            Text::new(tl!("Choose a stamp, then click on the page to place it.").to_string()).shade(Shade::Muted).show(ui);
            // The stamps are in the language of the interface where they have it; the others stay a click away.
            let words = app.stamp_words();
            if words == StampWords::Chinese || app.english_stamps == Some(true) {
                let entries = [Entry::new(StampWords::Chinese, tl!("Chinese")), Entry::new(StampWords::English, tl!("English"))];
                let picked = Segmented::new(tl!("Language of the stamps"), Bind::given(words), &entries).show(ui).events.landed().copied();
                if let Some(picked) = picked {
                    app.english_stamps = Some(picked == StampWords::English);
                }
            }
            let words = app.stamp_words();
            let titles = [
                (StampGroup::Dynamic, tl!("Dynamic")),
                (StampGroup::SignHere, tl!("Sign Here")),
                (StampGroup::StandardBusiness, tl!("Standard Business")),
            ];
            // The kinds in group order, and the headers' keys after every tile's.
            let mut kinds: Vec<(StampGroup, StampKind)> = Vec::new();
            let mut groups = Vec::new();
            for (n, (group, title)) in titles.iter().enumerate() {
                let start = kinds.len();
                kinds.extend(StampKind::ALL.into_iter().filter(|k| k.group() == *group).map(|k| (*group, k)));
                groups.push(TileGroup::new(1_000_000 + n, start, kinds.len() - start, title.to_uppercase()));
            }
            let mut selection = match app.quick_tool {
                crate::QuickTool::Stamp(current) => kinds.iter().position(|(_, kind)| *kind == current).map(Selection::single).unwrap_or_default(),
                _ => Selection::default(),
            };
            let before = selection.clone();
            let _ = TileGrid::<usize>::new(tl!("Stamps").to_string())
                .natural_height(true)
                .justified()
                .zoom(halopdf_ui::tile_grid::GridZoom::Fixed(zoom))
                .caption(CaptionPlace::None)
                .select(SelectMode::Single)
                .selection(Bind::bound(&mut selection))
                .groups(&groups)
                .show_items(ui, &Stamps(kinds.len()), &mut |key, _| {
                    let Some((group, kind)) = kinds.get(*key).copied() else { return Tile::new(String::new()) };
                    let [r, g, b] = kind.color().map(|v| (v * 255.0) as u8);
                    let color = egui::Color32::from_rgb(r, g, b);
                    let by = if words == StampWords::Chinese { tl!("Name, date and time") } else { "By name at time, date" };
                    let (label, by) = (kind.text(words).to_string(), by.to_string());
                    Tile::new(label.clone()).thumb(ThumbAspect::new(6, 1), move |cx, rect| paint_chip(cx, rect, group, &label, &by, color))
                });
            if selection != before
                && let Some(&at) = selection.items.first()
                && let Some((_, kind)) = kinds.get(at)
            {
                app.quick_tool = crate::QuickTool::Stamp(*kind);
            }
            crate::stamps_ui::palette_section(app, ui);
        });
    });
    if shown.output.closed.is_some() || shown.output.action == Some(HeaderAction::Close) {
        app.set_left_open(false);
    }
}

/// A stamp's chip: its colour as a tinted frame (Sign Here as a pentagon pointing left, with the label
/// in white), the label, and the Dynamic stamps' second line.
fn paint_chip(
    cx: &halopdf_ui::primitives::ContentPainterCx<'_>,
    chip: egui::Rect,
    group: halopdf_engine::StampGroup,
    label: &str,
    by: &str,
    col: egui::Color32,
) {
    use egui::vec2;
    use halopdf_engine::StampGroup;
    use halopdf_ui::primitives::{PaintShape, StrokeWidth};
    use halopdf_ui::style::DataColor;
    // Sizes follow the chip's height, so the chip scales with its tile.
    let height = chip.height();
    let line = cx.stroke_width(StrokeWidth::Thin);
    let chip = chip.shrink2(vec2(0.0, line));
    if group == StampGroup::SignHere {
        let tip = height * 0.45;
        let pts =
            vec![chip.left_center(), chip.left_top() + vec2(tip, 0.0), chip.right_top(), chip.right_bottom(), chip.left_bottom() + vec2(tip, 0.0)];
        cx.with_draw(|draw| draw.data_fill(&PaintShape::Polygon(pts), DataColor::new(col)));
        centred_text(cx, chip.center() + vec2(tip / 2.0, 0.0), label, height * 0.28, egui::Color32::WHITE);
    } else {
        let shape = PaintShape::Rect(chip, egui::CornerRadius::same((height * 0.12).round().clamp(0.0, 255.0) as u8));
        cx.with_draw(|draw| {
            // The light tint the stamp has in the file, in a dark window too.
            draw.data_fill(&shape, DataColor::new(egui::Color32::WHITE.lerp_to_gamma(col, 0.12)));
            draw.stroke(&shape, StrokeWidth::Thin, DataColor::new(col));
        });
        let y = if group == StampGroup::Dynamic { chip.center().y - height * 0.15 } else { chip.center().y };
        centred_text(cx, egui::pos2(chip.center().x, y), label, height * 0.28, col);
        if group == StampGroup::Dynamic {
            centred_text(cx, egui::pos2(chip.center().x, chip.bottom() - height * 0.25), by, height * 0.19, col);
        }
    }
}

/// `text` in the proportional face, centred on `at`, in a colour from the stamp's data.
fn centred_text(cx: &halopdf_ui::primitives::ContentPainterCx<'_>, at: egui::Pos2, text: &str, size: f32, color: egui::Color32) {
    use halopdf_ui::fonts::FontRef;
    use halopdf_ui::primitives::{DocRun, DocText};
    use halopdf_ui::style::DataColor;
    let runs = [DocRun::new(text, FontRef::proportional(), size, DataColor::new(color))];
    let layout = cx.layout(&DocText::new(&runs));
    let pos = at - layout.galley.size() / 2.0;
    cx.with_draw(|draw| draw.galley(pos, &layout));
}

/// Edit a PDF ▸ Spacing and scale: for the text being edited, the selected added text (one undoable change), or the style
/// new text gets. Whether it showed anything.
fn format_section(app: &mut HaloPdfApp, ui: &mut egui::Ui) -> bool {
    use crate::format_text_ui::{Current, Target, current, pane};
    if let Some(Current { target, format, .. }) = current(app) {
        let adding = app.quick_tool == crate::QuickTool::AddText;
        let new_text = match &target {
            Target::Draft(draft) => adding && draft.index.is_none(),
            target => matches!(target, Target::Armed(_)),
        };
        if new_text {
            crate::content_ui::hint(ui);
        }
        pane::section(app, ui, &target, &format);
        return true;
    }
    let image = app.active_ids().and_then(|(i, id)| {
        let (page, index) = app.views.get(i)?.session.content.selected?;
        let doc = app.session.get(id)?;
        match &doc.added().iter().filter(|a| a.page == page).nth(index)?.content {
            halopdf_engine::AddedContent::Image(img) => Some((page, index, img.clone())),
            _ => None,
        }
    });
    let Some((page, index, img)) = image else { return false };
    match crate::content_ui::image_panel(ui, &img) {
        Some(crate::content_ui::ImageAction::Update(content)) => {
            app.apply_edit(ui.ctx(), halopdf_engine::Edit::UpdateContent { page, index, content });
        }
        Some(crate::content_ui::ImageAction::Replace) => app.replace_image_dialog(page, index),
        None => {}
    }
    true
}

impl HaloPdfApp {
    /// Format text changed while added text is being typed in view `index`: the box takes the new
    /// style at once and stays open. Text already on the page is updated with what has been typed,
    /// as one undoable change; new text waits until it is finished. Text typed after this styling
    /// starts from it too.
    pub(crate) fn restyle_draft(&mut self, ctx: &egui::Context, index: usize, mut style: halopdf_engine::AddedText) {
        // A gray or CMYK ink the colour no longer shows goes now (#6440): kept, the draft would
        // differ from the item the page reads back without it, and a later pick of the ink's
        // look would bring it back.
        style.drop_stale_ink();
        let Some(view) = self.views.get_mut(index) else { return };
        let Some(d) = view.session.content.draft.as_mut() else { return };
        let committed = d.style.clone();
        // `text` and `rect` stay what the page has; the rest is the new style.
        d.style = halopdf_engine::AddedText { text: committed.text.clone(), rect: committed.rect, ..style };
        d.focus = true;
        self.text_font_page = d.style.font_resource.as_ref().map(|_| (view.id, d.page));
        self.text_style = halopdf_engine::AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..d.style.clone() };
        let (page, item, raw_text, rect, next_style) = (d.page, d.index, d.text.clone(), d.rect, d.style.clone());
        // Text the selected font can't draw stays in the box, unwritten, until it is corrected (#125).
        let blocked = view.session.content.blocked().is_some();
        let text = raw_text.trim_end().to_string();
        let Some(item) = item.filter(|_| !text.trim().is_empty() && !blocked) else { return };
        let aligns = halopdf_engine::paragraph_align::remap(&raw_text, &text, &next_style.aligns);
        let updated = halopdf_engine::AddedText { text, rect, aligns, ..next_style };
        if updated == committed {
            return;
        }
        if self
            .apply_edit(ctx, halopdf_engine::Edit::UpdateContent { page, index: item, content: halopdf_engine::AddedContent::Text(updated.clone()) })
            && let Some(d) = self.views.get_mut(index).and_then(|v| v.session.content.draft.as_mut())
        {
            // What the page has now. The aligns stay those of the text in the box.
            d.style = halopdf_engine::AddedText { aligns: std::mem::take(&mut d.style.aligns), ..updated };
            // The page has the box's text: its typing history restarts from it, even when the
            // restyle left the text as it was, so a Redo can't put undone typing back.
            let now = crate::edit_text_ui::Typed::of(d.text.clone(), d.selection, d.style.aligns.clone());
            d.history.restart(now);
        }
    }

    /// Gives the open paragraph what was picked for it. At a caret what is for letters is for the ones typed next, as in Word,
    /// and only what is for the paragraph goes on the page.
    pub(crate) fn format_open_text(&mut self, ctx: &egui::Context, index: usize, mut ed: crate::edit_text_ui::LineEditor) {
        if ed.at_caret() {
            ed.type_next();
            if !ed.changes_paragraph() {
                ed.focus = true;
                self.views[index].session.line_editor = Some(ed);
                return;
            }
            let mut own = self.with_letters_down(ctx, index, ed.clone());
            own.take_paragraph_picks(&ed);
            ed = own;
        }
        self.apply_line_format(ctx, index, ed);
    }

    /// The open paragraph `ed` once the letters typed in a look of their own are on the page with it: a change of its own.
    /// Without any it is as it was.
    pub(crate) fn with_letters_down(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        ed: crate::edit_text_ui::LineEditor,
    ) -> crate::edit_text_ui::LineEditor {
        if !ed.has_dressed_letters() {
            return ed;
        }
        self.apply_line_format(ctx, index, ed.as_was_typed());
        self.views[index].session.line_editor.clone().unwrap_or(ed)
    }

    /// Apply the open paragraph's formatting as one change; the paragraph stays open.
    pub(crate) fn apply_line_format(&mut self, ctx: &egui::Context, index: usize, ed: crate::edit_text_ui::LineEditor) {
        let edit = ed.format_edit();
        self.change_open_text(ctx, index, ed, edit);
    }

    /// Makes the edits of `paragraphs`, each of which has text selected on the page, all in one step. The selection stays, so
    /// that the next change is for the same letters. Whether they were made.
    pub(crate) fn format_several(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        paragraphs: Vec<(crate::edit_text_ui::LineEditor, halopdf_engine::Edit)>,
    ) -> bool {
        use crate::format_text_ui::chosen;
        let id = self.views[index].id;
        let Some(doc) = self.session.get(id).filter(|_| !paragraphs.is_empty()) else { return false };
        let made = paragraphs.clone();
        let (paragraphs, edits): (Vec<_>, Vec<_>) = paragraphs.into_iter().unzip();
        let planned = doc.plan_several(edits);
        let ahead: Vec<usize> = paragraphs.iter().map(|ed| ed.letters_ahead(&doc.text_blocks(ed.page))).collect();
        let session = &self.views[index].session;
        let unchanged = chosen::unchanged(session, doc, &paragraphs);
        let kept = chosen::keep(session).or_else(|| session.kept.clone().map(chosen::Kept::anew));
        let (edit, layouts) = match planned {
            Ok(edit) => edit,
            Err(e) => {
                let label = halopdf_engine::Edit::Batch { label: halopdf_engine::FORMAT_SEVERAL.into(), edits: Vec::new() }.label();
                self.refuse_edit(&label, &e);
                return false;
            }
        };
        if !self.apply_edit(ctx, edit) {
            return false;
        }
        self.show_formatted(index, paragraphs.into_iter().zip(ahead).collect(), unchanged.clone(), kept, Some(&layouts));
        let generation = self.session.get(id).map_or(0, halopdf_engine::Document::edit_generation);
        self.views[index].session.format_step = Some(crate::format_text_ui::room::FormatStep::new(generation, made).beside(unchanged));
        true
    }

    /// Shows the page's selection, `kept` from before, with `paragraphs` as a change of their format left them, and those selected
    /// with them that it left `unchanged`, each with how many letters came before it. `layouts` say how much longer they got; without them there was room made.
    pub(crate) fn show_formatted(
        &mut self,
        index: usize,
        paragraphs: Vec<(crate::edit_text_ui::LineEditor, usize)>,
        unchanged: Vec<(crate::edit_text_ui::LineEditor, usize)>,
        kept: Option<crate::format_text_ui::chosen::Kept>,
        layouts: Option<&[halopdf_engine::TextEditLayout]>,
    ) {
        use crate::format_text_ui::chosen;
        let Some(doc) = self.session.get(self.views[index].id) else { return };
        let page = paragraphs.first().map_or(0, |(ed, _)| ed.page);
        let (blocks, lines) = (doc.text_blocks(page), std::sync::Arc::new(doc.text_lines(page)));
        let mut now = Vec::with_capacity(paragraphs.len() + unchanged.len());
        for (n, (mut ed, ahead)) in paragraphs.into_iter().enumerate() {
            ed.applied();
            if ed.take_up(doc, (&blocks, std::sync::Arc::clone(&lines)), ahead) {
                match layouts.map(|layouts| layouts.get(n)) {
                    Some(Some(layout)) => ed.grew(layout),
                    Some(None) => {}
                    None => ed.has_room(),
                }
                now.push(ed);
            }
        }
        for (mut ed, ahead) in unchanged {
            if ed.take_up(doc, (&blocks, std::sync::Arc::clone(&lines)), ahead) {
                now.push(ed);
            }
        }
        now.sort_by_key(|ed| ed.block);
        let forms = doc.paragraph_forms(page, &now.iter().map(|ed| ed.block).collect::<Vec<_>>());
        now.iter_mut().zip(forms).for_each(|(ed, form)| ed.set_as(form));
        let session = &mut self.views[index].session;
        if session.text.selection.is_none() && kept.is_some() {
            (session.kept, session.chosen) = (kept, Some(chosen::Choice::after(doc.edit_generation(), now)));
        }
    }

    /// Applies `edit`, which changes how the open paragraph `ed` looks; the paragraph stays open with the same letters
    /// selected. Whether it was applied.
    pub(crate) fn change_open_text(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        mut ed: crate::edit_text_ui::LineEditor,
        edit: halopdf_engine::Edit,
    ) -> bool {
        let id = self.views[index].id;
        let ahead = self.session.get(id).map_or(0, |doc| ed.letters_ahead(&doc.text_blocks(ed.page)));
        // Text selected on the page isn't open yet: the first change opens it, unless it is refused.
        let open = self.views[index].session.line_editor.is_some();
        let (made, was) = ((ed.clone(), edit.clone()), (ed.page, ed.block, self.session.get(id).map(halopdf_engine::Document::edit_generation)));
        let applied = self.apply_edit(ctx, edit);
        if !open && !applied {
            return false;
        }
        if applied {
            ed.applied();
            if let Some(doc) = self.session.get(id)
                && ed.take_up(doc, (&doc.text_blocks(ed.page), std::sync::Arc::new(doc.text_lines(ed.page))), ahead)
            {
                ed.set_as(doc.paragraph_form(ed.page, ed.block).unwrap_or_default());
                // A format it had already is no edit.
                if was.2 != Some(doc.edit_generation()) && !ed.over_scan() {
                    if let Some(layout) = doc.changed_layout(was.0, was.1) {
                        ed.grew(&layout);
                    }
                    let step = crate::format_text_ui::room::FormatStep::new(doc.edit_generation(), vec![made]);
                    self.views[index].session.format_step = Some(step);
                }
                // The page has the paragraph's text: its typing history restarts from it.
                let now = crate::edit_text_ui::Typed::of(ed.text.clone(), ed.selection, ed.look.aligns.clone());
                ed.history.restart(now);
            }
        }
        self.open_as(index, ed);
        applied
    }

    /// Shows the paragraph `ed`, which `ahead` letters of its page came before, open as the page has it after the change of its
    /// format was made with room below.
    pub(crate) fn show_open_text(&mut self, index: usize, mut ed: crate::edit_text_ui::LineEditor, ahead: usize) {
        let Some(doc) = self.session.get(self.views[index].id) else { return };
        ed.applied();
        if ed.take_up(doc, (&doc.text_blocks(ed.page), std::sync::Arc::new(doc.text_lines(ed.page))), ahead) {
            ed.set_as(doc.paragraph_form(ed.page, ed.block).unwrap_or_default());
        }
        ed.has_room();
        self.open_as(index, ed);
    }

    /// Shows `ed` as the open paragraph, with Edit text in hand.
    fn open_as(&mut self, index: usize, ed: crate::edit_text_ui::LineEditor) {
        if self.quick_tool != crate::QuickTool::EditText {
            self.quick_tool = crate::QuickTool::EditText;
            self.left = crate::LeftPanel::Tool("edit");
            self.views[index].clear_selection();
        }
        self.views[index].session.line_editor = Some(ed);
    }
}
