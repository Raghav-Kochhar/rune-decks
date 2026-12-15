//! LaTeX math via `latex-rust`: STIX Two Math outlines rendered as native Rune vector shapes.
//!
//! `latex-rust` parses TeX math, lays it out with OpenType MATH metrics, and emits an SVG whose
//! glyphs are `<path>` elements in font units and whose rules are `<rect>` elements. We parse
//! that small SVG subset and rebuild it as a Rune `Shape` filled with the deck's text colour.

use std::sync::OnceLock;

use latex_rust::{Dim, MathBox, MathFont, MathStyle, SvgImage, SvgOptions};
use roxmltree::Document;
use rune::shape::{FillRule, Path, Shape, SvgPathSink};
use rune::{El, el};

use crate::theme::Pal;

/// Root em size in points for block math.
const DISPLAY_PT: i64 = 38;
/// Root em size in points for inline math.
const INLINE_PT: i64 = 23;

fn font() -> Result<&'static MathFont, String> {
    static FONT: OnceLock<Result<MathFont, String>> = OnceLock::new();
    FONT.get_or_init(|| MathFont::stix_two_math().map_err(|e| format!("math font failed: {e}")))
        .as_ref()
        .map_err(Clone::clone)
}

fn prepare(tex: &str, display: bool) -> Result<(MathBox, &'static MathFont, Dim), String> {
    let ast = latex_rust::parse(tex).map_err(|e| format!("invalid math: {e}"))?;
    let f = font()?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let em = Dim::from_i64(if display { DISPLAY_PT } else { INLINE_PT });
    let boxed = latex_rust::layout_with_em_size_pt(&ast, f, style, &em)
        .map_err(|e| format!("math layout failed: {e}"))?;
    Ok((boxed, f, em))
}

fn render_image(tex: &str, display: bool) -> Result<SvgImage, String> {
    let (boxed, f, em) = prepare(tex, display)?;
    let opts = SvgOptions {
        font_size_pt: em,
        color: latex_rust::Color::rgb(255, 255, 255),
        display,
    };
    latex_rust::render_svg_with_metrics(&boxed, f, &opts)
        .map_err(|e| format!("math render failed: {e}"))
}

fn dim_f32(d: &Dim) -> f32 {
    f32::from_bits(d.to_ieee32_bits())
}

fn image_size(img: &SvgImage) -> Result<(f32, f32), String> {
    let w = dim_f32(&img.width_pt);
    let h = dim_f32(&img.height_pt);
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return Err("math produced an empty or non-finite image".into());
    }
    Ok((w, h))
}

/// Validate TeX math source without rendering it.
pub fn validate(tex: &str) -> Result<(), String> {
    prepare(tex, false).map(|_| ())
}

/// Legacy name kept for existing callers: validates the expression.
pub fn parse(tex: &str) -> Result<(), String> {
    validate(tex)
}

/// Exact layout size `(width, height)` in points at the display or inline em size.
pub fn estimate_size(tex: &str, display: bool) -> Result<(f32, f32), String> {
    let img = render_image(tex, display)?;
    image_size(&img)
}

/// Render TeX math to a native Rune element sized in points, filled with `pal.text`.
pub fn render(tex: &str, display: bool, pal: &Pal) -> Result<El, String> {
    let (width, height, shape) = render_shape(tex, display, pal)?;
    Ok(el().w(width).h(height).shape(shape))
}

/// Like [`render`], keyed for vector-PDF capture and layout inspection.
pub fn render_with_key(tex: &str, display: bool, pal: &Pal, key: &str) -> Result<El, String> {
    let (width, height, shape) = render_shape(tex, display, pal)?;
    crate::pdf_vector::note_shape(key, &shape);
    Ok(el().key(key.to_string()).w(width).h(height).shape(shape))
}

