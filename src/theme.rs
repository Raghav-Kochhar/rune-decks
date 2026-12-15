//! Design tokens: one accent, one type scale, one spacing rhythm.

use rune::{Color, TextStyle};

/// Hex is authored in sRGB; `Color` stores linear light, so every token goes through `hex`.
fn c(s: &str) -> Color {
    rune::hex(s).expect("design token must be valid hex")
}

/// The built-in appearance presets. Agents pick one; they cannot invent colours.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    Default,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ThemeKind {
    #[default]
    Dark,
    Paper,
    Light,
    #[serde(rename = "high-contrast")]
    HighContrast,
}

pub fn palette(kind: ThemeKind) -> Pal {
    match kind {
        ThemeKind::Dark => dark(),
        ThemeKind::Paper => paper(),
        ThemeKind::Light => light(),
        ThemeKind::HighContrast => high_contrast(),
    }
}

pub fn syntax_for(kind: ThemeKind) -> Syn {
    match kind {
        ThemeKind::Dark => syntax(),
        ThemeKind::Paper | ThemeKind::Light => syntax_paper(),
        ThemeKind::HighContrast => syntax_contrast(),
    }
}

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color,
    pub panel: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub accent: Color,
    pub good: Color,
    pub bad: Color,
    /// Family for display/headline text; "Inter" unless a brand kit bundles a display face.
    pub display_family: &'static str,
}

impl Pal {
    /// Apply this deck's display family to a heading/display style.
    pub fn display_font(&self, style: TextStyle) -> TextStyle {
        if self.display_family == "Inter" {
            style
        } else {
            style.family(rune::tok::Family::Named(self.display_family))
        }
    }
}

pub fn dark() -> Pal {
    Pal {
        bg: c("#0A0B0F"),
        panel: c("#101319"),
        line: c("#20242E"),
        text: c("#EEF0F6"),
        muted: c("#9AA2B4"),
        dim: c("#5E6678"),
        accent: c("#7C8CFF"),
        good: c("#57D6A0"),
        bad: c("#EF7C82"),
        display_family: "Inter",
    }
}

/// A projector-friendly light theme: warm paper, near-black ink, one violet accent.
pub fn paper() -> Pal {
    Pal {
        bg: c("#F7F6F2"),
        panel: c("#FFFFFF"),
        line: c("#DAD7CE"),
        text: c("#1B1B1F"),
        muted: c("#55555E"),
        dim: c("#84848D"),
        accent: c("#5B5BD6"),
        good: c("#1F7A4D"),
        bad: c("#B3261E"),
        display_family: "Inter",
    }
}

/// A clean light theme for bright rooms and printed handouts: cool off-white canvas and crisp
/// white cards, mirroring the paper theme's elevation hierarchy.
pub fn light() -> Pal {
    Pal {
        bg: c("#F4F6FB"),
        panel: c("#FFFFFF"),
        line: c("#D5DCE9"),
        text: c("#11151D"),
        muted: c("#4A5364"),
        dim: c("#77808F"),
        accent: c("#3347CC"),
        good: c("#0E7A52"),
        bad: c("#C02B32"),
        display_family: "Inter",
    }
}

/// Pure black, white ink, one yellow accent: the maximum-contrast preset.
pub fn high_contrast() -> Pal {
    Pal {
        bg: c("#000000"),
        panel: c("#0E0E0E"),
        line: c("#3D3D3D"),
        text: c("#FFFFFF"),
        muted: c("#F2F2F2"),
        dim: c("#B8B8B8"),
        accent: c("#FFD400"),
        good: c("#00E676"),
        bad: c("#FF6B6B"),
        display_family: "Inter",
    }
}

/// Syntax colours, tuned to sit on `Pal::panel` without shouting.
pub struct Syn {
    pub plain: Color,
    pub kw: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub func: Color,
    pub ty: Color,
    pub punct: Color,
    pub mac: Color,
}

pub fn syntax() -> Syn {
    Syn {
        plain: c("#D9DEEA"),
        kw: c("#C792EA"),
        string: c("#A8DE86"),
        number: c("#F2A272"),
        comment: c("#5B6475"),
        func: c("#82AAFF"),
        ty: c("#F4CE7A"),
        punct: c("#8B93A6"),
        mac: c("#7C8CFF"),
    }
}

/// Syntax colours for the paper theme.
pub fn syntax_paper() -> Syn {
    Syn {
        plain: c("#24242A"),
        kw: c("#7C3AED"),
        string: c("#1F7A4D"),
        number: c("#B45309"),
        comment: c("#84848D"),
        func: c("#1D4ED8"),
        ty: c("#A16207"),
        punct: c("#55555E"),
        mac: c("#5B5BD6"),
    }
}

/// Syntax colours for the high-contrast preset.
pub fn syntax_contrast() -> Syn {
    Syn {
        plain: c("#FFFFFF"),
        kw: c("#FFD400"),
        string: c("#7CFFB2"),
        number: c("#FFB86B"),
        comment: c("#A8A8A8"),
        func: c("#7CC7FF"),
        ty: c("#FFD166"),
        punct: c("#D0D0D0"),
        mac: c("#FFD400"),
    }
}

