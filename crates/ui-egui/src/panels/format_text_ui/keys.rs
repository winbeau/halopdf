//! The keys that format the text being edited, as Word's do. They are the open text's own: while it has the keyboard they
//! come before the app's commands on the same keys (⌘B is New bookmark elsewhere, ⌘1 the actual size), and so they do for the
//! text selected on the page; with the keyboard anywhere else they are the app's. They are bound in the keymap like any command, so a key given to another
//! command there is left to it.

use halopdf_keymap::CommandRef;
use halopdf_text::ui::editor::{TextEditor, TextEditorCommand, TextEditorOutput};
use halopdf_ui::contract::{CommandSet, Props as _, Show as _};
use halopdf_ui::runtime::commands::{CommandChain, bindings, declare_child, take_around};

use super::ribbon::{Alignment, Pick};
use super::{Current, Format, FormatControl, chosen, current, painter, ribbon};
use crate::{HaloPdfApp, QuickTool};

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, CommandSet)]
#[command(prefix = "textFormat", scope = "textFormat", typing)]
pub(crate) enum FormatKey {
    /// Bold, or not.
    #[command(label = "Bold", default = "Cmd+B")]
    Bold,
    /// Italic, or not.
    #[command(label = "Italic", default = "Cmd+I")]
    Italic,
    /// Underlined, or not.
    #[command(label = "Underline", default = "Cmd+U")]
    Underline,
    /// Struck through, or not.
    #[command(label = "Strikethrough", default = "Cmd+Shift+X")]
    Strike,
    /// The next size up.
    #[command(label = "Increase font size", default = "Cmd+Shift+.")]
    Larger,
    /// The next size down.
    #[command(label = "Decrease font size", default = "Cmd+Shift+,")]
    Smaller,
    /// To the left.
    #[command(label = "Align left", default = "Cmd+L")]
    Left,
    /// In the middle.
    #[command(label = "Center", default = "Cmd+E")]
    Center,
    /// To the right.
    #[command(label = "Align right", default = "Cmd+R")]
    Right,
    /// To both sides.
    #[command(label = "Justify", default = "Cmd+J")]
    Justify,
    /// Lines set apart by their size.
    #[command(label = "Single line spacing", default = "Cmd+1")]
    Single,
    /// Lines set apart by twice their size.
    #[command(label = "Double line spacing", default = "Cmd+2")]
    Double,
    /// Lines set apart by one and a half times their size.
    #[command(label = "1.5 line spacing", default = "Cmd+5")]
    OneAndAHalf,
    /// Keeps the format of the text to give to other text.
    #[command(label = "Copy formatting", default = "Cmd+Shift+C")]
    CopyFormat,
    /// Gives the text the format that was copied.
    #[command(label = "Paste formatting", default = "Cmd+Shift+V")]
    PasteFormat,
    /// The Font dialog.
    #[command(label = "Font…", default = "Cmd+D")]
    FontDialog,
}

impl FormatKey {
    /// Every key, in the order the list of shortcuts has them.
    pub(crate) const ALL: [FormatKey; 16] = [
        FormatKey::Bold,
        FormatKey::Italic,
        FormatKey::Underline,
        FormatKey::Strike,
        FormatKey::Larger,
        FormatKey::Smaller,
        FormatKey::Left,
        FormatKey::Center,
        FormatKey::Right,
        FormatKey::Justify,
        FormatKey::Single,
        FormatKey::OneAndAHalf,
        FormatKey::Double,
        FormatKey::CopyFormat,
        FormatKey::PasteFormat,
        FormatKey::FontDialog,
    ];

    /// The key as the keymap has it now, which the user can have changed; `None` when it has none.
    pub(crate) fn chord(self, ctx: &egui::Context) -> Option<halopdf_keymap::Chord> {
        bindings(ctx, &CommandRef::from(self)).into_iter().next().map(|binding| binding.trigger.chord)
    }