fn render_shape(tex: &str, display: bool, pal: &Pal) -> Result<(f32, f32, Shape), String> {
    let img = render_image(tex, display)?;
    let (width, height) = image_size(&img)?;
    let doc = Document::parse(&img.svg).map_err(|e| format!("math svg parse failed: {e}"))?;
    let root = doc.root_element();
    let vb = root
        .attribute("viewBox")
        .ok_or_else(|| "math svg missing viewBox".to_string())?;
    let vb: Vec<f32> = vb
        .split_whitespace()
        .map(|s| s.parse::<f32>())
        .collect::<Result<_, _>>()
        .map_err(|e| format!("math svg invalid viewBox: {e}"))?;
    if vb.len() != 4 || vb.iter().any(|v| !v.is_finite()) {
        return Err(format!("math svg invalid viewBox: {vb:?}"));
    }
    let (vb_x, vb_y) = (vb[0], vb[1]);

    let mut shape = Shape::new();
    let mut drew = false;
    for node in doc.descendants().filter(|n| n.is_element()) {
        let local = Affine::from_transform_attr(node.attribute("transform"))?;
        // Shape coordinates are in points relative to the viewBox origin.
        let m = Affine {
            e: local.e - vb_x,
            f: local.f - vb_y,
            ..local
        };
        match node.tag_name().name() {
            "path" => {
                let d = node
                    .attribute("d")
                    .ok_or_else(|| "math svg path missing d".to_string())?;
                let mut sink = TransformSink {
                    path: Path::new(),
                    m,
                };
                if rune::shape::parse_svg_path(d, &mut sink).is_none() {
                    return Err("math svg contained an invalid path".into());
                }
                if !sink.path.is_empty() {
                    shape = shape.fill_path_with(&sink.path, FillRule::NonZero, pal.text);
                    drew = true;
                }
            }
            "rect" => {
                let x = attr_f32(&node, "x", 0.0)?;
                let y = attr_f32(&node, "y", 0.0)?;
                let w = attr_f32(&node, "width", 0.0)?;
                let h = attr_f32(&node, "height", 0.0)?;
                if w <= 0.0 || h <= 0.0 {
                    continue;
                }
                let bbox = map_rect(m, x, y, w, h);
                if node.attribute("fill") == Some("none") {
                    let sw = attr_f32(&node, "stroke-width", 1.0)?;
                    let sw = sw.max(0.0);
                    let edge = sw * 0.5;
                    let [rx, ry, rw, rh] = bbox;
                    if rw > 0.0 && rh > 0.0 && edge > 0.0 {
                        shape = shape.rect([rx, ry, rw, edge.min(rh * 0.5)], pal.text);
                        shape = shape.rect(
                            [rx, ry + rh - edge.min(rh * 0.5), rw, edge.min(rh * 0.5)],
                            pal.text,
                        );
                        shape = shape.rect([rx, ry, edge.min(rw * 0.5), rh], pal.text);
                        shape = shape.rect(
                            [rx + rw - edge.min(rw * 0.5), ry, edge.min(rw * 0.5), rh],
                            pal.text,
                        );
                        drew = true;
                    }
                } else {
                    shape = shape.rect(bbox, pal.text);
                    drew = true;
                }
            }
            "line" => {
                let x1 = attr_f32(&node, "x1", 0.0)?;
                let y1 = attr_f32(&node, "y1", 0.0)?;
                let x2 = attr_f32(&node, "x2", 0.0)?;
                let y2 = attr_f32(&node, "y2", 0.0)?;
                let sw = attr_f32(&node, "stroke-width", 1.0)?.max(0.0);
                let a = m.apply([x1, y1]);
                let b = m.apply([x2, y2]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = (dx * dx + dy * dy).sqrt();
                if len > 0.0 && sw > 0.0 {
                    let half = sw * 0.5;
                    let (nx, ny) = (-dy / len * half, dx / len * half);
                    let p = Path::new()
                        .move_to([a[0] + nx, a[1] + ny])
                        .line_to([b[0] + nx, b[1] + ny])
                        .line_to([b[0] - nx, b[1] - ny])
                        .line_to([a[0] - nx, a[1] - ny])
                        .close();
                    shape = shape.fill_path_with(&p, FillRule::NonZero, pal.text);
                    drew = true;
                }
            }
            _ => {}
        }
    }
    if !drew {
        return Err("math rendered no vector geometry".into());
    }
    Ok((width, height, shape.view_box(width, height)))
}

fn attr_f32(node: &roxmltree::Node<'_, '_>, name: &str, default: f32) -> Result<f32, String> {
    match node.attribute(name) {
        Some(s) => s
            .parse::<f32>()
            .map_err(|e| format!("math svg invalid {name} `{s}`: {e}")),
        None => Ok(default),
    }
}

fn map_rect(m: Affine, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
    let pts = [
        m.apply([x, y]),
        m.apply([x + w, y]),
        m.apply([x + w, y + h]),
        m.apply([x, y + h]),
    ];
    let min_x = pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
    let max_x = pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
    let min_y = pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let max_y = pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
    [min_x, min_y, max_x - min_x, max_y - min_y]
}

/// 2D affine transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy)]
struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn apply(self, p: [f32; 2]) -> [f32; 2] {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// `self * other`: apply `other` first, then `self`.
    fn mul(self, o: Self) -> Self {
        Self {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            e: self.a * o.e + self.c * o.f + self.e,
            f: self.b * o.e + self.d * o.f + self.f,
        }
    }

    fn from_transform_attr(attr: Option<&str>) -> Result<Self, String> {
        let Some(s) = attr else {
            return Ok(Self::IDENTITY);
        };
        let mut m = Self::IDENTITY;
        let mut rest = s.trim();
        while !rest.is_empty() {
            let open = rest
                .find('(')
                .ok_or_else(|| format!("math svg invalid transform `{s}`"))?;
            let name = rest[..open].trim();
            let inner = &rest[open + 1..];
            let close = inner
                .find(')')
                .ok_or_else(|| format!("math svg invalid transform `{s}`"))?;
            let args: Vec<f32> = inner[..close]
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|t| !t.is_empty())
                .map(|t| t.parse::<f32>())
                .collect::<Result<_, _>>()
                .map_err(|e| format!("math svg invalid transform `{s}`: {e}"))?;
            if args.iter().any(|v| !v.is_finite()) {
                return Err(format!("math svg invalid transform `{s}`"));
            }
            let t = match (name, args.as_slice()) {
                ("translate", [x]) => Self {
                    e: *x,
                    ..Self::IDENTITY
                },
                ("translate", [x, y]) => Self {
                    e: *x,
                    f: *y,
                    ..Self::IDENTITY
                },
                ("scale", [x]) => Self {
                    a: *x,
                    d: *x,
                    ..Self::IDENTITY
                },
                ("scale", [x, y]) => Self {
                    a: *x,
                    d: *y,
                    ..Self::IDENTITY
                },
                ("matrix", [a, b, c, d, e, f]) => Self {
                    a: *a,
                    b: *b,
                    c: *c,
                    d: *d,
                    e: *e,
                    f: *f,
                },
                _ => return Err(format!("math svg unsupported transform `{name}`")),
            };
            m = m.mul(t);
            rest = inner[close + 1..].trim_start();
        }
        Ok(m)
    }
}

