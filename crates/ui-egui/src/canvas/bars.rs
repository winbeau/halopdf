use halopdf_behavior::IconId;
use halopdf_pages::ui::PageBody;
use halopdf_theme::variant::Tone;
use halopdf_ui::contract::Show as _;
use halopdf_ui::notices::{Notice as Bar, NoticeAction, NoticeIcon, NoticeLayout};

use super::{DocView, Pos2, Rect, SnapshotKind};
use crate::workflows::page_damage::DamagedPages;

/// Whether `p` lies in the bottom-left quadrant of `area`, where the page size shows (#1855).
pub(super) fn in_size_hint_zone(area: Rect, p: Pos2) -> bool {
    p.x >= area.min.x && p.x < area.center().x && p.y > area.center().y && p.y <= area.max.y
}

/// The current page's size, floating at the bottom-left of the document area while the pointer is
/// in that quadrant, as Acrobat does, where no status bar says it. Same formatter and unit as Document Properties. The pointer
/// counts only when it is over the body in the body's own layer, so a dialog or popup above hides the hint.
pub(super) fn page_size_hint(ui: &mut egui::Ui, body: &PageBody<'_>, page: &halopdf_render::PageInfo, units: crate::units::Unit) {
    let probe = ui.interact(body.rect, ui.scope_id().with("page-size-hint-zone"), egui::Sense::hover());
    let inside = probe.hover_pos().is_some_and(|p| in_size_hint_zone(body.rect, p));
    if !inside {
        return;
    }
    let text = units.size(f64::from(page.width), f64::from(page.height));
    // The card measures its own text and surface padding in the active theme. Give it the
    // available document width instead of guessing that width with egui's unrelated Body font.
    let left = (body.rect.min.x + 10.0).min(body.rect.max.x);
    let right = (body.rect.max.x - 10.0).max(left);
    let corner = egui::Rect::from_min_max(egui::pos2(left, body.rect.min.y), egui::pos2(right, (body.rect.max.y - 10.0).max(body.rect.min.y)));
    let builder = egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::bottom_up(egui::Align::Min)).sense(egui::Sense::hover());
    ui.scope_builder(builder, |ui| {
        Bar::new(Tone::Neutral, text).layout(NoticeLayout::Card).icon(NoticeIcon::None).show(ui);
    });
}

/// What the notice bar's buttons ask for.
pub(super) enum Notice {
    /// Reload the file that changed on disk, dropping unsaved changes.
    Reload,
    Security,
    Signatures,
    Repairs,
    /// Highlight fields was turned on or off.
    FieldHighlights(bool),
    /// Unlock… (enter the permissions password).
    Unlock,
    /// Close this historical snapshot tab (View signed version / View revision).
    Close,
    /// Stop showing the secured-document notice, in every document (#4035).
    HideSecured,
    /// Dismiss only the ordinary AcroForm reminder across sessions.
    DismissFormReminder,
    /// Lock the placed signatures into the page (#2149).
    LockSignatures,
}

/// One page notice bar with the icon `icon`.
fn bar(_tone: Tone, icon: IconId, text: String) -> Bar<'static> {
    // Production paints every notice bar on the soft accent surface, whatever it warns of; the icon says which kind.
    Bar::new(Tone::Info, text).layout(NoticeLayout::Bar).icon(NoticeIcon::Custom(icon.into()))
}

/// What decides which notices [`notices`] shows, besides the document itself.
#[derive(Clone, Copy)]
pub(super) struct NoticeFlags {
    /// The form-field reminder is on in Preferences.
    pub show_form_field_reminder: bool,
    /// Opened without the owner password and something is restricted, and the notice is not turned off (#4035).
    pub secured: bool,
    /// The file was damaged and has been repaired.
    pub repaired: bool,
    /// Offer to lock a signature just placed into the page; false for a digitally signed document.
    pub lock_offer: bool,
    /// The document is still being looked through for what can't be read.
    pub looking: bool,
}

