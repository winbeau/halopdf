//! The Zoom dialog the status bar's percentage opens: the page's width, the whole page, the usual sizes, or any other.

use halopdf_ui::contract::Bind;
use halopdf_ui::dialog::{DialogId, DialogResult, dialog_id};
use halopdf_ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use halopdf_ui::runtime::env::UnitKind;

use crate::HaloPdfApp;
use crate::canvas::Fit;

const KEY: &str = "view.zoom.other";
const TO: &str = "to";
const PERCENT: &str = "percent";
const CUSTOM: &str = "custom";
/// The smallest and the largest zoom, in percent, as in Preferences.
const ENDS: (i64, i64) = (8, 6400);

fn id() -> DialogId {
    dialog_id(KEY)
}

/// The choices, and what each does to the view: how the page fits, or its size in percent.
fn choices() -> [(&'static str, &'static str, Result<Fit, i64>); 6] {
    [
        ("width", tl!("Page width"), Ok(Fit::Width)),
        ("page", tl!("Whole page"), Ok(Fit::Page)),
        ("200", "200%", Err(200)),
        ("100", tl!("100% (actual size)"), Err(100)),
        ("75", "75%", Err(75)),
        (CUSTOM, tl!("Other"), Ok(Fit::None)),
    ]
}

/// Opens the dialog on the zoom of the document in front.
pub(super) fn open(app: &mut HaloPdfApp, ctx: &egui::Context) {
    let Some(view) = app.active.and_then(|i| app.views.get(i)) else { return };
    let percent = (view.zoom() * 100.0).round() as i64;
    let fits = |(_, _, to): &(_, _, Result<Fit, i64>)| match to {
        Ok(fit) => *fit != Fit::None && *fit == view.fit(),
        Err(size) => view.fit() == Fit::None && *size == percent,
    };
    let to = choices().iter().find(|choice| fits(choice)).map_or(CUSTOM, |choice| choice.0);
    let mut fields = DialogFields::from_pairs([(TO, to)]);
    fields.set(PERCENT, percent.clamp(ENDS.0, ENDS.1));
    let dialog = HostedParamDialog::new(ctx, KEY, fields, |fields| {
        let options = choices().iter().map(|(key, name, _)| ((*key).to_owned(), (*name).into())).collect();
        let rows = vec![
            Param::new(TO, tl!("Zoom to"), ParamKind::radio(options, Some("100".into()))).stacked_options(),
            Param::new(PERCENT, tl!("Percent"), ParamKind::int(Some(ENDS.0), Some(ENDS.1), 100))
                .unit(UnitKind::Percent)
                .field_chars(5)
                .under_option(CUSTOM)
                .visible_when(TO, CUSTOM),
        ];
        ParamDialog::new(KEY, tl!("Zoom"), rows).values(Bind::bound(fields))
    });
    crate::dialogs::host::open(app, dialog);
}

/// Takes the dialog's answer.
pub(super) fn take(app: &mut HaloPdfApp) {
    let Some(DialogResult::Ok(answer)) = app.dialogs.take_by_id::<HostedParamDialog>(id()) else { return };
    let Some(view) = app.active.and_then(|i| app.views.get_mut(i)) else { return };
    let to = answer.fields.text(TO).unwrap_or(CUSTOM).to_owned();
    let size = match choices().iter().find(|choice| choice.0 == to).map(|choice| choice.2) {
        Some(Ok(fit)) if fit != Fit::None => return view.view.fit = fit,
        Some(Err(size)) => size,
        _ => answer.fields.int(PERCENT).unwrap_or(100),
    };
    view.view.fit = Fit::None;
    view.view.zoom = size.clamp(ENDS.0, ENDS.1) as f64 / 100.0;
}
