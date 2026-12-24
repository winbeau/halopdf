//! The keys that format the text being edited, as Word's do. They are the open text's own: while it has the keyboard they
//! come before the app's commands on the same keys (⌘B is New bookmark elsewhere, ⌘1 the actual size), and with the
//! keyboard anywhere else they are the app's. They are bound in the keymap like any command, so a key given to another
//! command there is left to it.

use craft::text::ui::editor::{TextEditor, TextEditorCommand, TextEditorOutput};
use craft::ui::contract::{CommandSet, Props as _, Show as _};
use craft::ui::runtime::commands::{CommandChain, declare_child, take_around};

use super::ribbon::{Alignment, Pick};
use super::{Current, Format, FormatControl, current, painter, ribbon};
use crate::HaloPdfApp;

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
    pub(crate) fn chord(self, ctx: &egui::Context) -> Option<craft::keymap::Chord> {
        craft::ui::runtime::commands::bindings(ctx, &craft::keymap::CommandRef::from(self)).into_iter().next().map(|binding| binding.trigger.chord)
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

/// Does what the keys pressed in the text of view `view` ask for, each one change, and what Format painter was put on. A key
/// for something the text can't have says why.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize) {
    painter::run(app, ctx, view);
    #[cfg(not(target_arch = "wasm32"))]
    super::preview::poll(app, ctx, view);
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
