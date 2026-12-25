//! The Comments panel (Acrobat's right-hand comment list; 11-visual-spec §3, audit `a15-*`).
//!
//! The list, its search, filters, sort, folding, inline editors and reply box are the framework's
//! [`CommentsPanel`]. This module maps the document's annotations to its threads and its edits
//! back to engine edits, and draws the pane's filter button and the comments' rows of its "…" menu for the chrome.

use std::collections::{HashMap, HashSet};
use std::time::UNIX_EPOCH;

use halopdf_behavior::IconId;
use halopdf_engine::{Edit, NoteIcon, ReviewState, Shape};
use halopdf_render::{Annotation, Annotations, AttachmentSource, DocInfo, ReviewStates};
use halopdf_review::ui::comments::{CommentEdit, CommentsHeader, CommentsPanel, CommentsPanelState, CommentsWords, comments_filter_menu};
use halopdf_review::{CommentAnchor, CommentSort, CommentThread, PageOrder, ReviewStatus, ReviewerStatus, ThreadId};
use halopdf_ui::buttons::IconButton;
use halopdf_ui::contract::{Entry, Props as _, SelectMode, Show as _};
use halopdf_ui::display::Divider;
use halopdf_ui::menu::{MenuItem, entry_rows};
use halopdf_ui::primitives::{IconSpec, SubmitKey};
use halopdf_ui::runtime::env::Env;
use halopdf_ui::style::GlyphRole;

use crate::canvas::DocView;
// PLAN: assumed `crate::comments::{kind_of, pdf_date_seconds, thread_id, rgb8}` re-exported (`rgb8` is private in w7's bridge) and `CommentView::{panel, select_keys, copy_text_request}` (pdf-comments-w7)
use crate::comments::{CommentPrefs, CommentTool, CommentView, ReplyTo, kind_of, pdf_date_seconds, rgb8, thread_id};
use crate::panels::Nav;

/// Where a new note goes: this far from the page's right edge and down from its top, in page units.
const NOTE_FROM_RIGHT: f32 = 44.0;
const NOTE_FROM_TOP: f32 = 24.0;

/// Reader-friendly names for annotation subtypes (the PDF names are shown in tooltips).
pub fn subtype_label(s: &str) -> &str {
    match s {
        "Text" => "Note",
        "FreeText" => "Text box",
        "StrikeOut" => "Strikethrough",
        "Square" => "Rectangle",
        "Circle" => "Oval",
        "Ink" => "Drawing",
        "PolyLine" => "Polyline",
        "FileAttachment" => "Attachment",
        "Caret" => "Insert text",
        other => other,
    }
}

/// The comment type as the panel names it, telling callouts, clouds and replaced text apart by `/IT`.
pub fn kind_label(a: &Annotation) -> &str {
    match a.intent.as_deref() {
        // Replace Text: the caret (`/IT /Replace`) is the group's primary; earlier builds made
        // the strikeout primary.
        Some("StrikeOutTextEdit" | "Replace") => "Replace text",
        Some("FreeTextCallout") => "Callout",
        Some("PolygonCloud") => "Cloud",
        Some("FreeTextTypeWriter") => "Typewriter",
        Some("FreehandHighlight") if a.subtype == "Ink" => "Freehand-Highlight",
        _ => subtype_label(&a.subtype),
    }
}

/// The number shown in the header: comments, not their replies or status changes.
pub fn count(info: &DocInfo) -> usize {
    info.annotations.counts().0
}

/// The replies under the header's count, at any depth: not status changes, checkmarks or group
/// subordinates (`/RT /Group`, such as Replace Text's strikeout: part of the comment, not a reply).
pub fn reply_count(info: &DocInfo) -> usize {
    info.annotations.counts().1
}

/// The items a card's menu adds after the framework's own rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardRow {
    SaveAttachment,
    OpenAttachment,
    ToggleCheck,
    CopyText,
    Properties,
    MakeDefault,
    CopyComment,
}