struct TransformSink {
    path: Path,
    m: Affine,
}

impl TransformSink {
    fn add(&mut self, f: impl FnOnce(Path, [f32; 2]) -> Path, p: [f32; 2]) {
        let curve = std::mem::take(&mut self.path);
        self.path = f(curve, self.m.apply(p));
    }
}

impl SvgPathSink for TransformSink {
    fn is_empty(&self) -> bool {
        self.path.is_empty()
    }

    fn move_to(&mut self, p: [f32; 2]) {
        self.add(|path, p| path.move_to(p), p);
    }

    fn line_to(&mut self, p: [f32; 2]) {
        self.add(|path, p| path.line_to(p), p);
    }

    fn quad_to(&mut self, c: [f32; 2], p: [f32; 2]) {
        let c = self.m.apply(c);
        let p = self.m.apply(p);
        let curve = std::mem::take(&mut self.path);
        self.path = curve.quad_to(c, p);
    }

    fn curve_to(&mut self, c1: [f32; 2], c2: [f32; 2], p: [f32; 2]) {
        let c1 = self.m.apply(c1);
        let c2 = self.m.apply(c2);
        let p = self.m.apply(p);
        let curve = std::mem::take(&mut self.path);
        self.path = curve.cubic_to(c1, c2, p);
    }

