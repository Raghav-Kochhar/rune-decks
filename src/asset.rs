//! Image assets with a path sandbox: paths in a deck are relative, stay inside the deck's
//! directory after symlink resolution, and are small enough to decode every frame from cache.
//! PNG, JPEG, WebP and GIF (first frame) are accepted; all decode to straight-alpha RGBA8.

use std::path::{Component, Path};

use path_clean::PathClean;

pub const MAX_ASSET_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_MEDIA_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_ASSET_SIDE: u32 = 8192;
pub const MAX_ASSET_PIXELS: u64 = 16_000_000;

/// Relative, forward-slash local media path with an allowlisted container extension.
pub fn validate_media_path(src: &str) -> Result<(), String> {
    if src.is_empty() {
        return Err("must not be empty".into());
    }
    if src.contains('\\') {
        return Err("use forward slashes".into());
    }
    let path = Path::new(src);
    if path.is_absolute() {
        return Err("must be relative to the deck".into());
    }
    if path.clean() != path
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("must not contain `.` or `..`".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !matches!(
        extension.as_str(),
        "mp4"
            | "m4v"
            | "mov"
            | "webm"
            | "mkv"
            | "avi"
            | "mp3"
            | "m4a"
            | "aac"
            | "wav"
            | "flac"
            | "ogg"
            | "oga"
            | "opus"
    ) {
        return Err("must be an .mp4/.mov/.webm/.mkv/.avi video or .mp3/.m4a/.wav/.flac/.ogg/.opus audio file".into());
    }
    Ok(())
}

/// Existence, sandbox containment and size checks for a media source.
pub fn check_media_file(dir: &Path, src: &str) -> Result<(), String> {
    validate_media_path(src)?;
    let root = dir
        .canonicalize()
        .map_err(|e| format!("deck directory: {e}"))?;
    let path = dir.join(src);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err("resolves outside the deck directory".into());
    }
    let meta =
        std::fs::metadata(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))?;
    if !meta.is_file() {
        return Err("must be a regular file".into());
    }
    if meta.len() > MAX_MEDIA_BYTES {
        return Err(format!(
            "{}: {} bytes, over the 200 MiB media cap",
            canonical.display(),
            meta.len()
        ));
    }
    Ok(())
}

/// Structural check for a path written in the deck: relative, forward-slash, `.png`, no `..`.
pub fn validate_path(asset: &str) -> Result<(), String> {
    if asset.is_empty() {
        return Err("must not be empty".into());
    }
    if asset.contains('\\') {
        return Err("use forward slashes".into());
    }
    let path = Path::new(asset);
    if path.is_absolute() {
        return Err("must be relative to the deck".into());
    }
    if path.clean() != path
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("must not contain `.` or `..`".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return Err("must be a .png, .jpg, .jpeg, .webp or .gif file".into());
    }
    Ok(())
}

/// Structural check for a WebVTT caption path in a deck: relative, forward-slash, `.vtt`.
pub fn validate_caption_path(src: &str) -> Result<(), String> {
    if src.is_empty() {
        return Err("must not be empty".into());
    }
    if src.contains('\\') {
        return Err("use forward slashes".into());
    }
    let path = Path::new(src);
    if path.is_absolute()
        || path.clean() != path
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("must be relative and contain no `.` or `..`".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if extension != "vtt" {
        return Err("must be a .vtt file".into());
    }
    Ok(())
}

/// Existence, sandbox, size and WebVTT parse checks for a caption file.
pub fn check_caption_file(dir: &Path, src: &str) -> Result<(), String> {
    validate_caption_path(src)?;
    let root = dir
        .canonicalize()
        .map_err(|e| format!("deck directory: {e}"))?;
    let path = dir.join(src);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err("resolves outside the deck directory".into());
    }
    let meta =
        std::fs::metadata(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))?;
    if !meta.is_file() {
        return Err("must be a regular file".into());
    }
    if meta.len() > 2 * 1024 * 1024 {
        return Err(format!(
            "{}: {} bytes, over the 2 MiB caption cap",
            canonical.display(),
            meta.len()
        ));
    }
    crate::captions::load(dir, src)?;
    Ok(())
}

/// Existence, sandbox and header checks against the deck's directory.
pub fn check_file(dir: &Path, asset: &str) -> Result<(), String> {
    validate_path(asset)?;
    let root = dir
        .canonicalize()
        .map_err(|e| format!("deck directory: {e}"))?;
    let path = dir.join(asset);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err("resolves outside the deck directory".into());
    }
    let size = std::fs::metadata(&canonical)
        .map_err(|e| format!("{}: {e}", canonical.display()))?
        .len();
    if size > MAX_ASSET_BYTES {
        return Err(format!(
            "{}: {size} bytes, over the 16 MiB asset cap",
            canonical.display()
        ));
    }
    let (width, height) = dimensions(&canonical)?;
    if width == 0
        || height == 0
        || width > MAX_ASSET_SIDE
        || height > MAX_ASSET_SIDE
        || width as u64 * height as u64 > MAX_ASSET_PIXELS
    {
        return Err(format!(
            "{}: {width}x{height} is outside 1..={MAX_ASSET_SIDE} per side and {MAX_ASSET_PIXELS} pixels",
            canonical.display()
        ));
    }
    Ok(())
}

