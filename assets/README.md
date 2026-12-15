# Bundled Fonts

Rune Deck embeds every font it needs at compile time and disables host system fonts at runtime. That guarantees identical text metrics, PNG captures, and vector PDFs on every machine—with no local Rune checkout required.

- **UI & display — Inter:** `Inter-Regular.ttf`, `Inter-Medium.ttf`, and `Inter-SemiBold.ttf` (SIL OFL 1.1; see [Inter-LICENSE.txt](Inter-LICENSE.txt)).
- **Code & tabular numbers — IBM Plex Mono:** `IBMPlexMono-Regular.ttf` (SIL OFL 1.1; see [IBMPlexMono-LICENSE.txt](IBMPlexMono-LICENSE.txt)).
- **Arabic & Hebrew fallback — DejaVu Sans (subset):** `DejaVuSans.ttf`, subset strictly to Arabic and Hebrew Unicode ranges (`U+0590-05FF`, `U+0600-06FF`, `U+0750-077F`, `U+08A0-08FF`, `U+FB50-FDFF`, `U+FE70-FEFF`). Subsetting keeps the binary small and prevents fallback glyphs from silently intercepting Latin or math copy (Bitstream Vera license; see [DejaVu-LICENSE.txt](DejaVu-LICENSE.txt)).
- **Icons & math (via crates):** Lucide icons and STIX Two Math are embedded directly from the `lucide-icons` and `latex-rust` crates.
