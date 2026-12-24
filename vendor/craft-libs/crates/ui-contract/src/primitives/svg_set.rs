//! The SVG icon catalog the build embeds, the app icon sets registered beside it, and their rasteriser.

use craft_svg::tree::draw::{self as svg_draw, tiny_skia};
use egui::{Color32, ColorImage};
use std::sync::{PoisonError, RwLock};

use super::svg_tree;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// An app's own icon set: SVG documents drawn beside the built-in catalog in every `IconSet`.
///
/// Besides its documents a set may carry, by icon name:
/// - **fill layers** ([`with_fills`](Self::with_fills)): a second document drawn under the icon in a fill colour of the
///   theme (`icon.fill` and its tones, [`IconTone`]), so an outline icon reads in two tones, as a document app's ribbon
///   icons do: the regular outline in the icon's ink over the filled drawing of the same icon in a pale tint;
/// - **dark drawings** ([`with_dark`](Self::with_dark)): the document drawn in place of the icon's own under a dark
///   theme, for a set drawn in its own colours.
///
/// A set drawn [in its own colours](Self::in_colour) (full-colour originals) is not tinted at all; while its component
/// is disabled it reads in the disabled ink, its shading kept (darker parts denser), not as a flat silhouette. That is
/// the shading of its own drawing under a dark theme too: the dark one's lines are light, and would hardly show.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub(in crate) struct AppIcons {
    /// The set's name, for the log line that refuses a clashing registration.
    pub(in crate) name: &'static str,
    /// The documents' own stroke width, `None` when they are drawn as drawn.
    pub(in crate) stroke_width: Option<f32>,
    /// Each icon's name and SVG document.
    pub(in crate) icons: &'static [(&'static str, &'static [u8])],
    /// Each two-tone icon's name, the tone of its fill and the fill layer's document, drawn under the icon.
    pub(in crate) fills: &'static [(&'static str, IconTone, &'static [u8])],
    /// Each icon's name and the document drawn in its place under a dark theme.
    pub(in crate) dark: &'static [(&'static str, &'static [u8])],
    /// Whether the documents are drawn in their own colours rather than tinted in the icon's ink.
    pub(in crate) colour: bool,
}

impl AppIcons {
    /// The set `name` of `icons`, each an icon name and its SVG document, drawn with `stroke_width` when it is `Some`.
    pub(in crate) const fn new(name: &'static str, stroke_width: Option<f32>, icons: &'static [(&'static str, &'static [u8])]) -> Self {
        Self { name, stroke_width, icons, fills: &[], dark: &[], colour: false }
    }

    /// The fill layers of the set's two-tone icons: an icon named here draws its fill document under itself, in the
    /// theme's fill colour of its tone. An icon not in the set, or named twice, keeps the first entry.
    pub(in crate) const fn with_fills(mut self, fills: &'static [(&'static str, IconTone, &'static [u8])]) -> Self {
        self.fills = fills;
        self
    }

    /// The documents drawn in place of the set's own under a dark theme, by icon name.
    pub(in crate) const fn with_dark(mut self, dark: &'static [(&'static str, &'static [u8])]) -> Self {
        self.dark = dark;
        self
    }

    /// Draws the set's documents in their own colours: full-colour pictures, never tinted.
    pub(in crate) const fn in_colour(mut self) -> Self {
        self.colour = true;
        self
    }
}

/// The tone of a two-tone icon's fill layer: which of the theme's icon fills (`icon.fill`, `icon.fill_good`,
/// `icon.fill_warm`, `icon.fill_bad`) it reads in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub(in crate) enum IconTone {
    /// The usual pale blue.
    #[default]
    Fill,
    /// Adding and passing: green.
    Good,
    /// Headers and footers, favourites, opening and highlighting: orange.
    Warm,
    /// Deleting and clearing: red.
    Bad,
}

