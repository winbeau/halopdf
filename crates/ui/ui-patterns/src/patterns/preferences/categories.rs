//! [`PreferencesLayout::Categories`](super::PreferencesLayout::Categories): the pages as icons under their headings, one
//! page at a time, and what a search found.

use super::PreferencesLayout;
use super::model::PreferencesModel;
use super::page::{BodyOut, ShownPage, shown_page};
use super::rows::show_row;
use super::search::{self, Listed};
use super::window::PreferencesState;
use super::words::PreferencesWords;
use crate::buttons::{Arrangement, Button, ControlPlace};
use crate::contract::{
    ActivateOn, Bind, BodyCx, CollectionEvent, Gap, Pad, Props as _, Scroll, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
    clicked,
};
use crate::display::{Shade, TargetMark, Text};
use crate::form::FieldGroup;
use crate::layout::RowAlign;
use crate::layout_components::{Grid, Row, Stack};
use crate::list::{List, ListRow};
use crate::notices::{Notice, NoticeLayout};
use crate::primitives::IconSpec;
use crate::runtime::env::{Env, Label, Units, with_env};
use crate::style::{SurfaceKind, TypeRole};
use crate::text::TextField;
use egui::Ui;
use halopdf_behavior::{ColumnWidth, DisplayOrder, IconId, ItemSource, Selection};
use halopdf_i18n::matcher::Matcher;
use halopdf_theme::Variant;
use halopdf_theme::variant::Tone;

/// The categories stand six to a line, whatever their names.
const CATEGORIES: &[ColumnWidth] = &[ColumnWidth::fill(1.0); 6];

/// The width of the search field, in characters: it leaves the rest of its line to the page's name.
const SEARCH_CHARS: u16 = 22;

/// A page among the categories.
struct Category {
    id: String,
    title: Label,
    icon: Option<IconId>,
    section: Option<Label>,
    elsewhere: bool,
}

/// A setting the search found, or a page whose name it found (`row` is empty).
struct Hit {
    page: String,
    row: String,
    title: Label,
    /// The page's name, for a setting.
    place: Label,
    icon: Option<IconId>,
    elsewhere: bool,
}

/// What the view shows this pass, copied from the host's model so that the host can be borrowed again.
enum View {
    Categories(Vec<Category>),
    Found(Vec<Hit>),
    Page(ShownPage),
}

fn view_of<H: PreferencesModel + ?Sized>(host: &H, matcher: &Matcher, selected: &str) -> View {
    let pages = host.pages();
    if !matcher.is_empty() {
        let mut hits = Vec::new();
        for listed in search::list_pages(&pages, matcher) {
            let page = &pages[listed.index];
            let title = Label::from(page.title.to_owned());
            let hit = |row: &str, title: Label, place: Label| Hit {
                page: page.id.to_owned(),
                row: row.to_owned(),
                title,
                place,
                icon: page.icon.clone(),
                elsewhere: page.elsewhere,
            };
            if listed.all_rows {
                hits.push(hit("", title.clone(), Label::default()));
            }
            let rows = page.groups.iter().flat_map(|group| &group.rows).filter(|row| row.visible && search::row_matches(matcher, row));
            hits.extend(rows.map(|row| hit(row.key, Label::from(row.label.to_owned()), title.clone())));
        }
        return View::Found(hits);
    }
    if let Some((index, page)) = pages.iter().enumerate().find(|(_, page)| page.id == selected && !page.elsewhere) {
        return View::Page(shown_page(matcher, &Listed { index, dimmed: false, all_rows: true }, page));
    }
    let category = |page: &super::PageSpec<'_>| Category {
        id: page.id.to_owned(),
        title: Label::from(page.title.to_owned()),
        icon: page.icon.clone(),
        section: page.section.map(|section| Label::from(section.to_owned())),
        elsewhere: page.elsewhere,
    };
    View::Categories(pages.iter().filter(|page| page.has_content()).map(category).collect())
}

