# Editing existing images and figures

In **Edit a PDF → Edit text and images**, click a figure to select it. Drag the selected
figure to move it, drag a corner to resize it proportionally, or press Delete to remove
that placement. The context menu also rotates or flips it. Changes support undo and
survive saving/reopening. For single-figure transforms, a clipping path exclusive to one image moves and resizes
together with its pixels, including nested graphics states, intervening state operators
and paths split across content streams. A clip shared with other content stays where it is.
When the figure already sits alone in a `q … cm … Q` (its own placement, or the one an
earlier edit added), moving or resizing it again changes that `cm`, so repeated edits don't
nest one more graphics state each time. Moving a privately cropped figure again likewise
changes the `cm` before its clip instead of adding another.

## Putting a picture on a page

**Insert → Picture**, pasting, and dropping files on a page do the same. PNG, JPEG, WebP, TIFF, BMP, GIF (its first
frame) and JPEG 2000 are read, HEIC on a Mac (by the system), and with the button the first page of a PDF, which stays
vector. A JPEG is stored as it is, also one that a phone turned: the page turns it. The picture is as large as its
resolution says, at most half the page, never distorted, and selected. While it is dragged it lines up with the middle, the
edges and the text margins of the page and with the paragraphs and pictures beside it. **Picture Format** has its size, angle
and opacity as fields.

A picture dropped beside the pages, or with other files, opens as a document.

## Seals

A seal is a custom stamp with a width in millimetres. **Add a seal** takes the paper away from a photo or a scan
(`crates/cutout`): the light is evened to white, and what is left is the ink with its own colour and a clear edge. It is
stamped at its size, one click after another, until Escape; **Stamp several pages** puts it at the same distance from the
nearest corner of each page, and **Stamp over page edges** cuts it into strips, one to a page, that make the whole seal when
the pages are laid like a fan. A seal photographed at a slant is not straightened. A seal is a picture and proves nothing: a
certificate signature does.

## Figures

PDF figures are not always bitmap images. Imported diagrams often use a **Form XObject**,
which packages text, vector paths, and nested images into one object. HaloPDF selects
this object using its `BBox` and optional `Matrix` and edits it as a whole. Its original
content, resources, clipping box, and transparency settings remain intact. Moving or
deleting one use of a shared figure does not alter its other placements or pages.

**Replace Image** and **Save Image As** apply only to raster Image XObjects; these menu
items are disabled for grouped Form artwork. **Ungroup** (right-click) draws one placement's
content in place so its text and pictures can be edited; while grouped, the tool does not edit
a Form's individual internal elements. It does not select arbitrary ungrouped vector paths or
edit inline images (`BI`/`ID`/`EI`). A Form's bounding box may include whitespace.

For automation, `page_images` lists both kinds with `kind: "image"` or `kind: "form"`.
Forms have `pixels: [0, 0]`, since they have no single bitmap resolution. Use the returned
number with `image_edit` (move, rotate, flip_horizontal, flip_vertical, delete).
Coordinates are top-left-origin page points. `image_save` and `image_edit`'s replace action
return a clear error for Form artwork.

Selection frames follow the visible portion of artwork after page and path clipping. Clicking
editable text takes precedence over overlapping artwork, including labels inside an image's
visible rectangle. Hidden image placements have no selection frame. Bezier extrema determine
curved-path frames. Hit testing evaluates the actual clipping paths with their nonzero or
even-odd fill rule, so holes and empty corners do not intercept clicks. Intersections of several
curved clips can still have a loose bounding frame. Dragging the visible frame moves or resizes
the full placement by the same change; resizing keeps the opposite corner fixed, including
horizontal-only or vertical-only corner drags, and grabbing a grip slightly off-centre does not
jump. A selected corner keeps control of its drag even over a text label; the drag previews one
frame and applies one undoable edit on release. Exclusive crops and their holes move
with the selected image, also when the picture sits inside a clip it shares with its section
(a report drawing each picture as `q re W n cm Do Q` within a table's clip): the picture's own
clip scales with it, and shared clips stay fixed without moving neighbouring text or artwork.

A picture with transparency (a soft mask, a stencil or colour-key `/Mask`, or a stencil
image) is picked only where it shows: a click through the transparent margin of a PNG
signature or a cut-out photo goes to what is below it. Opacity is read on a grid of at most
256 cells a side, a cell counting as showing if any of its pixels does (alpha ≥ 16 of 255).
Form artwork, pictures without transparency, and pictures that can't be decoded (JPEG 2000,
JBIG2, CCITT) keep their whole box.

`image_hit` applies the same path, hole and transparency checks headlessly. `page_images` retains `rect` as
the full placement rectangle used by `image_edit` and adds `visible_rect` for selection (null
when fully clipped). `object_list` reports visible artwork bounds while keeping the original
source indexes. A selection frame does not create, remove or enlarge the PDF's clipping path.
