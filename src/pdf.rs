//! Deterministic raster PDF writer built on the `krilla` PDF crate: one 960x540-pt page per
//! rendered slide, each page embedding its captured PNG. Text is raster (not selectable); that is
//! the documented trade for a portable file.

use std::path::{Path, PathBuf};

use krilla::Document;
use krilla::geom::Size;
use krilla::image::Image;
use krilla::page::PageSettings;

/// Page size in points: a 1920x1080 capture becomes a 960x540 pt page (13.33 x 7.5 in).
const PAGE_W: f32 = 960.0;
const PAGE_H: f32 = 540.0;

pub fn write_pdf(out: &Path, pngs: &[PathBuf], _title: &str) -> Result<PathBuf, String> {
    if pngs.is_empty() {
        return Err("no pages to write".into());
    }
    let mut doc = Document::new();
    let page_size =
        Size::from_wh(PAGE_W, PAGE_H).ok_or_else(|| "invalid PDF page size".to_string())?;
    for png in pngs {
        let decoded = image::ImageReader::open(png)
            .map_err(|e| format!("{}: {e}", png.display()))?
            .decode()
            .map_err(|e| format!("{}: {e}", png.display()))?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        let image = Image::from_rgba8(rgba.into_raw(), width, height);
        let settings = PageSettings::from_wh(PAGE_W, PAGE_H)
            .ok_or_else(|| "invalid PDF page size".to_string())?;
        let mut page = doc.start_page_with(settings);
        let mut surface = page.surface();
        surface.draw_image(image, page_size);
        surface.finish();
        page.finish();
    }
    let bytes = doc
        .finish()
        .map_err(|e| format!("raster PDF encode failed: {e}"))?;
    let path = out.join("deck.pdf");
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_page_per_image() {
        let dir = std::env::temp_dir().join(format!("rune-deck-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pixel.png");
        let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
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

        let pdf = write_pdf(&dir, &[path.clone(), path.clone()], "Two pages").unwrap();
        let bytes = std::fs::read(&pdf).unwrap();
        assert!(bytes.starts_with(b"%PDF-"), "missing PDF header");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/MediaBox[0 0 960 540]"), "{text}");
        assert_eq!(text.matches("/Type/Page/").count(), 2, "{text}");
        let again = write_pdf(&dir, &[path.clone(), path], "Two pages").unwrap();
        assert_eq!(std::fs::read(&again).unwrap(), bytes, "deterministic");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
