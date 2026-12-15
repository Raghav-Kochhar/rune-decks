//! Vector PDF export built on the `krilla` PDF crate and `parley` text layout.
//!
//! Each slide is laid out once by Rune's real view function. Laid-out elements contribute their
//! boxes, fills, borders and glyph runs; Rune `Shape` geometry is captured by key and replayed as
//! PDF vector paths. Images and Mermaid card regions (whose internal shapes come from
//! `rune-mermaid`) are embedded as clipped rasters while surrounding copy stays vector text.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path as KPath, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use parley::style::{FontFamily, FontFamilyName, FontStyle, FontWeight, LineHeight, StyleProperty};
use parley::{BaseDirection, FontContext, LayoutContext};
use rune::shape::{FillRule as RFillRule, Op, Shape};
use rune::{Color, Pixels};

use crate::deck::Deck;
use crate::render::geometry::Rect;
use crate::rich::RichPaint;

static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Everything a slide's layout contributes to the vector PDF beyond its element tree: Rune
/// `Shape` geometry keyed by element key, decoded image pixels keyed by element key, and rich
/// inline paints keyed by plain copy. One `DisplayList` is captured per slide and consumed by
/// the PDF exporter.
#[derive(Default)]
pub struct DisplayList {
    shapes: HashMap<String, Shape>,
    images: HashMap<String, (u32, u32, Vec<u8>)>,
    rich: HashMap<String, Vec<RichPaint>>,
    isolations: HashMap<String, Vec<(usize, usize, rune::Direction)>>,
}

impl DisplayList {
    pub fn note_rich(
        &mut self,
        plain: &str,
        paints: Vec<RichPaint>,
        isolations: Vec<(usize, usize, rune::Direction)>,
    ) {
        if !paints.is_empty() {
            self.rich.insert(plain.to_string(), paints);
        }
        if !isolations.is_empty() {
            self.isolations.insert(plain.to_string(), isolations);
        }
    }

    pub fn note_shape(&mut self, key: &str, shape: &Shape) {
        self.shapes.insert(key.to_string(), shape.clone());
    }

    pub fn note_image(&mut self, key: &str, pixels: &Pixels) {
        if let Some((width, height, rgba)) = pixels.to_rgba() {
            if width > 0 && height > 0 {
                self.images.insert(key.to_string(), (width, height, rgba));
            }
        }
    }

    pub fn shape(&self, key: &str) -> Option<&Shape> {
        self.shapes.get(key)
    }

    pub fn image(&self, key: &str) -> Option<&(u32, u32, Vec<u8>)> {
        self.images.get(key)
    }

    pub fn rich(&self, text: &str) -> Option<&[RichPaint]> {
        self.rich.get(text).map(Vec::as_slice)
    }

    pub fn isolations(&self, text: &str) -> Option<&[(usize, usize, rune::Direction)]> {
        self.isolations.get(text).map(Vec::as_slice)
    }
}

fn active_display_list() -> &'static Mutex<Option<DisplayList>> {
    static LIST: OnceLock<Mutex<Option<DisplayList>>> = OnceLock::new();
    LIST.get_or_init(|| Mutex::new(None))
}

/// Records palette-resolved inline rich runs for the plain copy of an element being captured
/// (no-op outside PDF export), so vector PDF keeps bold/italic/code/link/badge/icon parity.
pub fn note_rich(
    plain: &str,
    paints: Vec<RichPaint>,
    isolations: Vec<(usize, usize, rune::Direction)>,
) {
    if !CAPTURING.load(Ordering::Acquire) || (paints.is_empty() && isolations.is_empty()) {
        return;
    }
    if let Some(list) = active_display_list()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        list.note_rich(plain, paints, isolations);
    }
}

/// Records a vector shape for the slide currently being captured (no-op outside PDF export).
pub fn note_shape(key: &str, shape: &Shape) {
    if !CAPTURING.load(Ordering::Acquire) {
        return;
    }
    if let Some(list) = active_display_list()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        list.note_shape(key, shape);
    }
}

/// Records decoded image pixels for the slide currently being captured.
pub fn note_image(key: &str, pixels: &Pixels) {
    if !CAPTURING.load(Ordering::Acquire) {
        return;
    }
    if let Some(list) = active_display_list()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        list.note_image(key, pixels);
    }
}

fn begin_capture() {
    *active_display_list()
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(DisplayList::default());
    CAPTURING.store(true, Ordering::Release);
}

fn end_capture() -> DisplayList {
    CAPTURING.store(false, Ordering::Release);
    active_display_list()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap_or_default()
}