/// Registers `set` in the process-wide list beside the built-in catalog; runs before the first pass.
///
/// Registering the same set again is a no-op; a name the built-in catalog or an earlier app set has is refused with a
/// log line.
pub(in crate) fn register_app_icons(set: &'static AppIcons) {
    let mut guard = APPS.write().unwrap_or_else(PoisonError::into_inner);
    let registry = &mut *guard;
    if registry.sets.iter().any(|known| std::ptr::eq(*known, set)) {
        return;
    }
    let set_at = registry.sets.len();
    registry.sets.push(set);
    for (icon, (name, _)) in set.icons.iter().enumerate() {
        if find(name).is_some() {
            log::warn!("app icon set {:?}: icon {name:?} is refused, the built-in catalog has it", set.name);
            continue;
        }
        match registry.index.binary_search_by(|(known, ..)| (*known).cmp(name)) {
            Ok(at) => {
                let earlier = registry.sets[registry.index[at].1].name;
                log::warn!("app icon set {:?}: icon {name:?} is refused, set {earlier:?} has it", set.name);
            }
            Err(at) => registry.index.insert(at, (name, set_at, icon)),
        }
    }
}

/// The registered sets and the sorted index of their icons: name, set, position in the set.
struct Registry {
    sets: Vec<&'static AppIcons>,
    index: Vec<(&'static str, usize, usize)>,
}

/// Process-wide like the generated catalog: it is the icon catalog, not pass state.
static APPS: RwLock<Registry> = RwLock::new(Registry { sets: Vec::new(), index: Vec::new() });

/// An icon the lookup found: a catalog position or an app set's icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Entry {
    /// The position in the built-in catalog.
    Catalog(usize),
    /// The icon `icon` of the registered set `set`.
    App { set: usize, icon: usize },
}

/// The icon called `name`: the built-in catalog first, then the registered app sets.
pub(crate) fn lookup(name: &str) -> Option<Entry> {
    if let Some(index) = find(name) {
        return Some(Entry::Catalog(index));
    }
    let registry = APPS.read().unwrap_or_else(PoisonError::into_inner);
    let at = registry.index.binary_search_by(|(known, ..)| (*known).cmp(name)).ok()?;
    let (_, set, icon) = registry.index[at];
    Some(Entry::App { set, icon })
}

/// The name, document and own stroke width of an app icon.
fn app_icon(set: usize, icon: usize) -> (&'static str, &'static [u8], Option<f32>) {
    let registry = APPS.read().unwrap_or_else(PoisonError::into_inner);
    let set = registry.sets[set];
    let (name, svg) = set.icons[icon];
    (name, svg, set.stroke_width)
}

/// The set an app icon belongs to.
fn app_set(set: usize) -> &'static AppIcons {
    let registry = APPS.read().unwrap_or_else(PoisonError::into_inner);
    registry.sets[set]
}

/// The tone and document of `entry`'s fill layer, `None` for an icon without one.
pub(crate) fn fill_of(entry: Entry) -> Option<(IconTone, &'static [u8])> {
    let Entry::App { set, icon } = entry else { return None };
    let (name, ..) = app_icon(set, icon);
    app_set(set).fills.iter().find(|(fill, ..)| *fill == name).map(|(_, tone, svg)| (*tone, *svg))
}

/// Whether `entry` is drawn in its own colours.
pub(crate) fn in_colour(entry: Entry) -> bool {
    matches!(entry, Entry::App { set, .. } if app_set(set).colour)
}

/// Whether `entry` has a drawing of its own for a dark theme.
pub(crate) fn has_dark(entry: Entry) -> bool {
    let Entry::App { set, icon } = entry else { return false };
    let (name, ..) = app_icon(set, icon);
    app_set(set).dark.iter().any(|(dark, _)| *dark == name)
}

/// The position of the icon called `name` in the catalog.
pub(crate) fn find(name: &str) -> Option<usize> {
    NAMES.binary_search(&name).ok()
}

/// Every icon name, sorted.
pub(crate) fn names() -> &'static [&'static str] {
    &NAMES
}

/// Whether `entry` flips under right-to-left; no app icon does.
pub(crate) fn directional(entry: Entry) -> bool {
    match entry {
        Entry::Catalog(index) => DIRECTIONAL[index],
        Entry::App { .. } => false,
    }
}

/// The document's own stroke width of `entry` in `set`, `None` for a document drawn with fills or as drawn.
pub(crate) fn entry_stroke_width(entry: Entry, set: IconSet) -> Option<f32> {
    match entry {
        Entry::Catalog(index) => stroke_width(index, set),
        Entry::App { set: s, icon } => app_icon(s, icon).2,
    }
}

