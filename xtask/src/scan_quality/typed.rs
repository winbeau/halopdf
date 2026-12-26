//! Pages that were never on paper: the rows of a sheet as the text of a PDF, with its watermark over them the ways other
//! programs put one there. Words are found, clicked and changed on them as on a scan.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use halopdf_cos::{Dict, Document, ObjRef, Object, SaveOptions, Stream};
use halopdf_engine::Session;

use super::sheet::{Kind, Row, Sheet, Way};

/// How the watermark of a page is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// As text among the page's own, seen through.
    Text,
    /// The same, drawn before the page's text, which lies over it.
    Beneath,
    /// As a drawing of its own that holds the text, marked as a watermark.
    Form,
    /// As a picture that is seen through.
    Picture,
}

/// Writes pages in the fonts it was made with.
pub struct Press {
    /// A page with the fonts in its resources and nothing on it.
    bare: Arc<Vec<u8>>,
    fonts: Vec<Font>,
}

/// A font of the page: which face it is, its name there, and the code of each character.
struct Font {
    of: Arc<Vec<u8>>,
    name: String,
    codes: HashMap<char, u16>,
}

fn dict<const N: usize>(entries: [(&str, Object); N]) -> Dict {
    let mut out = Dict::new();
    entries.into_iter().for_each(|(key, value)| out.set(key.as_bytes().to_vec(), value));
    out
}

fn numbers(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|v| Object::Real(*v)).collect())
}

/// The first page of `doc`.
fn first_page(doc: &Document) -> Result<ObjRef> {
    let of = |r: ObjRef, key: &[u8]| doc.get(r).as_dict().and_then(|d| d.get(key)).cloned();
    let Some(Object::Ref(pages)) = doc.root().and_then(|root| of(root, b"Pages")) else { return Err(anyhow!("a page without a tree")) };
    let kids = of(pages, b"Kids").map(|kids| doc.resolve(&kids)).context("a tree without pages")?;
    match kids.as_array().and_then(|kids| kids.first()) {
        Some(Object::Ref(page)) => Ok(*page),
        _ => Err(anyhow!("a tree without a page")),
    }
}

/// The codes of a font this app embeds, from the table that says what they read as.
fn codes(doc: &Document, font: &Object) -> Result<HashMap<char, u16>> {
    let font = doc.resolve(font);
    let table = font.as_dict().and_then(|d| d.get(b"ToUnicode")).map(|t| doc.resolve(t)).context("a font without its characters")?;
    let Object::Stream(table) = table.as_ref() else { return Err(anyhow!("a font without its characters")) };
    let table = table.decoded_within(32 << 20).map_err(|e| anyhow!("{e}"))?;
    let line = |line: &str| {
        let (code, text) = line.strip_prefix('<')?.strip_suffix('>')?.split_once("> <")?;
        let units: Vec<u16> = (0..text.len() / 4).filter_map(|i| u16::from_str_radix(text.get(4 * i..4 * i + 4)?, 16).ok()).collect();
        Some((String::from_utf16(&units).ok()?.chars().next()?, u16::from_str_radix(code, 16).ok()?))
    };
    Ok(String::from_utf8_lossy(&table).lines().filter_map(line).collect())
}

impl Press {
    /// For the rows of `sheet`, `ppi` of whose pixels are an inch.
    pub fn of(sheet: &Sheet, ppi: f64) -> Result<Press> {
        let (w, h) = (sheet.size.0 as f64 * 72.0 / ppi, sheet.size.1 as f64 * 72.0 / ppi);
        let mut doc = Document::open(Session::new().create_blank(w, h, 1)?).map_err(|e| anyhow!("{e}"))?;
        let (mut resources, mut fonts) = (Dict::new(), Vec::<Font>::new());
        for row in &sheet.rows {
            if fonts.iter().any(|f| f.of == row.set.font) {
                continue;
            }
            let (family, _) = halopdf_fonts::embedding::names_at(&row.set.font, row.set.index).map_err(|e| anyhow!(e))?;
            let name =
                halopdf_fonts::embedding::embed_face(&mut doc, &mut resources, &row.set.font, row.set.index, &family).map_err(|e| anyhow!(e))?;
            let codes = codes(&doc, resources.get(name.as_bytes()).context("the font that was just put there")?)?;
            fonts.push(Font { of: row.set.font.clone(), name, codes });
        }
        let page = first_page(&doc)?;
        doc.update_dict(page, |d| d.set(b"Resources".to_vec(), Object::Dict(dict([("Font", Object::Dict(resources))]))))?;
        Ok(Press { bare: Arc::new(halopdf_cos::write_full(&doc, &SaveOptions::default())?), fonts })
    }

