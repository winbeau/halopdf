//! The full SVG parser: usvg, behind one bounded entry point.
//!
//! usvg (re-exported as [`usvg`]) turns an SVG into a tree with styles resolved, `use` expanded,
//! text laid out and units converted. It is the parser every Craft app that reads SVG in full
//! shares, at the one version this crate pins; apps take it from here and not as a dependency of
//! their own, so they also share the checks it needs. usvg trusts its input more than a file
//! from anywhere deserves: it unpacks SVGZ with no limit, expands entities with no total limit,
//! and converts the tree by recursion, a few stack frames an element, so a small hostile file
//! can exhaust memory or overflow the stack (an abort, not an error).
//!
//! [`parse`] is the entry point: the bytes of an SVG or SVGZ file and [`Limits`] in, a
//! [`usvg::Tree`] out. It runs, in order: [`crate::svgz::text`] (bounded unpacking, encodings),
//! [`crate::guard::entities_expand_past`], [`crate::guard::too_wide`] (attributes an element),
//! [`crate::guard::prescan`] (nesting in the text),
//! [`height`] (nesting with references followed, as usvg walks them), then usvg.
//! [`draw`] bounds what drawing a tree with resvg allocates.
//!
//! Stack: usvg uses about 15 kB of stack for each level of nesting (measured natively by
//! VectorCraft). [`Limits::tree_depth`] levels, times one more than [`Limits::embedded_depth`], must
//! fit the stack of the thread that calls [`parse`]: the default of 256 needs a thread with
//! 16 MB or so, and a 1 MB stack takes a depth of about 34.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

pub use usvg;

use crate::cascade::{MAX_CSS_SELECTOR_CHECKS, StyleMap, computed_style, parse_stylesheets};
use crate::{guard, svgz};

pub mod draw;

/// What one import may use. The defaults suit a desktop app that parses on a thread with a
/// large stack (see the module text).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of the document, unpacked if it is SVGZ.
    pub bytes: usize,
    /// How deep the XML elements may nest (the root alone is 1).
    pub depth: usize,
    /// Maximum depth usvg may create after following references such as `<use>`, patterns,
    /// clip paths, masks and markers (the root alone is 1). Choose this for the stack available
    /// to the parsing thread; usvg conversion recurses after this preflight.
    pub tree_depth: usize,
    /// Bytes the document type's entity references may expand to in all.
    pub entity_bytes: usize,
    /// Refuse a document type that declares an entity holding markup, instead of counting what
    /// it expands to ([`guard::entity_holds_markup`]).
    pub refuse_entity_markup: bool,
    /// Attributes one element may have ([`guard::too_wide`]).
    pub attributes: usize,
    /// The sum over all elements of their attribute count squared ([`guard::too_wide`]).
    pub attribute_work: usize,
    /// Nodes the XML may hold once entities are expanded.
    pub xml_nodes: u32,
    /// Accept a document type declaration; `false` refuses any `<!DOCTYPE`.
    pub allow_dtd: bool,
    /// Bytes of all SVG documents embedded in `<image>` data URLs, unpacked, for
    /// `image_resolver`.
    pub embedded_bytes: usize,
    /// SVG documents embedded inside one another, for `image_resolver`.
    pub embedded_depth: usize,
    /// Cumulative raster decode pixels for a drawing. usvg sends each data-URL
    /// resolution separately, so repeated uses normally spend a separate charge.
    /// The legacy resolver can share a charge for the same live input allocation.
    pub embedded_raster_pixels: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            bytes: 64 << 20,
            depth: 256,
            tree_depth: 256,
            entity_bytes: guard::MAX_ENTITY_EXPANSION,
            refuse_entity_markup: false,
            attributes: guard::MAX_ATTRIBUTES,
            attribute_work: guard::MAX_ATTRIBUTE_WORK,
            xml_nodes: 4_000_000,
            allow_dtd: true,
            embedded_bytes: 32 << 20,
            embedded_depth: 4,
            embedded_raster_pixels: 24_000_000,
        }
    }
}

/// Why a file was not parsed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Too large, a damaged or nested SVGZ, or text in no encoding SVG files use.
    #[error(transparent)]
    Text(#[from] svgz::Error),
    #[error("the SVG's entities expand to too much text")]
    Entities,
    #[error("the SVG's document type declares an entity holding markup, which isn't supported")]
    EntityMarkup,
    /// Elements nest deeper than this many levels, references followed.
    #[error("the SVG's elements are nested more than {0} levels deep")]
    TooDeep(usize),
    /// An element has more than this many attributes, or all elements together too many.
    #[error("an element of the SVG has more than {0} attributes, or its elements have too many in all")]
    TooWide(usize),
    /// A style sheet that names other elements (`url(#…)`) and that this crate cannot read as
    /// usvg will, so the nesting it makes cannot be measured.
    #[error("the SVG's style sheet can't be checked: {0}")]
    Stylesheet(String),
    #[error("invalid SVG: {0}")]
    Xml(String),
    /// usvg's own error.
    #[error("invalid SVG: {0}")]
    Parse(String),
    /// The root viewport is missing or has dimensions this SVG helper cannot preserve.
    #[error("invalid SVG root viewport: {0}")]
    Viewport(String),
    /// The rewritten SVG would exceed the caller's output byte budget.
    #[error("rewritten SVG exceeds {0} bytes")]
    OutputTooLarge(usize),
}