/// Which annotation each thread and message is, for turning the panel's edits back into the
/// engine's `(page, index)` keys.
struct ThreadMap {
    /// Per thread, its place in the list and the annotation of each message: the comment first, then its replies.
    keys: HashMap<ThreadId, (usize, Vec<(usize, usize)>)>,
    /// The thread every annotation of a thread belongs to, group members and replies included.
    owner: HashMap<(usize, usize), ThreadId>,
}

impl ThreadMap {
    /// The annotation of message `index` of `thread`.
    fn key(&self, thread: ThreadId, index: usize) -> Option<(usize, usize)> {
        self.keys.get(&thread)?.1.get(index).copied()
    }
}

/// The panel's threads for one list of comments and one reader. The panel and its header use them every frame, and
/// making them goes through all comments, so they are kept until the comments or the reader's name are others.
pub(crate) struct Threads {
    comments: Annotations,
    reader: String,
    list: Vec<CommentThread>,
    map: ThreadMap,
    /// One thread for each type, author and colour in the list, which is all the filter menu lists.
    choices: Vec<CommentThread>,
    /// The thread whose messages say whether they can be deleted ([`Self::mark_deletable`]).
    lead: Option<usize>,
}

impl Threads {
    /// The threads of `doc` as `prefs`' author sees them: `kept` while they are still right.
    fn of(kept: Option<Self>, doc: &halopdf_engine::Document, prefs: &CommentPrefs) -> Self {
        let comments = &doc.info.annotations;
        if let Some(kept) = kept.filter(|kept| kept.comments.same(comments) && kept.reader == prefs.author) {
            return kept;
        }
        let (list, map) = threads(doc, prefs);
        let mut seen = HashSet::new();
        let choices = list
            .iter()
            .filter(|thread| seen.insert((thread.kind, thread.messages.first().map(|first| &first.author), thread.color)))
            .cloned()
            .collect();
        Self { comments: comments.clone(), reader: prefs.author.clone(), list, map, choices, lead: None }
    }

    /// Say which messages of `lead` can be deleted. Only the lead card has menus; asking for every comment would go
    /// through the page's annotations for each of them.
    fn mark_deletable(&mut self, doc: &halopdf_engine::Document, lead: Option<ThreadId>) {
        if let Some(before) = self.lead.take().and_then(|at| self.list.get_mut(at)) {
            for message in &mut before.messages {
                message.deletable = false;
            }
        }
        let Some((at, keys)) = lead.and_then(|lead| self.map.keys.get(&lead)) else { return };
        let Some(thread) = self.list.get_mut(*at) else { return };
        for (message, &(page, index)) in thread.messages.iter_mut().zip(keys) {
            message.deletable = doc.annotation_deletable(page, index);
        }
        self.lead = Some(*at);
    }
}

fn review_status(state: &str) -> Option<ReviewStatus> {
    Some(match state {
        "None" => ReviewStatus::None,
        "Accepted" => ReviewStatus::Accepted,
        "Rejected" => ReviewStatus::Rejected,
        "Cancelled" => ReviewStatus::Cancelled,
        "Completed" => ReviewStatus::Completed,
        _ => return None,
    })
}

fn review_state(status: ReviewStatus) -> ReviewState {
    match status {
        ReviewStatus::None => ReviewState::None,
        ReviewStatus::Accepted => ReviewState::Accepted,
        ReviewStatus::Rejected => ReviewState::Rejected,
        ReviewStatus::Cancelled => ReviewState::Cancelled,
        ReviewStatus::Completed => ReviewState::Completed,
    }
}

/// Each reviewer's latest status on `a` with the text of the status reply that set it. A state
/// is "for the specified user" (ISO 32000-2 §12.5.6.3); an unknown state name is skipped.
fn reviewer_statuses(states: &ReviewStates<'_>, a: &Annotation) -> Vec<ReviewerStatus> {
    states
        .statuses(a)
        .into_iter()
        .filter_map(|(who, state)| {
            let status = review_status(state)?;
            let text = states
                .history(a)
                .iter()
                .rev()
                .find(|r| !r.is_mark() && r.state.is_some() && r.author.as_deref().unwrap_or_default().trim() == who.trim())
                .and_then(|r| r.contents.clone())
                .unwrap_or_default();
            Some(ReviewerStatus { reviewer: who.to_owned(), status, text })
        })
        .collect()
}