// Type scale. Line heights are points, not multiples: Rune's `TextStyle::lh` is absolute.
pub const DISPLAY: TextStyle = TextStyle::new(78.0, 700.0).lh(82.0).tracking(-2.2);
pub const STATEMENT: TextStyle = TextStyle::new(56.0, 650.0).lh(66.0).tracking(-1.4);
pub const H1: TextStyle = TextStyle::new(46.0, 700.0).lh(54.0).tracking(-1.1);
pub const H2: TextStyle = TextStyle::new(27.0, 600.0).lh(34.0).tracking(-0.3);
pub const LEAD: TextStyle = TextStyle::new(21.0, 400.0).lh(31.0);
pub const BODY: TextStyle = TextStyle::new(17.0, 400.0).lh(26.0);
pub const ITEM: TextStyle = TextStyle::new(19.0, 600.0).lh(25.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 400.0).lh(18.0);
pub const KICKER: TextStyle = TextStyle::new(11.5, 600.0).lh(14.0).tracking(2.2);
pub const MONO: TextStyle = TextStyle::new(15.0, 500.0).lh(24.0).mono();
pub const MONO_COMPACT: TextStyle = TextStyle::new(18.0, 500.0).lh(28.0).mono();
pub const MONO_DENSE: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0).mono();
pub const MONO_SMALL: TextStyle = TextStyle::new(12.5, 500.0).lh(18.0).mono();
pub const TABLE_HEAD: TextStyle = TextStyle::new(12.5, 600.0).lh(18.0).tracking(0.8);
pub const QUOTE: TextStyle = TextStyle::new(42.0, 500.0).lh(54.0).tracking(-0.8);
pub const QUOTE_SHORT: TextStyle = TextStyle::new(56.0, 500.0).lh(70.0).tracking(-1.2);
pub const KPI_VALUE: TextStyle = TextStyle::new(46.0, 700.0).lh(52.0).tracking(-1.4);
pub const SECTION_NUM: TextStyle = TextStyle::new(150.0, 700.0).lh(150.0).tracking(-4.0);
pub const STAT: TextStyle = TextStyle::new(190.0, 700.0).lh(190.0).tracking(-7.0);
pub const NUM: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0).mono();

// Spacing rhythm: 4 / 8 / 12 / 16 / 24 / 32 / 48 / 64.
pub const MARGIN_X: f32 = 96.0;
pub const MARGIN_TOP: f32 = 76.0;
pub const FOOTER_Y: f32 = 648.0;
pub const CONTENT_W: f32 = 1280.0 - MARGIN_X * 2.0;
pub const CONTENT_BOTTOM: f32 = FOOTER_Y - 16.0;
pub const CONTENT_H: f32 = CONTENT_BOTTOM - MARGIN_TOP;

// Cover geometry. The title column is narrower than the content width.
pub const COVER_COL_W: f32 = 760.0;
pub const COVER_COL_H: f32 = 380.0;

// Code panel geometry, shared by the renderer and the audit so they cannot disagree.
pub const CODE_HEADER_H: f32 = 40.0;
pub const CODE_PAD: f32 = 18.0;
pub const CODE_LINE_H: f32 = MONO.line_height;
pub const CODE_GUTTER_W: f32 = 34.0;

/// Short snippets get larger type; long listings step down so the panel stays balanced.
pub fn code_style(lines: usize) -> TextStyle {
    if lines <= 6 {
        MONO_COMPACT
    } else if lines <= 13 {
        MONO
    } else {
        MONO_DENSE
    }
}

pub fn code_panel_height(lines: usize) -> f32 {
    CODE_HEADER_H + 1.0 + CODE_PAD * 2.0 + lines as f32 * code_style(lines).line_height + 4.0
}

pub fn code_text_width() -> f32 {
    CONTENT_W - CODE_PAD * 2.0 - CODE_GUTTER_W - 12.0
}

// Vertical stack above the code panel: kicker, its gap, the title, and the gap under it.
// The note's own lines are budgeted separately.
pub const CODE_STACK_BASE: f32 = 14.0 + 16.0 + 22.0;
pub const CODE_NOTE_GAP: f32 = 18.0;

// Comparison cards.
pub const CARD_PAD: f32 = 28.0;
pub const COMPARE_GAP: f32 = 24.0;
pub const COMPARE_CARD_H: f32 = 300.0;
pub const COMPARE_DOT_W: f32 = 5.0;
pub const COMPARE_ROW_GAP: f32 = 12.0;
/// Padding, dot and row gap inside a card: the width its text actually gets.
pub const COMPARE_ROWS_GAP: f32 = 16.0;
/// Padding, dot and row gap inside a card: the width its text actually gets.
pub const COMPARE_INSET: f32 = CARD_PAD * 2.0 + COMPARE_DOT_W + COMPARE_ROW_GAP;

// Flow row.
pub const FLOW_CARD_W: f32 = 232.0;
pub const FLOW_CARD_H: f32 = 140.0;
pub const FLOW_GAP: f32 = 14.0;
pub const FLOW_ARROW_W: f32 = 10.0;