/// The SVG text of the bytes of an SVG or SVGZ file, checked against `limits`: what [`parse`]
/// hands usvg. For a caller that edits the text before it parses ([`parse_text`]).
pub fn text<'a>(bytes: &'a [u8], limits: &Limits) -> Result<Cow<'a, str>, Error> {
    let text = svgz::text(bytes, limits.bytes)?;
    preflight(&text, limits)?;
    Ok(text)
}

/// The tree of an SVG or SVGZ file, within `limits`. `options` are usvg's: fonts, the default
/// size, and the image resolver (`image_resolver` unless the caller reads linked files).
pub fn parse(bytes: &[u8], limits: &Limits, options: &usvg::Options<'_>) -> Result<usvg::Tree, Error> {
    parse_text(&svgz::text(bytes, limits.bytes)?, limits, options)
}

/// [`parse`] for SVG text the caller already holds.
pub fn parse_text(svg: &str, limits: &Limits, options: &usvg::Options<'_>) -> Result<usvg::Tree, Error> {
    preflight(svg, limits)?.parse(options)
}

/// SVG text after shared byte, entity, attribute, XML and expansion-depth checks.
/// Keep it opaque so consumers use the same checked tree and don't reparse XML locally.
pub struct Preflight<'s> {
    xml: roxmltree::Document<'s>,
    depth: usize,
}

impl Preflight<'_> {
    /// The deepest stack of open source elements, before references are followed; a
    /// self-closing leaf opens no level (`<svg><g><path/></g></svg>` is 2).
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Converts this already-checked XML into the configured usvg tree.
    pub fn parse(self, options: &usvg::Options<'_>) -> Result<usvg::Tree, Error> {
        usvg::Tree::from_xmltree(&self.xml, options).map_err(|e| Error::Parse(e.to_string()))
    }
}

/// Checks already-decoded SVG text once, retaining the parsed XML for both depth policy and tree conversion.
pub fn preflight<'s>(svg: &'s str, limits: &Limits) -> Result<Preflight<'s>, Error> {
    #[cfg(test)]
    PREFLIGHT_PASSES.with(|count| count.set(count.get().saturating_add(1)));
    let preflight_limits = crate::preflight::Limits {
        bytes: limits.bytes,
        depth: limits.depth,
        entity_bytes: limits.entity_bytes,
        refuse_entity_markup: limits.refuse_entity_markup,
        attributes: limits.attributes,
        attribute_work: limits.attribute_work,
        xml_nodes: limits.xml_nodes,
        allow_dtd: limits.allow_dtd,
    };
    let (xml, _, depth) = crate::preflight::parse_text_with_depth(svg, &preflight_limits).map_err(|e| match e {
        crate::preflight::Error::Text(e) => Error::Text(e),
        crate::preflight::Error::Entities => Error::Entities,
        crate::preflight::Error::EntityMarkup => Error::EntityMarkup,
        crate::preflight::Error::TooDeep(depth) => Error::TooDeep(depth),
        crate::preflight::Error::TooWide(attributes) => Error::TooWide(attributes),
        crate::preflight::Error::Xml(msg) => Error::Xml(msg),
    })?;
    if height(&xml, limits.tree_depth)?.is_none() {
        return Err(Error::TooDeep(limits.tree_depth));
    }
    Ok(Preflight { xml, depth })
}

/// Properties whose value an element's descendants use too: the paint server they name is
/// converted at each descendant, under everything between.
const INHERITED: [&str; 6] = ["fill", "stroke", "marker", "marker-start", "marker-mid", "marker-end"];

/// Properties that name other elements and that the cascade does not track by itself.
const MARKERS: [&str; 4] = ["marker", "marker-start", "marker-mid", "marker-end"];

/// The ids of the `url(#id)` references in a property value.
fn urls(value: &str) -> impl Iterator<Item = &str> {
    value.split("url(").skip(1).filter_map(|rest| {
        let id = rest.trim_start().trim_start_matches(['"', '\'']).strip_prefix('#')?;
        id.split([')', '"', '\'']).next().map(str::trim).filter(|id| !id.is_empty())
    })
}

type XNode<'a, 'i> = roxmltree::Node<'a, 'i>;

