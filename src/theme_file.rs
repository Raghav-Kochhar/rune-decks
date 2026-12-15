//! External brand kits: a validated JSON overlay on a built-in theme preset.
//!
//! A kit can override any subset of [`Pal`] tokens and optionally attach a logo. It never
//! defines syntax colours: the base preset's `ThemeKind::syntax_for` palette is kept, so the
//! caller picks syntax colours from the preset named by `extends` while using
//! [`BrandKit::palette`] for everything else.

use crate::asset;
use crate::theme::{Pal, ThemeKind, palette};
use rune::Color;
use std::path::{Component, Path};

const SCHEMA_VERSION: &str = "1.0";
const MIN_CONTRAST: f32 = 4.5;
const MAX_BRAND_BYTES: u64 = 256 * 1024;
const MAX_FONT_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_LOGO_HEIGHT: f32 = 22.0;
const MIN_LOGO_HEIGHT: f32 = 12.0;
const MAX_LOGO_HEIGHT: f32 = 64.0;

/// A validated brand kit: palette overrides merged onto a built-in preset, plus an optional logo.
///
/// A brand kit keeps the base preset's syntax palette; the caller resolves syntax colours from
/// the preset kind named by `extends` (via `ThemeKind::syntax_for`).
pub struct BrandKit {
    pub name: String,
    pub kind: ThemeKind,
    pub palette: Pal,
    pub logo: Option<LogoSpec>,
    /// Footer line replacing the built-in "RUNE DECK" label; defaults to the kit name.
    pub footer_label: String,
    /// Loaded custom font faces (empty unless the kit declared `fonts`).
    pub fonts: FontPack,
    pub(crate) font_paths: FontPaths,
}

#[derive(Clone, Copy, Debug)]
pub struct FontFace {
    pub family: &'static str,
    pub bytes: &'static [u8],
}

/// Typographic punctuation the built-in themes use; a Latin brand face must cover every one of
/// these that appears in a deck instead of silently borrowing a glyph from an embedded fallback.
pub(crate) const DECK_PUNCTUATION: [char; 6] = ['·', '—', '…', '→', '↑', '↓'];

#[derive(Clone, Copy, Debug, Default)]
pub struct FontPack {
    pub display: Option<FontFace>,
    pub body: Option<FontFace>,
    pub mono: Option<FontFace>,
}

impl FontPack {
    pub fn iter(&self) -> impl Iterator<Item = &FontFace> {
        self.display
            .iter()
            .chain(self.body.iter())
            .chain(self.mono.iter())
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FontPaths {
    pub(crate) display: Option<String>,
    pub(crate) body: Option<String>,
    pub(crate) mono: Option<String>,
}

/// A brand logo reference. `src` is relative to the deck directory.
#[derive(Clone, Debug, PartialEq)]
pub struct LogoSpec {
    pub src: String,
    /// Default 22, clamped to 12..=64.
    pub max_height_px: f32,
    /// Default true.
    pub show_on_cover: bool,
}

impl std::fmt::Debug for BrandKit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let p = &self.palette;
        let palette = [
            ("bg", p.bg.hex()),
            ("panel", p.panel.hex()),
            ("line", p.line.hex()),
            ("text", p.text.hex()),
            ("muted", p.muted.hex()),
            ("dim", p.dim.hex()),
            ("accent", p.accent.hex()),
            ("good", p.good.hex()),
            ("bad", p.bad.hex()),
        ];
        f.debug_struct("BrandKit")
            .field("name", &self.name)
            .field("palette", &palette)
            .field("logo", &self.logo)
            .finish()
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BrandFile {
    schema_version: String,
    name: String,
    #[serde(default)]
    extends: ThemeKind,
    #[serde(default)]
    tokens: TokensFile,
    logo: Option<LogoFile>,
    footer_label: Option<String>,
    fonts: Option<FontsFile>,
}

#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FontsFile {
    display: Option<String>,
    body: Option<String>,
    mono: Option<String>,
}

#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TokensFile {
    bg: Option<String>,
    panel: Option<String>,
    line: Option<String>,
    text: Option<String>,
    muted: Option<String>,
    dim: Option<String>,
    accent: Option<String>,
    good: Option<String>,
    bad: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LogoFile {
    src: String,
    max_height_px: Option<f32>,
    show_on_cover: Option<bool>,
}

/// Parse and validate brand kit JSON.
///
/// Requires `schema_version` `"1.0"`. `extends` defaults to `dark`; token overrides are merged
/// onto that preset and `text`, `muted`, `accent`, `good` and `bad` must clear WCAG AA (4.5:1)
/// on both `bg` and `panel`. `line` and `dim` are override-only. Logo path syntax is checked
/// here; file existence is checked by [`load_brand`], which knows the deck directory.
pub fn parse_brand(text: &str) -> Result<BrandKit, String> {
    let file: BrandFile =
        serde_json::from_str(text).map_err(|e| format!("invalid brand kit JSON: {e}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "schema_version: unsupported version `{}`, expected `{SCHEMA_VERSION}`",
            file.schema_version
        ));
    }
    if file.name.trim().is_empty() {
        return Err("name: must not be empty".into());
    }
    let footer_label = match file.footer_label {
        Some(label) => {
            let label = label.trim().to_string();
            if label.is_empty() {
                return Err("footer_label: must not be empty".into());
            }
            if label.chars().count() > 48 {
                return Err("footer_label: at most 48 characters".into());
            }
            if label.contains('\n') || label.contains('\r') {
                return Err("footer_label: must be one line".into());
            }
            label
        }
        None => file.name.clone(),
    };

