//! Deterministic pixel comparison and visual diff PNGs for `deck compare` and `deck diff`.
//!
//! Comparisons operate on `image::RgbaImage` buffers decoded by the shared asset loader. Diff
//! images keep unchanged pixels as a dimmed grayscale and paint changed pixels in accent red.

use std::path::Path;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// Pixel comparison summary for two same-sized RGBA images.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffStats {
    pub width: u32,
    pub height: u32,
    pub differing: usize,
    pub over_limit: usize,
    pub max_delta: u8,
    pub mean_delta: f32,
    pub limit: u8,
}

impl DiffStats {
    pub fn ratio(&self) -> f32 {
        let total = (self.width as usize * self.height as usize).max(1);
        self.differing as f32 / total as f32
    }
}

fn decode_image(path: &Path) -> Result<RgbaImage, String> {
    let (width, height, rgba) = crate::asset::decode(path)?;
    RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| format!("{}: invalid RGBA buffer", path.display()))
}

/// Compare two PNG files. `limit` is the per-channel delta above which a pixel counts as "over".
pub fn compare(a: &Path, b: &Path, limit: u8) -> Result<DiffStats, String> {
    let first = decode_image(a)?;
    let second = decode_image(b)?;
    compare_images(&first, &second, limit)
}

/// Compare two RGBA image buffers. Shared by `deck compare`, `deck diff` and unit tests.
pub fn compare_rgba(
    a: &[u8],
    b: &[u8],
    width: u32,
    height: u32,
    limit: u8,
) -> Result<DiffStats, String> {
    if a.len() != b.len() || a.len() % 4 != 0 {
        return Err("image buffers have different sizes".into());
    }
    let first = RgbaImage::from_raw(width, height, a.to_vec())
        .ok_or_else(|| "first image buffer does not match its dimensions".to_string())?;
    let second = RgbaImage::from_raw(width, height, b.to_vec())
        .ok_or_else(|| "second image buffer does not match its dimensions".to_string())?;
    compare_images(&first, &second, limit)
}

/// Compare two decoded images using the `image` crate's pixel iteration.
pub fn compare_images(a: &RgbaImage, b: &RgbaImage, limit: u8) -> Result<DiffStats, String> {
    if a.dimensions() != b.dimensions() {
        let (aw, ah) = a.dimensions();
        let (bw, bh) = b.dimensions();
        return Err(format!("{aw}x{ah} vs {bw}x{bh}"));
    }
    let (width, height) = a.dimensions();
    let mut differing = 0usize;
    let mut over_limit = 0usize;
    let mut max_delta = 0u8;
    let mut sum_delta = 0u64;
    for (pa, pb) in a.pixels().zip(b.pixels()) {
        let mut pixel_max = 0u8;
        let mut pixel_sum = 0u64;
        for channel in 0..4 {
            let delta = pa[channel].abs_diff(pb[channel]);
            pixel_max = pixel_max.max(delta);
            pixel_sum += delta as u64;
        }
        if pixel_max > 0 {
            differing += 1;
        }
        if pixel_max > limit {
            over_limit += 1;
        }
        max_delta = max_delta.max(pixel_max);
        sum_delta += pixel_sum;
    }
    let samples = (width as u64 * height as u64 * 4).max(1);
    Ok(DiffStats {
        width,
        height,
        differing,
        over_limit,
        max_delta,
        mean_delta: sum_delta as f32 / samples as f32,
        limit,
    })
}

/// Compare two PNGs and write a highlighted diff PNG to `out`.
pub fn write_diff(a: &Path, b: &Path, out: &Path) -> Result<DiffStats, String> {
    let first = decode_image(a)?;
    let second = decode_image(b)?;
    let stats = compare_images(&first, &second, 0)?;
    let mut canvas = RgbaImage::new(first.width(), first.height());
    for ((dst, ca), cb) in canvas.pixels_mut().zip(first.pixels()).zip(second.pixels()) {
        let delta = (0..4)
            .map(|channel| ca[channel].abs_diff(cb[channel]))
            .max()
            .unwrap_or(0);
        if delta == 0 {
            // 25% luminance grayscale so the unchanged layout remains readable.
            let luma = ((0.2126 * ca[0] as f32 + 0.7152 * ca[1] as f32 + 0.0722 * ca[2] as f32)
                * 0.25) as u8;
            *dst = Rgba([luma, luma, luma, 255]);
        } else {
            let boost = 128u8.saturating_add(delta / 2);
            *dst = Rgba([u8::MAX, boost, boost / 2, 255]);
        }
    }
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
    }
    DynamicImage::ImageRgba8(canvas)
        .save_with_format(out, ImageFormat::Png)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_images_have_zero_delta() {
        let px = [1u8, 2, 3, 255, 4, 5, 6, 255];
        let stats = compare_rgba(&px, &px, 2, 1, 2).unwrap();
        assert_eq!(stats.differing, 0);
        assert_eq!(stats.max_delta, 0);
        assert_eq!(stats.ratio(), 0.0);
    }

    #[test]
    fn changed_pixels_are_counted_and_mean_delta_is_reported() {
        let a = [0u8, 0, 0, 255, 10, 10, 10, 255];
        let b = [0u8, 0, 0, 255, 20, 10, 10, 255];
        let stats = compare_rgba(&a, &b, 2, 1, 2).unwrap();
        assert_eq!(stats.differing, 1);
        assert_eq!(stats.over_limit, 1);
        assert_eq!(stats.max_delta, 10);
        assert!(stats.mean_delta > 0.0);
    }
}