fn message(a: &Annotation, deletable: bool) -> halopdf_review::CommentMessage {
    halopdf_review::CommentMessage {
        author: a.author.clone().unwrap_or_default(),
        created: a.modified_pdf.as_deref().and_then(pdf_date_seconds).unwrap_or(0),
        modified: None,
        text: a.contents.clone().unwrap_or_default(),
        reactions: Vec::new(),
        read: true,
        deletable,
    }
}

/// The document's comments as the panel's threads, in document order, and the map back to the
/// annotations. Replies find their parent by reference (`/NM` need not be unique) and a reply at
/// any depth joins the thread of the comment it starts from. Status and checkmark replies are
/// read through `ReviewStates`, so they are no messages. A group (`/RT /Group`, ISO 32000-2
/// §12.5.6.2) is one comment, its primary's: a subordinate is no reply, and a reply to one is
/// the group's.
fn threads(doc: &halopdf_engine::Document, prefs: &CommentPrefs) -> (Vec<CommentThread>, ThreadMap) {
    let info = &doc.info;
    let tops = info.annotations.tops();
    let states = ReviewStates::new(&info.annotations);
    let mut replies: HashMap<(usize, usize), Vec<&Annotation>> = HashMap::new();
    for a in &info.annotations {
        if a.is_group_member() {
            continue;
        }
        if let Some(parent) = a.parent
            && a.state.is_none()
        {
            replies.entry(tops.get(&(a.page, a.index)).copied().unwrap_or(parent)).or_default().push(a);
        }
    }
    let mut list = Vec::new();
    let mut keys = HashMap::new();
    for a in info.annotations.iter().filter(|a| a.is_comment() && !a.is_group_member()) {
        let key = (a.page, a.index);
        let id = thread_id(key.0, key.1);
        let replies = replies.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        let mut messages = vec![message(a, false)];
        let mut members = vec![key];
        for r in replies {
            messages.push(message(r, false));
            members.push((r.page, r.index));
        }
        keys.insert(id, (list.len(), members));
        list.push(CommentThread {
            id,
            anchor: CommentAnchor::Page { page: a.page, at: [f64::from(a.rect[0]), f64::from(a.rect[1])] },
            kind: Some(kind_of(&info.annotations, a)),
            color: a.color.map(rgb8),
            messages,
            statuses: reviewer_statuses(&states, a),
            reply_statuses: replies.iter().flat_map(|r| reviewer_statuses(&states, r)).collect(),
            marked: states.marked_by(a, &prefs.author),
            locked: a.locked,
            resolved: false,
        });
    }
    let owner = info
        .annotations
        .iter()
        .filter_map(|a| {
            let key = (a.page, a.index);
            let top = tops.get(&key).copied().unwrap_or(key);
            let id = thread_id(top.0, top.1);
            keys.contains_key(&id).then_some((key, id))
        })
        .collect();
    (list, ThreadMap { keys, owner })
}

fn annotation_at(info: &DocInfo, key: (usize, usize)) -> Option<&Annotation> {
    info.annotations.at(key)
}