    let base_kind = file.extends;
    let mut palette = palette(base_kind);
    let tokens = &file.tokens;
    apply_override("bg", &tokens.bg, &mut palette.bg)?;
    apply_override("panel", &tokens.panel, &mut palette.panel)?;
    apply_override("line", &tokens.line, &mut palette.line)?;
    apply_override("text", &tokens.text, &mut palette.text)?;
    apply_override("muted", &tokens.muted, &mut palette.muted)?;
    apply_override("dim", &tokens.dim, &mut palette.dim)?;
    apply_override("accent", &tokens.accent, &mut palette.accent)?;
    apply_override("good", &tokens.good, &mut palette.good)?;
    apply_override("bad", &tokens.bad, &mut palette.bad)?;

    check_contrast(&palette)?;

    let logo = match file.logo {
        Some(logo) => {
            asset::validate_path(&logo.src).map_err(|e| format!("logo.src: {e}"))?;
            let height = logo.max_height_px.unwrap_or(DEFAULT_LOGO_HEIGHT);
            Some(LogoSpec {
                src: logo.src,
                max_height_px: height.clamp(MIN_LOGO_HEIGHT, MAX_LOGO_HEIGHT),
                show_on_cover: logo.show_on_cover.unwrap_or(true),
            })
        }
        None => None,
    };

    let font_paths = match file.fonts {
        Some(fonts) => {
            let paths = FontPaths {
                display: normalize_font_path("fonts.display", fonts.display)?,
                body: normalize_font_path("fonts.body", fonts.body)?,
                mono: normalize_font_path("fonts.mono", fonts.mono)?,
            };
            if paths.display.is_none() && paths.body.is_none() && paths.mono.is_none() {
                return Err("fonts: name at least one of display, body or mono".into());
            }
            paths
        }
        None => FontPaths::default(),
    };

    Ok(BrandKit {
        name: file.name,
        kind: base_kind,
        palette,
        logo,
        footer_label,
        fonts: FontPack::default(),
        font_paths,
    })
}

fn normalize_font_path(field: &str, raw: Option<String>) -> Result<Option<String>, String> {
    let Some(src) = raw else {
        return Ok(None);
    };
    validate_font_path(&src).map_err(|e| format!("{field}: {e}"))?;
    Ok(Some(src))
}

