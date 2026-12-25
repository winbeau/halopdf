//! Compares two builds of the renderer pixel by pixel. Each line of LIST is `path<TAB>page`, pages counted from 1.
//!
//! `page_pixels compare OLD LIST` starts `OLD dump LIST`, `OLD` being this program from the other build, and compares its
//! pixels with its own. It prints one line for each view that differs: file, page, view, size, how many pixels differ, the
//! largest difference, how many differ by 1, 2, 3-4, 5-8, 9-16, 17-32, 33-64 and more, and the box of the pixels that
//! differ by more than 8.
//! `page_pixels show OLD FILE PAGE VIEW OUT` writes `OUT.old.ppm`, `OUT.new.ppm` and `OUT.diff.ppm`.
//! `page_pixels dump LIST` writes the pixels of every view to the standard output, for `compare`.
//!
//! A file with a password has it beside it, in a file of the same name that ends in `.txt`.

use std::error::Error;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use halopdf_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind, Tile};

type Outcome<T> = Result<T, Box<dyn Error>>;

/// One way a page is drawn.
struct View {
    name: &'static str,
    /// As the page view draws it, which may use fonts of this computer.
    on_screen: bool,
    scale: f32,
    tile: Option<Tile>,
    preview: bool,
}

const VIEWS: [View; 3] = [
    View { name: "screen", on_screen: true, scale: 1.5, tile: None, preview: false },
    View { name: "preview", on_screen: false, scale: 0.4, tile: None, preview: true },
    View { name: "tile", on_screen: false, scale: 4.0, tile: Some(Tile { x: 200, y: 200, w: 700, h: 700 }), preview: false },
];

/// A picture, four bytes a pixel.
#[derive(PartialEq)]
struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Picture {
    fn write(&self, out: &mut impl Write) -> Outcome<()> {
        for number in [self.width, self.height, u32::try_from(self.rgba.len())?] {
            out.write_all(&number.to_le_bytes())?;
        }
        Ok(out.write_all(&self.rgba)?)
    }

    fn read(input: &mut impl Read) -> Outcome<Self> {
        let mut number = || -> Outcome<u32> {
            let mut bytes = [0u8; 4];
            input.read_exact(&mut bytes)?;
            Ok(u32::from_le_bytes(bytes))
        };
        let (width, height, len) = (number()?, number()?, number()?);
        let mut rgba = vec![0u8; len as usize];
        input.read_exact(&mut rgba)?;
        Ok(Self { width, height, rgba })
    }

    /// Writes it as a PPM file, each colour made by `of` from the pixel and its place.
    fn save(&self, path: &str, of: impl Fn(usize, &[u8]) -> [u8; 3]) -> Outcome<()> {
        let mut out = BufWriter::new(std::fs::File::create(path)?);
        write!(out, "P6\n{} {}\n255\n", self.width, self.height)?;
        for (at, pixel) in self.rgba.as_chunks::<4>().0.iter().enumerate() {
            out.write_all(&of(at, pixel))?;
        }
        Ok(out.flush()?)
    }
}

/// The file whose pages are drawn, kept from page to page.
#[derive(Default)]
struct Pages {
    file: String,
    plain: Option<PageRenderer>,
    screen: Option<PageRenderer>,
}

impl Pages {
    fn draw(&mut self, file: &str, page: usize, view: &View) -> Outcome<Picture> {
        if self.file != file || self.plain.is_none() {
            let bytes = Arc::new(std::fs::read(file)?);
            let password = std::fs::read_to_string(Path::new(file).with_extension("txt")).ok();
            let config = RenderConfig { password: password.map(|text| text.trim_end_matches('\n').into()), ..RenderConfig::default() };
            self.plain = Some(PageRenderer::new(bytes.clone(), config.clone()));
            self.screen = Some(PageRenderer::new(bytes, config.on_screen()));
            file.clone_into(&mut self.file);
        }
        let renderer = if view.on_screen { self.screen.as_mut() } else { self.plain.as_mut() }.ok_or("no file is open")?;
        let page = page.checked_sub(1).ok_or("pages are counted from 1")?;
        let drawn =
            renderer.render(RenderRequest { page, kind: RequestKind::Pixels, tile: view.tile, scale: view.scale, tag: 0, preview: view.preview });
        Ok(Picture { width: drawn.width, height: drawn.height, rgba: drawn.rgba.to_vec() })
    }
}

/// The largest difference of a colour of two pixels.
fn apart(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}