/// The rows a comment's card menu adds: its attachment, checkmark, copy and properties. Replies
/// add none.
fn card_rows(doc: &halopdf_engine::Document, map: &ThreadMap, thread: &CommentThread, index: usize) -> Vec<Entry<CardRow>> {
    let info = &doc.info;
    let Some(a) = (index == 0).then(|| map.key(thread.id, 0)).flatten().and_then(|key| annotation_at(info, key)) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let source = AttachmentSource::Annotation { page: a.page, index: a.index };
    if let Some(file) = info.attachments.iter().find(|f| f.source == source) {
        rows.push(Entry::new(CardRow::SaveAttachment, tl!("Save attachment…").to_string()));
        if file.name.to_lowercase().ends_with(".pdf") {
            rows.push(Entry::new(CardRow::OpenAttachment, tl!("Open in a new tab").to_string()));
        }
        rows.push(Entry::separator());
    }
    let check = if thread.marked { tl!("Remove checkmark") } else { tl!("Mark with checkmark") };
    rows.push(Entry::new(CardRow::ToggleCheck, check.to_string()));
    rows.push(Entry::new(CardRow::CopyText, tl!("Copy text").to_string()));
    rows.push(Entry::new(CardRow::Properties, tl!("Properties…").to_string()));
    let defaultable = crate::comments::defaultable(a);
    let mut make_default = Entry::new(CardRow::MakeDefault, tl!("Make Current Properties Default").to_string()).enabled(defaultable);
    if !defaultable {
        make_default = make_default.disabled_reason(tl!("Comments of this kind have no tool to set defaults for").to_string());
    }
    rows.push(make_default);
    rows.push(Entry::new(CardRow::CopyComment, tl!("Copy comment").to_string()));
    rows
}

impl crate::HaloPdfApp {
    /// Selects the comment after the selected one (`forward`), or before it, in reading order, and shows it; round to the
    /// other end after the last. With none selected it starts at the page in view.
    pub(crate) fn step_comment(&mut self, forward: bool) {
        let Some((at, id)) = self.active_ids() else { return };
        let (Some(view), Some(doc)) = (self.views.get_mut(at), self.session.get(id)) else { return };
        let info = &doc.info;
        // Down the page, then across it.
        let place = |a: &Annotation| {
            let [x, y] = info.pages.get(a.page).map_or([0.0; 2], |page| page.user_to_view(a.rect[0], a.rect[3]));
            (a.page, y, x)
        };
        let mut all: Vec<(&Annotation, (usize, f32, f32))> = info.annotations.iter().filter(|a| a.is_comment()).map(|a| (a, place(a))).collect();
        all.sort_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
        let selected = view.session.comments.primary().and_then(|key| all.iter().position(|(a, _)| (a.page, a.index) == key));
        let page = view.current();
        let next = match (selected, forward) {
            (Some(now), true) => now + 1,
            (Some(now), false) => now.checked_sub(1).unwrap_or(all.len().saturating_sub(1)),
            (None, true) => all.iter().position(|(a, _)| a.page >= page).unwrap_or(0),
            (None, false) => all.iter().rposition(|(a, _)| a.page <= page).unwrap_or(all.len().saturating_sub(1)),
        };
        let Some((comment, _)) = all.get(next).or(all.first()) else { return };
        let (key, rect) = ((comment.page, comment.index), comment.rect);
        view.session.comments.select_only(key);
        view.session.comments.reveal = true;
        view.reveal_rect(key.0, rect, info);
        // What it says is in the pane: the page only shows where it is.
        self.choose_right_panel(Some(crate::RightPanel::Comments));
    }
}

fn now_seconds() -> i64 {
    crate::platform::wall_time().duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok()).unwrap_or(0)
}

/// Keeps `typed`, the reply begun under the comment that led the list, when another one leads it now, and brings back
/// the one begun under that. Without it the text would answer the wrong comment, or be lost.
fn switch_reply(comments: &mut CommentView, typed: String, info: &DocInfo, map: &ThreadMap) {
    let lead = comments.panel.selected.lead.and_then(|lead| map.key(lead, 0)).and_then(|key| annotation_at(info, key));
    let to: Option<ReplyTo> = lead.map(|a| (a.page, a.name.clone().unwrap_or_else(|| a.index.to_string()), a.author.clone()));
    if to == comments.replying_to {
        return;
    }
    if let Some(from) = std::mem::replace(&mut comments.replying_to, to.clone())
        && !typed.trim().is_empty()
    {
        comments.reply_drafts.insert(from, typed);
    }
    comments.panel.reply = to.and_then(|to| comments.reply_drafts.remove(&to)).unwrap_or_default();
}

