# Rune Deck Catalogue & Verification Audit

This reference tracks every capability in Rune Deck—starting from the original 48-item specification (43 items across six layers plus 5 early gaps) through the post-catalogue expansions—alongside the code paths and checks that verify them.

*Status key:* **Done** means the feature, tests, and at least one CLI-level check are in place. **Adapted** means the intent is met through a platform-appropriate mechanism.

---

## 1. Original 48-Item Audit

### Content Model (CM)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| CM-01 | Sandboxed images (`contain`/`cover`, side split, caption, alt) | Done | `image` layout with `side`, `fit`, required `alt`, `note`; `docs/side-image.png`; sandbox & asset tests |
| CM-02 | Native vector charts (bar, line, scatter, sparkline) | Done | `bars`, `line`, `scatter`, `stat.trend`; `docs/bars.png`, `examples/assets/line.png`, `docs/scatter.png`, `docs/sparkline.png` |
| CM-03 | Theme tokens & 4 presets (`dark`, `light`, `paper`, `high-contrast`) | Done | `src/theme.rs`; WCAG AA tests across all four presets; `docs/light.png`, `docs/high-contrast.png` |
| CM-04 | Speaker notes & pacing budgets | Done | `notes` in manifest/timeline; `words`/`seconds` per slide and deck total; `deck list` pacing |
| CM-05 | Code highlights, filenames & diff mode | Done | `filename`, `highlight`, `diff` (inline & unified); `docs/code-filename.png`, `docs/unified-diff.png` |
| CM-06 | Section dividers & split layouts | Done | `section`, `image.side`, and general 2-pane `split` layout; `examples/paper-deck.json`, `examples/split-deck.json` |
| CM-07 | Constrained inline rich text & inline math | Done | Shared `RichRun` IR (`src/rich.rs`, `src/math_inline.rs`) for bold, italic, code, links, badges, icons, `$math$` (STIX Two Math); mirrored in vector PDF |
| CM-08 | Citations, footnotes & persistent chrome | Done | Deck `sources` + slide `footnotes` (`[^n]` superscripts rendered in footer); marker/reference validation |
| CM-09 | Configurable slide cap & pacing warnings | Done | Optional `max_slides` (any positive integer; no 18-slide ceiling; overview paginates at 18/page); density/pacing warnings fail under `--strict` |

### Machine Interface (MI)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| MI-01 | Structured diagnostics (pointers, rules, fix hints) | Done | `deck check --json` reports `slide`, RFC 6901 `pointer`, `rule_id`, `hint`, plus `source_file`/`source_pointer` on includes |
| MI-02 | Atomic slide patching | Done | `deck patch --slide N --set FILE` and RFC 6902 `--patch FILE`; validates contract/assets before temp-file rename |
| MI-03 | Selective single-slide & reveal builds | Done | `deck build --slide` / `--reveal`; partial builds bypass the full-deck cache |
| MI-04 | Scoped schema & budget introspection | Done | `deck schema` (`--list`, `--layout NAME`, `--pane NAME`) and `deck budgets [--layout NAME]`; compact scoped lookups for agents |
| MI-05 | Element-tree & bounding-box inspector | Done | `deck inspect --json`; layout contract reads presented rects |
| MI-06 | Stdin/stdout streaming & dry-run builds | Done | `-` input on check/list/text/inspect; `deck build --dry-run` |
| MI-07 | Parallel batch build & workspace check | Done | `deck build --batch DIR --jobs N`; multi-deck CLI test |
| MI-08 | Stdio MCP server | Done | `deck mcp` exposing five agent tools |