/// One class set of an icon's drawing. An app icon's parts marked `class="accent"` read in the accent ink and those
/// marked `class="fixed"` keep their own colours; every other part reads in the icon's ink. A two-tone icon's fill
/// document is a layer of its own, and a set drawn in its own colours has only the fixed layer: the whole drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Layer {
    /// The parts outside both classes, in white.
    Ink,
    /// The `accent` parts, in white.
    Accent,
    /// The `fixed` parts in their own colours.
    Fixed,
    /// The `fixed` parts in white, for an icon that paints every layer in one ink (disabled).
    FixedMask,
    /// The fill document of a two-tone icon, in white.
    Fill,
    /// A full-colour drawing as a shade of white: each pixel's alpha its coverage times its darkness, so the drawing
    /// keeps its shading in one ink (disabled).
    Shade,
}

impl Layer {
    /// The style sheet that hides every part outside the layer; the SVG engine applies it, so the class is matched
    /// by its own selectors. The fill and shade layers draw a whole document.
    fn style_sheet(self) -> Option<&'static str> {
        match self {
            Layer::Ink => Some(".accent, .accent *, .fixed, .fixed * { visibility: hidden }"),
            Layer::Accent => Some("* { visibility: hidden } .accent, .accent * { visibility: visible }"),
            Layer::Fixed | Layer::FixedMask => Some("* { visibility: hidden } .fixed, .fixed * { visibility: visible }"),
            Layer::Fill | Layer::Shade => None,
        }
    }
}

/// The `layer` of `entry` at `px` x `px` physical pixels, in white or, for [`Layer::Fixed`], as drawn. A catalog entry
/// has only an ink layer, drawn as [`rasterise`]; its other layers are transparent. An app entry is drawn with its
/// set's stroke width, the layer's parts only; one in a set drawn in its own colours is drawn whole in its fixed,
/// fixed-mask and shade layers and has no other. `dark` picks the set's dark drawing of the icon where it has one, but for
/// the shade: that is of the dark lines on light the icon is drawn with.
pub(crate) fn rasterise_entry(entry: Entry, set: IconSet, px: u32, stroke_px: f32, mirrored: bool, layer: Layer, dark: bool) -> ColorImage {
    let empty = || ColorImage::filled([px as usize; 2], Color32::TRANSPARENT);
    match (entry, layer) {
        (Entry::Catalog(index), Layer::Ink) => rasterise(index, set, px, stroke_px, mirrored),
        (Entry::Catalog(_), _) => empty(),
        (Entry::App { .. }, Layer::Fill) => match fill_of(entry) {
            Some((_, svg)) => image(draw(svg, None, None, px, stroke_px, mirrored), px, Paint::White, || "an app icon's fill".to_owned()),
            None => empty(),
        },
        (Entry::App { set: s, icon }, layer) => {
            let (name, mut svg, own) = app_icon(s, icon);
            if dark
                && layer != Layer::Shade
                && let Some((_, drawing)) = app_set(s).dark.iter().find(|(dark, _)| *dark == name)
            {
                svg = drawing;
            }
            let (sheet, paint) = match (app_set(s).colour, layer) {
                (true, Layer::Fixed) => (None, Paint::AsDrawn),
                (true, Layer::FixedMask) => (None, Paint::White),
                (true, Layer::Shade) => (None, Paint::Shade),
                (true, _) | (false, Layer::Shade) => return empty(),
                (false, layer) => (layer.style_sheet(), if layer == Layer::Fixed { Paint::AsDrawn } else { Paint::White }),
            };
            image(draw(svg, sheet, own, px, stroke_px, mirrored), px, paint, || format!("app icon {name}"))
        }
    }
}

/// How a drawn pixmap becomes an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paint {
    /// White with the drawing's alpha.
    White,
    /// In the drawing's own colours.
    AsDrawn,
    /// White with the drawing's alpha times its darkness.
    Shade,
}

