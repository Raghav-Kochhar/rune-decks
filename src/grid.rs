//! Contact sheets: thumbnails of every rendered slide in one PNG, composed with the `image`
//! crate's nearest-neighbour resize and pixel replacement for deterministic, fast output.

use std::io::BufWriter;
use std::path::{Path, PathBuf};

use image::imageops::{FilterType, replace, resize};
use image::{Rgba, RgbaImage};

pub const THUMB_W: u32 = 480;
pub const THUMB_H: u32 = 270;
pub const GAP: u32 = 12;
pub const COLS: usize = 3;
/// The deck's background, so gaps match the stage.
pub const BG: [u8; 4] = [10, 11, 15, 255];

pub fn write_grid(out: &Path, pngs: &[PathBuf]) -> Result<PathBuf, String> {
    if pngs.is_empty() {
        return Err("no slides to compose".into());
    }
    let cols = COLS.min(pngs.len());
    let rows = pngs.len().div_ceil(cols);
    let width = cols as u32 * THUMB_W + (cols as u32 + 1) * GAP;
    let height = rows as u32 * THUMB_H + (rows as u32 + 1) * GAP;
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba(BG));

    for (index, png) in pngs.iter().enumerate() {
        let (sw, sh, rgba) = crate::asset::decode(png)?;
        let source = RgbaImage::from_raw(sw, sh, rgba)
            .ok_or_else(|| format!("{}: invalid RGBA buffer", png.display()))?;
        let thumb = resize(&source, THUMB_W, THUMB_H, FilterType::Nearest);
        let col = (index % cols) as i64;
        let row = (index / cols) as i64;
        let ox = GAP as i64 + col * (THUMB_W as i64 + GAP as i64);
        let oy = GAP as i64 + row * (THUMB_H as i64 + GAP as i64);
        replace(&mut canvas, &thumb, ox, oy);
    }

    let path = out.join("contact-sheet.png");
    let file = BufWriter::new(
        std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    );
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    writer
        .write_image_data(canvas.as_raw())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    writer
        .finish()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel_png(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        let file = BufWriter::new(std::fs::File::create(&path).unwrap());
        let mut encoder = png::Encoder::new(file, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ])
            .unwrap();
        writer.finish().unwrap();
        path
    }

    #[test]
    fn composes_a_deterministic_grid() {
        let dir = std::env::temp_dir().join(format!("rune-deck-grid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = pixel_png(&dir, "a.png");
        let sheet = write_grid(&dir, &[a.clone(), a]).unwrap();
        let bytes = std::fs::read(&sheet).unwrap();
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        assert_eq!(width, 2 * THUMB_W + 3 * GAP);
        assert_eq!(height, THUMB_H + 2 * GAP);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