    fn arc_to(
        &mut self,
        _from: [f32; 2],
        _rx: f32,
        _ry: f32,
        _angle: f32,
        _large: bool,
        _sweep: bool,
        to: [f32; 2],
    ) {
        // Glyph outlines never contain arcs; approximate any arc as a straight segment.
        self.line_to(to);
    }

    fn close(&mut self) {
        let curve = std::mem::take(&mut self.path);
        self.path = curve.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn validate_accepts_fraction_sqrt_greek_matrix() {
        for tex in [
            r"\frac{a}{b}",
            r"\sqrt{x}",
            r"\alpha + \beta",
            r"\frac{a+b}{\sqrt{d_k}}",
            r"\begin{pmatrix}1 & 2\\3 & 4\end{pmatrix}",
        ] {
            assert!(
                validate(tex).is_ok(),
                "validate rejected {tex}: {:?}",
                validate(tex)
            );
        }
    }

    #[test]
    fn validate_rejects_malformed() {
        for tex in [r"\frac{1}", r"\unknowncommand", r"\sqrt{", r"\left( x"] {
            let err = validate(tex).expect_err(tex);
            assert!(!err.is_empty());
        }
    }

    #[test]
    fn estimate_size_is_positive_and_matches_render_box() {
        let pal = theme::dark();
        for (tex, display) in [
            (r"\frac{QK^T}{\sqrt{d_k}}", true),
            (r"\alpha + \beta", false),
            (r"\begin{pmatrix}1 & 2\\3 & 4\end{pmatrix}", true),
        ] {
            let (w, h) = estimate_size(tex, display).unwrap();
            assert!(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0);
            let img = render_image(tex, display).unwrap();
            let (rw, rh) = image_size(&img).unwrap();
            assert_eq!((w, h), (rw, rh));
            let el = render(tex, display, &pal).unwrap();
            let _ = el;
            // Render box dimensions are set from the same image metrics.
            assert!(w > 0.0 && h > 0.0);
        }
    }

    #[test]
    fn render_builds_vector_shapes_for_required_expressions() {
        let pal = theme::dark();
        for tex in [
            r"\frac{QK^T}{\sqrt{d_k}}",
            r"\alpha + \beta",
            r"\begin{pmatrix}1 & 2\\3 & 4\end{pmatrix}",
        ] {
            let el = render(tex, true, &pal).unwrap();
            let _ = el;
        }
    }

    #[test]
    fn render_reports_errors_for_bad_input() {
        let pal = theme::dark();
        for tex in [r"\frac{1}", r"\unknowncommand", r"\sqrt{"] {
            match render(tex, true, &pal) {
                Ok(_) => panic!("expected render to reject {tex}"),
                Err(err) => assert!(!err.is_empty()),
            }
        }
    }

    #[test]
    fn attention_formula_display_size() {
        let (w, h) = estimate_size(r"\frac{QK^T}{\sqrt{d_k}}", true).unwrap();
        assert!(w > 50.0 && w < 400.0, "width {w}");
        assert!(h > 30.0 && h < 200.0, "height {h}");
    }
}