    /// The operators that show `row`.
    fn show(&self, sheet: &Sheet, row: &Row, ppi: f64) -> Result<String> {
        let Way::Straight(falls) = row.way else { return Err(anyhow!("only straight rows are typed")) };
        let font = self.fonts.iter().find(|f| f.of == row.set.font).context("a row in another font")?;
        let code = |c: char| font.codes.get(&c).map(|code| format!("{code:04X}")).with_context(|| format!("{c:?} isn't in the font"));
        let text = row.text.chars().map(code).collect::<Result<String>>()?;
        let (sin, cos) = (-falls).to_radians().sin_cos();
        let scale = 72.0 / ppi;
        let (x, y) = (row.at[0] * scale, (sheet.size.1 as f64 - row.at[1]) * scale);
        let [r, g, b] = row.ink.map(|v| f64::from(v) / 255.0);
        let spread = row.tracking * row.set.size * scale;
        Ok(format!(
            "BT\n/{} {:.4} Tf\n{r:.4} {g:.4} {b:.4} rg\n{spread:.4} Tc\n{cos:.6} {sin:.6} {:.6} {cos:.6} {x:.4} {y:.4} Tm\n<{text}> Tj\nET\n",
            font.name,
            row.set.size * scale,
            -sin
        ))
    }

    /// The page with `rows` on it, those of the watermark written as `mark` says.
    pub fn page(&self, sheet: &Sheet, rows: &[Row], mark: Mark, ppi: f64) -> Result<Arc<Vec<u8>>> {
        let mut doc = Document::open(self.bare.clone()).map_err(|e| anyhow!("{e}"))?;
        let page = first_page(&doc)?;
        let mut resources = doc
            .get(page)
            .as_dict()
            .and_then(|d| d.get(b"Resources"))
            .map(|r| doc.resolve(r))
            .and_then(|r| r.as_dict().cloned())
            .context("resources")?;
        let show = |kind: Kind| rows.iter().filter(move |r| r.kind == kind).map(|r| self.show(sheet, r, ppi)).collect::<Result<String>>();
        let mut content = show(Kind::Body)?;
        let marks: Vec<&Row> = rows.iter().filter(|r| r.kind == Kind::Mark).collect();
        if let Some(first) = marks.first() {
            let pale = dict([("Type", Object::name("ExtGState")), ("ca", Object::Real(first.strength)), ("CA", Object::Real(first.strength))]);
            resources.set(b"ExtGState".to_vec(), Object::Dict(dict([("Pale", Object::Dict(pale))])));
            let (w, h) = (sheet.size.0 as f64 * 72.0 / ppi, sheet.size.1 as f64 * 72.0 / ppi);
            let own = match mark {
                Mark::Text | Mark::Beneath => format!("q\n/Pale gs\n{}Q\n", show(Kind::Mark)?),
                Mark::Form => {
                    let fonts = resources.get(b"Font").cloned().context("fonts")?;
                    let form = dict([
                        ("Type", Object::name("XObject")),
                        ("Subtype", Object::name("Form")),
                        ("BBox", numbers(&[0.0, 0.0, w, h])),
                        ("Resources", Object::Dict(dict([("Font", fonts)]))),
                    ]);
                    let form = doc.add(Object::Stream(Stream::flate(form, show(Kind::Mark)?.as_bytes())));
                    resources.set(b"XObject".to_vec(), Object::Dict(dict([("Mark", Object::Ref(form))])));
                    "/Artifact <</Type /Pagination /Subtype /Watermark>> BDC\nq\n/Pale gs\n/Mark Do\nQ\nEMC\n".to_owned()
                }
                Mark::Picture => {
                    let picture = self.picture(&mut doc, sheet, &marks)?;
                    resources.set(b"XObject".to_vec(), Object::Dict(dict([("Mark", Object::Ref(picture))])));
                    format!("q\n{w:.4} 0 0 {h:.4} 0 0 cm\n/Mark Do\nQ\n")
                }
            };
            content = if mark == Mark::Beneath { own + &content } else { content + &own };
        }
        let content = doc.add(Object::Stream(Stream::flate(Dict::new(), content.as_bytes())));
        doc.update_dict(page, |d| {
            d.set(b"Contents".to_vec(), Object::Ref(content));
            d.set(b"Resources".to_vec(), Object::Dict(resources));
        })?;
        Ok(Arc::new(halopdf_cos::write_full(&doc, &SaveOptions::default())?))
    }

    /// A picture as large as the page of nothing but `marks`, which the page is seen through.
    fn picture(&self, doc: &mut Document, sheet: &Sheet, marks: &[&Row]) -> Result<ObjRef> {
        let (w, h) = sheet.size;
        let mut seen = vec![0u8; w * h];
        for row in marks {
            let cover = sheet.cover(row)?;
            seen.iter_mut().enumerate().for_each(|(i, v)| *v = (*v).max((f64::from(cover.at(i % w, i / w)) * row.strength * 255.0).round() as u8));
        }
        let ink: Vec<u8> = marks.first().map(|r| r.ink).unwrap_or_default().iter().copied().cycle().take(3 * w * h).collect();
        let picture = |colours: &str| {
            dict([
                ("Type", Object::name("XObject")),
                ("Subtype", Object::name("Image")),
                ("Width", Object::Int(w as i64)),
                ("Height", Object::Int(h as i64)),
                ("ColorSpace", Object::name(colours)),
                ("BitsPerComponent", Object::Int(8)),
            ])
        };
        let mask = doc.add(Object::Stream(Stream::flate(picture("DeviceGray"), &seen)));
        let mut colours = picture("DeviceRGB");
        colours.set(b"SMask".to_vec(), Object::Ref(mask));
        Ok(doc.add(Object::Stream(Stream::flate(colours, &ink))))
    }
}