### Verification & Determinism (VD)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| VD-01 | Embedded fonts & host fallback ban | Done | Bundled `Inter` (Regular/Medium/SemiBold), `IBM Plex Mono`, Arabic/Hebrew-subset `DejaVuSans.ttf` in `assets/`, plus `lucide-icons` and STIX Two Math; host fonts disabled |
| VD-02 | Exhaustive reveal-state audit | Done | Layout contract renders and verifies every reveal step of every slide |
| VD-03 | Deterministic PNGs & pixel-hash goldens | Done | BLAKE3 per PNG, `--goldens`, upgrade harness baseline |
| VD-04 | Cross-backend & cross-OS verification | Adapted | `scripts/dev/cross-gpu.ps1` compares Intel UHD vs. WARP (`deck compare --max-delta 4`); `scripts/linux-headless.sh` verifies fontless Linux Docker (Xvfb + Lavapipe) matches Windows vector PDF goldens |
| VD-05 | Pairwise text-overlap detector | Done | Flags text boxes overlapping by >4 pt² and >20% of the smaller box; zero findings across all decks |
| VD-06 | WCAG AA contrast & legibility gate | Done | Tests every foreground against every background across all four themes and custom brand kits |
| VD-07 | External asset sandbox & pre-flight | Done | Relative asset paths canonicalized inside deck root; 16 MiB / 8192 px image caps; header validation |
| VD-08 | Pinned-Rune upgrade harness | Done | `scripts/dev/upgrade-rune.ps1 -Check` verifies rev `9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776` and goldens |

### Presentation Runtime (PR)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| PR-01 | Hot reload | Done | `deck watch` (mtime polling, restart on change, missing-file test) |
| PR-02 | Headless scripted playback | Done | `deck app --script scripts/playback/...` integration coverage |
| PR-03 | Pure navigation state machine | Done | Next/prev/home/end, paginated overview (`O`, 18/page), `G` jump, blackout, fullscreen; bin tests |
| PR-04 | Multi-resolution & aspect fit | Done | Fit zoom + `deck build --size WxH` recorded in manifest |
| PR-05 | Reveal-state PNG export | Done | `deck build --reveals` emits every reveal step |
| PR-06 | Render telemetry | Done | `deck build --timings` records per-slide milliseconds in manifest |

### Distribution & Integration (DI)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| DI-01 | Deterministic PDF (raster & vector) | Done | `deck build --pdf` and `--pdf --pdf-mode vector` (`krilla` + `parley`); deterministic bytes, selectable `/ToUnicode` text; Mermaid slots are the only raster fallback |
| DI-02 | Static HTML viewer | Done | `--html` index and `--html --single-file` self-contained interactive bundle (overview, notes, audio) |
| DI-03 | Timeline & TTS handoff | Done | `timeline.json` plus `--narrate --tts-cmd` (WAVs, `narration.vtt`, concat lists, `mux.sh`) |
| DI-04 | Release archives & checksums | Done | `deck release` + `SHA256SUMS`; verified by `scripts/install.sh` / `scripts/install.ps1` |
| DI-05 | Portable deck archive | Done | `deck bundle` store-only ZIP with fixed 1980-01-01 timestamps, assets, brand fonts, and include fragments |
| DI-06 | Contact sheet | Done | `deck build --grid` (480x270 thumbnails) |

### Data & Versioning (DV)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| DV-01 | Stable semantic slide IDs | Done | Explicit `id` or positional fallback; duplicate/format validation |
| DV-02 | Schema version & migration | Done | `"schema_version": "1.0"`, legacy `"version": 1` migration via `deck migrate`/`deck fmt`, frozen v1.0 fixtures in `tests/fixtures/v1.0/` |
| DV-03 | Incremental content-addressed cache | Done | Slide JSON, theme/font bytes, data files, and assets hashed into cache key (~0.15 s cached rebuild) |
| DV-04 | Canonical formatter | Done | `deck fmt [--check]`; idempotence tested |
| DV-05 | Structural & visual diff gate | Done | `deck diff` over decks or manifests, `--out-diffs`, `--max-changed-slides`, `--fail-on-visual-change` |
| DV-06 | Build provenance | Done | Manifest records tool version, Rune rev, schema version, backend, renderer, size, scale, and deck/theme/asset/data BLAKE3 hashes |

### Five Early Gaps (X)

