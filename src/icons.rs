//! Lucide icon grammar backed by the `lucide-icons` crate and Rune's embedded font engine.
//!
//! The crate ships the Lucide TTF font (ISC/MIT) and a typed `Icon` enum whose values map to
//! private-use glyphs; Rune's text stack renders those glyphs as vector coverage at any scale.

use rune::{Color, El, TextStyle, el, text};
use std::sync::OnceLock;

/// Registers the Lucide font with Rune's process-wide font collection once.
pub fn register() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let _ = rune::text::add_static_font(lucide_icons::LUCIDE_FONT_BYTES);
    });
}

/// Resolves a Lucide name (kebab-case; underscores and spaces are tolerated) or explains the
/// nearest valid name.
pub fn resolve(name: &str) -> Result<lucide_icons::Icon, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("icon name must not be empty".into());
    }
    let key = trimmed.to_ascii_lowercase().replace(['_', ' '], "-");
    lucide_icons::Icon::try_from(key.as_str()).map_err(|_| {
        let suggestion = nearest(&key);
        match suggestion {
            Some(nearest) => format!("unknown icon `{name}`; did you mean `{nearest}`?"),
            None => format!("unknown icon `{name}`"),
        }
    })
}

/// Validates an icon name for `deck check`.
pub fn validate(name: &str) -> Result<(), String> {
    resolve(name).map(|_| ())
}

/// Resolves a name or falls back to a stable placeholder glyph for runtime rendering.
pub fn icon(name: &str, size: f32, color: Color) -> El {
    register();
    let glyph = resolve(name)
        .unwrap_or(lucide_icons::Icon::Circle)
        .unicode()
        .to_string();
    el().size(size, size)
        .justify_center()
        .items_center()
        .role("img")
        .label(name.to_string())
        .child(
            text(glyph)
                .font(
                    TextStyle::new(size, 400.0)
                        .family(rune::tok::Family::Named("lucide"))
                        .lh(size),
                )
                .color(color),
        )
}

fn names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        // The bundled TTF carries no post-table glyph names, but every icon maps to a unique
        // Private Use Area code point that `Icon::try_from(char)` resolves back to its name.
        let mut out = Vec::new();
        for code in 0xE000u32..=0xF8FFu32 {
            if let Some(ch) = char::from_u32(code) {
                if let Ok(icon) = lucide_icons::Icon::try_from(ch) {
                    let name = icon.to_string();
                    if !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        out
    })
}

fn nearest(input: &str) -> Option<String> {
    names()
        .iter()
        .filter(|candidate| lucide_icons::Icon::try_from(candidate.as_str()).is_ok())
        .min_by_key(|candidate| (strsim::levenshtein(input, candidate), candidate.len()))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_lucide_names_and_suggests_nearest() {
        assert!(matches!(resolve("cpu").unwrap(), lucide_icons::Icon::Cpu));
        assert!(matches!(
            resolve("shield-check").unwrap(),
            lucide_icons::Icon::ShieldCheck
        ));
        let err = resolve("shild-check").unwrap_err();
        assert!(err.contains("did you mean `shield-check`"), "{err}");
        assert!(validate("  ").is_err());
    }

    #[test]
    fn catalog_comes_from_the_bundled_font() {
        let all = names();
        assert!(all.len() > 500, "glyph catalog too small: {}", all.len());
        assert!(all.iter().any(|n| n == "cpu"));
        assert!(strsim::levenshtein("kitten", "sitting") == 3);
    }
}