/// Draw the panel. Returns an edit to apply (posting, replying, deleting…).
pub(crate) fn show(
    ui: &mut egui::Ui,
    doc: &halopdf_engine::Document,
    view: &mut DocView,
    prefs: &CommentPrefs,
    allowed: bool,
    nav: &mut Option<Nav>,
) -> Option<Edit> {
    let info = &doc.info;
    let mut threads = Threads::of(view.session.comments.threads.take(), doc, prefs);
    let map = &threads.map;
    // Keep the panel's selection in step with the page's (clicks on the page, or newly added comments),
    // without disturbing an open inline editor.
    let mut selected_threads = Vec::new();
    for key in view.session.comments.selection() {
        if let Some(&id) = map.owner.get(&key)
            && !selected_threads.contains(&id)
        {
            selected_threads.push(id);
        }
    }
    let lead = selected_threads.first().copied();
    let reply = view.session.comments.panel.reply.clone();
    let synced = halopdf_behavior::Selection::new(selected_threads, lead, lead);
    if view.session.comments.panel.selected.items != synced.items || view.session.comments.panel.selected.lead != synced.lead {
        view.session.comments.panel.selected = synced;
    }
    // A comment selected elsewhere (on the page, or just added) is revealed in this same pass: the
    // panel unfolds its page and scrolls its card in. A reply or group member reveals its comment.
    // `reveal` drops an inline edit when the lead changes, so preserve a newly opened editor on the
    // revealed comment or an unsaved note being typed in another card.
    if std::mem::take(&mut view.session.comments.reveal)
        && let Some(id) = view.session.comments.selection().first().and_then(|key| map.owner.get(key).copied())
    {
        let saved_edit = view.session.comments.panel.editing.clone();
        view.session.comments.panel.reveal(id);
        match saved_edit {
            Some((thread, index, text)) if thread == id => view.session.comments.panel.edit(thread, index, text),
            Some((thread, index, text)) if !text.is_empty() => {
                view.session.comments.panel.editing = Some((thread, index, text));
            }
            _ => {}
        }
    }
    switch_reply(&mut view.session.comments, reply, info, &threads.map);
    let reply = view.session.comments.panel.reply.clone();
    threads.mark_deletable(doc, view.session.comments.panel.selected.lead);
    let (list, map) = (&threads.list, &threads.map);
    let output = CommentsPanel::new(tl!("Comments"), list, &mut view.session.comments.panel)
        .header(CommentsHeader::Hosted)
        .page_order(PageOrder::Document)
        .select_mode(SelectMode::Multi)
        .reply_submit(SubmitKey::Enter)
        .read_only(!allowed)
        .now(now_seconds())
        .page_label(|page| info.pages.get(page).map_or("?", |p| p.label.as_str()).to_owned())
        .card_rows(|thread, index| card_rows(doc, map, thread, index))
        .show(ui);
    switch_reply(&mut view.session.comments, reply, info, map);
    // Picking a card in the panel (even one already selected on the page) acts on the card's
    // comment, forgetting any group subordinate a page click remembered (#4358).
    if output.response.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
        view.session.comments.member = None;
    }
    let mut applied = Vec::new();
    for e in output.edits {
        match e {
            CommentEdit::Add { text, .. } => {
                let page = view.current().min(info.pages.len().saturating_sub(1));
                if let Some(p) = info.pages.get(page) {
                    let at = p.view_to_user(p.width - NOTE_FROM_RIGHT, NOTE_FROM_TOP);
                    applied.push(Edit::AddAnnotation(halopdf_engine::NewAnnotation {
                        page,
                        shape: Shape::Note { at: [at[0] as f64, at[1] as f64], icon: NoteIcon::Comment },
                        style: prefs.style(CommentTool::Note),
                        contents: text.trim().to_string(),
                        author: prefs.author.clone(),
                    }));
                }
            }
            CommentEdit::Reply { thread, text, .. } => {
                if let Some((page, index)) = map.key(thread, 0) {
                    applied.push(Edit::ReplyToAnnotation { page, index, text: text.trim().to_string(), author: prefs.author.clone() });
                }
            }
            CommentEdit::Edit { thread, index, text, .. } => {
                if let Some((page, index)) = map.key(thread, index) {
                    applied.push(Edit::SetAnnotationContents { page, index, text });
                }
            }
            CommentEdit::Delete { thread, index, .. } => {
                if let Some((page, at)) = map.key(thread, index)
                    && doc.annotation_deletable(page, at)
                {
                    if index == 0 {
                        view.session.comments.clear_selection();
                    } else if let Some((et, ei, _)) = view.session.comments.panel.editing.as_mut()
                        && *et == thread
                    {
                        if *ei == index {
                            view.session.comments.panel.editing = None;
                        } else if *ei > index {
                            *ei -= 1;
                        }
                    }
                    applied.push(Edit::DeleteAnnotation { page, index: at });
                }
            }
            CommentEdit::SetStatus { thread, status, .. } => {
                if let Some((page, index)) = map.key(thread, 0) {
                    applied.push(Edit::SetAnnotationStatus { page, index, state: review_state(status), author: prefs.author.clone() });
                }
            }
            CommentEdit::Mark { thread, marked, .. } => {
                if let Some((page, index)) = map.key(thread, 0) {
                    applied.push(Edit::MarkAnnotation { page, index, marked, author: prefs.author.clone() });
                }
            }
            CommentEdit::Select(ids) => {
                // The lead goes first: `select_keys` makes its first key the one with the handles.
                let lead = view.session.comments.panel.selected.lead;
                let ordered = lead.into_iter().chain(ids.iter().copied().filter(|id| Some(*id) != lead));
                let keys: Vec<(usize, usize)> = ordered.filter_map(|id| map.key(id, 0)).collect();
                view.session.comments.select_keys(&keys);
                if let Some(&key) = keys.first()
                    && let Some(a) = annotation_at(info, key)
                {
                    let rotation = info.pages.get(a.page).map_or(0, |p| p.rotation);
                    *nav = Some(Nav::Flash(a.page, a.shown_rect(rotation)));
                }
            }
            CommentEdit::CopyText { thread, index, .. } => {
                if let Some(a) = map.key(thread, index).and_then(|key| annotation_at(info, key)) {
                    view.session.comments.copy_text_request = Some(a.contents.clone().unwrap_or_default());
                }
            }
            _ => {}
        }
    }
    if let Some((id, index, row)) = output.host
        && let Some(key) = map.key(id, index)
    {
        match row {
            CardRow::SaveAttachment => view.session.comments.attachment_request = Some((key.0, key.1, false)),
            CardRow::OpenAttachment => view.session.comments.attachment_request = Some((key.0, key.1, true)),
            CardRow::ToggleCheck => {
                let marked = list.iter().find(|t| t.id == id).is_some_and(|t| t.marked);
                applied.push(Edit::MarkAnnotation { page: key.0, index: key.1, marked: !marked, author: prefs.author.clone() });
            }
            CardRow::CopyText => {
                let text = annotation_at(info, key).and_then(|a| a.contents.clone()).unwrap_or_default();
                view.session.comments.copy_text_request = Some(text);
            }
            CardRow::Properties => view.session.comments.props_request = Some(key),
            CardRow::MakeDefault => view.session.comments.default_request = Some(key),
            CardRow::CopyComment => {
                // The card's comment alone (the page's menu copies the whole selection).
                view.session.comments.select_only(key);
                view.session.comments.copy_request = true;
            }
        }
    }
    view.session.comments.threads = Some(threads);
    match applied.len() {
        0 | 1 => applied.pop(),
        _ => Some(Edit::Batch { label: tl!("Comments").to_string(), edits: applied }),
    }
}