    /// What it does, in the interface language.
    pub(crate) fn name(self) -> &'static str {
        match self {
            FormatKey::Bold => tl!("Bold"),
            FormatKey::Italic => tl!("Italic"),
            FormatKey::Underline => tl!("Underline"),
            FormatKey::Strike => tl!("Strikethrough"),
            FormatKey::Larger => tl!("Increase font size"),
            FormatKey::Smaller => tl!("Decrease font size"),
            FormatKey::Left => tl!("Align left"),
            FormatKey::Center => tl!("Center"),
            FormatKey::Right => tl!("Align right"),
            FormatKey::Justify => tl!("Justify"),
            FormatKey::Single => tl!("Single line spacing"),
            FormatKey::Double => tl!("Double line spacing"),
            FormatKey::OneAndAHalf => tl!("1.5 line spacing"),
            FormatKey::CopyFormat => tl!("Copy formatting"),
            FormatKey::PasteFormat => tl!("Paste formatting"),
            FormatKey::FontDialog => tl!("Font…"),
        }
    }

    /// The control that does the same.
    fn control(self) -> Option<FormatControl> {
        Some(match self {
            FormatKey::CopyFormat | FormatKey::PasteFormat | FormatKey::FontDialog => return None,
            FormatKey::Bold => FormatControl::Bold,
            FormatKey::Italic => FormatControl::Italic,
            FormatKey::Underline | FormatKey::Strike => FormatControl::Underline,
            FormatKey::Larger | FormatKey::Smaller => FormatControl::Size,
            FormatKey::Left | FormatKey::Center | FormatKey::Right | FormatKey::Justify => FormatControl::Align,
            FormatKey::Single | FormatKey::Double | FormatKey::OneAndAHalf => FormatControl::LineSpacing,
        })
    }

    /// What it asks for of a text set as `format` says: letters that are only partly bold become bold.
    fn pick(self, format: &Format) -> Option<Pick> {
        let turned = |on: Option<bool>| on != Some(true);
        Some(match self {
            FormatKey::CopyFormat | FormatKey::PasteFormat => return None,
            FormatKey::FontDialog => Pick::FontDialog,
            FormatKey::Bold => Pick::Bold(turned(format.text.bold)),
            FormatKey::Italic => Pick::Italic(turned(format.text.italic)),
            FormatKey::Underline => Pick::Underline(turned(format.text.underline)),
            FormatKey::Strike => Pick::Strike(turned(format.text.strike)),
            FormatKey::Larger => Pick::Step(true),
            FormatKey::Smaller => Pick::Step(false),
            FormatKey::Left => Pick::Align(Alignment::Left),
            FormatKey::Center => Pick::Align(Alignment::Center),
            FormatKey::Right => Pick::Align(Alignment::Right),
            FormatKey::Justify => Pick::Align(Alignment::Justify),
            FormatKey::Single => Pick::LineSpacing(1.0),
            FormatKey::Double => Pick::LineSpacing(2.0),
            FormatKey::OneAndAHalf => Pick::LineSpacing(1.5),
        })
    }
}

/// Shows `editor`, the editor of a text that can be formatted, at `rect`, and notes the keys pressed in it that ask for a
/// format. They are done once the pass has shown the page ([`run`]).
pub(crate) fn show_at(editor: TextEditor<'_>, ui: &mut egui::Ui, rect: egui::Rect, pressed: &mut Vec<FormatKey>) -> TextEditorOutput {
    // An editor with this scope still takes the commands of every text editor.
    declare_child(ui.ctx(), FormatKey::SCOPE, TextEditorCommand::SCOPE);
    let output = editor.command_scope(FormatKey::SCOPE).show_at(ui, rect);
    while let Some((key, _)) = take_around::<FormatKey>(ui.ctx(), output.response.id, &CommandChain::default()) {
        pressed.push(key);
    }
    output
}

/// Whether the keys of Format text are for the text selected on the page: it has no editor that would take them.
fn selection_has_keys(app: &mut HaloPdfApp, ctx: &egui::Context) -> bool {
    if app.quick_tool != QuickTool::Select || app.modal_open() || app.palette_open || crate::menus::text_editing(ctx) {
        return false;
    }
    if chosen::is_behind(app) {
        chosen::follow(app, false);
    }
    let Some((view, _)) = app.active_ids() else { return false };
    let Some(shown) = app.views.get(view) else { return false };
    let open = shown.session.line_editor.is_some() || shown.session.content.draft.is_some() || shown.session.content.selected.is_some();
    !open && (shown.all_text_active() || chosen::of(app, view).is_some())
}

/// Does what `key` asks for of the text selected on the page, or says why that text can't have it. A key that only shows the page
/// another way in the rest of the app does that where the text can't change. Whether it was taken.
fn press_on_selection(app: &mut HaloPdfApp, ctx: &egui::Context, key: FormatKey) -> bool {
    let Some(why) = chosen::why_not(app) else {
        if let Some(view) = app.active_ids().and_then(|(view, _)| app.views.get_mut(view)) {
            view.session.format_keys.push(key);
        }
        return true;
    };
    let chord = key.chord(ctx);
    let shows = halopdf_engine::commands::COMMANDS.iter().filter(|spec| spec.id.starts_with("view.") || spec.id == "file.properties");
    let bound = |id: &str| bindings(ctx, &CommandRef::new(id)).into_iter().any(|binding| Some(binding.trigger.chord) == chord);
    if shows.into_iter().any(|spec| bound(spec.id)) {
        return false;
    }
    app.notify(why);
    true
}