fn srgb8(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * libm::powf(c, 1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn pdf_color(c: Color) -> (rgb::Color, f32) {
    (
        rgb::Color::new(srgb8(c.r), srgb8(c.g), srgb8(c.b)),
        c.a.clamp(0.0, 1.0),
    )
}

fn nf(v: f32) -> NormalizedF32 {
    if v <= 0.0 {
        NormalizedF32::ZERO
    } else if v >= 1.0 {
        NormalizedF32::ONE
    } else {
        NormalizedF32::new(v).unwrap_or(NormalizedF32::ONE)
    }
}

fn fill_for(color: Color, opacity: f32, rule: FillRule) -> Fill {
    let (paint, alpha) = pdf_color(color);
    Fill {
        paint: paint.into(),
        opacity: nf(alpha * opacity),
        rule,
    }
}

fn stroke_for(color: Color, width: f32, opacity: f32, cap: LineCap, join: LineJoin) -> Stroke {
    let (paint, alpha) = pdf_color(color);
    Stroke {
        paint: paint.into(),
        width,
        line_cap: cap,
        line_join: join,
        opacity: nf(alpha * opacity),
        ..Default::default()
    }
}

struct TextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<rgb::Color>,
    fonts: HashMap<(u64, u32, Vec<i16>), Font>,
    fallback: Font,
    body_family: String,
    mono_family: String,
    math_family: String,
}

impl TextEngine {
    fn new(deck: &Deck) -> Result<Self, String> {
        let mut collection =
            parley::fontique::Collection::new(parley::fontique::CollectionOptions {
                shared: false,
                system_fonts: false,
            });
        let mut faces: Vec<&'static [u8]> = crate::EMBEDDED_FONTS.to_vec();
        if let Some(brand) = deck.brand {
            for face in brand.fonts.iter() {
                if !faces.iter().any(|bytes| std::ptr::eq(*bytes, face.bytes)) {
                    faces.push(face.bytes);
                }
            }
        }
        for bytes in faces {
            collection.register_fonts(parley::fontique::Blob::new(Arc::new(bytes.to_vec())), None);
        }
        let font_cx = FontContext {
            collection,
            source_cache: parley::fontique::SourceCache::default(),
        };
        let fallback = Font::new(krilla::Data::from(crate::EMBEDDED_FONTS[0]), 0)
            .ok_or_else(|| "could not load Inter for PDF text".to_string())?;
        let body_family = deck
            .brand
            .and_then(|brand| brand.fonts.body.map(|face| face.family))
            .unwrap_or("Inter")
            .to_string();
        let mono_family = deck
            .brand
            .and_then(|brand| brand.fonts.mono.map(|face| face.family))
            .unwrap_or("IBM Plex Mono")
            .to_string();
        Ok(Self {
            font_cx,
            layout_cx: LayoutContext::new(),
            fonts: HashMap::new(),
            fallback,
            body_family,
            mono_family,
            math_family: "STIX Two Math".to_string(),
        })
    }

    fn base_names(&self, raw_family: &str) -> Vec<String> {
        let mut names = Vec::new();
        if raw_family.is_empty()
            || raw_family.eq_ignore_ascii_case("Inter")
            || raw_family.eq_ignore_ascii_case("sans")
        {
            names.push(self.body_family.clone());
        } else if raw_family.eq_ignore_ascii_case("IBM Plex Mono")
            || raw_family.eq_ignore_ascii_case("mono")
        {
            names.push(self.mono_family.clone());
        } else {
            names.push(raw_family.to_string());
        }
        for fallback in [
            self.body_family.as_str(),
            "Inter",
            "lucide",
            self.math_family.as_str(),
            "DejaVu Sans",
        ] {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(fallback)) {
                names.push(fallback.to_string());
            }
        }
        names
    }

    fn mono_names(&self) -> Vec<String> {
        let mut names = vec![self.mono_family.clone()];
        for fallback in [
            self.body_family.as_str(),
            "Inter",
            "lucide",
            self.math_family.as_str(),
            "DejaVu Sans",
        ] {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(fallback)) {
                names.push(fallback.to_string());
            }
        }
        names
    }

    fn math_names(&self) -> Vec<String> {
        let mut names = vec![self.math_family.clone()];
        for fallback in [self.body_family.as_str(), "Inter", "lucide", "DejaVu Sans"] {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(fallback)) {
                names.push(fallback.to_string());
            }
        }
        names
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        surface: &mut Surface,
        text: &str,
        rect: [f32; 4],
        inset: [f32; 4],
        style: &rune::ResolvedTextStyle,
        color: Color,
        opacity: f32,
        wrap: bool,
        base_direction: rune::Direction,
        paints: Option<&[RichPaint]>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let mark_map = text
            .chars()
            .any(crate::rich::is_isolate_mark)
            .then(|| mark_map(text));
        let plain_text: &str = mark_map.as_ref().map_or(text, |(plain, _)| plain.as_str());
        let raw_family = style.family.as_deref().unwrap_or("");
        let size = style.size.max(1.0);
        let line_height = style.line_height.max(1.0);
        let weight = style.weight.clamp(100.0, 900.0);
        let (fill_color, alpha) = pdf_color(color);
        let base_family = family_list(self.base_names(raw_family));
        let mono_family = family_list(self.mono_names());
        let math_family = family_list(self.math_names());
        let mut builder = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, text, 1.0, false);
        builder.set_base_direction(match base_direction {
            rune::Direction::Rtl => BaseDirection::Rtl,
            rune::Direction::Ltr => BaseDirection::Ltr,
            rune::Direction::Auto => BaseDirection::Auto,
        });
        builder.push_default(StyleProperty::Brush(fill_color));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(line_height)));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        if style.tracking.abs() > 0.001 {
            builder.push_default(StyleProperty::LetterSpacing(style.tracking));
        }
        builder.push_default(StyleProperty::FontFamily(base_family));
        if let Some(paints) = paints {
            for paint in paints {
                let start = paint.start.min(text.len());
                let end = paint.end.min(text.len());
                if start >= end {
                    continue;
                }
                let range = start..end;
                if paint.icon {
                    builder.push(
                        StyleProperty::FontFamily(family_list(vec!["lucide".to_string()])),
                        range.clone(),
                    );
                } else if paint.math {
                    builder.push(
                        StyleProperty::FontFamily(math_family.clone()),
                        range.clone(),
                    );
                } else if paint.mono {
                    builder.push(
                        StyleProperty::FontFamily(mono_family.clone()),
                        range.clone(),
                    );
                }
                if let Some(weight) = paint.weight {
                    builder.push(
                        StyleProperty::FontWeight(FontWeight::new(weight)),
                        range.clone(),
                    );
                }
                if paint.italic {
                    builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
                }
                if let Some(color) = paint.color {
                    builder.push(StyleProperty::Brush(pdf_color(color).0), range);
                }
            }
        }
        let mut layout = builder.build(text);
        let avail_w = (rect[2] - inset[0] - inset[2]).max(1.0);
        if wrap {
            layout.break_all_lines(Some(avail_w));
        } else {
            layout.break_all_lines(None);
        }
        layout.align(parley::Alignment::Start, Default::default());
        // Unwrapped text lays out at its natural width, so RTL start alignment needs the
        // remaining line-box space added explicitly (wrapped lines get it from Parley).
        let natural_rtl_shift = if !wrap && matches!(base_direction, rune::Direction::Rtl) {
            avail_w - layout.width()
        } else {
            0.0
        };

        let origin_x = rect[0] + inset[0] + natural_rtl_shift;
        let origin_y = rect[1] + inset[1];
        let paint_alpha = alpha * opacity;
        let paints = paints.unwrap_or(&[]);
        for line in layout.lines() {
            let metrics = *line.metrics();
            let baseline_y = origin_y + metrics.baseline;
            let line_top = origin_y + metrics.content_block_min_coord;
            let line_bottom = origin_y + metrics.content_block_max_coord;
            let line_offset_x = origin_x + metrics.offset;

            // Background badges and link underlines are drawn first so glyphs stay on top.
            let mut pen = line_offset_x;
            let mut badge: Option<(f32, f32, usize)> = None;
            let mut underline: Option<(f32, f32, usize)> = None;
            for run in line.runs() {
                for cluster in run.visual_clusters() {
                    if cluster.is_ligature_continuation() {
                        continue;
                    }
                    let mut width = 0.0;
                    for glyph in cluster.glyphs() {
                        width += glyph.advance;
                    }
                    let cluster_start = pen;
                    let cluster_end = pen + width;
                    pen = cluster_end;
                    let range = cluster.text_range();
                    let bg = paints.iter().position(|p| {
                        p.background.is_some() && p.start < range.end && range.start < p.end
                    });
                    match (bg, badge) {
                        (Some(idx), Some((x0, x1, cur))) if cur == idx => {
                            badge = Some((x0.min(cluster_start), x1.max(cluster_end), idx));
                        }
                        (Some(idx), _) => {
                            flush_badge(
                                surface,
                                &mut badge,
                                paints,
                                line_top,
                                line_bottom,
                                opacity,
                            );
                            badge = Some((cluster_start, cluster_end, idx));
                        }
                        (None, _) => {
                            flush_badge(
                                surface,
                                &mut badge,
                                paints,
                                line_top,
                                line_bottom,
                                opacity,
                            );
                        }
                    }
                    let link = paints
                        .iter()
                        .position(|p| p.underline && p.start < range.end && range.start < p.end);
                    match (link, underline) {
                        (Some(idx), Some((x0, x1, cur))) if cur == idx => {
                            underline = Some((x0.min(cluster_start), x1.max(cluster_end), idx));
                        }
                        (Some(idx), _) => {
                            flush_underline(
                                surface,
                                &mut underline,
                                paints,
                                opacity,
                                baseline_y,
                                size,
                            );
                            underline = Some((cluster_start, cluster_end, idx));
                        }
                        (None, _) => {
                            flush_underline(
                                surface,
                                &mut underline,
                                paints,
                                opacity,
                                baseline_y,
                                size,
                            );
                        }
                    }
                }
            }
            flush_badge(surface, &mut badge, paints, line_top, line_bottom, opacity);
            flush_underline(surface, &mut underline, paints, opacity, baseline_y, size);

            let mut line_x = line_offset_x;
            for run in line.runs() {
                let font_handle = run.font().clone();
                let norm: Vec<i16> = run
                    .normalized_coords()
                    .iter()
                    .map(|c| c.to_bits())
                    .collect();
                let font_key = (
                    font_handle.data.id(),
                    font_handle.index as u32,
                    norm.clone(),
                );
                let krilla_font = if let Some(font) = self.fonts.get(&font_key) {
                    font.clone()
                } else {
                    let (probe, _) = font_handle.data.clone().into_raw_parts();
                    let user_coords = normalized_user_coords(
                        probe.as_ref().as_ref(),
                        font_handle.index as u32,
                        &norm,
                    );
                    let (font_data, _) = font_handle.data.into_raw_parts();
                    let font = if user_coords.is_empty() {
                        Font::new(font_data.into(), font_handle.index as u32)
                    } else {
                        Font::new_variable(font_data.into(), font_handle.index as u32, &user_coords)
                    }
                    .unwrap_or_else(|| self.fallback.clone());
                    self.fonts.insert(font_key, font.clone());
                    font
                };
                let font_size = run.font_size();
                let mut glyphs: Vec<KrillaGlyph> = Vec::new();
                let mut cur_style: Option<u16> = None;
                let mut segment_x = line_x;
                let mut pen_x = line_x;
                let mapped_range = |range: std::ops::Range<usize>| -> std::ops::Range<usize> {
                    match &mark_map {
                        Some((_, map)) => {
                            let len = plain_text.len();
                            let start = map.get(range.start).copied().unwrap_or(len).min(len);
                            let end = map.get(range.end).copied().unwrap_or(len).min(len);
                            start..end.max(start)
                        }
                        None => range,
                    }
                };
                for cluster in run.visual_clusters() {
                    if cluster.is_ligature_continuation() {
                        if let Some(glyph) = glyphs.last_mut() {
                            glyph.text_range.end = mapped_range(cluster.text_range()).end;
                        }
                        continue;
                    }
                    let style_index = cluster.style_index();
                    if cur_style != Some(style_index) && !glyphs.is_empty() {
                        let brush = layout.styles()[cur_style.expect("style set") as usize].brush;
                        draw_glyphs(
                            surface,
                            segment_x,
                            baseline_y,
                            &glyphs,
                            krilla_font.clone(),
                            plain_text,
                            font_size,
                            brush,
                            paint_alpha,
                        );
                        glyphs.clear();
                        segment_x = pen_x;
                    }
                    cur_style = Some(style_index);
                    let glyph_range = mapped_range(cluster.text_range());
                    for glyph in cluster.glyphs() {
                        // Isolate controls shape to zero-width placeholder glyphs; skip them so
                        // PDF copy maps contain only the real copy.
                        if mark_map.is_some() && glyph_range.is_empty() {
                            continue;
                        }
                        glyphs.push(KrillaGlyph::new(
                            GlyphId::new(glyph.id as u32),
                            glyph.advance / font_size,
                            glyph.x / font_size,
                            glyph.y / font_size,
                            0.0,
                            glyph_range.clone(),
                            None,
                        ));
                        pen_x += glyph.advance;
                    }
                }
                if !glyphs.is_empty() {
                    let brush = layout.styles()[cur_style.expect("style set") as usize].brush;
                    draw_glyphs(
                        surface,
                        segment_x,
                        baseline_y,
                        &glyphs,
                        krilla_font,
                        plain_text,
                        font_size,
                        brush,
                        paint_alpha,
                    );
                }
                line_x = pen_x;
            }
        }
    }
}