fn image_reader(
    path: &Path,
) -> Result<image::ImageReader<std::io::BufReader<std::fs::File>>, String> {
    Ok(image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("{}: {e}", path.display()))?)
}

/// Header dimensions without decoding pixels.
pub fn dimensions(path: &Path) -> Result<(u32, u32), String> {
    image_reader(path)?
        .into_dimensions()
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Decode an image to straight-alpha RGBA8, the only form `Pixels` takes.
pub fn decode(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let decoded = image_reader(path)?
        .decode()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let rgba = decoded.to_rgba8();
    Ok((rgba.width(), rgba.height(), rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_relative_images_without_escapes() {
        for ok in [
            "assets/shot.png",
            "assets/photo.jpg",
            "assets/hero.webp",
            "a/b.gif",
        ] {
            assert!(validate_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "/tmp/x.png",
            "../x.png",
            "assets/../x.png",
            "assets\\x.png",
            "assets/x.svg",
            "assets/x.bmp",
            "./x.png",
        ] {
            assert!(validate_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn jpeg_decodes_to_rgba() {
        let path = std::env::temp_dir().join(format!("rune-deck-asset-{}.jpg", std::process::id()));
        let rgb: Vec<u8> = [255u8, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255].repeat(4);
        let mut out = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
        encoder
            .encode(&rgb, 4, 4, image::ExtendedColorType::Rgb8)
            .unwrap();
        std::fs::write(&path, out).unwrap();
        let (w, h, rgba) = decode(&path).unwrap();
        assert_eq!((w, h), (4, 4));
        assert_eq!(rgba.len(), 4 * 4 * 4);
        assert_eq!(dimensions(&path).unwrap(), (4, 4));
        let _ = std::fs::remove_file(&path);
    }

    fn write_png_fixture(
        name: &str,
        color: png::ColorType,
        depth: png::BitDepth,
        palette: Option<(Vec<u8>, Vec<u8>)>,
        data: &[u8],
    ) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("rune-deck-{name}-{}.png", std::process::id()));
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, 2, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if let Some((colors, trns)) = palette {
                encoder.set_palette(colors);
                encoder.set_trns(trns);
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
        }
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn palette_png_with_transparency_decodes_to_rgba() {
        let path = write_png_fixture(
            "palette",
            png::ColorType::Indexed,
            png::BitDepth::Eight,
            Some((vec![255, 0, 0, 0, 0, 255], vec![255, 128])),
            &[0, 1],
        );
        let (w, h, rgba) = decode(&path).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![255, 0, 0, 255, 0, 0, 255, 128]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sixteen_bit_png_strips_to_eight_bit_channels() {
        let path = write_png_fixture(
            "rgb16",
            png::ColorType::Rgb,
            png::BitDepth::Sixteen,
            None,
            &[
                0xFF, 0xFF, 0x00, 0x00, 0x80, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00,
            ],
        );
        let (w, h, rgba) = decode(&path).unwrap();
        assert_eq!((w, h), (2, 1));
        let first = &rgba[0..4];
        assert_eq!(first[0], 255);
        assert_eq!(first[1], 0);
        assert!(first[2] == 128 || first[2] == 127, "green={}", first[2]);
        assert_eq!(first[3], 255);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_sandbox_rejects_a_file_outside_the_deck() {
        let dir = std::env::temp_dir().join(format!("rune-deck-asset-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("deck")).unwrap();
        std::fs::write(dir.join("outside.png"), b"not a png").unwrap();
        let err = check_file(&dir.join("deck"), "../outside.png").unwrap_err();
        assert!(err.contains("must not contain"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn media_paths_are_sandboxed() {
        for ok in ["assets/demo.mp4", "audio/tone.wav", "a/b.webm", "clip.mov"] {
            assert!(validate_media_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "/abs/demo.mp4",
            "../demo.mp4",
            "assets\\demo.mp4",
            "assets/run.exe",
            "./a.mp4",
        ] {
            assert!(validate_media_path(bad).is_err(), "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("rune-deck-media-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("deck")).unwrap();
        std::fs::write(dir.join("outside.mp4"), b"x").unwrap();
        let err = check_media_file(&dir.join("deck"), "../outside.mp4").unwrap_err();
        assert!(err.contains("must not contain"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
