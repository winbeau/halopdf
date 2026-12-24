//! The files inside a PowerPoint package (`.pptx` and its kin): which slides it has, which pictures
//! they show and where, and a copy of the package without its macros.
//!
//! What counts as a source picture follows `source_info` of PPTX Precise for Mac 1.2.0, Copyright
//! (c) 2026 Wenbiao Zhao, MIT (licenses/pptx-precise-mac/LICENSE). A package is somebody else's
//! file: its size, its nesting and what it unpacks to are all bounded.

use std::collections::{BTreeMap, HashMap};

use halopdf_xml::{Canonical, El, Node, Options};
use halopdf_zip::{Archive, Compression, Writer};

use super::pictures::{Source, Thumbnail};
use super::{KeptPicture, WhyKept};

const NAMES: &[(&str, &str)] = &[
    ("p", "http://schemas.openxmlformats.org/presentationml/2006/main"),
    ("p", "http://purl.oclc.org/ooxml/presentationml/main"),
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    ("a", "http://purl.oclc.org/ooxml/drawingml/main"),
    ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
    ("r", "http://purl.oclc.org/ooxml/officeDocument/relationships"),
    ("mc", "http://schemas.openxmlformats.org/markup-compatibility/2006"),
    ("", "http://schemas.openxmlformats.org/package/2006/relationships"),
];

const MAX_ENTRIES: u64 = 50_000;
/// All the parts read from one package, unpacked.
const MAX_UNPACKED: u64 = 4 << 30;
const MAX_XML: u64 = 64 << 20;
const MAX_MEDIA: u64 = 512 << 20;
const MAX_SLIDES: usize = 10_000;
/// Different picture files looked at in one presentation; the rest keep PowerPoint's version.
const MAX_PICTURES: usize = 5_000;
/// English Metric Units in a point.
const EMU: f64 = 12_700.0;

/// The bytes that mark a ZIP package.
const ZIP: &[u8] = b"PK\x03\x04";

/// One place a slide shows a picture.
pub(super) struct Use {
    pub slide: usize,
    /// The cropped part as it looks, when the slide crops the picture.
    pub cropped: Option<Thumbnail>,
    /// The slide recolours the picture or crops it in a way not followed here.
    pub altered: bool,
    /// Where an unrotated, uncropped, unaltered picture lies directly on the slide: left, top, width
    /// and height in points.
    pub place: Option<[f64; 4]>,
}

/// One picture file the slides show.
pub(super) struct Picture {
    /// Its path in the package.
    pub part: String,
    pub size: (u32, u32),
    pub thumbnail: Thumbnail,
    pub uses: Vec<Use>,
}

pub(super) struct Slide {
    pub hidden: bool,
}

/// What a presentation holds, as far as its pictures go.
pub(super) struct Deck {
    pub slides: Vec<Slide>,
    /// The size of a slide in points.
    pub size: (f64, f64),
    pub pictures: Vec<Picture>,
    /// Pictures that can't be put back whatever the PDF holds, each said once.
    pub kept: Vec<KeptPicture>,
}

