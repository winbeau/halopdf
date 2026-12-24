# Editing existing text and source subsets

In **Edit text and images**, text drawn inside a Form XObject (grouped artwork) is edited
with one click: clicking its text prepares that page in an undoable **Prepare grouped text**
step and opens the paragraph clicked for typing. Nothing is prepared while pages are only
shown or scrolled. A drag still moves the selected group as a whole; a click on grouped
artwork that preparation wouldn't open (a logo, a refused group) selects it as before, and
changes nothing. To select a text group for moving, right-click it. While a paragraph is open
or another edit is waiting, the click selects the group instead, as before; the next click
prepares it. The group's original operators, clip, placement and resources become page
content; shared forms on other pages stay unchanged. Ungroup (the artwork's right-click menu)
draws one placement in place with the same code. Headless callers use `text_prepare`, then
list `text_paragraphs` and call `text_edit`.
This edits existing glyph operators; it adds neither a cover rectangle nor an Add Text box.
Preparation refuses knockout/blended groups, groups that blend in a colour space other than
the page group's (DeviceRGB on a page that names none), forms whose default
colour spaces differ from the page's, tagged forms, forms drawn inside text objects or
unfinished paths, groups whose nested content can't be checked and unreadable content. Forms
that draw only images or vector artwork are left grouped. Decoding is capped at 16 MiB, 64
placements and eight expansion levels per page; text grouped deeper is reported. Unsupported
groups remain intact: `text_prepare` lists each with its reason, and the repair log records
them when the page is prepared. A narrowly fingerprinted legacy THSarabunPSK exporter map can
also be repaired in copied page fonts, only when every glyph the subset kept advances as its
assumed Thai character does; `text_prepare` repairs it also for text that was never grouped,
and the repair log records both preparation and map recovery.

Press on a text region in **Edit a PDF → Edit text and images**: it opens at once with the caret at the
letter pressed, and a drag selects from there, as in Word (`crates/ui-egui/src/tools/edit_text_ui/press.rs`).
With changes in another paragraph those are applied first, and the letters dragged over are selected in the
one that opens. The frame around the letters is for the paragraph: a drag above or below them moves it, one at
its sides sets its width, and a click selects its box, which Delete removes and the arrow keys move. On a page
turned by a quarter the frame moves it on all four sides. Recognized words lie unseen over the picture that
shows them: nothing moves them alone, by the frame, the keys or with other text, and the app says why; selected
together with their picture they move with it.

With the keyboard, Tab goes from paragraph to paragraph, on the page and on to the next ones, and each shows its
frame; Enter opens it, Escape comes back to the frame, and from there Escape puts the tool down. Past the last
paragraph Tab goes on to the rest of the window.

One editor contains its
source rows and mixed styles. Embedded TrueType and OpenType/CFF faces are used in memory;
source font programs, colour, size and baseline anchors stay intact. A textless preview
prevents a second copy underneath. The frame shows the live extent as text grows or shrinks.
Typing changes only the letters typed (`crates/edit/src/text_regions/in_place.rs`): the others keep
their font, codes, kerning and word gaps, upright or turned. What follows on the row moves by the
difference. A row that gets too long narrows its word gaps, those after the change first; a row whose
neighbours end unevenly may stick out a little, as far as the next row's first word still wouldn't have
fitted on it; else its last words go on in the next row, and so on down the paragraph
(`crates/edit/src/text_regions/in_place/flow.rs`), with a new row at its end when it needs one. A row
that ends more than two letter sizes short of the column takes words of the next ones. A smaller hole
stays, so that a small change moves nothing else; in justified text every row that got other words is stretched to the
edge again. Words keep their glyphs as they move; a hyphen that
only parted a word at the end of a row goes when the word is whole again. Changed rows of a justified
paragraph are stretched to its edge again, and those of a centred one keep its middle. Where that can't
be done (another number of rows, right-to-left or contextual scripts, a background painted between the
rows), the paragraph is laid out again: rows an edit doesn't reach keep their original operators, and the
others are set from their characters, without the original kerning. So they are, too, when formatting a
selection or the whole paragraph, or changing its width or position. A paragraph begun with Return is set
in as the one it was typed in.

A row that stands by itself (a cell, a heading, an entry of a list) grows from where it is held: a number
at the right edge of its column, a heading over its middle, other text at its left
(`crates/edit/src/text_regions/cells.rs`). The rules of a table around it tell that, and the rows above and
below it. In a cell, or beside other text, it is made narrower, by up to 30 %, before it goes on in a row
of its own.

What is typed is drawn as the page will have it (`Document::text_draft`): the draft is applied to a copy of
the document, the paragraph alone is drawn from that over the page without it, and the caret stands where
its letters are. Where that takes more than a quarter of a second, for turned and right-to-left text, and
while letters are typed in another font file, the editor lays the text out itself, as before.

When a paragraph that got longer runs over what is below it, the note about that offers to move what is
below down (`crates/edit/src/text/room.rs`): text, pictures, rules, clips and links under the paragraph,
but not the footer, in one step with the edit. It is refused, with the reason, on turned pages, where
something reaches across the place (a frame, a table), where a column beside it would be torn, and where
the page has no room at its end. What is drawn up against something that moves goes with it, so a table
moves whole. Text that comes to lie over a picture, a rule or a fill is told as text over text is.

macOS also writes a justified row of Chinese in many text objects, some of which begin right where the one
before them ends. In writing without spaces such pieces are one row; two labels in other writing that touch
stay two.

A row put in below a paragraph is written after it, and all of its rows keep their operators. macOS writes
a character whose glyph would read as a radical, and a tab, in a sequence of its own whose `/ActualText`
says what it is: such rows are changed in place too, and the sequence of one that changes says what is
there now.

Replace all draws letters the paragraph's font lacks in a font like it, as typing them does, and says so in
its message. In writing without spaces it finds a word that is parted at the end of a row.

Letters that change width, by their size, font or weight, change where the rows end. From the first
row that changes, the words are shared out over the rows again (`crates/edit/src/text_regions/reflow.rs`):
rows above it stay, a row is as high as its largest letter needs, and a paragraph's own ends stay ends.
Each row end is written as `/PCSoft` or `/PCHard`, with the width of the column in ems, so that as many
steps smaller as larger give the same rows again. Rows that end where a program broke them without a
mark are told by the space left on them; a column narrower than eight letters is taken for a list and
keeps its rows. Refilled rows of a justified paragraph aren't stretched to the edge.

Many programs draw each row in a clip of its own, some a little higher than the row. Rewritten text is
drawn outside the clips it doesn't fit in (`crates/edit/src/text/clips.rs`): the open levels are closed
with `Q`, the text is drawn with the state they had, and they are opened again after it, so its place
among the page's other content and its marks stay. A clip that cuts the text already, and one the page
begins with, is there to hide something and isn't left; a change that would hide more of the text there
is refused, and nothing changes.

Bold and italic keep the font: the bold of the same family that is on the page, else an installed one a
document may carry, else the font's own letters with an outline of 0.035 em (`2 Tr`) or leaning by 12
degrees. An outline as thin as that in the letters' own colour is read as bold, also when another program
wrote it, and can be taken off again. Only the standard fonts, which every viewer has in all styles, are
changed for their bold.

Add Text also opens existing text when it is clicked; a blank-space click starts a new item.
Both text tools retype an added text item with one click. Draft boxes grow to the page edge
before wrapping, and the saved item uses that width. A single visual source row grows across font/style boundaries;
multi-row paragraphs retain their existing wrap width. Retyping uses a preview with only
that added item's old drawing removed, so deleted draft characters do not show underneath.

A subset font contains only some of the original face's glyphs. A new character cannot be
reconstructed from a glyph the PDF does not contain. **Load font…** imports an openly licensed,
embeddable standalone `.ttf` or `.otf` face. **Installed fonts…** discovers eligible user-installed
faces on request, off the UI thread; the document-font menu selects resources already on the
page. Select **Keep source fonts** to preserve each run's original face. A matching full face
completes its subsets automatically, including new Chinese characters. When the PDF itself embeds
the complete program of a paragraph's font (not a subset) and its licence allows editable
embedding, a character the font's encoding can't show is drawn with that same program. A
character no available face has is refused with an error that names it, and a CJK character
without a craft-fonts build says so. Replacement text takes the craft-fonts face of its own
language when it can draw all of it: the Japanese faces (BIZ UDPGothic, BIZ UDMincho, Shippori
Mincho), or the Korean one (NanumGothic) for text with Hangul. Then comes the bundled Inter face
(`assets/fonts`) for the Latin, Greek and Cyrillic letters those lack (Uzbek `қизил`, Kazakh
`әже`): that face needs no build input, so these work in every build, the web one included. After
it come the other languages' faces, so Simplified Chinese that the Japanese faces lack (`欢`) is
drawn by Noto Sans CJK SC or LXGW WenKai Lite.

Letters that stand in are as heavy as the text: a face that has no bold is drawn with the outline that
**Bold** gives other letters, in a font whose name says bold.

A Latin, Greek or Cyrillic letter the paragraph's font lacks comes from, in this order: another part of
the same font on the page; a complete program of it; the font itself if it is installed, which has to
draw the letters the page has the same way, not just have its name; the usual text font installed that
draws them most alike, at the size that makes them as large; and a standard font. A subset can give a
letter a code and a width and leave its glyph out, as LaTeX's do, so the glyph is looked at. Letters from
the installed font itself are added under its name, so that the line still reads as one font; from any
other the edit says which font it used.

New Chinese characters come first from a font installed on the Mac: the paragraph's own if it is
there, else one that looks like it (Song, Hei, Kai or Fangsong, in the same weight). Only a font whose
permissions let an editable document carry it is used, and only the glyphs typed go into the file. Text
with kana, or in a Japanese or Korean font, keeps to the faces above; text in a Chinese font without an
installed match takes the bundled Chinese face before the Japanese ones, so that one line does not mix
the two.

Add text, headers and footers, text watermarks and text-box comments write Chinese, Japanese and
Korean with the same craft-fonts faces, in the same order of languages (the Japanese faces; the
Korean one for text with Hangul; one face for the whole text when a single face has every
character, so a text keeps one look), with a serif asking for the Mincho first. The glyphs the text
uses are written as a Type 3 font with a ToUnicode map, so the file needs no font file and no
installed font to reopen, print and copy the same. Add text wraps CJK between characters, never
before a closing mark or after an opening one. The Latin that WinAnsiEncoding holds stays in the
item's standard font, and Greek and Cyrillic come from the bundled Inter face. A character no
bundled face has is refused with its name. Form fields, redaction overlay text, typed signatures
and documents created from text still draw only Western European, Greek and Cyrillic letters and
refuse CJK (or, for form fields and comments, keep the text and warn that its appearance shows `?`).

Choosing another face
is explicit. Fonts with restricted embedding, unsupported collections, excluded families or
no open-licence declaration are refused. Interface fallback fonts are never exported.

The full selected program, glyph mappings, widths and Unicode text are embedded in the PDF.
Saving and reopening therefore needs no locally installed font. Editing the same text again
reuses the font resource the page already has, and every resource made from one program
shares a single copy of it. The Type 3 fonts generated for Japanese or Hebrew characters the
page's fonts lack are made anew by each edit; after an edit, those nothing on the page shows any
more leave the page's resources, unless some content that could name them can't be read.
Original subset bytes are
preserved. Optional matching faces from `CRAFT_FONTS_DIR` can also complete source subsets;
this works only when that build input actually contains the full face. This change does not
add a font binary or change the release font pin. Fonts shared by releases belong in
`storytold/craft-fonts` under the repository's asset rules.

With **Keep source fonts**, an upright single-style paragraph can combine its source font
with a fallback even when the replacement has no explicit line break (#2750), and so can a justified
or a turned one. A font split into several resources is one font there. Characters
the source can draw keep that font and its advances; only missing characters enter the
generated Type 3 fonts, in batches. Wrapping and alignment measure both faces, including
character spacing and horizontal scaling. Explicit family/weight changes and the existing
right-to-left and visual-order paths retain their selection rules. The styled-path
fallback grouping below remains independent of this single-style path.

**Keep source fonts** retains the existing Thai family, weight and point size. For legacy
THSarabunPSK subsets, HaloPDF reconstructs an editor-only Unicode cmap from the PDF's
Unicode and CID-to-glyph maps. HarfRust uses the retained Thai positional glyphs, and the
saved text refers to the original PDF font resources. Several subsets of the same exact
face can supply Thai and punctuation glyphs, including a Thai run whose clusters are split
across subsets, and a subset whose glyph for a character is empty is skipped; Regular and
Bold stay separate. Source font
programs are never modified or replaced. Text settings, including character/word spacing,
horizontal scale, rise, color and paint mode, remain in the PDF text state.

A source subset that lacks a needed contextual glyph produces an error asking for the
complete original face or an explicit replacement. Cross-family replacement requires an
explicit choice. The document-font menu offers **Noto Sans Thai**: pass its `text_fonts`
resource (normally `builtin:thai`) as `text_edit.font_resource` or a range's `font_resource`. This replacement
requires the optional craft-fonts Thai input and currently uses Regular. A matching Noto
subset can still be completed by that same bundled family when it is Regular and upright; a
subset its name or descriptor marks bold or italic needs an explicit replacement.

The bundled variable Thai face is written as bounded Type 3 glyph outlines, with shaped
vowel/tone positions and logical Unicode text, rather than embedded as a static font.
Saved paragraphs can be reopened and edited again without installing a font. Modern Thai
shaping of vowels and tone marks uses the source's GPOS mark positioning (a `mark` or `mkmk` feature in the script and language system the shaper
selects for Thai, not just a GPOS table); GSUB substitution is optional, as specified by
[the OpenType Thai model](https://learn.microsoft.com/en-us/typography/script-development/thai).
Verified legacy Thai PUA fonts use positional substitutions instead of requiring GPOS; their
alternates are used only when each kept one has a mark's zero advance (or, for the two
consonant forms, an advance) and, where the PDF's own map names its character, the character
that alternate stands for. A THSarabunPSK program with its own Thai mark
positioning, such as a complete face loaded with Load font, is shaped by that layout instead,
still in its own codes. One without it takes the legacy path only when every Thai glyph it keeps
is where the legacy glyph order puts it, and is otherwise shaped as an ordinary source font. A
subset needs only the glyphs its new text uses. When no subset can show the new text in its
existing codes, a complete program of the same face and style (one added with Load font, CFF
included) shapes the whole span with its own layout, Latin rows too, rather than the edit being
refused; a Regular program never completes text the source marks bold or italic.
Mixed contextual style runs and dictionary word segmentation remain limited. No font binary
or release pin changes are needed.

When mixed-style text needs outline fallback, characters using the same actual fallback face
share Type 3 fonts, with at most 240 distinct glyphs per font. Adjacent characters with the same
font and source style are written as one run. Latin characters that the source font can encode
stay in it; Japanese serif/sans and weight choices remain separate. More than 240 missing glyphs
use additional fonts; a styled paragraph needing more than 15,360 distinct fallback glyphs is
refused with an error. Unsupported glyphs are refused before fallback objects are written.
This does not expand glyph coverage, shape mixed contextual runs or remove old unused fonts
when editing again. The single-style Keep source fonts path above has its own fallback grouping.

Rewrapped Chinese and Japanese text, which has no spaces between words, may break between any
two characters. A row never begins with closing punctuation, a closing bracket or quote, a small
kana or the prolonged sound mark, and never ends with an opening bracket or quote or a currency
sign before an amount: the line-start and line-end rules of JIS X 4051, as in Unicode line
breaking (UAX #14). Latin words inside such text are not split. Korean and Thai still break only
at spaces.

Text pasted from a browser or a word processor often carries an invisible break instead of a
newline. Every Unicode row break starts a new row: U+2028 LINE SEPARATOR, U+2029 PARAGRAPH
SEPARATOR, U+0085 NEXT LINE, the vertical tab, the form feed and the information separators
(U+001C to U+001E), alongside the carriage return and the newline. These move the text down a
row rather than being looked up in a font, so a paste no longer fails because no face has an
outline for them. Other white space is still written as one space.

Text selected on the page with the Select tool takes a format as it is
(`crates/ui-egui/src/panels/format_text_ui/chosen.rs`): the ribbon shows how it is set, and the first
change opens its paragraph with the same letters selected. The glyphs of the page's text layer are found
among the letters of its paragraphs by where they are and by the letters beside them
(`crates/engine/src/selected_text.rs`). A selection over several paragraphs of a page changes all of them in one
step and stays for the next change. The controls are off, and say why, for a selection over several pages, a
column or parts of a table's rows, recognized words, text in grouped artwork, and a protected document. Three
clicks with the Select tool take a paragraph. Two take a word: in Chinese and Japanese that is one of ICU4X's
dictionary, or what `crates/edit/src/words.rs` puts together of characters it doesn't know.

Select text within the editor before changing size, colour, font, underline or spacing to
format that selection. Automation supports up to 1024 disjoint UTF-8 byte ranges with the
same properties; invalid or overlapping ranges fail atomically. Untouched source formatting
survives. OpenType shaping uses the selected/source face's substitution and positioning
rules, preserves marks and ligatures, and applies Unicode bidi ordering for a single face.
Each shaped run is one text object: its glyphs are shown in one `TJ` array whose adjustments
place each glyph where shaping put it, and a mark set above or below its letter is raised
with the text rise. Logical text remains available after save/reopen through ToUnicode and ActualText.
Added Arabic text records ActualText per shaped line for copying and searching in typing order.
ActualText already supplies typing order, so the editor preserves it without applying
a second bidi reversal; adjacent visual glyph runs still recover their own reading order.
Only right-to-left ActualText is kept apart this way: left-to-right spans, such as the Latin
ligatures (`fi`, `fl`) Word and Chrome wrap in ActualText mid-word, join their line as before.

A justified paragraph stretches each row but its last to the paragraph's width by widening its
spaces. Word spacing (`Tw`) widens only single-byte code 32, so where the font shows a space with
another code (a composite font, the generated Type 3 fallback) each space is followed by a `TJ`
adjustment instead. Justifying a paragraph with several formats in it is not supported yet: it is
left-aligned.

For headless editing, use `text_font_files` → `text_font_import` → `text_fonts` and pass a
resource to `text_edit.font_resource`. `text_edit.ranges` holds selected range formatting.
`text_edit_layout` accepts resource/ranges too and measures a draft without applying it.
All file inputs respect CLI root confinement; importing a font and applying text are undoable.

On a scanned page, recognised text (Scan & OCR) is an invisible layer over the picture. Edit
text groups it into phrases: words joined by a word space, with a table cell, a tab stop and each
scanned line kept apart. Applying an edit draws the new text visibly in the scan's ink colour (or
the one chosen) and first covers the old words with the paper colour sampled around them. Each
word keeps its position and width, and a longer phrase grows rightwards rather than wrapping.
OCR sizes each word from its own box, so a phrase's words can come out several points apart: the
editor and the rewrite set the whole phrase in one size, the median of its words' sizes.
A text edit covers and redraws only the words it changes: the rest of the line stays the scan, and
a deleted word leaves its gap, because the words after it are pixels. A replacement a little too
wide is squeezed across to fit its place (by up to a quarter); wider than that it takes over the
word it would run into, and new words with nothing to replace take a neighbour.
The whole phrase is redrawn for a change of formatting or a new line, and for a layer whose words
would move without the ones before them. While the phrase is open, the editor still shows all of
it in the layer's Helvetica. The cover is one flat colour, and the text uses the layer's Helvetica, not the scanned typeface.
This applies to any invisible text (rendering mode 3), not just a HaloPDF OCR layer: editing
invisible text, such as another OCR tool's layer, makes the rewritten paragraph visible over a
painted cover in the sampled paper colour. Edit text also groups invisible text differently: its lines never
merge into multi-line paragraphs, and words split at gaps of 0.6 em or more.

Explicit marked paragraph/heading scopes prevent unrelated tagged regions from merging.
Compatible geometry groups untagged content, including runs split across content streams
or equivalent graphics transforms. Geometry cannot infer author intent in every untagged
PDF. Semantic structure-tree preservation, legacy Type 1/Type 3 inline font preview,
font collections/variable-font instances, mixed-font/style contextual runs and complete rotated
layout fidelity still need broader coverage. Do not interpret the passing real-file checks
as a guarantee for every PDF.

Private acceptance tests are opt-in and keep inputs unmodified. They exercise actual Chinese
keyboard insertion/deletion on all four pages, source-face/baseline checks and identical
in-memory renders before and after saving/reopening. Synthetic tests cover full TrueType
mapping, OpenType/CFF, Arabic marks/ligatures/mixed bidi, repeated edits, disjoint styles,
invalid ranges, font selection and root confinement. CLI acceptance repeats insertion/deletion
and two saves/reopens on four pages; independent PDFium checks extraction and rendering.
No private document, font or screenshot
is included in the repository.

## Paragraph numbers (automation)

A paragraph's number is its position in a list that is regrouped from geometry on every read,
so an edit that merges two paragraphs, or splits one, moves the others. After `text_paragraphs`
the numbers name the paragraphs *that listing showed*: `text_edit`, `text_edit_layout` and
`page_render`'s `hide_text_block` find the paragraph again by its text and box, so editing paragraph 3 then paragraph 1 still edits the
two the listing showed. A paragraph an edit merged into a neighbour (or changed) is refused, and so is the edited paragraph
itself when the edit merged it into one, with
a message to list the page again, instead of rewriting whichever paragraph took its number
(#2516). The result of an edit names the numbers that are gone in `stale_paragraphs`. Listing
a page again renumbers it. The listings kept are capped (256 pages); once the cap drops
them, a page of an affected document is refused until it is listed again, instead of reading its
numbers as positions. Without a listing, a number is a position in the page's current
paragraphs, as before. The inline editor holds the paragraph a switching click asked for the
same way. What is still missing is an identity that survives save and reopen (design: #2508).
