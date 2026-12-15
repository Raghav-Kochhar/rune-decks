# Catalogue audit

The original run produced 43 improvements across six layers, plus five gaps the first pass missed
(48 items). This page records what shipped and how it is verified. "Done" means the code path,
tests and at least one command-level check exist; "adapted" means the item's intent is covered in
a different way because the platform does not expose the proposed mechanism.

## Content model (CM)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| CM-01 | Images: figure, side slot, contain/cover, caption, alt | Done | `image` layout, `side`, `fit`, required `alt`, note; `docs/side-image.png`; asset/path tests |
| CM-02 | Native vector charts: bar, line, scatter, sparkline | Done | `bars`, `line`, `scatter`, `stat.trend`; `docs/bars.png`, `examples/assets/line.png`, `docs/scatter.png`, `docs/sparkline.png` |
| CM-03 | Theme tokens + presets: dark, light, paper, high contrast | Done | Four presets in `src/theme.rs`; WCAG test over all four; `docs/light.png`, `docs/high-contrast.png` |
| CM-04 | Non-rendered speaker notes + pacing budgets | Done | `notes` in manifest/timeline; `words`/`seconds` per slide and deck total; `deck list` pacing |
| CM-05 | Code emphasis, filenames, diff mode | Done | `filename`, `highlight`, `diff`; `docs/code-filename.png`; validation tests |
| CM-06 | Section dividers + heterogeneous split layouts | Done | `section` layout and `image.side` split; both in `examples/paper-deck.json` |
| CM-07 | Constrained inline rich text: bold, code, link, math | Done | `rich.rs` + `math_inline.rs`: shared `RichRun` IR for bold, code, italic, links, badges, icons and `$math$`; width checks strip markup; vector PDF mirrors spans and embeds STIX Two Math |
| CM-08 | Citations, footnotes, persistent deck chrome | Done | Deck `sources` plus slide `footnotes`; `[^n]` becomes a superscript, numbered entries render in the footer; marker/reference validation |
| CM-09 | Configurable slide cap + soft pacing warnings | Done | optional `max_slides` author cap (any positive value); density/pacing warnings; strict mode fails them |

## Machine interface (MI)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| MI-01 | Structured diagnostics: pointers, paths, fix hints | Done | Violations carry `slide`, `pointer`, `hint`, `message`; shown in the diagnostic demo |
| MI-02 | Atomic slide patching | Done | `deck patch --slide N --set FILE`; validates contract and assets; temp-file rename; tests |
| MI-03 | Selective build `--slide`, `--reveal` | Done | `deck build --slide/--reveal`; cache bypass for partial builds |
| MI-04 | Schema and budget introspection | Done | `deck schema [--list|--layout NAME|--pane NAME]`, `deck budgets [--layout NAME]`; compact scoped lookups for agents |
| MI-05 | Element tree and boxes | Done | `deck inspect`; contract tests read `presented` rects |
| MI-06 | Stdin/stdout streaming and check-only dry run | Done | `-` for check/list/text/inspect; `deck build --dry-run` |
| MI-07 | Parallel batch build and workspace verification | Done | `deck build --batch DIR --jobs N`; two-deck CLI test |
| MI-08 | Stdio MCP server | Done | `deck mcp`, five tools |

## Verification and determinism (VD)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| VD-01 | Font determinism and fallback ban | Done | Inter Regular/Medium/SemiBold and IBM Plex Mono embedded via local `assets/`; DejaVu Sans subset to Arabic/Hebrew ranges; same fonts on every machine |
| VD-02 | Exhaustive reveal-state layout verification | Done | Contract renders every state of every slide |
| VD-03 | Deterministic PNG + pixel-hash goldens | Done | BLAKE3 per PNG, `--goldens`, upgrade harness baseline |
| VD-04 | Cross-backend verification | Adapted | Rune exposes only wgpu/D3D12 here; `scripts/dev/cross-gpu.ps1` compares Intel UHD against the WARP software rasterizer with `deck compare` |
| VD-05 | Pairwise text overlap detector | Done | Contract flags text boxes sharing more than 4 pt^2 and 20% of the smaller box; zero findings on all decks |
| VD-06 | Contrast and legibility contract | Done | WCAG AA test for every foreground on every background in all four themes |
| VD-07 | External asset sandbox and pre-flight | Done | Relative PNGs, canonicalized inside the deck dir, 16 MiB/8192 px caps, header check |
| VD-08 | Pinned-Rune upgrade harness | Done | `scripts/dev/upgrade-rune.ps1 -Check`; self-check passed |