fn validate_font_path(src: &str) -> Result<(), String> {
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
    if path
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
    if !matches!(extension.as_str(), "ttf" | "otf") {
        return Err("must be a .ttf or .otf font file".into());
    }
    Ok(())
}

fn load_font_face(dir: &Path, src: &str) -> Result<FontFace, String> {
    validate_font_path(src)?;
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir
        .join(src)
        .canonicalize()
        .map_err(|e| format!("{}: {e}", src))?;
    if !path.starts_with(&root) {
        return Err(format!("{src}: resolves outside the deck directory"));
    }
    let meta = std::fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{src}: must be a regular file"));
    }
    if meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
        return Err(format!(
            "{src}: {} bytes, over the 4 MiB font cap or empty",
            meta.len()
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let face = ttf_parser::Face::parse(&bytes, 0)
        .map_err(|e| format!("{src}: not a valid TTF/OTF font: {e}"))?;
    if face.number_of_glyphs() == 0 {
        return Err(format!("{src}: font contains no glyphs"));
    }
    let basic_latin = (' '..='~').all(|ch| face.glyph_index(ch).is_some());
    let arabic = ['\u{0627}', '\u{0628}', '\u{0644}', '\u{0645}', '\u{064A}']
        .iter()
        .all(|ch| face.glyph_index(*ch).is_some());
    let hebrew = ['\u{05D0}', '\u{05D1}', '\u{05DC}', '\u{05DE}', '\u{05EA}']
        .iter()
        .all(|ch| face.glyph_index(*ch).is_some());
    if !basic_latin && !(arabic || hebrew) {
        return Err(format!(
            "{src}: font must cover basic Latin or Arabic/Hebrew script"
        ));
    }
    let mut family: Option<String> = None;
    for name in face.names() {
        if name.name_id == ttf_parser::name_id::FAMILY {
            if let Some(text) = name.to_string() {
                let clean = text.trim().to_string();
                if !clean.is_empty() {
                    let preferred = name.platform_id == ttf_parser::PlatformId::Windows
                        && name.language_id == 0x409;
                    if preferred || family.is_none() {
                        family = Some(clean);
                        if preferred {
                            break;
                        }
                    }
                }
            }
        }
    }
    let family = family.ok_or_else(|| format!("{src}: font has no family name"))?;
    Ok(FontFace {
        family: intern_font_str(&family),
        bytes: intern_font_bytes(bytes),
    })
}

/// Batch/theme builds load many brand kits in one process; intern font buffers and family names
/// by content hash so repeated decks share one leaked allocation instead of leaking per deck.
fn intern_font_bytes(bytes: Vec<u8>) -> &'static [u8] {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<[u8; 32], &'static [u8]>>> = OnceLock::new();
    let key: [u8; 32] = blake3::hash(&bytes).into();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&key) {
        return existing;
    }
    let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    cache.insert(key, leaked);
    leaked
}

fn intern_font_str(family: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(family) {
        return existing;
    }
    let leaked: &'static str = Box::leak(family.to_string().into_boxed_str());
    cache.insert(leaked);
    leaked
}

/// Load a brand kit from `dir` at the relative JSON path `src`, then check that any logo exists
/// inside the same directory sandbox and decodes as a supported image.
pub fn load_brand(dir: &Path, src: &str) -> Result<BrandKit, String> {
    validate_brand_path(src).map_err(|e| format!("{src}: {e}"))?;
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(src);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !canonical.starts_with(&root) {
        return Err(format!("{src}: resolves outside the deck directory"));
    }
    let meta =
        std::fs::metadata(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))?;
    if !meta.is_file() {
        return Err(format!("{src}: must be a regular file"));
    }
    if meta.len() > MAX_BRAND_BYTES {
        return Err(format!(
            "{}: {} bytes, over the 256 KiB brand kit cap",
            canonical.display(),
            meta.len()
        ));
    }
    let text =
        std::fs::read_to_string(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))?;
    let mut brand = parse_brand(&text).map_err(|e| format!("{src}: {e}"))?;
    let mut pack = FontPack::default();
    if let Some(path) = brand.font_paths.display.as_deref() {
        pack.display = Some(load_font_face(dir, path).map_err(|e| format!("fonts.display: {e}"))?);
    }
    if let Some(path) = brand.font_paths.body.as_deref() {
        pack.body = Some(load_font_face(dir, path).map_err(|e| format!("fonts.body: {e}"))?);
    }
    if let Some(path) = brand.font_paths.mono.as_deref() {
        pack.mono = Some(load_font_face(dir, path).map_err(|e| format!("fonts.mono: {e}"))?);
    }
    if let Some(face) = pack.display.or(pack.body) {
        brand.palette.display_family = face.family;
    }
    brand.fonts = pack;
    if let Some(logo) = &brand.logo {
        asset::check_file(dir, &logo.src).map_err(|e| format!("logo.src: {e}"))?;
    }
    Ok(brand)
}

