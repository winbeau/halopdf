//! What is picked at a caret, as Word has it: it is for the letters typed next, and for no others. The paragraph remembers
//! which of its letters were typed in a format of their own until they go on the page with it.

use std::ops::Range;

use halopdf_engine::text_script::Script;
use halopdf_engine::{FontFamily, FontSource, LetterFonts, RangeStyle, TextFormat, TextPaint};
use halopdf_text::ui::editor::EditKind;

use super::LineEditor;

/// A format for letters, value by value, and what its font is called.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub(crate) paint: TextPaint,
    pub(crate) font: Option<String>,
}

impl Look {
    /// This look, with what `other` says in place of its own.
    pub(crate) fn with(&self, other: &Look) -> Look {
        let (own, new) = (&self.paint, &other.paint);
        let (fonts, font) = if new.fonts.is_empty() { (&own.fonts, &self.font) } else { (&new.fonts, &other.font) };
        let paint = TextPaint {
            fonts: fonts.clone(),
            size: new.size.or(own.size),
            color: new.color.or(own.color),
            bold: new.bold.or(own.bold),
            italic: new.italic.or(own.italic),
            underline: new.underline.or(own.underline),
            strike: new.strike.or(own.strike),
            char_spacing: new.char_spacing.or(own.char_spacing),
            scale: new.scale.or(own.scale),
            ..TextPaint::default()
        };
        Look { paint, font: font.clone() }
    }

    /// The change that gives the letters in `range` this look, on top of what `other` asks for them.
    fn on(&self, range: Range<usize>, other: Option<&RangeStyle>) -> RangeStyle {
        let (paint, other) = (&self.paint, other.cloned().unwrap_or_default());
        let in_font = other.family.is_some() || other.resource.is_some() || !other.fonts.is_empty();
        RangeStyle {
            range,
            fonts: if in_font { other.fonts } else { paint.fonts.clone() },
            size: other.size.or(paint.size),
            color: other.color.or(paint.color),
            bold: other.bold.or(paint.bold).filter(|_| other.family.is_none()),
            italic: other.italic.or(paint.italic).filter(|_| other.family.is_none()),
            underline: other.underline.or(paint.underline),
            strike: other.strike.or(paint.strike),
            char_spacing: other.char_spacing.or(paint.char_spacing),
            scale: other.scale.or(paint.scale),
            ..other
        }
    }

    /// The standard family it is in, if it is.
    pub(super) fn family(&self) -> Option<FontFamily> {
        match self.paint.fonts.other {
            Some(FontSource::Standard(family)) => Some(family),
            _ => None,
        }
    }

    /// `format`, of letters that then took this look.
    pub(super) fn over(&self, format: TextFormat) -> TextFormat {
        let paint = &self.paint;
        TextFormat {
            font: self.font.clone().map(|name| (String::new(), name)).or(format.font),
            size: paint.size.or(format.size),
            color: paint.color.or(format.color),
            bold: paint.bold.or(format.bold),
            italic: paint.italic.or(format.italic),
            underline: paint.underline.or(format.underline),
            strike: paint.strike.or(format.strike),
            char_spacing: paint.char_spacing.or(format.char_spacing),
            scale: paint.scale.or(format.scale),
        }
    }
}

/// Letters that were typed in a look of their own: which bytes of the text they are.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dressed {
    pub(crate) range: Range<usize>,
    pub(crate) look: Look,
}

/// What was picked at the caret, for the letters typed next. It holds until the caret moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Typing {
    pub(crate) look: Look,
    /// Raised or lowered characters are typed.
    pub(crate) script: Option<Script>,
}

/// The letters `dressed`, once `came` bytes in `look` stand where `gone` was.
fn follow(dressed: &[Dressed], gone: &Range<usize>, came: usize, look: Option<Look>) -> Vec<Dressed> {
    let moved = |at: usize| at - gone.end + gone.start + came;
    let mut out: Vec<Dressed> = Vec::with_capacity(dressed.len() + 1);
    let mut add = |range: Range<usize>, look: &Look| {
        if range.is_empty() {
            return;
        }
        match out.last_mut().filter(|last| last.range.end == range.start && last.look == *look) {
            Some(last) => last.range.end = range.end,
            None => out.push(Dressed { range, look: look.clone() }),
        }
    };
    let new = gone.start..gone.start + came;
    let before = dressed.iter().filter(|own| own.range.start < gone.start);
    before.for_each(|own| add(own.range.start..own.range.end.min(gone.start), &own.look));
    if let Some(look) = &look {
        add(new, look);
    }
    let after = dressed.iter().filter(|own| own.range.end > gone.end);
    after.for_each(|own| add(moved(own.range.start.max(gone.end))..moved(own.range.end), &own.look));
    out
}