## Presentation runtime (PR)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| PR-01 | Atomic hot reload | Done | `deck watch`; mtime polling, pid restart, missing-file test |
| PR-02 | Headless scripted input | Done | Rune `--script` scenes, existing integration coverage |
| PR-03 | Pure navigation state machine | Done | Next/prev/home/end, overview, `G` goto, blackout, fullscreen; bin tests |
| PR-04 | Multi-resolution/aspect targets | Done | Fit zoom plus `deck build --size WxH`; size recorded in manifest |
| PR-05 | Reveal-state PNG export | Done | `--reveals` emits every state |
| PR-06 | Cold-start and render telemetry | Done | `--timings` adds per-slide ms to the manifest |

## Distribution (DI)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| DI-01 | Deterministic PDF | Done | `deck build --pdf`; 9 pages at 960x540, stable object order |
| DI-02 | Static HTML viewer | Done | `--html` writes a self-contained index |
| DI-03 | Timeline/TTS handoff | Done | `timeline.json` with copy, notes, sources and PNG paths |
| DI-04 | Release binaries + checksums | Done | `deck release`, `SHA256SUMS`; `sha256sum -c` passes |
| DI-05 | Portable archive with assets | Done | `deck bundle`; store-only ZIP, fixed timestamps, assets kept at source paths |
| DI-06 | Contact sheet | Done | `deck build --grid`; 480x270 thumbnails |

## Data and versioning (DV)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| DV-01 | Stable semantic slide IDs | Done | Explicit `id` or positional fallback; duplicate/format checks |
| DV-02 | Schema version + migrate | Done | `version`, `deck migrate`, schema-denied unknowns |
| DV-03 | Content-addressed incremental cache | Done | Asset bytes included in the slide hash; cached rebuild ~0.15 s |
| DV-04 | Canonical formatter | Done | `deck fmt [--check]`; idempotence test |
| DV-05 | Structural and visual diff | Done | `deck diff` over manifests with per-slide hashes |
| DV-06 | Build provenance | Done | Tool, Rune rev, schema, backend, size, scale, deck hash, asset hashes |

## Five gaps the first pass missed (X)

| ID | Item | Status | Evidence |
| --- | --- | --- | --- |
| X-01 | Non-Latin text audit | Done | Script-aware width estimate; CJK title test |
| X-02 | Content linter | Done | Density, repeated bullets, cover/end placement, title length, citations, fallback |
| X-03 | `deck text` outline | Done | Plain-text export with markup stripped |
| X-04 | Named deck templates | Done | `deck init --template technical|exec|postmortem` |
| X-05 | Asset manifest | Done | Manifest `assets` array with path, BLAKE3, bytes and dimensions |

## Post-catalogue polish and features (Gemini review rounds)

Review rounds in the same Gemini conversation drove:

- Polish: shrink-wrapped media and optical centering, code density tiers, syntax-preserving diffs
  with gutter bars and language pills, chart insets/halos/baselines/endpoint labels, padded
  sparklines with area wash and end values, proportional shrink-wrapped tables with unit-aware
  numeric alignment and tnum, quieter chrome, soft shadows, centered KPI cards, quote display tier,
  timeline detail spacing, diagram edge labels above the shaft.
- Features: `quote`, `agenda`, `timeline`, `kpi_grid` executive layouts; declarative `diagram`
  layout; CSV/JSON data binding for tables, bars, line charts and stats.

## Media, math and format expansion

- Image assets decode PNG, JPEG, WebP and GIF (first frame) via the `image` crate, including
  palette+tRNS and 16-bit PNG fixtures, still sandboxed and capped.