/// True when `src` is a safe relative brand-kit JSON path (used by bundle packaging).
pub fn parse_brand_path_safe(src: &str) -> bool {
    validate_brand_path(src).is_ok()
}

/// Relative, forward-slash JSON path with no `.` or `..` components.
fn validate_brand_path(src: &str) -> Result<(), String> {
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
    if path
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
    if extension != "json" {
        return Err("must be a .json file".into());
    }
    Ok(())
}

/// A token must be exactly `#RRGGBB`; `rune::hex` also accepts `#rgb` and `#rrggbbaa`, so the
/// shorter and alpha forms are rejected here.
fn parse_color(token: &str, value: &str) -> Result<Color, String> {
    let valid = value
        .strip_prefix('#')
        .and_then(|digits| hex::decode(digits).ok())
        .is_some_and(|bytes| bytes.len() == 3);
    if !valid {
        return Err(format!(
            "tokens.{token}: `{value}` must be a #RRGGBB hex colour"
        ));
    }
    rune::hex(value).ok_or_else(|| format!("tokens.{token}: `{value}` is not a valid colour"))
}

fn apply_override(token: &str, raw: &Option<String>, slot: &mut Color) -> Result<(), String> {
    if let Some(value) = raw {
        *slot = parse_color(token, value)?;
    }
    Ok(())
}