fn family_list(names: Vec<String>) -> FontFamily<'static> {
    let families: Vec<FontFamilyName> = names
        .into_iter()
        .map(|name| FontFamilyName::Named(std::borrow::Cow::Owned(name)))
        .collect();
    FontFamily::List(std::borrow::Cow::Owned(families))
}

fn normalized_user_coords(bytes: &[u8], index: u32, norm: &[i16]) -> Vec<(krilla::text::Tag, f32)> {
    if norm.is_empty() {
        return Vec::new();
    }
    let Ok(face) = ttf_parser::Face::parse(bytes, index) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (axis_index, (axis, bits)) in face
        .variation_axes()
        .into_iter()
        .zip(norm.iter())
        .enumerate()
    {
        // Parley reports coordinates after the font's `avar` mapping; Krilla expects user-space
        // values and applies `avar` itself, so invert the segment map when one is present.
        let mapped = f32::from(*bits) / 16384.0;
        let normalized = match face
            .tables()
            .avar
            .and_then(|avar| avar.segment_maps.into_iter().nth(axis_index))
        {
            Some(map) if !map.is_empty() => {
                let points: Vec<(f32, f32)> = map
                    .into_iter()
                    .map(|record| {
                        (
                            f32::from(record.from_coordinate) / 16384.0,
                            f32::from(record.to_coordinate) / 16384.0,
                        )
                    })
                    .collect();
                inverse_avar_map(&points, mapped)
            }
            _ => mapped,
        };
        if mapped.abs() < 0.0001 && normalized.abs() < 0.0001 {
            continue;
        }
        let user = if normalized >= 0.0 {
            axis.def_value + normalized * (axis.max_value - axis.def_value)
        } else {
            axis.def_value + normalized * (axis.def_value - axis.min_value)
        };
        out.push((krilla::text::Tag::new(&axis.tag.to_bytes()), user));
    }
    out
}

