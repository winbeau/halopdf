//! Lifts the mark off a picture and shows it: the picture, then the mark on white, on dark blue and on stripes.
//!
//! ```text
//! cargo run -p halopdf-cutout --example look -- in.jpg out.png [strength] [signature] [all]
//! ```

use halopdf_cutout::{Kind, Picture, Prepared, Settings, outline};
use halopdf_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, rest @ ..] = args.as_slice() else { return Err("usage: look in.jpg out.png [strength] [signature] [all]".into()) };
    let image = halopdf_image_codecs::decode(&std::fs::read(from).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let picture = Picture::new(image.width(), image.height(), image.to_rgba8()).map_err(|e| e.to_string())?;
    let kind = if rest.iter().any(|a| a == "signature") { Kind::Signature } else { Kind::Seal };
    let strength = rest.iter().find_map(|a| a.parse().ok()).unwrap_or(halopdf_cutout::DEFAULT_STRENGTH);
    let started = std::time::Instant::now();
    let ready = Prepared::new(&picture, kind).map_err(|e| e.to_string())?;
    let prepared = started.elapsed();
    let mark = ready.cut(Settings { strength, one_ink: !rest.iter().any(|a| a == "all") }).map_err(|e| e.to_string())?;
    println!("{} by {}, {:?}, ready in {prepared:?}, cut in {:?}", mark.width(), mark.height(), outline(&mark), started.elapsed() - prepared);
    let (w, h) = (mark.width() as usize, mark.height() as usize);
    let grounds: [fn(usize, usize) -> [f32; 3]; 3] =
        [|_, _| [255.0; 3], |_, _| [26.0, 51.0, 128.0], |x, y| if (x + y) / 24 % 2 == 0 { [205.0; 3] } else { [150.0; 3] }];
    let beside = picture.fitted(mark.height().max(1));
    let (bw, bh) = (beside.width() as usize, beside.height() as usize);
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..bw {
            let i = (y * bw + x) * 4;
            out.extend(beside.rgba().get(i..i + 3).filter(|_| y < bh).unwrap_or(&[128; 3]));
        }
        for ground in grounds {
            for x in 0..w {
                let p = &mark.rgba()[(y * w + x) * 4..][..4];
                let a = f32::from(p[3]) / 255.0;
                out.extend((0..3).map(|k| (f32::from(p[k]) * a + ground(x, y)[k] * (1.0 - a)).round() as u8));
            }
        }
    }
    let image = Image::from_u8((bw + 3 * w) as u32, h as u32, ChannelLayout::Rgb, out).map_err(|e| e.to_string())?;
    std::fs::write(to, halopdf_image_codecs::encode(&image, Format::Png, &EncodeOptions::default()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