pub const BULLET_ROW_H: f32 = 106.0;
pub const BAR_ROW_H: f32 = 44.0;
pub const BAR_LABEL_W: f32 = 220.0;
pub const BAR_VALUE_W: f32 = 90.0;
pub const BAR_TRACK_W: f32 = CONTENT_W - BAR_LABEL_W - BAR_VALUE_W - 32.0;

// Line/scatter chart panel. The plot is the panel minus its legend, gutter and x labels.
pub const LINE_PANEL_H: f32 = 400.0;
pub const LINE_PANEL_PAD: f32 = 20.0;
pub const LINE_GUTTER: f32 = 56.0;
pub const LINE_TOP: f32 = 44.0;
pub const LINE_BOTTOM: f32 = 28.0;
pub const LINE_PLOT_W: f32 = CONTENT_W - LINE_PANEL_PAD * 2.0 - LINE_GUTTER;
pub const LINE_PLOT_H: f32 = LINE_PANEL_H - LINE_TOP - LINE_BOTTOM;
pub const LINE_TICKS: usize = 5;

// Image panel: one 16:9-ish frame between the title and the note.
pub const IMAGE_PANEL_H: f32 = 420.0;
pub const IMAGE_SIDE_TEXT_W: f32 = 448.0;
pub const IMAGE_SIDE_GAP: f32 = 40.0;
pub const IMAGE_SIDE_PANEL_W: f32 = CONTENT_W - IMAGE_SIDE_TEXT_W - IMAGE_SIDE_GAP;
pub const STAT_VALUE_H: f32 = 190.0;
pub const DIAGRAM_H: f32 = 360.0;
pub const MATH_H: f32 = 330.0;
pub const DIAGRAM_GAP_X: f32 = 96.0;
pub const DIAGRAM_GAP_Y: f32 = 14.0;
pub const DIAGRAM_NODE_MAX_W: f32 = 180.0;
pub const DIAGRAM_NODE_MIN_H: f32 = 52.0;
pub const DIAGRAM_NODE_MAX_H: f32 = 76.0;
pub const SPARK_W: f32 = 360.0;
pub const SPARK_H: f32 = 56.0;

#[cfg(test)]
mod contrast_tests {
    use super::*;

    /// WCAG relative luminance is defined on linear-light channels, which is exactly how
    /// `Color` stores them: no sRGB conversion here.
    fn luminance(color: Color) -> f32 {
        0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
    }

    fn ratio(a: Color, b: Color) -> f32 {
        let (l1, l2) = (luminance(a), luminance(b));
        let (light, dark) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (light + 0.05) / (dark + 0.05)
    }

    /// WCAG AA for normal text is 4.5:1. Every foreground the deck uses for words must clear it
    /// on every background it is drawn on.
    #[test]
    fn every_text_colour_meets_wcag_aa_in_every_theme() {
        for kind in [
            ThemeKind::Dark,
            ThemeKind::Paper,
            ThemeKind::Light,
            ThemeKind::HighContrast,
        ] {
            let p = palette(kind);
            let pairs = [
                ("text on bg", p.text, p.bg),
                ("text on panel", p.text, p.panel),
                ("muted on bg", p.muted, p.bg),
                ("muted on panel", p.muted, p.panel),
                ("accent on bg", p.accent, p.bg),
                ("good on panel", p.good, p.panel),
                ("bad on panel", p.bad, p.panel),
            ];
            for (name, fg, bg) in pairs {
                let ratio = ratio(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "{kind:?}: {name} is {ratio:.2}:1, below WCAG AA 4.5:1"
                );
            }
        }
    }
}

/// Deterministic series palette: accent first, then secondary tokens that keep a minimum
/// colour distance from everything already in the palette, so a custom accent never collapses
/// two series into the same visible colour.
pub fn series_color(index: usize, pal: &Pal) -> Color {
    let distance = |a: Color, b: Color| (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs();
    let mut palette: Vec<Color> = vec![pal.accent];
    for candidate in [pal.good, pal.bad, pal.muted, pal.text] {
        if palette
            .iter()
            .all(|used| distance(*used, candidate) >= 0.22)
        {
            palette.push(candidate);
        }
    }
    if index < palette.len() {
        palette[index]
    } else {
        palette[index % palette.len()]
    }
}

#[cfg(test)]
mod series_tests {
    use super::*;

    #[test]
    fn custom_accent_keeps_series_colors_distinct() {
        for kind in [
            ThemeKind::Dark,
            ThemeKind::Paper,
            ThemeKind::Light,
            ThemeKind::HighContrast,
        ] {
            let mut pal = palette(kind);
            pal.accent = pal.good;
            let first = series_color(0, &pal);
            let second = series_color(1, &pal);
            let distance = (first.r - second.r).abs()
                + (first.g - second.g).abs()
                + (first.b - second.b).abs();
            assert!(
                distance > 0.1,
                "{kind:?}: accent override collapsed series 0 and 1"
            );
        }
    }
}