- `deck import` compiles deterministic Markdown to typed slides (cover, bullets, tables, fenced
  code, quotes, notes, Mermaid fences, math fences); frontmatter and validation; fences of three
  or more backticks/tildes; second headings become note text; `examples/sample.md` and
  `examples/diagrams.md`.
- Native `math` layout renders a TeX subset (fractions, roots, scripts, Greek, operators,
  matrices) with deterministic parse errors, a 4000-byte input cap and a render-size estimate audit.
- Mermaid diagrams render natively through the pinned `rune-mermaid` workspace crate from raw
  `source` on `mermaid` slides; 17 diagram families are supported with automatic fit scaling and
  native `Shape` geometry. Markdown import keeps Mermaid fences raw and `deck check` validates them.
- Media layout: `media` slides play sandboxed video or audio with Rune's `media` feature
  (`Player::file`/`Player::audio`, `El::video`), a process Player registry, active-slide-only
  playback, poster fallback for headless exports and a visible diagnostics strip on live decoder
  failure; `waveform: true` draws a deterministic waveform decoded with `runedeck::AudioClip` and
  `captions` embeds a sandboxed WebVTT file parsed with the `vtt` crate.
  `examples/media-deck.json` includes `examples/assets/demo.mp4` (5s 1280x720 loop), `tone.wav`
  and `tone.vtt`; capture `media-demo.mp4` (release asset) is driven by `scripts/playback/media-demo.json`.
- Expanded charts: `donut`, `stacked`, `area`, `heatmap` and `waterfall` layouts in
  `src/charts.rs`, validated budgets in `deck.rs`, example `examples/charts-deck.json` and
  rendered docs frames.
- Expanded languages: nine more tokenizers (C, C++, Go, Java, Ruby, YAML, Markdown, HTML, CSS)
  for sixteen total; unified-diff parsing and dual line-number rendering in `src/diff.rs` +
  `src/render/text_slides.rs` and `src/diff.rs`; example `examples/diff-deck.json`.
- Brand kits: `src/theme_file.rs` validates `schema_version: "1.0"`, preset `extends`, palette
  token overrides, WCAG AA contrast on every text/background pair, sandboxed logo and optional
  `footer_label`; decks reference the kit by relative path in `"theme"`. Example
  `examples/brand-kit.json` + `examples/brand-deck.json`.
- True vector PDF: `deck build --pdf --pdf-mode vector` uses `krilla` + `parley` to emit real PDF
  paths for shapes/charts and embedded, selectable text (fonts carry ToUnicode maps); Mermaid
  slots are the only raster fallback. Deterministic bytes and manifest `pdf_mode`.
- Icons: KPI cards accept Lucide icon names from the `lucide-icons` TTF (`"icon": "shield-check"`),
  rendered at 20x20 through Rune's text stack; unknown names fail `deck check` with exit 1 and a
  nearest-name suggestion.
- Templates and rhythm: `deck init --template architecture-rfc|qbr|product-launch`; `deck check
  --rhythm --json` reports `rhythm/consecutive_layout` (3+ same body layout) and
  `rhythm/missing_closing` with JSON pointers.
- Multi-theme builds: `deck build --themes paper,dark,brand-kit.json --out DIR` writes one
  subfolder per theme plus a shared top-level `manifest.json` index; `DECK_THEME` overrides the
  app theme during capture.
- Split layout: `split` pairs two compact panes (`code`, `bullets`, `bars`, `line`, `table`,
  `mermaid`, `image`, `kpi_grid`, `stat`) with a `ratio` such as `45:55`, validated and rendered
  on the shared contract.
- Bento grid, style cascade and reusable source: `bento` places 1-8 typed panes on a 12x6 integer
  grid (6-12 columns, 3-8 rows, overlap/span checks, shared pane budgets) for asymmetric
  dashboards and keynotes; every deck/slide accepts `style` (`theme`, WCAG-checked `accent`,
  `chrome` full/minimal/none, `background` dots/grid/tint); deck `vars` interpolate `{{name}}`
  placeholders (including built-ins `title`, `theme`, `version`, `slide_count`) and
  `{"include": "shared/x.json"}` splices sandboxed slide fragments with cycle/traversal checks.
  Example: `examples/customize-deck.json` + `examples/shared/customize-end.json`.