| ID | Capability | Status | Evidence |
| --- | --- | --- | --- |
| X-01 | Script-aware text width audit | Done | CJK/Hangul/full-width em estimates; CJK title overflow test |
| X-02 | Content & rhythm linter | Done | Word density, repeated bullets, cover/end placement, `deck check --rhythm --json` (`rhythm/consecutive_layout`, `rhythm/missing_closing`) |
| X-03 | Plain-text outline export | Done | `deck text --json` strips inline markup and icon glyphs |
| X-04 | Named deck templates | Done | `deck init --template` with `technical`, `exec`, `postmortem`, `architecture-rfc`, `qbr`, or `product-launch` |
| X-05 | Asset & data manifests | Done | Manifest `assets` entries with path, BLAKE3, bytes, and dimensions, plus `data_files` entries with path, BLAKE3, and bytes |

---

## 2. Post-Catalogue Capabilities

### Layouts & Composition (30 Total)

- **Executive & editorial:** `quote` (accent bar + em-dash attribution), `agenda` (2–7 numbered chapters with active highlight), `timeline` (3–6 `done`/`active`/`planned` milestones), `kpi_grid` (2–4 metric cards with Lucide icons, delta pills, mini-sparklines), `cards` (2–6 icon/badge pillars with optional `featured` highlight), and `matrix_2x2` (normalized coordinates with deterministic label nudging).
- **Composable grids:** `split` (2 panes at configurable ratio) and `bento` (1–8 panes on a 6–12 × 3–8 integer grid with per-pane span floors: `code`/`table`/`mermaid` >=5x3, `line` >=4x3, others >=3x2). Both share one `PaneContext` and 10-pane allowlist including tinted `callout` panes (`src/render/panes.rs`, `src/render/bento.rs`).
- **Diagrams & Mermaid:** Native `diagram` layout (1–8 typed nodes, up to 12 edges, longest-path layering or explicit `col`/`row`, above-shaft edge labels) plus native `mermaid` rendering via `rune-mermaid` (17 diagram families, fit-scaled `Shape` geometry).

### Charts & Data Binding

- **Expanded charts (`src/charts.rs`):** `donut` (2–6 slices, center KPI), `stacked` (bar totals with top headroom), `area`, `heatmap` (contrast-aware ink, 6% floor), and `waterfall` (totals, signed deltas, connectors), alongside `bars`, `line`, `scatter`, and `stat.trend` sparklines.
- **Live data & assertions (`src/model/data_bind.rs`):** Bind `table`, `bars`, `line`, and `stat` to sandboxed CSV/JSON files (8 MiB cap) with `filter`, `sort`, `limit`, `columns`/`format`, `fresh_within_secs`, and Rhai `assert` expressions (`data/assertion_failed`, `data/stale`).

### Rich Inline Text, Math & RTL

- **Unified `RichRun` IR (`src/rich.rs`):** Drives Rune spans, width budgets, and vector PDF for bold, italic, code, links, `[badge:LABEL|tone]`, `[icon:name|tone]` (Lucide, `content/unknown_icon`), and inline `$math$` across cover lines, titles, and body copy.
- **Math (`src/math.rs`, `src/math_inline.rs`):** Block `math` slides render TeX via `latex-rust` + `roxmltree` (4000-byte cap, size-estimate audit); inline `$...$` converts to Unicode math in STIX Two Math (`content/invalid_math`, `\$` and backticks stay literal).
- **RTL & BiDi (`examples/rtl-deck.json`):** `style.dir: auto|ltr|rtl` mirrors artboards, rows, and Parley base direction; bundled Arabic/Hebrew subset `DejaVuSans.ttf` covers native + PDF `/ToUnicode`; UAX #9 isolates keep mixed Latin phrases, `-v` flags, code, and math ordered while `deck inspect` and `/ToUnicode` strip invisible control chars.

### Themes, Brand Kits, Motion & Reuse