/// The Comments pane's filter button, with its menu.
pub(crate) fn header(ui: &mut egui::Ui, doc: &halopdf_engine::Document, view: &mut DocView, prefs: &CommentPrefs) {
    let threads = Threads::of(view.session.comments.threads.take(), doc, prefs);
    let filter = IconButton::new(IconSpec::svg(IconId::new("funnel")))
        .label(tl!("Filter comments").to_string())
        .glyphs(GlyphRole::ToolRail)
        .selected(view.session.comments.panel.filter.is_active())
        .show(ui);
    comments_filter_menu(ui, &filter, &threads.choices, &mut view.session.comments.panel);
    view.session.comments.threads = Some(threads);
}

/// What the list is sorted by and, by page, the folding of its pages.
fn sort_rows(ui: &mut egui::Ui, list: &[CommentThread], state: &mut CommentsPanelState) {
    let words = Env::of(ui).words::<CommentsWords>();
    let row = |label: &str| MenuItem::new(label.to_owned());
    MenuItem::heading(words.sort_heading.clone()).show(ui);
    let by_page = state.sort == CommentSort::Page;
    for (sort, label) in [
        (CommentSort::Page, words.sort_page.as_str()),
        (CommentSort::Author, words.sort_author.as_str()),
        (CommentSort::Date, words.sort_date.as_str()),
        (CommentSort::Type, words.sort_type.as_str()),
        // Not the "Color" of a printer.
        (CommentSort::Color, tl_ctx!("comment sort", "Color")),
    ] {
        if row(label).radio_mark(state.sort == sort).show(ui).ran {
            state.sort = sort;
        }
    }
    if by_page {
        if row(words.collapse_all.as_str()).show(ui).ran {
            let pages: std::collections::BTreeSet<usize> = list.iter().filter_map(|thread| thread.anchor.page()).collect();
            state.collapsed_pages = pages.into_iter().collect();
        }
        if row(words.expand_all.as_str()).show(ui).ran {
            state.collapsed_pages.clear();
        }
    }
}