/// Shows the line with the way back, the page's name and the search, and under it the categories, the page picked or
/// what the search found. Returns the id of the page shown.
pub(super) fn show<H: PreferencesModel + ?Sized>(
    ui: &mut Ui,
    cx: &mut BodyCx<'_>,
    host: &mut H,
    matcher: &Matcher,
    state: &mut PreferencesState,
    (words, units): (&PreferencesWords, &Units),
    out: &mut BodyOut,
) -> Option<String> {
    let view = view_of(&*host, matcher, &state.selected);
    let results = ui.scope_id().with("found");
    let title = match &view {
        View::Page(page) => Some(page.title.clone()),
        _ => None,
    };
    let mut back = false;
    let mut shown = None;
    Stack::new().fill_width().gap(Gap::CardRow).id_salt("view").show(ui, |ui, _| {
        back |= bar(ui, title.as_ref(), results, state, words);
        shown = match &view {
            View::Categories(categories) => {
                show_categories(ui, categories, state, out);
                None
            }
            View::Found(hits) => {
                show_found(ui, hits, results, state, words, out);
                None
            }
            View::Page(page) => {
                show_page(ui, host, page, state, (words, units), out);
                Some(page.id.clone())
            }
        };
    });
    // Escape goes back a step before it closes the window: from a page to the categories, from a search to what it hid.
    let inside = !matches!(view, View::Categories(_)) || !state.search.is_empty();
    if back || (inside && !crate::runtime::measure::active(ui.ctx()) && cx.take_cancel()) {
        if state.search.is_empty() {
            state.selected.clear();
        }
        state.search.clear();
        state.marked.clear();
    }
    shown
}

/// The line over the view: on a page the way back and its name, and the search at the end. Whether the way back was
/// pressed.
fn bar(ui: &mut Ui, title: Option<&Label>, results: egui::Id, state: &mut PreferencesState, words: &PreferencesWords) -> bool {
    let mut back = false;
    Row::new().fill_width().align(RowAlign::SpaceBetween).id_salt("bar").show(ui, |ui, _| {
        Row::new().gap(Gap::Item).id_salt("back").show(ui, |ui, _| {
            if let Some(title) = title {
                let button = Button::new(words.show_all.clone()).icon(IconSpec::svg(IconId::new("chevron_left"))).id_salt("show_all").show(ui);
                back = clicked(&button);
                Text::new(title.clone()).role(TypeRole::Heading).show(ui);
            }
        });
        Row::new().id_salt("search").show(ui, |ui, _| {
            TextField::search(words.search_label.clone(), Bind::bound(&mut state.search))
                .placeholder(words.search_placeholder.clone())
                .width_chars(SEARCH_CHARS)
                .drives(results)
                .show(ui);
        });
    });
    back
}

/// The categories, those of one heading on a card of their own.
fn show_categories(ui: &mut Ui, categories: &[Category], state: &mut PreferencesState, out: &mut BodyOut) {
    Stack::new().fill_width().gap(Gap::CardRow).id_salt("categories").show(ui, |ui, _| {
        for (at, group) in categories.chunk_by(|a, b| a.section.as_ref().map(Label::as_str) == b.section.as_ref().map(Label::as_str)).enumerate() {
            let name = group.first().and_then(|category| category.section.clone()).unwrap_or_default();
            Stack::new().fill_width().id_salt(at).show(ui, |ui, _| {
                if !name.as_str().is_empty() {
                    Text::new(name.clone()).role(TypeRole::BodyStrong).shade(Shade::Muted).show(ui);
                }
                Stack::new().fill_width().surface(SurfaceKind::Card).pad(Pad::Control).label(name.clone()).show(ui, |ui, _| {
                    with_env(
                        ui,
                        |scope| {
                            scope.values.set(ControlPlace::Category);
                        },
                        |ui| {
                            Grid::new(CATEGORIES).fill_width().show(ui, |ui, _| {
                                for (nth, category) in group.iter().enumerate() {
                                    let mut button = Button::new(category.title.clone())
                                        .variant(Variant::GHOST)
                                        .arrangement(Arrangement::Stacked)
                                        .sizing(Sizing::FillWidth)
                                        .id_salt(category.id.as_str());
                                    if at == 0 && nth == 0 {
                                        button = button.default_stop();
                                    }
                                    if let Some(icon) = &category.icon {
                                        button = button.icon(IconSpec::svg(icon.clone()));
                                    }
                                    if clicked(&button.show(ui)) {
                                        go_to(category.id.as_str(), "", category.elsewhere, state, out);
                                    }
                                }
                            });
                        },
                    );
                });
            });
        }
    });
}

/// Shows the page `page` next, its row `row` marked; a page that is shown elsewhere is asked of the host.
fn go_to(page: &str, row: &str, elsewhere: bool, state: &mut PreferencesState, out: &mut BodyOut) {
    if elsewhere {
        out.open = Some(page.to_owned());
        return;
    }
    page.clone_into(&mut state.selected);
    row.clone_into(&mut state.marked);
    state.scrolled_to.clear();
    state.search.clear();
}

/// The rows of what the search found, keyed by their place in the list.
struct Hits<'a>(&'a [Hit]);