pub(super) struct Package<'a> {
    archive: Archive<'a>,
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, String> {
        let archive =
            Archive::open(bytes, halopdf_zip::Limits { max_entries: MAX_ENTRIES, max_total_bytes: MAX_UNPACKED }).map_err(|e| e.to_string())?;
        if archive.has_duplicate_names() {
            return Err("two files in the package have the same name".into());
        }
        Ok(Self { archive })
    }

    fn part(&mut self, name: &str, max: u64) -> Result<Vec<u8>, String> {
        self.archive.read(name, max).map_err(|e| e.to_string())?.ok_or_else(|| format!("{name} is missing"))
    }

    fn xml(&mut self, name: &str) -> Result<El, String> {
        let canonical = Canonical::new(NAMES);
        let bytes = self.part(name, MAX_XML)?;
        Options::canonical(&canonical).parse(&bytes).map_err(|e| format!("{name}: {e}"))
    }

    /// The relationships of `part`: id to target path, or `None` for a target outside the package.
    fn relationships(&mut self, part: &str) -> Result<HashMap<String, (String, Option<String>)>, String> {
        let (folder, file) = part.rsplit_once('/').unwrap_or(("", part));
        let name = if folder.is_empty() { format!("_rels/{file}.rels") } else { format!("{folder}/_rels/{file}.rels") };
        if !self.archive.contains(&name) {
            return Ok(HashMap::new());
        }
        let list = self.xml(&name)?;
        let entry = |e: &El| {
            let outside = e.attr("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External"));
            let target = e.attr("Target").filter(|_| !outside).and_then(|t| resolve(folder, t));
            Some((e.attr("Id")?.to_owned(), (e.attr("Type").unwrap_or_default().to_owned(), target)))
        };
        Ok(list.children("Relationship").filter_map(entry).collect())
    }

    /// The picture file `part`, decoded; `Err(None)` for one that isn't a bitmap (a drawing stays a
    /// drawing in the PDF, so there is nothing to put back).
    pub fn picture(&mut self, part: &str) -> Result<Source, Option<WhyKept>> {
        let bytes = self.part(part, MAX_MEDIA).map_err(|_| Some(WhyKept::Unreadable))?;
        Source::read(&bytes)
    }

    /// The slides in order, with the pictures on them. `stop` ends it early, with an error.
    pub fn deck(&mut self, stop: &dyn Fn() -> bool) -> Result<Deck, String> {
        let root = self.relationships("")?;
        let main = root
            .into_values()
            .find_map(|(kind, target)| target.filter(|_| kind.ends_with("/officeDocument")))
            .unwrap_or_else(|| "ppt/presentation.xml".to_owned());
        let presentation = self.xml(&main)?;
        let size = presentation.child("p:sldSz").ok_or("the slides have no size")?;
        let side = |name: &str| size.attr_f64(name).map(|v| v / EMU).filter(|v| v.is_finite() && (3.0..=14_400.0).contains(v));
        let size = side("cx").zip(side("cy")).ok_or("the slides have no usable size")?;
        let targets = self.relationships(&main)?;
        let mut parts = Vec::new();
        for id in presentation.child("p:sldIdLst").into_iter().flat_map(|l| l.children("p:sldId")) {
            let target = id.attr("r:id").and_then(|r| targets.get(r)).and_then(|(_, t)| t.clone()).ok_or("a slide is missing from the package")?;
            parts.push(target);
            if parts.len() > MAX_SLIDES {
                return Err(format!("there are more than {MAX_SLIDES} slides"));
            }
        }
        let mut reading = Reading::default();
        let mut slides = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if stop() {
                return Err("stopped".into());
            }
            let slide = self.xml(part)?;
            let rels = self.relationships(part)?;
            slides.push(Slide { hidden: !slide.flag("show", true) });
            let tree = slide.path(&["p:cSld", "p:spTree"]);
            let mut found = Vec::new();
            slide.elements().for_each(|e| pictures_in(e, &mut found));
            for pic in found {
                let direct = tree.is_some_and(|t| t.elements().any(|e| std::ptr::eq(e, pic)));
                reading.add(self, &rels, index, pic, direct);
            }
        }
        Ok(Deck { slides, size, pictures: reading.pictures, kept: reading.kept })
    }
}

/// `target`, a relationship's target in a part of `folder`, as a path in the package.
fn resolve(folder: &str, target: &str) -> Option<String> {
    let absolute = target.starts_with('/');
    let mut path: Vec<&str> = if absolute { Vec::new() } else { folder.split('/').filter(|s| !s.is_empty()).collect() };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            name => path.push(name),
        }
    }
    (!path.is_empty()).then(|| path.join("/"))
}

/// The pictures inside `el`, as PowerPoint reads it: where a part comes in alternative forms, the
/// fallback for old versions (a formula's bitmap, say) isn't shown.
fn pictures_in<'e>(el: &'e El, found: &mut Vec<&'e El>) {
    if el.is("p:pic") {
        found.push(el);
    } else if el.is("mc:AlternateContent") && el.child("mc:Choice").is_some() {
        el.children("mc:Choice").for_each(|c| pictures_in(c, found));
    } else {
        el.elements().for_each(|c| pictures_in(c, found));
    }
}

/// The pictures gathered so far.
#[derive(Default)]
struct Reading {
    pictures: Vec<Picture>,
    /// By content, so that one picture stored twice counts once.
    by_digest: HashMap<[u8; 32], usize>,
    /// By part, so that a picture shown on many slides is decoded once.
    by_part: HashMap<String, Option<usize>>,
    kept: Vec<KeptPicture>,
}

impl Reading {
    fn keep(&mut self, slide: usize, name: &str, why: WhyKept) {
        if !self.kept.iter().any(|k| k.name == name && k.why == why) {
            self.kept.push(KeptPicture { slide: slide + 1, name: name.to_owned(), why });
        }
    }