/// The comments' rows of the pane's "…" menu, over the pane's own: the search, the sort, then the commands on all comments. Returns
/// the command of the row picked, for the caller to run.
pub(crate) fn menu_items(
    ui: &mut egui::Ui,
    doc: &halopdf_engine::Document,
    view: &mut DocView,
    prefs: &CommentPrefs,
    enabled: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    let threads = Threads::of(view.session.comments.threads.take(), doc, prefs);
    let panel = &mut view.session.comments.panel;
    // The field stands over the list while it is on. Without it nothing says why comments are missing, so its text goes too.
    if MenuItem::new(tl!("Search comments")).check(panel.search_open).show(ui).ran {
        panel.search_open = !panel.search_open;
        panel.search.clear();
    }
    sort_rows(ui, &threads.list, panel);
    view.session.comments.threads = Some(threads);
    Divider::horizontal().show(ui);
    let hide_all = if doc.comments_hidden() { tl!("Show all comments") } else { tl!("Hide all comments") };
    let rows = [
        Entry::new("comment.hide_all", hide_all.to_string()).enabled(enabled("comment.hide_all")),
        Entry::new("comment.summarize", tl!("Create PDF comment summary…").to_string()).enabled(enabled("comment.summarize")),
        Entry::new("comment.export", tl!("Export all to data file…").to_string()).enabled(enabled("comment.export")),
        Entry::new("comment.import", tl!("Import comments…").to_string()).enabled(enabled("comment.import")),
        // Into the pages, for good once saved: apart from the list's other commands.
        Entry::separator(),
        Entry::new("comment.flatten", tl!("Flatten comments").to_string()).enabled(enabled("comment.flatten")),
    ];
    let picked = entry_rows(ui, &rows);
    Divider::horizontal().show(ui);
    picked.and_then(|at| rows.get(at)).and_then(Entry::value).copied()
}

#[cfg(test)]
mod tests {
    use halopdf_render::Annotation;

    use super::*;

    /// Builds a minimal annotation for comments-panel tests.
    fn mock_annotation(subtype: &str, intent: Option<&str>) -> Annotation {
        Annotation {
            page: 0,
            subtype: subtype.into(),
            author: None,
            contents: None,
            modified: None,
            modified_pdf: None,
            name: None,
            in_reply_to: None,
            parent: None,
            grouped: false,
            rect: [0.0; 4],
            color: None,
            index: 0,
            state: None,
            quads: Vec::new(),
            locked: false,
            intent: intent.map(str::to_owned),
            fill_sign: false,
            no_rotate: false,
            points: Vec::new(),
            text_box: None,
            popup: None,
        }
    }