- **Style cascade (`src/model/style.rs`):** Deck- and slide-level `theme`, WCAG-gated `accent`, `chrome` (`full|minimal|none`), `background` (`dots|grid|tint`), `transition` (`slide|fade|push|none`), `reveal_style` (`instant|fade_up`), and `dir`. Transitions run in playback/video captures while static exports stay settled.
- **Brand kits (`src/theme_file.rs`):** `brand-kit.json` (`schema_version: "1.0"`, `extends`, WCAG-gated token overrides, sandboxed logo, `footer_label`, and `fonts: {display, body, mono}` up to 4 MiB/face). Font bytes hash into `theme_blake3` and incremental caches; variable fonts instantiate exact weights in vector PDF (inverting `avar`), and missing used Latin punctuation (`· — … → ↑ ↓`) fails with `content/missing_glyph`.
- **Variables, includes & variants (`src/model/expand.rs`):** Deck `vars` (`{{name}}`), sandboxed `{"include": "..."}` fragments with `source_file`/`source_pointer` diagnostics and `deck bundle` packing, plus slide `tags` and `variants.<tag>` overlays (`--include-tags`/`--exclude-tags`).

### Media, Markdown Import & Packaging

- **Images & media (`src/asset.rs`, `src/captions.rs`):** PNG/JPEG/WebP/GIF decoding via `image` (including palette+tRNS and 16-bit fixtures); `media` slides mount Rune video/audio players on active slides only, fall back to neutral `POSTER`/`AUDIO` badges headlessly (and a visible diagnostics strip on live decoder failure), draw 96-bin waveforms via Rune's `AudioClip`, and embed WebVTT captions (`vtt`).
- **Code & Markdown (`src/code.rs`, `src/diff.rs`, `src/import.rs`):** 80 syntax lexers via `rune-highlights` (16 bundled names), unified diffs via `unidiff` with dual line-number gutters, and deterministic `deck import` via `pulldown-cmark` + `gray_matter` (frontmatter, tables, code, Mermaid, math, speaker notes).
- **Single binary & exports (`src/cli/build/`):** One `deck` executable combines CLI, native viewer (`deck app`), and CI gate (preserving `rune-deck` / `deck-check` argv0 aliases). Split/bento panes share `PaneContext`, vector PDFs capture each slide into one `DisplayList` and use `libm` trig/pow for bit-identical Windows/Linux hashes, and multi-theme matrix builds (`--themes`) emit per-theme folders plus one shared index manifest.

### Demo Captures (GitHub Releases v1.0.0)

- **Flagship showcase:** [everything-demo.mp4](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) (191.75s, 1080p60) — all 30 layouts, 4 themes, brand fonts, RTL, media, and navigation; recorded by `scripts/record-everything.sh`.
- **Chaptered tour:** [demo.mp4](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/demo.mp4) (111.1s, 1080p60) — chapter cards, `demo-deck`, `brand-deck`, dark `exec-deck`, `media-deck`, light `split-deck`, and `customize-deck`; recorded by `scripts/record-demo.sh` with configs in `scripts/playback/`.
- **Media standalone:** [media-demo.mp4](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/media-demo.mp4) (18s, 1080p60) — poster, waveform, and WebVTT captions (`scripts/playback/media-demo.json`).

---

## 3. Verification Snapshot

Verification is run locally via scripts rather than GitHub Actions:

```text
cargo test                     157 unit + 7 bin + 31 cli + 20 features + 25 layout + 4 proptest = 244 passed
deck check                     all example decks, templates, 14 built-in slides, and golden-deck: 0 violations
cargo fmt --check              clean
deck bundle / deck release     deterministic store-only ZIPs (assets + includes + brand fonts); SHA256SUMS passes
scripts/dev/cross-gpu.ps1      9/9 slides within max channel delta 4 (Intel UHD vs. WARP)
scripts/dev/upgrade-rune.ps1   pin (9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776) and goldens self-check passed
scripts/linux-headless.sh      fontless Linux Docker (Xvfb + Lavapipe): checks, snapshot, and Windows-matching PDF goldens
scripts/cold-start-verify.sh   verified outer+inner SHA256SUMS, tampered archive rejected, architecture-rfc strict + PDF ok
scripts/agent-smoke.sh         fresh-agent 6-slide deck from SKILL.md + release binary: strict+rhythm 0 findings, PDF ok
RTL (Arabic + Hebrew)          auto/rtl/ltr direction, mirrored native+PDF layout, phrase/inline isolates, PDF golden
tests/fixtures/v1.0/           frozen schema, budgets, version, exit-code, and missing-glyph contract gates pass
```