/// Invert a monotonic piecewise-linear `avar` segment map (`from -> to`) at `mapped`.
fn inverse_avar_map(points: &[(f32, f32)], mapped: f32) -> f32 {
    let Some(&(first_from, first_to)) = points.first() else {
        return mapped;
    };
    if points.len() == 1 || mapped <= first_to {
        return mapped - first_to + first_from;
    }
    for window in points.windows(2) {
        let (from0, to0) = window[0];
        let (from1, to1) = window[1];
        if mapped <= to1 {
            if (to1 - to0).abs() < 1e-6 {
                return from0;
            }
            let t = (mapped - to0) / (to1 - to0);
            return from0 + t * (from1 - from0);
        }
    }
    let &(last_from, last_to) = points.last().expect("non-empty");
    mapped - last_to + last_from
}

#[cfg(test)]
mod tests {
    use super::inverse_avar_map;

    #[test]
    fn avar_segment_map_inverts_linearly_and_preserves_identity() {
        let identity = [(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)];
        for value in [-0.75, -0.25, 0.0, 0.4, 0.9] {
            assert!((inverse_avar_map(&identity, value) - value).abs() < 1e-6);
        }
        let warped = [(-1.0, -1.0), (0.0, 0.0), (0.5, 0.75), (1.0, 1.0)];
        assert!((inverse_avar_map(&warped, 0.75) - 0.5).abs() < 1e-6);
        assert!((inverse_avar_map(&warped, 0.375) - 0.25).abs() < 1e-6);
        assert!((inverse_avar_map(&warped, 0.5) - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn display_list_records_shapes_and_rich_paints_by_key() {
        use super::DisplayList;
        use crate::rich::Rich;
        use crate::theme;
        use rune::Shape;
        let mut list = DisplayList::default();
        assert!(list.shape("missing").is_none());
        assert!(list.rich("missing").is_none());
        let shape = Shape::new()
            .view_box(10.0, 10.0)
            .rect([1.0, 2.0, 3.0, 4.0], theme::dark().accent);
        list.note_shape("s0-pane-left", &shape);
        assert!(list.shape("s0-pane-left").is_some());
        let rich = Rich::parse("**bold** نص");
        list.note_rich(&rich.plain, rich.paints(&theme::paper()), rich.isolations());
        assert_eq!(list.rich("bold نص").map(|spans| spans.len()), Some(1));
        assert!(list.isolations("bold نص").is_some());
        list.note_rich("ignored", Vec::new(), Vec::new());
        assert!(list.rich("ignored").is_none());
        let next = DisplayList::default();
        assert!(next.shape("s0-pane-left").is_none());
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glyphs(
    surface: &mut Surface,
    x: f32,
    baseline_y: f32,
    glyphs: &[KrillaGlyph],
    font: Font,
    text: &str,
    font_size: f32,
    brush: rgb::Color,
    opacity: f32,
) {
    if glyphs.is_empty() {
        return;
    }
    surface.set_fill(Some(Fill {
        paint: brush.into(),
        opacity: nf(opacity),
        rule: FillRule::NonZero,
    }));
    surface.set_stroke(None);
    surface.draw_glyphs(
        Point::from_xy(x, baseline_y),
        glyphs,
        font,
        text,
        font_size,
        false,
    );
}

fn flush_badge(
    surface: &mut Surface,
    segment: &mut Option<(f32, f32, usize)>,
    paints: &[RichPaint],
    line_top: f32,
    line_bottom: f32,
    opacity: f32,
) {
    if let Some((x0, x1, idx)) = segment.take() {
        if let Some(color) = paints.get(idx).and_then(|paint| paint.background) {
            let top = line_top - 0.5;
            let height = (line_bottom - line_top + 1.0).max(2.0);
            if let Some(path) = rounded_rect_path(x0 - 1.5, top, (x1 - x0) + 3.0, height, 3.0) {
                surface.set_fill(Some(fill_for(color, opacity, FillRule::NonZero)));
                surface.set_stroke(None);
                surface.draw_path(&path);
            }
        }
    }
}

fn flush_underline(
    surface: &mut Surface,
    segment: &mut Option<(f32, f32, usize)>,
    paints: &[RichPaint],
    opacity: f32,
    baseline_y: f32,
    font_size: f32,
) {
    if let Some((x0, x1, idx)) = segment.take() {
        if let Some(color) = paints.get(idx).and_then(|paint| paint.color) {
            let y = baseline_y + (font_size * 0.12).max(1.5);
            if let Some(path) = rounded_rect_path(x0, y, x1 - x0, 1.0, 0.0) {
                surface.set_fill(Some(fill_for(color, opacity, FillRule::NonZero)));
                surface.set_stroke(None);
                surface.draw_path(&path);
            }
        }
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<KPath> {
    let r = r.max(0.0).min(w.abs() / 2.0).min(h.abs() / 2.0);
    let mut pb = PathBuilder::new();
    if r <= 0.01 {
        pb.push_rect(krilla::geom::Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    const K: f32 = 0.552_284_8;
    let k = r * K;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn polygon_path(
    points: &[[f32; 2]],
    closed: bool,
    map: &impl Fn([f32; 2]) -> [f32; 2],
) -> Option<KPath> {
    if points.len() < 2 {
        return None;
    }
    let mut pb = PathBuilder::new();
    let first = map(points[0]);
    pb.move_to(first[0], first[1]);
    for p in &points[1..] {
        let q = map(*p);
        pb.line_to(q[0], q[1]);
    }
    if closed {
        pb.close();
    }
    pb.finish()
}

fn pdf_line_cap(cap: rune::shape::LineCap) -> LineCap {
    match cap {
        rune::shape::LineCap::Butt => LineCap::Butt,
        rune::shape::LineCap::Round => LineCap::Round,
        rune::shape::LineCap::Square => LineCap::Square,
    }
}

fn draw_shape(surface: &mut Surface, shape: &Shape, target: [f32; 4], opacity: f32) {
    let [ox, oy, tw, th] = target;
    let (sx, sy) = match shape.view_box {
        Some([vw, vh]) if vw > 0.0 && vh > 0.0 => (tw / vw, th / vh),
        _ => (1.0, 1.0),
    };
    let map = move |p: [f32; 2]| [ox + p[0] * sx, oy + p[1] * sy];
    let map_rect = |r: [f32; 4]| [ox + r[0] * sx, oy + r[1] * sy, r[2] * sx, r[3] * sy];
    for op in &shape.ops {
        match op {
            Op::Hidden => {}
            Op::Fill { points, color, .. } => {
                if let Some(path) = polygon_path(points, true, &map) {
                    surface.set_fill(Some(fill_for(*color, opacity, FillRule::NonZero)));
                    surface.set_stroke(None);
                    surface.draw_path(&path);
                }
            }
            Op::FillCompound {
                contours,
                rule,
                color,
                ..
            } => {
                let mut pb = PathBuilder::new();
                let mut any = false;
                for contour in contours {
                    if contour.len() < 3 {
                        continue;
                    }
                    let first = map(contour[0]);
                    pb.move_to(first[0], first[1]);
                    for p in &contour[1..] {
                        let q = map(*p);
                        pb.line_to(q[0], q[1]);
                    }
                    pb.close();
                    any = true;
                }
                if any {
                    if let Some(path) = pb.finish() {
                        let rule = match rule {
                            RFillRule::EvenOdd => FillRule::EvenOdd,
                            RFillRule::NonZero => FillRule::NonZero,
                        };
                        surface.set_fill(Some(fill_for(*color, opacity, rule)));
                        surface.set_stroke(None);
                        surface.draw_path(&path);
                    }
                }
            }
            Op::Rect {
                rect,
                radius,
                color,
            } => {
                let r = map_rect(*rect);
                if let Some(path) = rounded_rect_path(r[0], r[1], r[2], r[3], radius * sx.max(sy)) {
                    surface.set_fill(Some(fill_for(*color, opacity, FillRule::NonZero)));
                    surface.set_stroke(None);
                    surface.draw_path(&path);
                }
            }
            Op::RectCorners(op) => {
                let r = map_rect(op.rect);
                let radius = op.radii.iter().copied().fold(0.0f32, f32::max) * sx.max(sy);
                if let Some(path) = rounded_rect_path(r[0], r[1], r[2], r[3], radius) {
                    surface.set_fill(Some(fill_for(op.color, opacity, FillRule::NonZero)));
                    surface.set_stroke(None);
                    surface.draw_path(&path);
                }
            }
            Op::Stroke {
                points,
                closed,
                width,
                cap,
                color,
            } => {
                if let Some(path) = polygon_path(points, *closed, &map) {
                    surface.set_fill(None);
                    surface.set_stroke(Some(stroke_for(
                        *color,
                        *width,
                        opacity,
                        pdf_line_cap(*cap),
                        LineJoin::Round,
                    )));
                    surface.draw_path(&path);
                }
            }
            Op::Segment {
                a,
                b,
                width,
                cap,
                color,
            } => {
                if let Some(path) = polygon_path(&[*a, *b], false, &map) {
                    surface.set_fill(None);
                    surface.set_stroke(Some(stroke_for(
                        *color,
                        *width,
                        opacity,
                        pdf_line_cap(*cap),
                        LineJoin::Round,
                    )));
                    surface.draw_path(&path);
                }
            }
            Op::Tris(op) => {
                for (tri, points) in op.points.chunks_exact(3).enumerate() {
                    if let Some(color) = op.colors.get(tri).or_else(|| op.colors.last()).copied() {
                        if let Some(path) = polygon_path(points, true, &map) {
                            surface.set_fill(Some(fill_for(color, opacity, FillRule::NonZero)));
                            surface.set_stroke(None);
                            surface.draw_path(&path);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn draw_cropped_png(surface: &mut Surface, png: &Path, rect: Rect, page: Rect) {
    let Ok((iw, ih, rgba)) = crate::asset::decode(png) else {
        return;
    };
    if iw == 0 || ih == 0 {
        return;
    }
    let sx = iw as f32 / page.w;
    let sy = ih as f32 / page.h;
    let x0 = (rect.x.max(0.0) * sx).round().clamp(0.0, iw as f32) as u32;
    let y0 = (rect.y.max(0.0) * sy).round().clamp(0.0, ih as f32) as u32;
    let x1 = (rect.right().min(page.w) * sx)
        .round()
        .clamp(0.0, iw as f32) as u32;
    let y1 = (rect.bottom().min(page.h) * sy)
        .round()
        .clamp(0.0, ih as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut cropped = vec![0u8; (cw * ch * 4) as usize];
    for y in 0..ch {
        let src_start = (((y0 + y) * iw + x0) * 4) as usize;
        let dst_start = (y * cw * 4) as usize;
        cropped[dst_start..dst_start + (cw * 4) as usize]
            .copy_from_slice(&rgba[src_start..src_start + (cw * 4) as usize]);
    }
    draw_rgba(
        surface,
        cw,
        ch,
        cropped,
        [
            x0 as f32 / sx,
            y0 as f32 / sy,
            cw as f32 / sx,
            ch as f32 / sy,
        ],
    );
}

fn draw_rgba(surface: &mut Surface, width: u32, height: u32, rgba: Vec<u8>, rect: [f32; 4]) {
    if width == 0 || height == 0 || rect[2] <= 0.0 || rect[3] <= 0.0 {
        return;
    }
    let image = Image::from_rgba8(rgba, width, height);
    if let Some(size) = Size::from_wh(rect[2], rect[3]) {
        surface.push_transform(&Transform::from_translate(rect[0], rect[1]));
        surface.draw_image(image, size);
        surface.pop();
    }
}

/// Plain text plus a byte-offset map from the marked layout string to plain copy, so PDF
/// `/ToUnicode` maps never contain invisible bidi isolate controls.
fn mark_map(text: &str) -> (String, Vec<usize>) {
    let mut plain = String::with_capacity(text.len());
    let mut map = vec![plain.len(); text.len() + 1];
    for (offset, ch) in text.char_indices() {
        if crate::rich::is_isolate_mark(ch) {
            for k in 0..ch.len_utf8() {
                map[offset + k] = plain.len();
            }
        } else {
            for k in 0..ch.len_utf8() {
                map[offset + k] = plain.len() + k;
            }
            plain.push(ch);
        }
    }
    map[text.len()] = plain.len();
    (plain, map)
}

fn isolate_mark(direction: rune::Direction) -> char {
    match direction {
        rune::Direction::Ltr => '\u{2066}',
        rune::Direction::Rtl => '\u{2067}',
        rune::Direction::Auto => '\u{2068}',
    }
}

/// Apply the same UAX #9 LRI/RLI/FSI + PDI isolation marks Rune inserts for native shaping,
/// and remap rich paint ranges from plain byte offsets to marked byte offsets.
fn isolate_and_remap(
    plain: &str,
    paints: &[RichPaint],
    isolations: &[(usize, usize, rune::Direction)],
) -> (String, Vec<RichPaint>) {
    let mut valid: Vec<(usize, usize, rune::Direction)> = Vec::new();
    let mut end = 0usize;
    for &(start, stop, dir) in isolations {
        if start < end
            || start >= stop
            || stop > plain.len()
            || !plain.is_char_boundary(start)
            || !plain.is_char_boundary(stop)
        {
            continue;
        }
        valid.push((start, stop, dir));
        end = stop;
    }
    if valid.is_empty() {
        return (plain.to_string(), paints.to_vec());
    }
    let mut marked = String::with_capacity(plain.len() + 6 * valid.len());
    let mut at = 0usize;
    for &(start, stop, dir) in &valid {
        marked.push_str(&plain[at..start]);
        marked.push(isolate_mark(dir));
        marked.push_str(&plain[start..stop]);
        marked.push('\u{2069}');
        at = stop;
    }
    marked.push_str(&plain[at..]);
    let shift = |p: usize, open_at_p: bool, close_at_p: bool| -> usize {
        let opens = valid
            .iter()
            .filter(|&&(start, _, _)| start < p || (open_at_p && start == p))
            .count();
        let closes = valid
            .iter()
            .filter(|&&(_, stop, _)| stop < p || (close_at_p && stop == p))
            .count();
        p + 3 * (opens + closes)
    };
    let map_range = |start: usize, stop: usize| -> (usize, usize) {
        let within = valid.iter().find(|&&(a, b, _)| a <= start && stop <= b);
        let s = shift(start, within.is_some_and(|&(a, _, _)| a == start), true);
        let e = shift(stop, false, within.is_none_or(|&(_, b, _)| b != stop));
        (s, e.max(s))
    };
    let remapped = paints
        .iter()
        .map(|paint| {
            let mut next = paint.clone();
            let (start, stop) = map_range(paint.start.min(plain.len()), paint.end.min(plain.len()));
            next.start = start;
            next.end = stop;
            next
        })
        .collect();
    (marked, remapped)
}

fn is_descendant(elements: &[rune::ElementInfo], mut index: usize, ancestor: usize) -> bool {
    let mut steps = 0;
    while let Some(parent) = elements.get(index).and_then(|e| e.parent) {
        if parent == ancestor {
            return true;
        }
        if parent == index || steps > elements.len() {
            break;
        }
        index = parent;
        steps += 1;
    }
    false
}

/// Writes `deck.pdf` into `out_dir` as a vector PDF (960x540 pt pages, like the raster PDF).
pub fn write_pdf(
    out_dir: &Path,
    pngs: &[PathBuf],
    deck: &'static Deck,
    _title: &str,
) -> Result<PathBuf, String> {
    crate::use_embedded_fonts();
    crate::register_deck_fonts(deck);
    let mut doc = Document::new();
    let mut text_engine = TextEngine::new(deck)?;
    let page_rect = Rect::new(0.0, 0.0, crate::W, crate::H);
    for slide_index in 0..deck.slides.len() {
        let pal = crate::render::palette_syntax(deck, slide_index).0;
        let base_direction = crate::render::slide_direction(deck, slide_index);
        begin_capture();
        let mut state = crate::State::with_deck(deck, slide_index);
        state.step = deck.slides[slide_index].max_step();
        let mut rt = rune::Runtime::new(
            state,
            crate::render::view,
            (crate::W, crate::H),
            rune::Env::new(true, 1.0),
        );
        if let Some(brand) = deck.brand {
            for face in brand.fonts.iter() {
                let _ = rt.add_static_font(face.bytes);
            }
        }
        let (body, mono) = crate::deck_font_families(deck);
        rt.set_font_families(body, mono);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        let elements = rt.elements();
        let display = end_capture();

        let mut page = doc.start_page_with(
            PageSettings::from_wh(960.0, 540.0)
                .ok_or_else(|| "invalid PDF page size".to_string())?,
        );
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(0.75, 0.75));
        surface.set_fill(Some(Fill {
            paint: pdf_color(pal.bg).0.into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        surface.set_stroke(None);
        if let Some(bg) = rounded_rect_path(page_rect.x, page_rect.y, page_rect.w, page_rect.h, 0.0)
        {
            surface.draw_path(&bg);
        }

        let code_panel = elements
            .iter()
            .position(|e| e.key.as_deref() == Some(&format!("s{slide_index}-panel")));
        let counter_slot = elements
            .iter()
            .position(|e| e.key.as_deref() == Some("chrome-counter"));
        let mermaid_slot = elements
            .iter()
            .position(|e| e.key.as_deref() == Some(&format!("s{slide_index}-mermaid-slot")));
        let mut skip: Vec<usize> = Vec::new();
        if let (Some(slot_idx), Some(png)) = (mermaid_slot, pngs.get(slide_index)) {
            if let Some(slot) = elements.get(slot_idx) {
                let slot_rect = Rect::from_array(slot.target);
                if slot_rect.w > 0.0 && slot_rect.h > 0.0 {
                    draw_cropped_png(&mut surface, png, slot_rect, page_rect);
                }
                for idx in 0..elements.len() {
                    if idx == slot_idx || is_descendant(&elements, idx, slot_idx) {
                        skip.push(idx);
                    }
                }
            }
        }

        for (idx, e) in elements.iter().enumerate() {
            if skip.contains(&idx) || e.exiting {
                continue;
            }
            let rect = Rect::from_array(e.target);
            if rect.w <= 0.0
                || rect.h <= 0.0
                || rect.right() <= 0.0
                || rect.bottom() <= 0.0
                || rect.x >= page_rect.w
                || rect.y >= page_rect.h
                || e.opacity <= 0.01
            {
                continue;
            }
            let opacity = (e.opacity * e.layer_opacity).clamp(0.0, 1.0);
            if opacity <= 0.005 {
                continue;
            }
            if let Some(key) = e.key.as_deref() {
                if let Some(shape) = display.shape(key) {
                    draw_shape(&mut surface, shape, rect.to_array(), opacity);
                    continue;
                }
                if let Some((pw, ph, rgba)) = display.image(key) {
                    draw_rgba(&mut surface, *pw, *ph, rgba.clone(), rect.to_array());
                    continue;
                }
            }
            if let Some(fill) = e.effective_fill.or(Some(e.fill)).filter(|c| c.a > 0.001) {
                if let Some(path) = rounded_rect_path(rect.x, rect.y, rect.w, rect.h, e.radius) {
                    surface.set_fill(Some(fill_for(fill, opacity, FillRule::NonZero)));
                    surface.set_stroke(None);
                    surface.draw_path(&path);
                }
            }
            if let Some(border) = e.border_color.filter(|c| c.a > 0.001) {
                if let Some(path) = rounded_rect_path(rect.x, rect.y, rect.w, rect.h, e.radius) {
                    surface.set_fill(None);
                    surface.set_stroke(Some(stroke_for(
                        border,
                        1.0,
                        opacity,
                        LineCap::Butt,
                        LineJoin::Miter,
                    )));
                    surface.draw_path(&path);
                }
            }
            if let (Some(text), Some(style), Some(color)) =
                (e.text.as_deref(), e.text_style.as_ref(), e.text_color)
            {
                if !text.trim().is_empty() && color.a > 0.001 {
                    let ltr_island = code_panel
                        .is_some_and(|panel| idx == panel || is_descendant(&elements, idx, panel))
                        || counter_slot
                            .is_some_and(|slot| idx == slot || is_descendant(&elements, idx, slot));
                    let element_dir = if ltr_island {
                        rune::Direction::Ltr
                    } else {
                        base_direction
                    };
                    let stripped = crate::rich::strip_isolate_marks(text);
                    let key_text =
                        if display.rich(text).is_some() || display.isolations(text).is_some() {
                            text.to_string()
                        } else if display.rich(&stripped).is_some()
                            || display.isolations(&stripped).is_some()
                        {
                            stripped
                        } else {
                            text.to_string()
                        };
                    let (layout_text, paints) = match display.isolations(&key_text) {
                        Some(isolations) if !isolations.is_empty() => {
                            let plain = crate::rich::strip_isolate_marks(&key_text);
                            let (marked, remapped) = isolate_and_remap(
                                &plain,
                                display.rich(&key_text).unwrap_or(&[]),
                                isolations,
                            );
                            (marked, remapped)
                        }
                        _ => (
                            text.to_string(),
                            display
                                .rich(&key_text)
                                .map(<[RichPaint]>::to_vec)
                                .unwrap_or_default(),
                        ),
                    };
                    text_engine.draw(
                        &mut surface,
                        &layout_text,
                        rect.to_array(),
                        e.inset,
                        style,
                        color,
                        opacity,
                        e.wrap,
                        element_dir,
                        (!paints.is_empty()).then_some(paints.as_slice()),
                    );
                }
            }
        }
        surface.pop();
        surface.finish();
        page.finish();
    }
    let bytes = doc
        .finish()
        .map_err(|e| format!("vector PDF encode failed: {e}"))?;
    let path = out_dir.join("deck.pdf");
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}
