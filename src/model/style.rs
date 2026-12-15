//! Theme cascade: per-deck and per-slide style overrides layered over a preset or brand kit.

use crate::theme::{Pal, ThemeKind};
use rune::Color;

#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ChromeMode {
    #[default]
    Full,
    Minimal,
    None,
}

#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum TransitionKind {
    #[default]
    Slide,
    Fade,
    Push,
    None,
}

#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RevealStyle {
    #[default]
    Instant,
    FadeUp,
}

/// Base layout and text direction for a deck or slide: `auto` follows the first strong
/// character of the slide copy (Arabic/Hebrew -> RTL), `rtl` forces a right-to-left artboard
/// (mirrored rows/start alignment and RTL paragraph base) and `ltr` forces left-to-right.
#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum DirectionKind {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

impl DirectionKind {
    pub fn rune(self) -> rune::Direction {
        match self {
            DirectionKind::Auto => rune::Direction::Auto,
            DirectionKind::Ltr => rune::Direction::Ltr,
            DirectionKind::Rtl => rune::Direction::Rtl,
        }
    }
}

/// Resolve the base direction for a slide's copy: explicit styles win, while `auto` follows the
/// first strong character (falling back to LTR when there is none).
pub fn resolve_direction(kind: DirectionKind, text: &str) -> rune::Direction {
    match kind {
        DirectionKind::Ltr => rune::Direction::Ltr,
        DirectionKind::Rtl => rune::Direction::Rtl,
        DirectionKind::Auto => match rune::Direction::of(text) {
            Some(direction) => direction,
            None => rune::Direction::Ltr,
        },
    }
}

#[derive(
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundKind {
    #[default]
    None,
    Dots,
    Grid,
    Tint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Background {
    pub kind: BackgroundKind,
    pub color: Option<Color>,
    pub opacity: f32,
}

/// A cascade layer. `None` inherits from the deck root (or the deck theme at the root).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlideStyle {
    pub theme: Option<ThemeKind>,
    pub accent: Option<Color>,
    pub chrome: Option<ChromeMode>,
    pub background: Option<Background>,
    pub transition: Option<TransitionKind>,
    pub reveal_style: Option<RevealStyle>,
    pub dir: Option<DirectionKind>,
}

impl SlideStyle {
    pub fn merge(self, over: SlideStyle) -> SlideStyle {
        SlideStyle {
            theme: over.theme.or(self.theme),
            accent: over.accent.or(self.accent),
            chrome: over.chrome.or(self.chrome),
            background: over.background.or(self.background),
            transition: over.transition.or(self.transition),
            reveal_style: over.reveal_style.or(self.reveal_style),
            dir: over.dir.or(self.dir),
        }
    }
}

/// The validated schema form stored in `DeckFile` and every `SlideFile`.
#[derive(Clone, Default, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct StyleFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) theme: Option<ThemeKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) chrome: Option<ChromeMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) background: Option<BackgroundFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) transition: Option<TransitionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reveal_style: Option<RevealStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) dir: Option<DirectionKind>,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BackgroundFile {
    pub(crate) kind: BackgroundKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) opacity: Option<f32>,
}

impl StyleFile {
    pub(crate) fn to_style(&self) -> Result<SlideStyle, String> {
        let accent = match &self.accent {
            Some(hex) => Some(parse_hex("accent", hex)?),
            None => None,
        };
        let background = match &self.background {
            Some(bg) => Some(bg.to_background()?),
            None => None,
        };
        Ok(SlideStyle {
            theme: self.theme,
            accent,
            chrome: self.chrome,
            background,
            transition: self.transition,
            reveal_style: self.reveal_style,
            dir: self.dir,
        })
    }
}

impl BackgroundFile {
    fn to_background(&self) -> Result<Background, String> {
        let color = match &self.color {
            Some(hex) => Some(parse_hex("background.color", hex)?),
            None => None,
        };
        let default_opacity = match self.kind {
            BackgroundKind::None => 0.0,
            BackgroundKind::Dots | BackgroundKind::Grid => 0.12,
            BackgroundKind::Tint => 0.08,
        };
        let opacity = self.opacity.unwrap_or(default_opacity);
        if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
            return Err(format!(
                "background.opacity: must be between 0 and 1, got {opacity}"
            ));
        }
        Ok(Background {
            kind: self.kind,
            color,
            opacity,
        })
    }
}

fn parse_hex(field: &str, text: &str) -> Result<Color, String> {
    let valid = text
        .strip_prefix('#')
        .and_then(|digits| hex::decode(digits).ok())
        .is_some_and(|bytes| bytes.len() == 3);
    if !valid {
        return Err(format!("{field}: `{text}` must be a #RRGGBB hex color"));
    }
    rune::hex(text).ok_or_else(|| format!("{field}: `{text}` is not a valid color"))
}

/// Check a custom accent against the resolved palette surfaces (WCAG AA, 4.5:1).
pub(crate) fn validate_accent(accent: Color, palette: &Pal) -> Result<(), String> {
    for (name, surface) in [("bg", palette.bg), ("panel", palette.panel)] {
        let ratio = crate::theme_file::contrast_ratio(accent, surface);
        if ratio < 4.5 {
            return Err(format!(
                "`{}` on {name} has contrast {ratio:.2}:1, below WCAG AA 4.5:1",
                accent.hex()
            ));
        }
    }
    Ok(())
}

/// Resolve the palette for one slide: per-slide theme wins over the deck/brand palette, then
/// the accent override is applied on top.
pub fn resolve_palette(
    deck_theme: ThemeKind,
    brand: Option<&crate::theme_file::BrandKit>,
    style: SlideStyle,
) -> Pal {
    let mut palette = match style.theme {
        Some(kind) => crate::theme::palette(kind),
        None => match brand {
            Some(kit) => kit.palette,
            None => crate::theme::palette(deck_theme),
        },
    };
    if let Some(accent) = style.accent {
        palette.accent = accent;
    }
    // Font roles belong to the deck/brand kit, not to a theme preset override.
    if let Some(kit) = brand {
        palette.display_family = kit.palette.display_family;
    }
    palette
}