/// The changes `asked` over the looks letters were typed in, which hold for what those say nothing of.
pub(super) fn laid_over(dressed: &[Dressed], asked: Vec<RangeStyle>) -> Vec<RangeStyle> {
    if dressed.is_empty() {
        return asked;
    }
    let ranges = dressed.iter().map(|own| &own.range).chain(asked.iter().map(|style| &style.range));
    let mut edges: Vec<usize> = ranges.flat_map(|range| [range.start, range.end]).collect();
    edges.sort_unstable();
    edges.dedup();
    let piece = |edge: &[usize]| {
        let &[from, to] = edge else { return None };
        let typed = dressed.iter().find(|own| own.range.contains(&from));
        let style = asked.iter().find(|style| style.range.contains(&from));
        match (typed, style) {
            (Some(own), style) => Some(own.look.on(from..to, style)),
            (None, Some(style)) => Some(RangeStyle { range: from..to, ..style.clone() }),
            (None, None) => None,
        }
    };
    edges.windows(2).filter_map(piece).collect()
}

impl LineEditor {
    /// Whether nothing is selected: what is picked for letters then is for the ones typed next.
    pub(crate) fn at_caret(&self) -> bool {
        self.selection.is_some_and(|selection| selection.is_empty())
    }

    /// Whether letters were typed in a look of their own that the page hasn't got yet.
    pub(crate) fn has_dressed_letters(&self) -> bool {
        !self.typed.is_empty()
    }

    /// What was picked at the caret.
    pub(crate) fn typing(&self) -> Option<&Typing> {
        self.typing.as_ref()
    }

    /// Takes `look` for the letters typed next, beside what was picked for them before.
    pub(crate) fn type_in(&mut self, look: &Look) {
        let typing = self.typing.get_or_insert_default();
        typing.look = typing.look.with(look);
    }

    /// Whether the letters typed next are raised, or lowered.
    pub(crate) fn type_script(&mut self, script: Option<Script>) {
        self.typing.get_or_insert_default().script = script;
    }

    /// The caret went elsewhere: what is typed there looks like the letters around it.
    pub(super) fn caret_moved(&mut self) {
        self.typing = None;
    }

    /// The look of their own that letters at byte `at` were typed in, or that a letter typed there takes from the one before it.
    pub(super) fn look_at(&self, at: &Range<usize>) -> Option<&Look> {
        let inside = self.typed.iter().find(|own| own.range.contains(&at.start)).filter(|_| !at.is_empty());
        let first = self.text.get(..at.start).is_none_or(|before| before.is_empty() || before.ends_with('\n'));
        let beside = self.typed.iter().find(|own| own.range.start < at.start && at.start <= own.range.end);
        let next = || self.typed.iter().find(|own| own.range.start == at.start).filter(|_| first);
        inside.or(beside).or_else(next).map(|own| &own.look)
    }

    /// What `text` is as it is typed: raised or lowered, when that was picked.
    pub(super) fn as_typed(&self, text: &str, kind: EditKind) -> String {
        match self.typing.as_ref().and_then(|typing| typing.script).filter(|_| kind != EditKind::Composing) {
            Some(script) => text.chars().map(|c| script.form(c).unwrap_or(c)).collect(),
            None => text.to_owned(),
        }
    }

    /// The bytes `gone` of the text are to become `came` others: which letters have a look of their own then.
    pub(super) fn typed_over(&self, gone: &Range<usize>, came: usize) -> Vec<Dressed> {
        let own = self.look_at(gone).cloned();
        let picked = self.typing.as_ref().map(|typing| &typing.look).filter(|look| **look != Look::default());
        let look = match picked {
            Some(look) => Some(own.unwrap_or_default().with(look)),
            None => own,
        };
        follow(&self.typed, gone, came, look)
    }

    /// The parts of bytes `range` of the text, each with the look of its own its letters were typed in.
    pub(super) fn parts(&self, range: &Range<usize>) -> Vec<(Range<usize>, Option<&Look>)> {
        let mut out = Vec::new();
        let mut at = range.start;
        for own in self.typed.iter().filter(|own| own.range.start < range.end && own.range.end > range.start) {
            let (from, to) = (own.range.start.max(range.start), own.range.end.min(range.end));
            if at < from {
                out.push((at..from, None));
            }
            out.push((from..to, Some(&own.look)));
            at = to;
        }
        if at < range.end || out.is_empty() {
            out.push((at..range.end, None));
        }
        out
    }