- Executive layouts, callouts and inline badges: `cards` (2-6 icon/badge pillars with optional
  featured accent) and `matrix_2x2` (normalized x/y points, four quadrants, deterministic label
  nudging); `callout` pane in split/bento with tone, icon, title and body; inline
  `[badge:LABEL|tone]` tinted spans, `[icon:name|tone]` Lucide glyph spans and inline `$...$` math
  in all rich text including cover lines and slide titles (unknown icon names and malformed TeX
  are exit-1 content violations `content/unknown_icon` / `content/invalid_math` with nearest-name
  suggestions, exact JSON pointers and include `source_file` / `source_pointer`); inline math converts the
  `latex-rust` AST to Unicode scripts, fractions, roots and styled alphabets rendered in STIX Two
  Math, escaping `\$` and backticks. The vector PDF exporter consumes the same `RichRun` IR for
  bold/italic/code/link spans, math runs, badge backgrounds and Lucide faces. Text-only surfaces
  strip markup and icon glyphs via `rich::copy`, and title budgets strip markup via `rich::plain`.
  Layout count is 30. Example: `examples/inline-math-deck.json`.
  Bento cells enforce per-pane floors (code/table/mermaid >=5x3, line >=4x3, others >=3x2), and
  violations on included slides carry `source_file` + `source_pointer` alongside `/slides/N`
  (`""` single object, `/0` array, `/slides/0` wrapper). `deck bundle` packs include fragments.
- Custom brand font packs: brand kits accept `fonts: { display, body, mono }` pointing at
  sandboxed `.ttf`/`.otf` files (4 MiB cap, `ttf-parser` family extraction); faces register with
  Rune's font slots and Parley/Krilla PDF embedding, display roles flow through `Pal::display_font`,
  and font bytes hash into `theme_blake3` and incremental caches; vector PDF instantiates variable
  fonts at Parley's normalized weight coordinates (inverting `avar` when present) so
  regular/bold/badge runs embed distinct instances. Latin brand faces must cover Rune Deck
  typographic punctuation (`· — … → ↑ ↓`) used in slide copy; missing used glyphs report
  `content/missing_glyph` exit-1 violations instead of silently falling back to embedded fonts.
  Example `examples/brand-kit.json` uses Geist + Geist Mono.
- Declarative motion: style cascade `transition` (`slide|fade|push|none`) and `reveal_style`
  (`instant|fade_up`) animate native playback and scripted video captures; static exports remain
  settled. Scripted playback is deterministic and frame-identical across runs.
- Data assertions and freshness: slides with `data` accept `assert: [{expr, message}]` (Rhai
  expressions over typed `rows`) and `fresh_within_secs`; failures are exit-1 violations with
  `rule_id` `data/assertion_failed` / `data/stale` and exact JSON pointers.
- Audience variants: slides accept `tags` and `variants.<tag>` overlays; `--include-tags` and
  `--exclude-tags` on check/list/text/inspect/build compile audience-specific decks and remap
  slide-specific sources.
- Visual regression: `deck diff` compares deck files or manifests, writes highlighted diff PNGs
  with `--out-diffs`, reports per-slide pixel stats and gates on `--max-changed-slides` or
  `--fail-on-visual-change`.
- Narration and single-file HTML: `deck build --narrate --tts-cmd "..."` emits per-slide WAVs,
  deterministic `timeline.json`, `narration.vtt`, concat lists and `mux.sh`;
  `--html --single-file` embeds base64 PNGs (and narration audio) in one interactive HTML file
  with arrow navigation, an overview grid and notes.