/// The key press that `event` is, with the modifiers `held`. The platform sends its copy and its paste for ⌘⇧C and ⌘⇧V, too.
fn press_of(event: &egui::Event, held: egui::Modifiers) -> Option<egui::Event> {
    let stands = |key| egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: held };
    match event {
        egui::Event::Copy if held.shift => Some(stands(egui::Key::C)),
        egui::Event::Paste(_) if held.shift => Some(stands(egui::Key::V)),
        egui::Event::Key { pressed: true, modifiers, .. } if modifiers.command || modifiers.mac_cmd || modifiers.ctrl => Some(event.clone()),
        _ => None,
    }
}

/// Takes the keys of Format text out of `raw` while they are for the text selected on the page.
pub(crate) fn take_presses(app: &mut HaloPdfApp, ctx: &egui::Context, raw: &mut egui::RawInput) {
    let mut held = ctx.input(|i| i.modifiers);
    let mut presses = Vec::new();
    for (n, event) in raw.events.iter().enumerate() {
        if let egui::Event::ModifiersChanged(now) = event {
            held = *now;
        }
        presses.extend(press_of(event, held).map(|press| (n, press)));
    }
    if presses.is_empty() || !selection_has_keys(app, ctx) {
        return;
    }
    let os = halopdf_ui::runtime::windows::os_of(ctx);
    let mut layout = halopdf_keymap::Layout::new();
    layout.set_latin(raw.keyboard_layout_is_latin);
    let bound: Vec<_> = FormatKey::ALL.into_iter().filter_map(|key| Some((key, key.chord(ctx)?))).collect();
    let mut taken = Vec::new();
    for (n, press) in presses {
        let Some(input) = halopdf_keymap::KeyInput::from_egui(&press, os) else { continue };
        let key = bound.iter().find(|(_, chord)| layout.matches(chord, &input, os)).map(|(key, _)| *key);
        if key.is_some_and(|key| press_on_selection(app, ctx, key)) {
            taken.push(n);
        }
    }
    let mut n = 0;
    raw.events.retain(|_| {
        n += 1;
        !taken.contains(&(n - 1))
    });
}

/// Whether a key that ran `command` is one of Format text's for the text selected on the page, which it then is. The Mac's menu
/// bar takes the keys of its commands before the window does.
pub(crate) fn stands_for(app: &mut HaloPdfApp, ctx: &egui::Context, command: &CommandRef) -> bool {
    let chords: Vec<_> = bindings(ctx, command).into_iter().map(|binding| binding.trigger.chord).collect();
    let Some(key) = FormatKey::ALL.into_iter().find(|key| key.chord(ctx).is_some_and(|chord| chords.contains(&chord))) else { return false };
    selection_has_keys(app, ctx) && press_on_selection(app, ctx, key)
}

/// Does what the keys pressed in the text of view `view` ask for, each one change, and what Format painter was put on. A key
/// for something the text can't have says why.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize) {
    painter::run(app, ctx, view);
    #[cfg(not(target_arch = "wasm32"))]
    super::preview::poll(app, ctx, view);
    super::room::run(app, ctx, view);
    if app.views.get_mut(view).is_some_and(|v| std::mem::take(&mut v.session.wants_select)) {
        app.quick_tool = QuickTool::Select;
        ctx.request_repaint();
    }
    if let Some(pick) = app.views.get_mut(view).and_then(|v| v.session.format_pick.take()) {
        ribbon::run(app, ctx, pick);
    }
    let pressed = app.views.get_mut(view).map(|v| std::mem::take(&mut v.session.format_keys)).unwrap_or_default();
    for key in pressed {
        let Some(Current { target, format, .. }) = current(app).filter(|now| now.view == view) else { return };
        if let Some(why) = key.control().and_then(|control| ribbon::why_off(&target, control)) {
            app.notify(why);
            continue;
        }
        match (key, key.pick(&format)) {
            (_, Some(pick)) => ribbon::run(app, ctx, pick),
            (FormatKey::CopyFormat, None) => painter::copy_key(app),
            (_, None) => painter::paste_key(app, ctx),
        }
    }
}
