# Bundled fonts

Rune Deck embeds every face it needs at compile time so layout, PNG captures and vector PDFs are
identical on every machine. Host system fonts stay disabled at runtime.

- `Inter-Regular.ttf`, `Inter-Medium.ttf`, `Inter-SemiBold.ttf`: UI and display type (SIL OFL 1.1;
  see `Inter-LICENSE.txt`). Copied from the pinned Rune checkout so the crate builds from crates.io
  / git dependencies without a sibling checkout.
- `IBMPlexMono-Regular.ttf`: code and numeric copy (SIL OFL 1.1; see `IBMPlexMono-LICENSE.txt`).
- `DejaVuSans.ttf`: Arabic and Hebrew fallback subset (U+0590-05FF, U+0600-06FF, U+0750-077F,
  U+08A0-08FF, U+FB50-FDFF, U+FE70-FEFF) to keep the binary small and prevent fallback glyphs from
  intercepting Latin or math copy (Bitstream Vera license; see `DejaVu-LICENSE.txt`).
- Lucide icons and STIX Two Math are embedded from the `lucide-icons` and `latex-rust` crates.