    fn add(&mut self, package: &mut Package<'_>, rels: &HashMap<String, (String, Option<String>)>, slide: usize, pic: &El, direct: bool) {
        let Some(blip) = pic.path(&["p:blipFill", "a:blip"]) else { return };
        let Some(part) = blip.attr("r:embed").filter(|id| !id.is_empty()).and_then(|id| rels.get(id)).and_then(|(_, t)| t.clone()) else {
            if blip.has_attr("r:link") || blip.has_attr("r:embed") {
                let name = pic.path(&["p:nvPicPr", "p:cNvPr"]).and_then(|n| n.attr("name")).unwrap_or_default().to_owned();
                self.keep(slide, &name, WhyKept::Linked);
            }
            return;
        };
        let known = self.by_part.get(&part).copied();
        // Decoded again only for a crop: what it shows depends on this slide.
        let crop = pic.path(&["p:blipFill", "a:srcRect"]).and_then(crop_of);
        let source = if known.is_none() || (known.flatten().is_some() && matches!(crop, Some(Some(_)))) {
            if self.by_part.len() >= MAX_PICTURES {
                self.keep(slide, file_name(&part), WhyKept::TooLarge);
                return;
            }
            match package.picture(&part) {
                Ok(source) => Some(source),
                Err(why) => {
                    if let Some(why) = why {
                        self.keep(slide, file_name(&part), why);
                    }
                    self.by_part.insert(part, None);
                    return;
                }
            }
        } else {
            None
        };
        let index = match (known, &source) {
            (Some(index), _) => index,
            (None, Some(source)) => {
                let next = self.pictures.len();
                let index = *self.by_digest.entry(source.digest()).or_insert(next);
                if index == next {
                    let size = (source.width, source.height);
                    self.pictures.push(Picture { part: part.clone(), size, thumbnail: source.thumbnail(None), uses: Vec::new() });
                }
                self.by_part.insert(part, Some(index));
                Some(index)
            }
            (None, None) => None,
        };
        let Some(picture) = index.and_then(|i| self.pictures.get_mut(i)) else { return };
        let recoloured = blip.elements().any(|e| !e.is("a:extLst"));
        let altered = recoloured || matches!(crop, Some(None));
        let cropped = crop.flatten().and_then(|c| source.as_ref().map(|s| s.thumbnail(Some(c))));
        let place = if direct && !altered && cropped.is_none() { place_of(pic) } else { None };
        picture.uses.push(Use { slide, cropped, altered, place });
    }
}

pub(super) fn file_name(part: &str) -> &str {
    part.rsplit_once('/').map_or(part, |(_, name)| name)
}

/// The part of a picture `srcRect` leaves, as fractions from its left, top, right and bottom edges.
/// `None` when it crops nothing, `Some(None)` when it reaches outside the picture.
fn crop_of(rect: &El) -> Option<Option<[f64; 4]>> {
    let side = |name: &str| {
        let text = rect.attr(name).unwrap_or("0").trim();
        // Thousandths of a percent, or a percentage as the strict form writes it.
        let value = text.strip_suffix('%').map_or_else(|| text.parse::<f64>().map(|v| v / 100_000.0), |p| p.parse::<f64>().map(|v| v / 100.0));
        value.unwrap_or(f64::NAN)
    };
    let sides = [side("l"), side("t"), side("r"), side("b")];
    if sides.iter().all(|s| *s == 0.0) {
        return None;
    }
    let inside = sides.iter().all(|s| (0.0..1.0).contains(s)) && sides[0] + sides[2] < 1.0 && sides[1] + sides[3] < 1.0;
    Some(inside.then_some(sides))
}

/// Where an unrotated picture lies: left, top, width and height in points.
fn place_of(pic: &El) -> Option<[f64; 4]> {
    let frame = pic.path(&["p:spPr", "a:xfrm"])?;
    if ["rot", "flipH", "flipV"].iter().any(|k| !matches!(frame.attr(k), None | Some("0" | "false"))) {
        return None;
    }
    let (off, ext) = (frame.child("a:off")?, frame.child("a:ext")?);
    let place = [off.attr_f64("x")? / EMU, off.attr_f64("y")? / EMU, ext.attr_f64("cx")? / EMU, ext.attr_f64("cy")? / EMU];
    place.iter().all(|v| v.is_finite()).then_some(place)
}