/// The image of a drawn pixmap as `paint` says; a failed drawing gives a transparent image and a log line.
fn image(drawn: Result<tiny_skia::Pixmap, String>, px: u32, paint: Paint, label: impl FnOnce() -> String) -> ColorImage {
    let size = [px as usize; 2];
    match drawn {
        // Both tiny-skia's pixels and egui's colours are premultiplied.
        Ok(pixmap) => ColorImage::new(
            size,
            pixmap
                .pixels()
                .iter()
                .map(|p| match paint {
                    Paint::AsDrawn => Color32::from_rgba_premultiplied(p.red(), p.green(), p.blue(), p.alpha()),
                    Paint::White => Color32::from_white_alpha(p.alpha()),
                    Paint::Shade => Color32::from_white_alpha(shade(p.red(), p.green(), p.blue(), p.alpha())),
                })
                .collect(),
        ),
        Err(error) => {
            log::error!("{}: {error}", label());
            ColorImage::filled(size, Color32::TRANSPARENT)
        }
    }
}

/// The shade of a premultiplied pixel: its coverage times its darkness (one minus its luma), at least a quarter of its
/// coverage, so a white part of a full-colour drawing still shows faintly in one ink.
fn shade(red: u8, green: u8, blue: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        return 0;
    }
    let a = f32::from(alpha);
    // Unpremultiplied channels, then the Rec. 709 luma.
    let luma = (0.2126 * f32::from(red) + 0.7152 * f32::from(green) + 0.0722 * f32::from(blue)) / a;
    let darkness = (1.0 - luma).clamp(0.25, 1.0);
    (a * darkness).round() as u8
}

/// The icon in white at `px` x `px` physical pixels, its alpha from the drawing; tinted when drawn.
///
/// A document drawn with strokes is drawn `stroke_px` physical pixels wide, one drawn with fills as drawn. `mirrored`
/// flips the drawing horizontally. A document that fails to parse gives a transparent image and a log line.
pub(crate) fn rasterise(index: usize, set: IconSet, px: u32, stroke_px: f32, mirrored: bool) -> ColorImage {
    let drawn = draw(svg(index, set), None, stroke_width(index, set), px, stroke_px, mirrored);
    image(drawn, px, Paint::White, || format!("icon {} in {}", NAMES[index], set.id()))
}

/// `svg` under `style_sheet` (one class set, see [`Layer`]); `own` is the document's own stroke width in view-box
/// units; a document without one is drawn as it is.
fn draw(svg: &[u8], style_sheet: Option<&str>, own: Option<f32>, px: u32, stroke_px: f32, mirrored: bool) -> Result<tiny_skia::Pixmap, String> {
    let mut tree = svg_tree::parse_styled(svg, style_sheet)?;
    let view = tree.size();
    if let Some(own) = own {
        // Every `stroke-width` scales by the same factor, so a set's thinner details stay thinner.
        let units = stroke_px * view.width() / px as f32;
        let text = std::str::from_utf8(svg).map_err(|e| e.to_string())?;
        tree = svg_tree::parse_styled(scale_stroke_widths(text, units / own).as_bytes(), style_sheet)?;
    }
    let (sx, sy) = (px as f32 / view.width(), px as f32 / view.height());
    let transform =
        if mirrored { tiny_skia::Transform::from_row(-sx, 0.0, 0.0, sy, px as f32, 0.0) } else { tiny_skia::Transform::from_scale(sx, sy) };
    svg_draw::render(&tree, transform, px, px, 0, ICON_DRAW_BUDGET).map_err(|refusal| refusal.message)
}

/// Bytes drawing one icon may allocate, its target included.
const ICON_DRAW_BUDGET: u64 = 64 << 20;

/// `svg` with each `stroke-width="..."` attribute multiplied by `factor`.
fn scale_stroke_widths(svg: &str, factor: f32) -> String {
    const ATTR: &str = "stroke-width=\"";
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = rest.find(ATTR) {
        let value_start = start + ATTR.len();
        out.push_str(&rest[..value_start]);
        rest = &rest[value_start..];
        let end = rest.find('"').unwrap_or(rest.len());
        match rest[..end].parse::<f32>() {
            Ok(width) => out.push_str(&format!("{:.3}", width * factor)),
            Err(_) => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}