/// The notices above the pages, one after another: a file changed on disk first, then what a historical
/// snapshot is, then damaged pages, then pages cut at the renderer's limits, then the offer to lock a signature just
/// placed, then the signature status bar, security, forms, warnings and the scripts HaloPDF doesn't run. None in full screen.
#[allow(clippy::cognitive_complexity)]
pub(super) fn notices(
    view: &mut DocView,
    doc: &halopdf_engine::Document,
    flags: NoticeFlags,
    damaged: Option<&mut DamagedPages>,
    signed: Option<(&'static str, Tone, &str, String, String)>,
    ui: &mut egui::Ui,
) -> Option<Notice> {
    let NoticeFlags { show_form_field_reminder, secured, repaired, lock_offer, looking } = flags;
    // Full screen shows the page and nothing else (#1459), so the notice bar above the pages waits
    // until it is left; filling the screen, a bar would push the page past its bottom (#576).
    if view.presenting() {
        return None;
    }
    let info = &doc.info;
    let xfa = doc.xfa_form();
    // The file changed on disk while this document has unsaved changes (#431): ask before
    // replacing it, ahead of every other notice.
    if view.disk_changed {
        let out = bar(
            Tone::Info,
            IconId::new("rotate_cw"),
            tl!("This file changed on disk. Reload shows the new version and drops your unsaved changes; Save replaces it with this version.")
                .to_string(),
        )
        .action(NoticeAction::new(tl!("Reload").to_string()).default_action())
        .dismiss()
        .show(ui);
        if out.dismissed {
            view.disk_changed = false;
        }
        return (out.action == Some(0)).then_some(Notice::Reload);
    }
    // A historical snapshot (View signed version / View revision): what it is, above the
    // signature and security bars, so the tab is never mistaken for the live document.
    if let Some(snap) = view.snapshot.as_ref() {
        let text = if snap.kind == SnapshotKind::SignedVersion {
            crate::i18n::fmt(
                tl!("You are viewing the signed version of “{from}” (revision {rev}). It is a snapshot: changes here won't affect the original."),
                &[("from", &snap.from), ("rev", &snap.revision.to_string())],
            )
        } else {
            crate::i18n::fmt(
                tl!("You are viewing revision {rev} of “{from}”. It is a snapshot: changes here won't affect the original."),
                &[("rev", &snap.revision.to_string()), ("from", &snap.from)],
            )
        };
        let out = bar(Tone::Info, IconId::new("clock"), text).action(NoticeAction::new(tl!("Close").to_string())).show(ui);
        if out.action == Some(0) {
            return Some(Notice::Close);
        }
    }
    // How many objects can't be read says nothing once it is told what those are that no page shows as missing.
    let named = looking || damaged.as_ref().is_some_and(|damaged| damaged.names_rest());
    let warning = info.warnings.iter().find(|warning| !(named && crate::i18n::counts_unread(warning)));
    // Content the file has lost is told whatever else there is to say: the bars below can't replace it.
    if let Some(damaged) = damaged.filter(|damaged| damaged.untold()) {
        damaged_pages_bar(view, damaged, ui);
    }
    // Content cut at the renderer's limits (#623): what is missing is not visible, so the page
    // is named in a bar of its own, which the signature, form and security bars below can't
    // replace and dismissing them doesn't hide. Dismissing it covers the pages cut so far: a
    // page found cut later shows it again.
    if view.cut_pages().iter().any(|p| !view.cut_notice_dismissed.contains(p)) {
        cut_pages_bar(view, ui);
    }
    // A page with any other render warning is named too (#4340), so a fallback colour or a
    // missing image isn't mistaken for the page's real appearance.
    if view.reports.warned_pages().iter().any(|(page, _)| !view.warn_notice_dismissed.contains(page)) {
        warned_pages_bar(view, ui);
    }
    // A signature just placed with Fill & Sign is a comment others can move (#2149): offer to
    // lock it into the page now. `lock_offer` is false for a digitally signed document.
    if lock_offer && !view.lock_offer_dismissed {
        let out = bar(Tone::Info, IconId::new("lock"), tl!("Signature added. Others can move it until it's locked.").to_string())
            .action(NoticeAction::new(tl!("Lock now").to_string()).default_action())
            .dismiss()
            .show(ui);
        if out.dismissed {
            view.lock_offer_dismissed = true;
        }
        if out.action == Some(0) {
            return Some(Notice::LockSignatures);
        }
    }
    if let Some((icon, tone, template, arg, key)) = signed {
        // State-aware dismissal (#8637): a dismissed bar stays hidden while the signature state
        // is unchanged, reloads included, and only it is skipped: the form, security and other
        // notices below take its place. A changed state shows the bar again.
        if view.signature_dismissed.as_deref() != Some(key.as_str()) {
            view.signature_dismissed = None;
            let out = bar(tone, IconId::new(icon), crate::i18n::fmt(tl!(template), &[("by", &arg)]))
                .action(NoticeAction::new(tl!("Signature panel").to_string()))
                .dismiss()
                .show(ui);
            if out.dismissed {
                view.signature_dismissed = Some(key);
                // The notice it hid shows from the next frame.
                ui.ctx().request_repaint();
                return None;
            }
            return (out.action == Some(0)).then_some(Notice::Signatures);
        }
    } else {
        // No signature bar: clear any stale dismissal so a later signature isn't wrongly hidden (#8637).
        view.signature_dismissed = None;
    }
    let fillable_form = info.fields.iter().any(|f| f.kind != halopdf_render::FieldKind::PushButton);
    let ordinary = show_form_field_reminder && fillable_form && !doc.unrun_scripts && !secured && xfa.is_none();
    if view.notice_dismissed && !ordinary {
        return None;
    }
    // What the document is as a form, if it is one: what the bar says first, secured or not.
    let form = if xfa == Some(halopdf_engine::XfaForm::Unsupported) {
        Some((
            IconId::new("triangle-alert"),
            Tone::Warn,
            tl!("This is a dynamic XFA form, which HaloPDF doesn't support. What you see is the file's placeholder page.").to_string(),
            false,
        ))
    } else if xfa == Some(halopdf_engine::XfaForm::Fields) {
        Some((
            IconId::new("text-cursor-input"),
            Tone::Info,
            tl!("This form also holds XFA data, which HaloPDF doesn't support. You can fill in its fields; the XFA data is removed when you change one.")
                .to_string(),
            true,
        ))
    } else if fillable_form && (show_form_field_reminder || secured) {
        // Push buttons alone (LaTeX `animate` frames, navigation buttons) leave nothing to fill in.
        Some((
            IconId::new("text-cursor-input"),
            Tone::Info,
            crate::i18n::fmt(tl!("This document contains {n} interactive form fields."), &[("n", &info.fields.len().to_string())]),
            true,
        ))
    } else {
        None
    };
    let msg = if secured {
        // A secured form still says what it is, and keeps Highlight fields: the security
        // sentence follows the form's.
        let security = tl!("This document is secured. Some changes are restricted by its security settings.");
        Some(match form {
            Some((icon, tone, text, fields)) => (icon, tone, format!("{text} {security}"), fields),
            None => (IconId::new("lock"), Tone::Info, security.to_string(), false),
        })
    } else if form.is_some() {
        form
    } else if repaired {
        Some((
            IconId::new("bandage"),
            Tone::Info,
            tl!("This file was damaged and has been repaired. Saving keeps the repaired version.").to_string(),
            false,
        ))
    } else {
        warning.map(|warning| (IconId::new("triangle-alert"), Tone::Warn, crate::i18n::document_warning(warning), false))
    };
    // Scripts the file holds, which HaloPDF leaves in it unrun: said after whatever else the bar says.
    let scripts = doc.unrun_scripts.then(|| tl!("This document has scripts. HaloPDF doesn't run them; they stay in the file unchanged."));
    let msg = match (msg, scripts) {
        (Some((icon, tone, text, fields)), Some(scripts)) => Some((icon, tone, format!("{text} {scripts}"), fields)),
        (None, Some(scripts)) => Some((IconId::new("triangle-alert"), Tone::Info, scripts.to_string(), false)),
        (msg, None) => msg,
    };
    let (icon, tone, text, fields) = msg?;
    // What each action returns, by the action's index; `None` is the field highlight toggle.
    let mut results: Vec<Option<Notice>> = Vec::new();
    let mut notice = bar(tone, icon, text).dismiss();
    // Production lays the buttons out right to left, so the bar reads, left to right: Details, Don't show again,
    // Unlock, Security settings, then the field highlights next to the dismiss control.
    if repaired && !secured && info.fields.is_empty() {
        notice = notice.action(NoticeAction::new(tl!("Details").to_string()));
        results.push(Some(Notice::Repairs));
    }
    if secured {
        notice = notice.action(NoticeAction::new(tl!("Don't show again").to_string()));
        results.push(Some(Notice::HideSecured));
    }
    if secured && doc.can_unlock() {
        notice = notice.action(NoticeAction::new(tl!("Unlock…").to_string()).default_action());
        results.push(Some(Notice::Unlock));
    }
    if secured {
        notice = notice.action(NoticeAction::new(tl!("Security settings").to_string()));
        results.push(Some(Notice::Security));
    }
    if fields {
        let label = if view.session.highlight_fields { tl!("Hide field highlights") } else { tl!("Highlight fields") };
        notice = notice.action(NoticeAction::new(label.to_string()));
        results.push(None);
    }
    let out = notice.show(ui);
    if out.dismissed {
        if ordinary {
            return Some(Notice::DismissFormReminder);
        }
        view.notice_dismissed = true;
    }
    let taken = results.into_iter().nth(out.action?)?;
    Some(taken.unwrap_or_else(|| {
        view.session.highlight_fields = !view.session.highlight_fields;
        Notice::FieldHighlights(view.session.highlight_fields)
    }))
}

/// The bar naming the pages whose content can't be read, with a button to go to each page it names.
fn damaged_pages_bar(view: &mut DocView, damaged: &mut DamagedPages, ui: &mut egui::Ui) {
    let named: Vec<usize> = damaged.named().collect();
    let mut notice = bar(Tone::Warn, IconId::new("triangle-alert"), damaged.message()).dismiss();
    for (at, page) in named.iter().enumerate() {
        // The first is the bar's main button, which its wording tells from the shorter ones after it.
        let label = if at == 0 { tl!("Go to page {p}") } else { tl!("Page {p}") };
        notice = notice.action(NoticeAction::new(crate::i18n::fmt(label, &[("p", &(page + 1).to_string())])));
    }
    let out = notice.show(ui);
    if out.dismissed {
        damaged.closed = true;
    }
    if let Some(page) = out.action.and_then(|action| named.get(action)) {
        view.go_to_page(*page);
    }
}

/// The notice naming the pages whose content was cut at the renderer's limits (#623).
fn cut_pages_bar(view: &mut DocView, ui: &mut egui::Ui) {
    let cut = view.cut_pages();
    let Some(&first) = cut.first() else { return };
    let page = first.saturating_add(1).to_string();
    let n = cut.len();
    let text = if n == 1 {
        crate::i18n::fmt(
            tl!("Page {page} holds more content than HaloPDF can read: part of it isn't drawn, and only part of its text can be found or copied."),
            &[("page", &page)],
        )
    } else {
        crate::i18n::fmt(
            tl!(
                "{n} pages hold more content than HaloPDF can read, page {page} first: parts of them aren't drawn, and only part of their text can be found or copied."
            ),
            &[("n", &n.to_string()), ("page", &page)],
        )
    };
    if bar(Tone::Warn, IconId::new("triangle-alert"), text).dismiss().show(ui).dismissed {
        view.cut_notice_dismissed.extend(cut);
    }
}

/// The bar naming pages with a render warning other than content truncation (#4340): a colour
/// painted in a fallback colour, a malformed indexed image, or a Type 3 font spaced by its own
/// procedures. Dismissing it covers the pages warned so far; a page warned later shows it again.
fn warned_pages_bar(view: &mut DocView, ui: &mut egui::Ui) {
    let warned = view.reports.warned_pages();
    let Some((first, kinds)) = warned.iter().find(|(page, _)| !view.warn_notice_dismissed.contains(page)) else { return };
    let page = first.saturating_add(1).to_string();
    let what = kinds
        .iter()
        .map(|kind| match kind {
            halopdf_render::RenderWarning::ColourFallback => {
                tl!("a colour couldn't be computed, so part of the page is painted in a fallback colour")
            }
            halopdf_render::RenderWarning::MalformedIndexedImage => {
                tl!("an image's colour table is malformed, so it may be drawn wrongly or not at all")
            }
            halopdf_render::RenderWarning::Type3WidthsMissing => {
                tl!("a Type 3 font has no widths, so its glyphs are spaced by their procedures")
            }
            // Content truncation has its own bar above, which also covers search and copy.
            halopdf_render::RenderWarning::ContentTruncated => tl!("part of the content isn't drawn"),
        })
        .collect::<Vec<_>>()
        .join("; ");
    let n = warned.len();
    let text = if n == 1 {
        crate::i18n::fmt(tl!("Page {page}: {what}."), &[("page", &page), ("what", &what)])
    } else {
        crate::i18n::fmt(
            tl!("{n} pages have render warnings, page {page} first: {what}."),
            &[("n", &n.to_string()), ("page", &page), ("what", &what)],
        )
    };
    if bar(Tone::Warn, IconId::new("triangle-alert"), text).dismiss().show(ui).dismissed {
        view.warn_notice_dismissed.extend(warned.iter().map(|(page, _)| *page));
    }
}