/// WCAG relative luminance on linear-light channels, as `Color` stores them.
fn luminance(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

pub(crate) fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (light, dark) = if la > lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// Every token the deck draws as words must clear WCAG AA on both surfaces. `line` and `dim`
/// are decoration and density helpers, so they are override-only and not gated here.
fn check_contrast(palette: &Pal) -> Result<(), String> {
    let tokens = [
        ("text", palette.text),
        ("muted", palette.muted),
        ("accent", palette.accent),
        ("good", palette.good),
        ("bad", palette.bad),
    ];
    let surfaces = [("bg", palette.bg), ("panel", palette.panel)];
    for (token, front) in tokens {
        for (surface, back) in surfaces {
            let ratio = contrast_ratio(front, back);
            if ratio < MIN_CONTRAST {
                return Err(format!(
                    "tokens.{token}: {token} on {surface} has contrast {ratio:.2}:1, below WCAG AA 4.5:1"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    fn same_palette(a: &Pal, b: &Pal) -> bool {
        let same = |x: Color, y: Color| x.r == y.r && x.g == y.g && x.b == y.b && x.a == y.a;
        same(a.bg, b.bg)
            && same(a.panel, b.panel)
            && same(a.line, b.line)
            && same(a.text, b.text)
            && same(a.muted, b.muted)
            && same(a.dim, b.dim)
            && same(a.accent, b.accent)
            && same(a.good, b.good)
            && same(a.bad, b.bad)
    }

    #[test]
    fn valid_override_extends_paper_and_preserves_unspecified_tokens() {
        let kit = parse_brand(
            r##"{
                "schema_version": "1.0",
                "name": "acme-paper",
                "extends": "paper",
                "tokens": { "accent": "#C2410C", "line": "#E5E1D8" },
                "logo": { "src": "assets/logo.png", "max_height_px": 22, "show_on_cover": true }
            }"##,
        )
        .unwrap();
        let base = theme::paper();
        assert_eq!(kit.name, "acme-paper");
        assert_eq!(kit.palette.accent, rune::hex("#C2410C").unwrap());
        assert_eq!(kit.palette.line, rune::hex("#E5E1D8").unwrap());
        assert_eq!(kit.palette.bg, base.bg);
        assert_eq!(kit.palette.panel, base.panel);
        assert_eq!(kit.palette.text, base.text);
        assert_eq!(kit.palette.muted, base.muted);
        assert_eq!(kit.palette.dim, base.dim);
        assert_eq!(kit.palette.good, base.good);
        assert_eq!(kit.palette.bad, base.bad);
        let logo = kit.logo.unwrap();
        assert_eq!(logo.src, "assets/logo.png");
        assert_eq!(logo.max_height_px, 22.0);
        assert!(logo.show_on_cover);

        // Full example from the kit format, lowercase hex accepted too.
        let full = parse_brand(
            r##"{
                "schema_version": "1.0",
                "name": "acme-paper",
                "extends": "paper",
                "tokens": {
                    "bg": "#FAF8F5", "panel": "#FFFFFF", "accent": "#c2410c",
                    "text": "#18181B", "muted": "#6B6B73", "line": "#E5E1D8",
                    "dim": "#84848D", "good": "#15803D", "bad": "#B91C1C"
                },
                "logo": { "src": "assets/logo.png", "max_height_px": 22, "show_on_cover": true }
            }"##,
        )
        .unwrap();
        assert_eq!(full.palette.bg, rune::hex("#FAF8F5").unwrap());
        assert_eq!(full.palette.panel, rune::hex("#FFFFFF").unwrap());
        assert_eq!(full.palette.accent, rune::hex("#C2410C").unwrap());
        assert_eq!(full.palette.muted, rune::hex("#6B6B73").unwrap());
        assert_eq!(full.palette.dim, rune::hex("#84848D").unwrap());
    }

    #[test]
    fn footer_label_defaults_to_name_and_validates() {
        let kit = parse_brand(r##"{"schema_version":"1.0","name":"acme-paper"}"##).unwrap();
        assert_eq!(kit.footer_label, "acme-paper");
        let kit = parse_brand(
            r##"{"schema_version":"1.0","name":"acme","footer_label":"ACME ENGINEERING"}"##,
        )
        .unwrap();
        assert_eq!(kit.footer_label, "ACME ENGINEERING");
        let empty = parse_brand(r##"{"schema_version":"1.0","name":"acme","footer_label":" "}"##)
            .unwrap_err();
        assert!(empty.contains("footer_label"), "{empty}");
        let long_text = format!(
            r##"{{"schema_version":"1.0","name":"acme","footer_label":"{}"}}"##,
            "x".repeat(49)
        );
        let long = parse_brand(&long_text).unwrap_err();
        assert!(long.contains("48"), "{long}");
    }

    #[test]
    fn extends_defaults_to_dark_and_all_presets_pass_untouched() {
        let kit = parse_brand(r##"{"schema_version":"1.0","name":"plain"}"##).unwrap();
        assert!(same_palette(&kit.palette, &theme::dark()));
        assert!(kit.logo.is_none());

        for (kind, name) in [
            (ThemeKind::Dark, "dark"),
            (ThemeKind::Paper, "paper"),
            (ThemeKind::Light, "light"),
            (ThemeKind::HighContrast, "high-contrast"),
        ] {
            let text = format!(
                r##"{{"schema_version":"1.0","name":"base-{name}","extends":"{name}","tokens":{{}}}}"##
            );
            let kit = parse_brand(&text).unwrap();
            assert!(
                same_palette(&kit.palette, &theme::palette(kind)),
                "{name} base palette changed"
            );
        }
    }

    #[test]
    fn schema_version_extends_and_name_are_validated() {
        let missing = parse_brand(r##"{"name":"x"}"##).unwrap_err();
        assert!(missing.contains("schema_version"), "{missing}");
        let wrong = parse_brand(r##"{"schema_version":"2.0","name":"x"}"##).unwrap_err();
        assert!(
            wrong.contains("schema_version") && wrong.contains("2.0"),
            "{wrong}"
        );
        let bad_extends =
            parse_brand(r##"{"schema_version":"1.0","name":"x","extends":"neon"}"##).unwrap_err();
        assert!(
            bad_extends.contains("neon") && bad_extends.contains("unknown variant"),
            "{bad_extends}"
        );
        let empty_name = parse_brand(r##"{"schema_version":"1.0","name":"  "}"##).unwrap_err();
        assert!(empty_name.contains("name"), "{empty_name}");
    }

    #[test]
    fn low_contrast_tokens_are_rejected_with_pair_and_ratio() {
        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"weak","extends":"paper","tokens":{"accent":"#CCCCCC"}}"##,
        )
        .unwrap_err();
        let expected = format!(
            "{:.2}:1",
            contrast_ratio(rune::hex("#CCCCCC").unwrap(), rune::hex("#F7F6F2").unwrap())
        );
        assert!(err.contains("accent on bg"), "{err}");
        assert!(err.contains(&expected), "{err} does not contain {expected}");
        assert!(err.contains("4.5:1"), "{err}");

        // An override of the background alone can break base tokens that were not overridden.
        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"weak-bg","extends":"paper","tokens":{"bg":"#777777"}}"##,
        )
        .unwrap_err();
        assert!(err.contains("text on bg"), "{err}");

        // The panel surface is gated too, even when contrast on bg passes.
        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"weak-panel","extends":"paper","tokens":{"panel":"#E0E0E0"}}"##,
        )
        .unwrap_err();
        assert!(err.contains("accent on panel"), "{err}");
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"x","extends":"paper","tokens":{"pink":"#FF00FF"}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("unknown field") && err.contains("pink"),
            "{err}"
        );

        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"x","extends":"paper","logo":{"src":"assets/logo.png","width":10}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("unknown field") && err.contains("width"),
            "{err}"
        );

        let err =
            parse_brand(r##"{"schema_version":"1.0","name":"x","extends":"paper","extra":true}"##)
                .unwrap_err();
        assert!(
            err.contains("unknown field") && err.contains("extra"),
            "{err}"
        );
    }

    #[test]
    fn bad_hex_colours_are_rejected() {
        for bad in [
            "#GGGGGG",
            "#FFF",
            "#1234567",
            "#12345678",
            "C2410C",
            "",
            " #C2410C",
            "#C2410C ",
        ] {
            let text = format!(
                r##"{{"schema_version":"1.0","name":"x","extends":"paper","tokens":{{"accent":"{bad}"}}}}"##
            );
            let err = parse_brand(&text).unwrap_err();
            assert!(
                err.contains("tokens.accent") && err.contains("#RRGGBB"),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn logo_spec_defaults_clamps_height_and_validates_path() {
        let kit = |extra: &str| {
            format!(
                r##"{{"schema_version":"1.0","name":"logo","extends":"paper","logo":{{"src":"assets/logo.png"{extra}}}}}"##
            )
        };

        let logo = parse_brand(&kit("")).unwrap().logo.unwrap();
        assert_eq!(logo.max_height_px, 22.0);
        assert!(logo.show_on_cover);

        let tall = parse_brand(&kit(r##","max_height_px":200"##))
            .unwrap()
            .logo
            .unwrap();
        assert_eq!(tall.max_height_px, 64.0);

        let tiny = parse_brand(&kit(r##","max_height_px":4"##))
            .unwrap()
            .logo
            .unwrap();
        assert_eq!(tiny.max_height_px, 12.0);

        let hidden = parse_brand(&kit(r##","show_on_cover":false"##))
            .unwrap()
            .logo
            .unwrap();
        assert!(!hidden.show_on_cover);

        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"logo","extends":"paper","logo":{"src":"../logo.png"}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("logo.src") && err.contains("must not contain"),
            "{err}"
        );

        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"logo","extends":"paper","logo":{"src":"/abs/logo.png"}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("logo.src")
                && (err.contains("relative") || err.contains("must not contain")),
            "{err}"
        );

        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"logo","extends":"paper","logo":{"src":"assets\\logo.png"}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("logo.src") && err.contains("forward slashes"),
            "{err}"
        );

        let err = parse_brand(
            r##"{"schema_version":"1.0","name":"logo","extends":"paper","logo":{"src":"assets/logo.svg"}}"##,
        )
        .unwrap_err();
        assert!(
            err.contains("logo.src") && err.contains("must be a .png"),
            "{err}"
        );
    }

    #[test]
    fn malformed_json_is_rejected() {
        let err = parse_brand(r##"{"schema_version": "1.0", "name": "##).unwrap_err();
        assert!(err.contains("invalid brand kit JSON"), "{err}");
        let err = parse_brand("[]").unwrap_err();
        assert!(err.contains("invalid brand kit JSON"), "{err}");
    }

    // 1x1 straight-alpha PNG: the smallest file asset::check_file accepts.
    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60,
        0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6, 0x45, 0x40, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn load_brand_sandboxes_path_and_checks_logo_file() {
        let base = std::env::temp_dir().join(format!("rune-deck-brand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let deck = base.join("deck");
        std::fs::create_dir_all(deck.join("brands")).unwrap();
        let valid = r##"{
            "schema_version": "1.0",
            "name": "acme-paper",
            "extends": "paper",
            "tokens": { "accent": "#C2410C" }
        }"##;
        std::fs::write(deck.join("brands/acme.json"), valid).unwrap();
        std::fs::write(base.join("outside.json"), valid).unwrap();

        for (bad, needle) in [
            ("../outside.json", "must not contain"),
            ("brands/../outside.json", "must not contain"),
            ("./brands/acme.json", "must not contain"),
            ("brands\\acme.json", "forward slashes"),
            ("", "must not be empty"),
            ("brands/acme.txt", ".json"),
        ] {
            let err = load_brand(&deck, bad).unwrap_err();
            assert!(err.contains(needle), "{bad}: {err}");
        }
        let err = load_brand(&deck, "/outside.json").unwrap_err();
        assert!(
            err.contains("relative") || err.contains("must not contain"),
            "{err}"
        );

        let brand = load_brand(&deck, "brands/acme.json").unwrap();
        assert_eq!(brand.name, "acme-paper");
        assert_eq!(brand.palette.accent, rune::hex("#C2410C").unwrap());
        assert!(brand.logo.is_none());

        // Too large: over the 256 KiB cap before parsing.
        let huge = format!("{valid}{}", " ".repeat(MAX_BRAND_BYTES as usize));
        std::fs::write(deck.join("brands/huge.json"), huge).unwrap();
        let err = load_brand(&deck, "brands/huge.json").unwrap_err();
        assert!(err.contains("256 KiB"), "{err}");

        // Logo path syntax passes parse_brand, but the file must exist inside the deck.
        let with_logo = r##"{
            "schema_version": "1.0",
            "name": "logo-kit",
            "extends": "paper",
            "logo": { "src": "assets/logo.png", "max_height_px": 200, "show_on_cover": false }
        }"##;
        std::fs::write(deck.join("brands/logo.json"), with_logo).unwrap();
        let err = load_brand(&deck, "brands/logo.json").unwrap_err();
        assert!(err.contains("logo.src"), "{err}");

        std::fs::create_dir_all(deck.join("assets")).unwrap();
        std::fs::write(deck.join("assets/logo.png"), PNG_1X1).unwrap();
        let brand = load_brand(&deck, "brands/logo.json").unwrap();
        let logo = brand.logo.unwrap();
        assert_eq!(logo.src, "assets/logo.png");
        assert_eq!(logo.max_height_px, 64.0);
        assert!(!logo.show_on_cover);

        let _ = std::fs::remove_dir_all(&base);
    }
}