    /// Checks that a freehand highlight annotation uses its localized kind label.
    #[test]
    fn comment_messages_keep_the_seconds_from_the_pdf_date() {
        let mut annotation = mock_annotation("Text", None);
        annotation.modified = Some("2026-12-01 08:02".into());
        annotation.modified_pdf = Some("D:20261201080217+08'00'".into());
        let first = message(&annotation, false).created;
        assert_eq!(first, chrono::DateTime::parse_from_rfc3339("2026-12-01T08:02:17+08:00").unwrap().timestamp());
        annotation.modified_pdf = Some("D:20261201080218+08'00'".into());
        assert_eq!(message(&annotation, false).created, first + 1);
    }

    /// The panel's threads are kept while the comments are the same list and the reader the same person, and made again,
    /// with the new text, after an edit, Undo and a change of the reader's name.
    #[test]
    fn threads_are_kept_until_the_comments_or_the_reader_change() {
        let pdf = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF";
        let mut session = halopdf_engine::Session::new();
        let id = session.open("a.pdf", None, std::sync::Arc::new(pdf.to_vec()), None).expect("opens");
        let mut prefs = CommentPrefs::default();
        "Ann".clone_into(&mut prefs.author);
        let note = |text: &str| {
            Edit::AddAnnotation(halopdf_engine::NewAnnotation {
                page: 0,
                shape: Shape::Note { at: [20.0, 180.0], icon: NoteIcon::Comment },
                style: Default::default(),
                contents: text.into(),
                author: "Ann".into(),
            })
        };
        let texts = |threads: &Threads| threads.list.iter().map(|t| t.messages[0].text.clone()).collect::<Vec<_>>();
        session.apply(id, note("first")).unwrap();
        let mut threads = Threads::of(None, session.get(id).unwrap(), &prefs);
        assert_eq!((texts(&threads), threads.choices.len()), (vec!["first".to_string()], 1));
        // A mark no reading gives says whether these are the threads made before.
        threads.list[0].resolved = true;
        threads.mark_deletable(session.get(id).unwrap(), Some(threads.list[0].id));
        assert!(threads.list[0].messages[0].deletable);
        threads.mark_deletable(session.get(id).unwrap(), None);
        assert!(!threads.list[0].messages[0].deletable, "only the lead card's messages say so");
        let mut threads = Threads::of(Some(threads), session.get(id).unwrap(), &prefs);
        assert!(threads.list[0].resolved, "nothing changed: kept");

        session.apply(id, Edit::SetAnnotationContents { page: 0, index: 0, text: "changed".into() }).unwrap();
        threads = Threads::of(Some(threads), session.get(id).unwrap(), &prefs);
        assert_eq!(texts(&threads), ["changed"]);
        session.apply(id, note("second")).unwrap();
        threads = Threads::of(Some(threads), session.get(id).unwrap(), &prefs);
        assert_eq!(threads.list.len(), 2);
        assert_eq!(threads.choices.len(), 1, "both are of one type, author and colour");
        session.undo(id).unwrap();
        threads = Threads::of(Some(threads), session.get(id).unwrap(), &prefs);
        assert_eq!(texts(&threads), ["changed"]);

        session.apply(id, Edit::MarkAnnotation { page: 0, index: 0, marked: true, author: "Bob".into() }).unwrap();
        threads = Threads::of(Some(threads), session.get(id).unwrap(), &prefs);
        assert!(!threads.list[0].marked, "Bob's checkmark is not Ann's");
        prefs.author = "Bob".into();
        assert!(Threads::of(Some(threads), session.get(id).unwrap(), &prefs).list[0].marked);
    }

    #[test]
    fn freehand_highlight_kind_label() {
        let freehand = mock_annotation("Ink", Some("FreehandHighlight"));
        assert_eq!(kind_label(&freehand), "Freehand-Highlight");

        let plain_ink = mock_annotation("Ink", None);
        assert_eq!(kind_label(&plain_ink), "Drawing");

        let non_ink = mock_annotation("Square", Some("FreehandHighlight"));
        assert_eq!(kind_label(&non_ink), "Rectangle");
    }
}
