# Rune Deck

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)

**Presentations written by AI agents, verified before a human ever sees them.**

Rune Deck is a native presentation engine built in Rust on [Rune](https://github.com/anomalyco/rune). Instead of letting an agent guess pixel coordinates or wrestle with brittle HTML exports, you give it a clean, typed JSON format. Rune Deck checks every slide for overflow, contrast, and fit—then produces crisp 1080p PNGs, selectable vector PDFs, single-file HTML, or live native playback from one self-contained `deck` binary.

[3-minute flagship demo](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) · [All 30 layouts](docs/catalogue.md) · [Sample vector PDF](docs/agent-deck.pdf) · [Agent skill (`SKILL.md`)](SKILL.md)

---

## See It in Action

https://github.com/user-attachments/assets/9be64a59-0763-4638-be12-d2f5a35dbf65

*111-second tour. For the full sweep—all 30 layouts and all four themes—watch the [3-minute flagship showcase](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4).*

---

## Why Rune Deck Exists

AI agents are great at structuring an argument and terrible at eyeballing slide geometry. Rune Deck bridges that gap by treating a presentation like compiled code:

- **One pipeline, zero drift.** The native window, 1080p PNGs, video captures, and selectable vector PDFs all come from the same binary and bundled fonts—no web view, no host font surprises.
- **No broken slides.** `deck check` catches clipped titles, overflowing code blocks, bad contrast, missing glyphs, and stale data before a human opens the deck, returning exact JSON pointers and fix hints.
- **Built for agent loops.** Agents can scaffold from templates, look up just the schema for one layout, patch a single slide atomically, gate visual regressions, or talk over MCP with predictable exit codes (`0` clean, `1` content/layout issue, `2` malformed input).

---

## Layout Gallery

| | | |
| :---: | :---: | :---: |
| ![Code slide with filename and highlight](docs/code-filename.png)<br>**Code & line highlights** | ![Data-bound donut chart](docs/donut.png)<br>**Native vector charts** | ![Native Mermaid diagram](docs/mermaid.png)<br>**Mermaid diagrams** |
| ![Unified diff](docs/unified-diff.png)<br>**Unified diffs** | ![Rich inline text](docs/rich.png)<br>**Rich inline text & icons** | ![LaTeX math](docs/math.png)<br>**LaTeX math** |
| ![Paginated overview grid](docs/overview.png)<br>**Overview grid** | ![Light theme](docs/light.png)<br>**Themes & bento grids** | ![Brand kit](docs/brand.png)<br>**Custom brand kits** |

---

## What Agents Can Build

- **30 typed layouts:** Covers, agendas, timelines, KPI grids, 2x2 matrices, feature cards, split panes, 12x6 bento dashboards, quotes, and tables—see the full [catalogue](docs/catalogue.md). Decks have no 18-slide ceiling (optional `max_slides`), and the overview grid paginates cleanly at 18 cards per page.
- **Code, diagrams & math:** Syntax highlighting across 80 languages, unified diffs, step-by-step reveals, native Mermaid and flow diagrams, plus display and inline `$math$`.
- **Live data & charts:** Native bar, line, scatter, donut, stacked, area, heatmap, and waterfall charts—bound directly to sandboxed CSV or JSON files with Rhai data assertions and freshness checks.
- **Themes, brand kits & RTL:** 4 WCAG AA presets (`dark`, `paper`, `light`, `high-contrast`), per-deck and per-slide style overrides, custom font/logo brand kits, reusable variables and includes, and Arabic/Hebrew RTL with bidi isolation.
- **Flexible exports:** Incremental 1080p PNGs with BLAKE3 manifests, cross-platform byte-identical vector PDFs, self-contained interactive HTML, audio/WebVTT narration pipelines, and reproducible ZIP bundles.

---

## Quickstart

### 1. Install the `deck` binary

Grab a prebuilt archive from [Releases](https://github.com/Raghav-Kochhar/rune-decks/releases), or run the checksum-verified installer from this repository:

```sh
# Linux (x86_64)
sh scripts/install.sh

# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/install.ps1
```

### 2. Scaffold, verify, and build

```sh
deck init deck.json --template architecture-rfc
deck check deck.json --strict --rhythm --json
deck build deck.json --out dist --pdf --pdf-mode vector --html --single-file
deck app                                         # launch native viewer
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

<details>
<summary>Build from source</summary>

Rune is pinned as a git dependency at `9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776`; no sibling Rune checkout is required.

```sh
git clone https://github.com/Raghav-Kochhar/rune-decks
cd rune-decks
cargo run --bin deck -- app
```

</details>

---

## The Agent CLI

```sh
# Validate & inspect
deck check deck.json --strict --rhythm --json
deck schema --list                               # compact layout and pane index
deck schema --layout code                        # scoped JSON Schema for one layout
deck budgets --layout code --json                # artboard, margins, and metadata for one layout
deck inspect deck.json --json                    # element tree and bounding boxes
deck list deck.json --json                       # slide IDs, titles, reveal states

# Export & package
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --themes paper,dark,examples/brand-kit.json
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck bundle deck.json --out dist/bundle.zip

# Author, diff & integrate
deck import notes.md --out deck.json --check     # Markdown -> typed deck
deck patch deck.json --slide 3 --set slide.json  # atomic single-slide update
deck diff base.json head.json --max-changed-slides 1 --json
deck mcp                                         # stdio MCP server
```

**Viewer keys (`deck app`):** `Space`/`Right` advance, `Left` back, `O` overview grid (paginated at 18 cards/page), `G` + number to jump, `B` blackout, `F` fullscreen.

---

## Verified Locally, End to End

There is no hosted CI workflow by design; every verification gate is a script you can run locally:

- **244 automated tests (`cargo test`):** 157 unit, 7 binary, 31 CLI, 20 feature, 25 layout, and 4 `proptest` property tests covering containment, budgets, contrast, RTL, and vector PDF parity.
- **Cross-platform vector PDF goldens:** `scripts/linux-headless.sh` runs in a fontless Linux environment (Docker, Xvfb + Lavapipe) and confirms byte-identical vector PDF BLAKE3 hashes against Windows (`scripts/vector-pdf-goldens.txt`).
- **Install, GPU & fresh-agent gates:** `scripts/cold-start-verify.sh` checks SHA-256 verification and rejects tampered archives, `scripts/agent-smoke.sh` verifies a 6-slide deck authored from scratch using only [SKILL.md](SKILL.md) and the release binary (`benchmarks/agent-smoke-deck.json`), and `scripts/dev/cross-gpu.ps1` compares hardware GPU vs. software raster output.

---

## Explore More

- **Demos (v1.0.0 release assets):** [3-minute flagship](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) · [111s tour](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/demo.mp4) · [74s interactive walkthrough](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/showcase-demo.mp4) · [Cover preview](docs/01-cover.png)
- **For Agents:** [SKILL.md](SKILL.md) · [JSON Schema](deck.schema.json) · [Agent Benchmarks](benchmarks/README.md)
- **Reference:** [Catalogue & Audit](docs/catalogue.md) · [Example Decks](examples/README.md) · [Bundled Fonts](assets/README.md)

*What Rune Deck is not: no WYSIWYG editor, no drag-and-drop coordinates, no multiplayer sync, and no embedded browser.*

## License

MIT — see [LICENSE](LICENSE). Bundled fonts carry their respective open licenses: Inter ([assets/Inter-LICENSE.txt](assets/Inter-LICENSE.txt)), IBM Plex Mono ([assets/IBMPlexMono-LICENSE.txt](assets/IBMPlexMono-LICENSE.txt)), and subset DejaVu Sans for Arabic/Hebrew ([assets/DejaVu-LICENSE.txt](assets/DejaVu-LICENSE.txt)).