/// What is said of two pictures that are not the same.
fn told(old: &Picture, new: &Picture) -> String {
    if (old.width, old.height) != (new.width, new.height) {
        return format!("SIZE {}x{} -> {}x{}", old.width, old.height, new.width, new.height);
    }
    let mut steps = [0usize; 8];
    let (mut count, mut most) = (0usize, 0u8);
    let mut around: Option<[usize; 4]> = None;
    for (at, (a, b)) in new.rgba.as_chunks::<4>().0.iter().zip(old.rgba.as_chunks::<4>().0).enumerate() {
        let by = apart(a, b);
        if by == 0 {
            continue;
        }
        count += 1;
        most = most.max(by);
        // 1, 2, 3-4, 5-8 and so on: the bits of one less.
        let step = (u8::BITS - (by - 1).leading_zeros()) as usize;
        if let Some(step) = steps.get_mut(step.min(7)) {
            *step += 1;
        }
        if by > 8 {
            let (x, y) = (at % new.width as usize, at / new.width as usize);
            let [left, top, right, bottom] = around.unwrap_or([x, y, x, y]);
            around = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
        }
    }
    let list = |numbers: &[usize], between: &str| numbers.iter().map(usize::to_string).collect::<Vec<_>>().join(between);
    let around = around.map_or_else(|| "-".to_owned(), |around| list(&around, ","));
    format!("{}x{}\t{count}\t{most}\t{}\t{around}", new.width, new.height, list(&steps, " "))
}

fn listed(path: &str) -> Outcome<Vec<(String, usize)>> {
    let lines = std::fs::read_to_string(path)?;
    lines
        .lines()
        .map(|line| {
            let (file, page) = line.split_once('\t').ok_or_else(|| format!("not `path<TAB>page`: {line}"))?;
            Ok((file.to_owned(), page.parse()?))
        })
        .collect()
}

fn dump(list: &str) -> Outcome<()> {
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut pages = Pages::default();
    for (file, page) in listed(list)? {
        for view in &VIEWS {
            pages.draw(&file, page, view)?.write(&mut out)?;
        }
    }
    Ok(out.flush()?)
}

fn compare(old: &str, list: &str) -> Outcome<()> {
    let mut other = Command::new(old).args(["dump", list]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut input = BufReader::with_capacity(1 << 20, other.stdout.take().ok_or("the other program has no output")?);
    let mut pages = Pages::default();
    for (file, page) in listed(list)? {
        let name = Path::new(&file).file_name().unwrap_or_default().to_string_lossy();
        for view in &VIEWS {
            let (new, old) = (pages.draw(&file, page, view)?, Picture::read(&mut input)?);
            if new != old {
                println!("{name}\t{page}\t{}\t{}", view.name, told(&old, &new));
            }
        }
    }
    other.wait()?;
    Ok(())
}

fn show(old: &str, file: &str, page: usize, view: &str, out: &str) -> Outcome<()> {
    let at = VIEWS.iter().position(|known| known.name == view).ok_or("the view is screen, preview or tile")?;
    let list = format!("{out}.list");
    std::fs::write(&list, format!("{file}\t{page}"))?;
    let dumped = Command::new(old).args(["dump", &list]).stderr(Stdio::null()).output()?.stdout;
    std::fs::remove_file(&list)?;
    let mut input = dumped.as_slice();
    let mut before = Picture::read(&mut input)?;
    for _ in 0..at {
        before = Picture::read(&mut input)?;
    }
    let view = VIEWS.get(at).ok_or("no such view")?;
    let now = Pages::default().draw(file, page, view)?;
    let plain = |_: usize, pixel: &[u8]| [0, 1, 2].map(|i| pixel.get(i).copied().unwrap_or(0));
    before.save(&format!("{out}.old.ppm"), plain)?;
    now.save(&format!("{out}.new.ppm"), plain)?;
    now.save(&format!("{out}.diff.ppm"), |at, pixel| {
        let old = before.rgba.get(at * 4..at * 4 + 4).unwrap_or(&[0; 4]);
        [0, 1, 2].map(|i| {
            let by = |of: &[u8]| of.get(i).copied().unwrap_or(0);
            255 - by(pixel).abs_diff(by(old)).saturating_mul(8)
        })
    })
}

fn main() -> Outcome<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["dump", list] => dump(list),
        ["compare", old, list] => compare(old, list),
        ["show", old, file, page, view, out] => show(old, file, page.parse()?, view, out),
        _ => Err("page_pixels compare OLD LIST | show OLD FILE PAGE VIEW OUT | dump LIST".into()),
    }
}
