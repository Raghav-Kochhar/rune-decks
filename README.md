# Rune Deck

[![Linux headless CI](https://github.com/Raghav-Kochhar/rune-decks/actions/workflows/linux-headless.yml/badge.svg)](https://github.com/Raghav-Kochhar/rune-decks/actions/workflows/linux-headless.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)

**An agents-only presentation engine in Rust.** Write declarative JSON (or Markdown), validate every slide against a strict zero-overflow layout contract, and export deterministic 1080p PNGs, selectable vector PDFs, single-file HTML, or native GPU playback—all from one self-contained `deck` binary built on [Rune](https://github.com/anomalyco/rune).

**Showcase:** [3-minute flagship demo](docs/everything-demo.mp4) · [30 layout screenshots](docs/catalogue.md) · [sample PDF](docs/agent-deck.pdf) · [agent skill (`SKILL.md`)](SKILL.md)

![Rune Deck cover](docs/01-cover.png)

## Demo

<video src="https://github.com/user-attachments/assets/9be64a59-0763-4638-be12-d2f5a35dbf65" controls></video>

_111-second tour (`docs/demo.mp4`). The [3-minute flagship showcase](docs/everything-demo.mp4) covers all 30 layouts and all four themes._

## Why Rune Deck

Most presentation tools have two renderers (screen and export) and no way to prove a slide fits before a human sees it. Rune Deck compiles one typed `deck.json` through one native pipeline with no web view and no freeform pixel coordinates:

1. **Deterministic exports.** Window playback, 1920x1080 PNGs, video captures, and vector PDFs come from the same binary, using embedded fonts (`Inter`, `IBM Plex Mono`, `Lucide`, `STIX Two Math`, `DejaVu Sans`) with system font fallback disabled.
2. **Enforced layout contract.** `deck check` audits content budgets, element containment, WCAG AA (4.5:1) contrast, glyph coverage, and Rune's own overflow walk (`Runtime::overflow_warnings`), returning structured JSON pointers and fix hints.
3. **Built for agent loops.** Atomic slide patching (`deck patch`), incremental BLAKE3-cached builds, visual diff gating (`deck diff`), a stdio MCP server (`deck mcp`), and stable exit codes (`0` clean, `1` content violation, `2` malformed input).

[![All slides contact sheet — click to watch the flagship demo](docs/contact-sheet.png)](docs/everything-demo.mp4)

_Click the contact sheet to watch the 3-minute flagship demo (`docs/everything-demo.mp4`)._

## Quickstart

### Option 1: Prebuilt release binary

Download a single-file archive from [Releases](https://github.com/Raghav-Kochhar/rune-decks/releases), or clone this repository and run the checksum-verified installer:

```sh
# Unix / macOS / Linux
sh scripts/install.sh

# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/install.ps1
```

Then scaffold, verify, and build a deck:

```sh
deck init deck.json --template architecture-rfc
deck check deck.json --strict --rhythm --json
deck build deck.json --out dist --pdf --pdf-mode vector --html --single-file
deck app                                         # open in the native viewer
```

### Option 2: Build from source

Rune Deck pins a sibling Rune checkout at `9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776`:

```sh
git clone https://github.com/Raghav-Kochhar/rune-decks
cd rune-decks
git clone --filter=blob:none https://github.com/anomalyco/rune ../rune-src
git -C ../rune-src checkout 9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776
powershell -File scripts/check-pin.ps1           # verifies exact pin
cargo run --bin deck -- app
```

### Minimal `deck.json`

```json
{
  "schema_version": "1.0",
  "title": "Agent Deck",
  "slides": [
    {"type": "cover", "kicker": "AGENT DECK", "title": ["A deck an", "agent wrote."], "lead": "Declarative JSON, verified headlessly.", "meta": "deck.json"},
    {"type": "code", "kicker": "FORMAT", "title": "Code with reveal steps", "lang": "rust", "label": "rust", "reveal": [1], "code": ["fn main() {", "}"], "note": ""},
    {"type": "end", "title": ["Edit JSON.", "Verify. Ship."], "lead": "Declarative JSON, verified headlessly.", "url": "deck.json"}
  ]
}
```

## Highlights

- **30 typed layouts:** `cover`, `section`, `statement`, `bullets`, `code` (80 languages via `rune-highlights`, unified diffs, line highlights, step reveals), `compare`, `table`, `stat` (with sparklines), `quote`, `agenda`, `timeline`, `kpi_grid`, `cards`, `matrix_2x2`, `flow`, `diagram`, `mermaid` (native `rune-mermaid`), `math` (`latex-rust`), `image` (sandboxed, `contain`/`cover`, side split), `media` (video/audio, 96-bin waveform, WebVTT captions), `bars`, `line`/`scatter`, `donut`, `stacked`, `area`, `heatmap`, `waterfall`, `split`, `bento` (12x6 typed grid with `callout` panes), and `end`.
- **Rich inline text & RTL:** `**bold**`, `_italic_`, `` `code` ``, `[links](https://example.com)`, `$inline math$` (STIX Two Math), `[badge:LABEL|tone]`, `[icon:name|tone]` (Lucide), and `[^1]` footer footnotes—with `dir: auto | ltr | rtl`, UAX #9 bidi isolation, and bundled DejaVu Sans for Arabic/Hebrew.
- **Data binding & assertions:** Bind `table`, `bars`, `line`, and `stat` slides to sandboxed CSV/JSON files (`filter`, `sort`, `limit`, `format`, `fresh_within_secs`) and gate builds with `rhai` assertions (`data/assertion_failed`, `data/stale`).
- **Themes, brand kits & composition:** 4 WCAG AA presets (`dark`, `paper`, `light`, `high-contrast`), per-deck/per-slide `style` cascade (`theme`, `accent`, `chrome`, `background`, `transition`, `reveal_style`, `dir`), external `brand-kit.json` (custom `.ttf`/`.otf` font packs, logo, footer label), `vars` (`{{name}}`), sandboxed `include` fragments, and audience `tags` / `variants`.
- **Portable outputs:** Incremental 1920x1080 PNGs + `manifest.json` (BLAKE3 hashes), byte-identical cross-platform selectable vector PDFs (`krilla` + `parley`), single-file interactive HTML (overview, notes, audio), `--narrate` TTS/VTT/FFmpeg pipeline, and reproducible store-only ZIP bundles (`deck bundle`).

![Brand kit cover](docs/brand.png)

## Layout gallery

| Code, diffs & highlights | Data-bound charts | Native Mermaid |
| :---: | :---: | :---: |
| ![Code slide with filename and highlight](docs/code-filename.png) | ![Data-bound donut chart](docs/donut.png) | ![Native Mermaid diagram](docs/mermaid.png) |
| **Code, diffs & highlights** | **Data-bound charts** | **Native Mermaid** |
| ![Unified diff](docs/unified-diff.png) | ![Rich inline text](docs/rich.png) | ![LaTeX math](docs/math.png) |
| **Unified diffs** | **Rich inline text** | **LaTeX math** |
| ![Interactive overview grid](docs/overview.png) | ![Light theme](docs/light.png) | ![Brand kit](docs/brand.png) |
| **Overview grid** | **Light theme** | **Brand kit** |

## Agent CLI

```sh
# Validate & inspect
deck check deck.json --json [--strict] [--rhythm] [--include-tags core,exec]
deck list  deck.json --json              # ids, titles, types, reveal states
deck text  deck.json --json              # plain copy and speaker notes
deck inspect deck.json --json            # element tree, rects, roles

# Build & export
deck build deck.json --out dist --json
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --html --single-file
deck build deck.json --out dist --themes paper,dark,examples/brand-kit.json
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck build --batch decks/ --out dist --jobs 4

# Author, diff & package
deck init deck.json --template architecture-rfc   # technical|exec|postmortem|architecture-rfc|qbr|product-launch
deck import notes.md --out deck.json --check      # Markdown (+ Mermaid/math/tables) -> deck.json
deck patch deck.json --slide 3 --set slide.json   # or --patch rfc6902.json (atomic, validated)
deck diff base.json head.json --max-changed-slides 1 --out-diffs diffs --json
deck fmt deck.json [--check]                      # canonical field order
deck schema                                        # generated JSON Schema
deck budgets --json                               # machine-readable layout limits
deck bundle deck.json --out dist/bundle.zip       # self-contained reproducible archive
deck mcp                                          # stdio MCP server
```

| Exit code | Meaning |
| --- | --- |
| `0` | Clean |
| `1` | Content, layout, contrast, data-assertion, or rhythm violation (JSON Pointer + fix hint) |
| `2` | Malformed JSON, missing file, invalid schema/brand kit, or unknown command |

**Native viewer keys (`deck app`):** `Right`/`Space`/`Enter` advance (steps then slides), `Left`/`Backspace` back, `O` overview grid (jumps enter fully revealed), `G` + number to jump, `B` blackout, `F` fullscreen.

## Verification & Determinism

- **240 automated tests (`cargo test`):** 157 unit, 7 binary/navigation, 30 CLI/contract, 20 end-to-end feature/PDF parity, 24 layout/containment/scaling, and 2 `proptest` fuzz suites.
- **Cross-platform vector PDF goldens:** `scripts/linux-headless.sh` runs in fontless Linux Docker (Xvfb + Lavapipe) and verifies byte-identical vector PDF BLAKE3 hashes against Windows D3D12 (`scripts/vector-pdf-goldens.txt`).
- **Fresh-agent & cold-start gates:** `scripts/cold-start-verify.sh` tests checksum-verified install and tampered-archive rejection; `scripts/agent-smoke.sh` verifies a 6-slide deck authored by a fresh agent given only [SKILL.md](SKILL.md) and the release binary (`benchmarks/agent-smoke-deck.json`).
- **Hardware & pin harnesses:** `scripts/cross-gpu.ps1` compares hardware GPU vs. WARP software rasterization (`deck compare --max-delta 4`); `scripts/upgrade-rune.ps1` diffs goldens across Rune pin bumps.

## Demos & Documentation

| Resource | What it covers |
| --- | --- |
| [docs/everything-demo.mp4](docs/everything-demo.mp4) | 3-minute flagship showcase of all 30 layouts, 4 themes, brand kits, RTL, and media (1080p60) |
| [docs/demo.mp4](docs/demo.mp4) | 111s chaptered tour: charts, Mermaid, brand kits, media, `split`, `bento`, `cards`, `matrix_2x2` |
| [docs/showcase-demo.mp4](docs/showcase-demo.mp4) | 74s interactive walkthrough: reveals, footnotes, overview grid, `G 12` jump, blackout |
| [docs/catalogue.md](docs/catalogue.md) | Visual catalogue of all 30 layouts and the 48-item contract audit |
| [SKILL.md](SKILL.md) | Token-efficient agent quick reference and authoring loop |
| [deck.schema.json](deck.schema.json) | `schemars`-generated JSON Schema (`schema_version: "1.0"`) |
| [benchmarks/README.md](benchmarks/README.md) | Golden RFC prompt and fresh-agent smoke benchmark |
| [examples/](examples/) | Working decks (`everything-deck.json`, `customize-deck.json`, `brand-deck.json`, `rtl-deck.json`, `sample.md`) |

## What This Is Not

No WYSIWYG editor, no freeform drag-and-drop coordinates, no multiplayer collaboration, and no embedded browser. Agents author structured data; humans watch the verified output.

## License

MIT — see [LICENSE](LICENSE). Bundled DejaVu Sans (Arabic/Hebrew fallback) is distributed under the Bitstream Vera license ([assets/DejaVu-LICENSE.txt](assets/DejaVu-LICENSE.txt)).