/// The main content type of each kind of package that a plain document stands in for: one with
/// macros, a template, a slide show. Opened as they are, a template makes a new, untitled document
/// and a show starts playing.
const PLAIN_TYPES: &[(&str, &str)] = &[
    ("application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml", PRESENTATION),
    ("application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml", PRESENTATION),
    ("application/vnd.ms-powerpoint.template.macroEnabled.main+xml", PRESENTATION),
    ("application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml", PRESENTATION),
    ("application/vnd.openxmlformats-officedocument.presentationml.template.main+xml", PRESENTATION),
    ("application/vnd.ms-word.document.macroEnabled.main+xml", DOCUMENT),
    ("application/vnd.ms-word.template.macroEnabledTemplate.main+xml", DOCUMENT),
    ("application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml", DOCUMENT),
    ("application/vnd.ms-excel.sheet.macroEnabled.main+xml", WORKBOOK),
    ("application/vnd.ms-excel.template.macroEnabled.main+xml", WORKBOOK),
    ("application/vnd.openxmlformats-officedocument.spreadsheetml.template.main+xml", WORKBOOK),
];
const PRESENTATION: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
const DOCUMENT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";

/// Relationship types, by their last step, whose targets run code or ask for it.
const CODE: &[&str] = &["vbaProject", "wordVbaData", "extensibility", "keyMapCustomizations"];

/// `bytes`, a Word, Excel or PowerPoint package, as a plain document without macros; `None` when it
/// is one already.
pub(super) fn plain_copy(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    const TYPES: &str = "[Content_Types].xml";
    let mut package = Package::open(bytes)?;
    let mut types = Options::default().parse(&package.part(TYPES, MAX_XML)?).map_err(|e| e.to_string())?;
    let mut changed = false;
    for entry in types.elements_mut() {
        if let Some((_, plain)) = entry.attr("ContentType").and_then(|t| PLAIN_TYPES.iter().find(|(kind, _)| kind.eq_ignore_ascii_case(t))) {
            entry.set_attr("ContentType", plain);
            changed = true;
        }
    }
    let names: Vec<String> = package.archive.names().map(|n| n.into_owned()).collect();
    let mut rels = BTreeMap::new();
    let mut dropped = Vec::new();
    for name in names.iter().filter(|n| n.ends_with(".rels")) {
        let mut list = Options::default().parse(&package.part(name, MAX_XML)?).map_err(|e| format!("{name}: {e}"))?;
        // `ppt/_rels/presentation.xml.rels` holds the relationships of a part in `ppt`.
        let folder = name.rsplit_once("_rels/").map_or("", |(before, _)| before.trim_end_matches('/'));
        let runs_code = |e: &El| e.attr("Type").is_some_and(|t| t.rsplit('/').next().is_some_and(|last| CODE.contains(&last)));
        let before = list.children.len();
        dropped.extend(list.elements().filter(|e| runs_code(e)).filter_map(|e| resolve(folder, e.attr("Target")?)));
        list.children.retain(|n| !matches!(n, Node::El(e) if runs_code(e)));
        if list.children.len() != before {
            rels.insert(name.clone(), document(&list));
        }
    }
    if !changed && rels.is_empty() {
        return Ok(None);
    }
    let gone = |part: &str| dropped.iter().any(|d| d.eq_ignore_ascii_case(part.trim_start_matches('/')));
    types.children.retain(|n| !matches!(n, Node::El(e) if e.attr("PartName").is_some_and(gone)));
    let mut out = Writer::new();
    for name in names.iter().filter(|n| !n.ends_with('/') && !gone(n)) {
        let written = if name == TYPES {
            out.add(name, &document(&types), Compression::Deflated)
        } else if let Some(list) = rels.get(name) {
            out.add(name, list, Compression::Deflated)
        } else {
            // Pictures and sounds are compressed already.
            let kind = if name.contains("/media/") { Compression::Stored } else { Compression::Deflated };
            out.add(name, &package.part(name, MAX_MEDIA)?, kind)
        };
        written.map_err(|e| e.to_string())?;
    }
    out.finish().map(Some).map_err(|e| e.to_string())
}

fn document(root: &El) -> Vec<u8> {
    format!("{}{}", halopdf_xml::DECL_STANDALONE, root.to_xml()).into_bytes()
}

/// Whether an Office file needs a password to open: a package is then wrapped in an old-style file
/// with a stream of a telling name, and an old presentation has one of its own.
pub(super) fn needs_password(bytes: &[u8]) -> bool {
    if bytes.starts_with(ZIP) {
        return false;
    }
    ["EncryptedPackage", "EncryptedSummary"].iter().any(|name| {
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(wide.len()).any(|w| w == wide)
    })
}

pub(super) fn is_package(bytes: &[u8]) -> bool {
    bytes.starts_with(ZIP)
}