    /// Turns what was picked for letters into what is typed next; the paragraph's own letters keep what they have.
    pub(crate) fn type_next(&mut self) {
        let (look, was, extras, had) = (&self.look, &self.look0, self.extras, self.extras0);
        let turned = |is: bool, was: bool| (is != was).then_some(is);
        let moved = |is: f64, was: f64| (is != was).then_some(is);
        let page_font = self.font_resource.clone().map(FontSource::Page);
        let family = (look.family != was.family || self.family_chosen).then_some(look.family);
        let named = |font: &FontSource| match font {
            FontSource::Standard(family) => Some(family.label().to_owned()),
            _ => self.font_name.clone(),
        };
        let font = self.font_file.clone().map(FontSource::File).or(page_font).or(family.map(FontSource::Standard));
        let picked = Look {
            font: font.as_ref().and_then(named),
            paint: TextPaint {
                fonts: font.map(LetterFonts::all).unwrap_or_default(),
                size: (self.size_chosen || look.size != was.size).then_some(look.size),
                color: (self.color_chosen || look.color != was.color).then_some(look.color),
                bold: turned(look.bold, was.bold),
                italic: turned(look.italic, was.italic),
                underline: turned(extras.underline, had.underline),
                strike: turned(extras.strike, had.strike),
                char_spacing: moved(extras.char_spacing, had.char_spacing),
                scale: moved(extras.scale, had.scale),
                ..TextPaint::default()
            },
        };
        if picked != Look::default() {
            self.type_in(&picked);
        }
        self.look = halopdf_engine::AddedText { align: self.look.align, aligns: std::mem::take(&mut self.look.aligns), ..self.look0.clone() };
        let (line_spacing, paragraph_spacing) = (self.extras.line_spacing, self.extras.paragraph_spacing);
        self.extras = super::Extras { line_spacing, paragraph_spacing, ..self.extras0 };
        self.forget_picks();
    }

    /// How all of the paragraph's letters are set, whatever is selected.
    pub(crate) fn all_letters(&self) -> TextFormat {
        let all = super::TextSelection::new(0, self.text.chars().count());
        LineEditor { selection: Some(all), ..self.clone() }.letters(&[]).0
    }

    /// Whether something was picked for the paragraph as a whole.
    pub(crate) fn changes_paragraph(&self) -> bool {
        let spacing = |extras: &super::Extras| (extras.line_spacing, extras.paragraph_spacing);
        self.look.align != self.look0.align || self.look.aligns != self.look0.aligns || spacing(&self.extras) != spacing(&self.extras0)
    }

    /// The paragraph with its text and the looks its letters were typed in, and nothing else that was picked.
    pub(crate) fn as_was_typed(&self) -> LineEditor {
        let mut own = self.clone();
        (own.look, own.extras) = (own.look0.clone(), own.extras0);
        own.forget_picks();
        own
    }

    /// Takes over what was picked for the paragraph as a whole in `other`.
    pub(crate) fn take_paragraph_picks(&mut self, other: &LineEditor) {
        self.look.align = other.look.align;
        self.extras.line_spacing = other.extras.line_spacing;
        self.extras.paragraph_spacing = other.extras.paragraph_spacing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(on: bool) -> Look {
        Look { paint: TextPaint { bold: Some(on), ..TextPaint::default() }, font: None }
    }

    fn dressed(range: Range<usize>, look: &Look) -> Dressed {
        Dressed { range, look: look.clone() }
    }

    #[test]
    fn looks_follow_what_is_typed_around_them() {
        let own = [dressed(4..8, &bold(true))];
        let is = |gone: Range<usize>, came: usize, look: Option<Look>| {
            follow(&own, &gone, came, look).into_iter().map(|own| (own.range, own.look.paint.bold == Some(true))).collect::<Vec<_>>()
        };
        assert_eq!(is(0..0, 3, None), [(7..11, true)], "before them");
        assert_eq!(is(8..8, 2, Some(bold(true))), [(4..10, true)], "after them, in their look");
        assert_eq!(is(8..8, 2, Some(bold(false))), [(4..8, true), (8..10, false)], "after them, in another");
        assert_eq!(is(6..6, 1, None), [(4..6, true), (7..9, true)], "plain ones among them");
        assert_eq!(is(2..6, 0, None), [(2..4, true)], "some of them deleted");
        assert_eq!(is(4..8, 0, None), [], "all of them");
        assert_eq!(is(9..12, 0, None), [(4..8, true)], "others");
    }

    #[test]
    fn a_change_of_selected_letters_leaves_the_rest_of_their_looks() {
        let red = [0.7, 0.0, 0.0];
        let typed = [dressed(2..6, &bold(true))];
        let asked = vec![RangeStyle { range: 4..9, color: Some(red), ..RangeStyle::default() }];
        let is: Vec<_> = laid_over(&typed, asked).into_iter().map(|style| (style.range, style.bold, style.color)).collect();
        assert_eq!(is, [(2..4, Some(true), None), (4..6, Some(true), Some(red)), (6..9, None, Some(red))]);
        let plain = vec![RangeStyle { range: 0..9, bold: Some(false), ..RangeStyle::default() }];
        assert!(laid_over(&typed, plain).iter().all(|style| style.bold == Some(false)), "what is asked for wins");
    }
}