impl DisplayOrder<usize> for Hits<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        Some(std::borrow::Cow::Borrowed(self.0[at].title.as_str()))
    }
}

impl ItemSource<usize> for Hits<'_> {}

fn show_found(ui: &mut Ui, hits: &[Hit], id: egui::Id, state: &mut PreferencesState, words: &PreferencesWords, out: &mut BodyOut) {
    if hits.is_empty() {
        Notice::new(Tone::Info, words.no_matches.clone()).layout(NoticeLayout::Centred).show(ui);
        return;
    }
    let n = Env::of(ui).format().integer(hits.len() as u64);
    let count = if hits.len() == 1 { words.match_one.fill(&[("n", &n)]) } else { words.match_other.fill(&[("n", &n)]) };
    Text::new(count).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    let mut picked = None;
    Stack::new().fill_width().surface(SurfaceKind::Card).pad(Pad::Control).id_salt("found").show(ui, |ui, _| {
        let source = Hits(hits);
        let listed = List::<usize>::new(words.settings_label.clone())
            .id(id)
            .select(SelectMode::Single)
            .activate(ActivateOn::Click)
            .header(false)
            .sizing(Sizing::FillWidth)
            .selection(Bind::given(Selection::default()))
            .show_items(ui, &source, &mut |at, _| {
                let Some(hit) = hits.get(*at) else { return ListRow::new(Label::default()) };
                let mut row = ListRow::new(hit.title.clone()).trailing(hit.place.clone());
                if let Some(icon) = &hit.icon {
                    row = row.icon(IconSpec::svg(icon.clone()));
                }
                row
            });
        for event in listed.events {
            if let CollectionEvent::Activate(at) = event {
                picked = Some(at);
            }
        }
    });
    if let Some(hit) = picked.and_then(|at| hits.get(at)) {
        go_to(&hit.page, &hit.row, hit.elsewhere, state, out);
    }
}

/// One page: its groups on cards, whose captions share one column, a footnote, and the way back to the defaults.
fn show_page<H: PreferencesModel + ?Sized>(
    ui: &mut Ui,
    host: &mut H,
    page: &ShownPage,
    state: &mut PreferencesState,
    (words, units): (&PreferencesWords, &Units),
    out: &mut BodyOut,
) {
    // Anything the user does ends the mark on the setting a search led to.
    if ui.input(|input| input.pointer.any_pressed()) && !crate::runtime::measure::active(ui.ctx()) {
        state.marked.clear();
    }
    let mut marked = None;
    Stack::new().fill_width().scroll(Scroll::vertical()).label(page.title.clone()).id_salt(page.id.as_str()).show(ui, |ui, _| {
        if page.custom {
            Stack::new().fill_width().surface(SurfaceKind::Card).pad(Pad::Control).id_salt("custom").show(ui, |ui, _| {
                out.custom_changed |= host.custom_page(ui, &page.id);
            });
        }
        FieldGroup::new(page.title.clone()).gap(Gap::CardRow).show(ui, |ui, _| {
            for (at, group) in page.groups.iter().enumerate() {
                Stack::new().fill_width().id_salt(at).show(ui, |ui, _| {
                    if let Some(title) = &group.title {
                        Text::new(title.clone()).role(TypeRole::BodyStrong).shade(Shade::Muted).show(ui);
                    }
                    Stack::new().fill_width().surface(SurfaceKind::Card).pad(Pad::Control).id_salt("card").show(ui, |ui, _| {
                        for row in &group.rows {
                            let top = ui.cursor().min;
                            show_row(ui, host, row, units, PreferencesLayout::Categories, &mut out.rows);
                            if row.key == state.marked {
                                marked = Some(egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.min_rect().bottom())));
                            }
                        }
                    });
                });
            }
        });
        if let Some(note) = &page.footnote {
            Text::new(note.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        }
    });
    if let Some(rect) = marked {
        if state.scrolled_to != state.marked {
            ui.scroll_to_rect(rect, None);
            state.scrolled_to.clone_from(&state.marked);
        }
        TargetMark::new(rect).id_salt("mark").show_mark(ui);
    }
    Row::new().id_salt("defaults").show(ui, |ui, _| {
        let at_defaults = host.page_at_defaults(&page.id);
        if clicked(&Button::new(words.restore_defaults.clone()).enabled(!at_defaults).id_salt("reset").show(ui)) {
            out.reset = Some(page.id.clone());
        }
        if host.can_undo_reset(&page.id) && clicked(&Button::new(words.undo_restore.clone()).id_salt("undo").show(ui)) {
            out.undo_reset = Some(page.id.clone());
        }
    });
}