- Refactoring: `deck.rs` split into `src/model/{schema,data_bind,validate,patch,style}.rs`;
  rendering lives under `src/render/{chrome,text_slides,data,media,panes,geometry}.rs`; CLI moved to
  `src/cli/{mod,check,build,import,mcp,watch}.rs` and parsed with `clap`; schema generated with
  `schemars`; `csv`, `rhai`, `json-patch`, `strsim`, `base64`, `shlex`, `winsplit`, `walkdir`,
  `hex`, `unidiff`, `gray_matter`/`pulldown-cmark`, `slug`, `html-escape`, `path-clean`, `zip`,
  `sha2`, `blake3` and `proptest` replace handwritten parsers/helpers, with property tests in
  `tests/proptest.rs`.
- Schema v1.0 lock and installers: deck JSON canonicalizes to `"schema_version": "1.0"` (legacy
  `"version": 1` loads and migrates; unknown/newer versions fail with a hint). RTL copy is
  handled by the style cascade `dir: auto|ltr|rtl` (mirrored rows/start alignment and base
  direction in Rune + Parley PDF), with bundled DejaVu Sans fallback covering Arabic/Hebrew
  (`/ToUnicode` maps selectable, example `examples/rtl-deck.json` and cross-platform PDF golden).
  Mixed-direction rich copy applies UAX #9 isolates to inline math/code/icons/badges/links and to
  whole directional phrases, so multi-word Latin/`DejaVu Sans`, `-v`, math and Arabic/Hebrew
  phrases keep order; `deck inspect` and PDF `/ToUnicode` strip invisible isolate controls while
  the native layout keeps them for shaping.
  Release manifests
  record `"schema": "1.0"` and v1.0.0 archives, and `deck release` writes the archive SHA-256 into
  `SHA256SUMS`. `scripts/install.sh` / `scripts/install.ps1` verify both the archive checksum and
  every extracted file against the inner `SHA256SUMS`; `scripts/cold-start-verify.sh` proves the
  clean-directory flow: verified install, tampered archive rejection, `deck init --template
  architecture-rfc`, `deck check --strict`, vector PDF build. `scripts/agent-smoke.sh` installs a
  release archive and verifies `benchmarks/agent-smoke-deck.json`, a six-slide deck authored by a
  fresh agent from `SKILL.md` plus the single release binary, through `deck check --strict
  --rhythm --json` and a vector PDF build.
- Single executable: `deck` now combines the agent CLI, native presenter/renderer and CI gate in
  one binary (one `[[bin]]` in `Cargo.toml`). `deck app [FLAGS]` / `deck present [FLAGS]` launches
  the presenter or Rune headless tooling, `deck build` re-executes itself as the renderer instead
  of seeking a sibling binary, and invoking the binary as `rune-deck` or `deck-check` preserves
  the legacy argv0 entry points. Release archives and installers ship only `deck`/`deck.exe`.
  Hand-written utilities and parsers were replaced by established crates: `shlex` + `winsplit`
  for command lines, `walkdir` for directory walks, `hex` for hashes and colour validation, `image`
  for image decoding and contact-sheet composition, `unidiff` for unified-diff parsing,
  `gray_matter` for Markdown frontmatter, `pulldown-cmark` events +
  `pulldown-cmark-to-cmark` for fence-aware splitting, headings, lists and tables, `csv` for CSV
  data and Markdown table cell counts, `textwrap` for import line wrapping, `regex` for note
  comments, `slug` for IDs and theme folders, `html-escape` for HTML output, `path-clean` for
  sandbox path validation, `hhmmss_rs` + `vtt` for caption timestamps/rendering, and `png` for PNG
  headers (alongside `clap`, `schemars`, `rhai`, `json-patch`, `strsim`, `base64`, `zip`, `sha2`,
  `blake3`, `ttf-parser`, `krilla`, `parley`, `latex-rust`, `rune-highlights`, `rune-mermaid`,
  `roxmltree`).
  Brand font coverage errors remain `content/missing_glyph` exit-1 violations; frozen v1.0
  fixtures (`tests/fixtures/v1.0/deck.schema.json`, `budgets.json`, `version.txt`) lock the
  generated JSON Schema, budgets JSON, `deck --version` and 0/1/2 exit-code contract in tests.