/// How deep the elements of `xml` nest as usvg walks them (the root alone is 1); `None` past
/// `most`. Without recursion.
///
/// What counts is the tree usvg converts, not the XML alone: a `<use>` holds a copy of what it
/// refers to, and a clip path, mask, pattern, marker or filter is converted where it is used
/// (`clip-path: url(#a)` on an element of a clip path makes a chain as deep as there are clip
/// paths). So each element's depth is the deepest of what it holds and what it refers to, by
/// attribute, `style` and style sheet. A loop of references is not deep: usvg leaves it out.
///
/// An error when a style sheet names elements and cannot be read here as usvg reads it (a
/// selector or at-rule this crate's cascade does not apply, a sheet for another medium, a sheet
/// past its size or work limits): the nesting such a sheet makes cannot be measured.
pub fn height(xml: &roxmltree::Document<'_>, most: usize) -> Result<Option<usize>, Error> {
    let elements = || xml.descendants().filter(|n| n.is_element());
    // The first element of an id, as usvg resolves references: a later one of the same id would
    // hide a deep target behind a shallow one.
    let mut ids: HashMap<&str, XNode> = HashMap::new();
    for n in elements() {
        if let Some(id) = n.attribute("id") {
            ids.entry(id).or_insert(n);
        }
    }
    let mut warnings = Vec::new();
    let rules =
        parse_stylesheets(xml.root_element(), &MARKERS, "", &mut warnings).map_err(|e| Error::Stylesheet(e.0.trim_start_matches(": ").to_string()));
    let sheets = || elements().filter(|n| n.tag_name().name() == "style");
    let names_elements = sheets().any(|n| n.text().is_some_and(|t| t.contains("url(")));
    let rules = match rules {
        Ok(rules) => rules,
        // A sheet that names no element adds no nesting, whatever else is in it.
        Err(_) if !names_elements => Vec::new(),
        Err(e) => return Err(e),
    };
    if names_elements {
        if let Some(w) = warnings.first() {
            return Err(Error::Stylesheet(w.clone()));
        }
        if sheets().any(|n| n.attribute("media").is_some_and(|m| !matches!(m.trim(), "" | "all" | "screen"))) {
            return Err(Error::Stylesheet("a style sheet for another medium names elements".into()));
        }
    }
    let nothing = StyleMap::new();
    let mut checks = 0usize;
    // The elements `n` refers to, each with whether `n`'s descendants use it too.
    let mut references = |n: XNode, out: &mut Vec<(roxmltree::NodeId, bool)>| -> Result<(), Error> {
        for a in n.attributes().filter(|a| a.name() == "href") {
            out.extend(a.value().trim().strip_prefix('#').and_then(|id| ids.get(id)).map(|t| (t.id(), false)));
        }
        for (name, value) in computed_style(n, &nothing, &rules, &MARKERS, &mut checks) {
            let inherited = INHERITED.contains(&name.as_str());
            out.extend(urls(&value).filter_map(|id| ids.get(id)).map(|t| (t.id(), inherited)));
        }
        if checks > MAX_CSS_SELECTOR_CHECKS {
            return Err(Error::Stylesheet("the style sheet is too large for this many elements".into()));
        }
        Ok(())
    };
    // How deep each element's own tree goes, itself included; 0 while it is being worked out: a
    // reference back to it then is a loop, which usvg leaves out.
    let mut heights: HashMap<roxmltree::NodeId, usize> = HashMap::new();
    enum Step {
        Enter(roxmltree::NodeId),
        Leave(roxmltree::NodeId, Vec<(roxmltree::NodeId, bool)>),
    }
    let mut stack = vec![Step::Enter(xml.root_element().id())];
    while let Some(step) = stack.pop() {
        match step {
            Step::Enter(id) => {
                let Some(n) = xml.get_node(id) else { continue };
                match heights.entry(id) {
                    Entry::Occupied(_) => continue,
                    Entry::Vacant(v) => v.insert(0),
                };
                let mut refs = vec![];
                references(n, &mut refs)?;
                let targets: Vec<roxmltree::NodeId> = refs.iter().map(|(t, _)| *t).collect();
                stack.push(Step::Leave(id, refs));
                stack.extend(n.children().filter(|c| c.is_element()).map(|c| c.id()).chain(targets).map(Step::Enter));
            }
            Step::Leave(id, refs) => {
                let Some(n) = xml.get_node(id) else { continue };
                let of = |id: roxmltree::NodeId| heights.get(&id).copied().unwrap_or(0);
                let held = n.children().filter(|c| c.is_element()).map(|c| of(c.id())).max().unwrap_or(0);
                let used = |inherited: bool| refs.iter().filter(|(_, i)| *i == inherited).map(|(t, _)| of(*t)).max().unwrap_or(0);
                let height = 1 + held.max(used(false)) + used(true);
                if height > most {
                    return Ok(None);
                }
                heights.insert(id, height);
            }
        }
    }
    Ok(Some(heights.get(&xml.root_element().id()).copied().unwrap_or(0)))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    static PREFLIGHT_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