- Unified pane and display capture: split/bento panes render through `PaneContext` +
  `pane_slide_stack` (single owner for pane keys, inner boxes, palette/syntax and line/chart
  pane construction), and PDF capture uses one `DisplayList` struct per slide for shapes,
  images and rich paints. Unit tests cover both; LTR vector-PDF goldens stay byte-identical and
  the RTL golden was refreshed for the bidi isolation changes.
- Agent onboarding: `SKILL.md` (clarifies the single `deck` executable and `deck app`, per-layout
  `note` support, rhythm rules and budget reporting), `benchmarks/golden-rfc.md` +
  `golden-deck.json`, the fresh-agent `benchmarks/agent-smoke-deck.json` + `scripts/agent-smoke.sh`
  smoke gate, and `scripts/install.sh` / `scripts/install.ps1` prebuilt release installers.
- Linux headless verification: `scripts/linux-headless.sh` runs strict/rhythm checks,
  deterministic vector PDFs against checked-in BLAKE3 goldens (`scripts/vector-pdf-goldens.txt`),
  a native headless snapshot, Unicode inline math copy and exit-1 inline-markup violations;
  `scripts/cold-start-verify.sh` and `scripts/agent-smoke.sh` verify the release archive install,
  tampered-archive rejection and fresh-agent smoke deck locally. Cross-platform determinism uses
  registered app fonts with system fonts disabled, explicit deck font families in every runtime,
  and `libm` trig/power for chart/background geometry; a fontless Linux Docker run (Xvfb +
  Lavapipe) matches Windows vector PDF BLAKE3 hashes for customize, inline-math, brand and RTL
  decks and produces identical `deck inspect` rects.
- Flagship showcase video: [everything-demo.mp4](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4), 191.75s at
  1920x1080 60fps, recorded by `scripts/record-everything.sh` from `examples/everything-deck.json`
  and the example decks; covers all 30 layouts, four themes, charts, diagrams, math, code, data,
  bento/cards/matrix/split, media, brand fonts, RTL, inline math, overview, go-to and blackout.
- Demo video: [demo.mp4](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/demo.mp4), 111.1s at 1920x1080 60fps, concatenates dark,
  high-contrast, light and paper chapter cards, the 18-slide `examples/demo-deck.json` tour
  (script `scripts/playback/demo.json`), the 5-slide brand deck (`scripts/playback/demo-brand.json`), a dark
  exec-deck mini-tour (`scripts/playback/demo-dark.json`), the 18s `examples/media-deck.json` capture, the
  12s light-theme `examples/split-deck.json` capture (`scripts/playback/demo-light.json`), and the 14s
  `examples/customize-deck.json` capture (`scripts/playback/demo-customize.json`) showing bento, cards,
  matrix_2x2, callout, inline badges, variables, includes and per-slide style overrides; reproduce
  with `scripts/record-demo.sh`.

## Verification snapshot

```
cargo test                157 unit + 7 bin + 31 cli + 20 features + 25 layout + 4 proptest = 244 passed
deck check                all example decks and templates: 0 violations; golden-deck strict + rhythm clean
deck check                14 built-in slides, 0 violations
cargo fmt --check         clean
deck bundle               deterministic archives, assets + include fragments + brand fonts included
deck release              SHA256SUMS verifies
scripts/dev/cross-gpu.ps1     9/9 slides within delta 4 (Intel UHD vs WARP)
scripts/dev/upgrade-rune.ps1  pin and goldens self-check passed
scripts/linux-headless.sh Linux headless checks + vector PDF goldens verified in fontless Docker
Linux (Docker, Xvfb+Lavapipe, no fonts)  release build passed checks, deterministic vector PDFs, goldens match Windows, snapshot ok
cold-start install       verified SHA256SUMS (outer + inner), tampered archive rejected, architecture-rfc strict check + vector PDF ok
fresh-agent smoke        SKILL.md + release binaries authored 6-slide deck: strict+rhythm 0 findings, vector PDF ok
v1.0 contract fixtures   schema/budgets/version snapshots + exit-code and missing-glyph/renderer tests pass
RTL (Arabic + Hebrew)    auto/rtl/ltr direction, mirrored native+PDF layout, phrase/inline isolates, embedded DejaVu fallback, clean copy, cross-platform PDF golden
```
