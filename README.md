# Rune Deck

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)

**Presentations authored by AI agents, verified before a human ever sees them.**

Rune Deck is a native presentation engine written in Rust on [Rune](https://github.com/anomalyco/rune). Instead of letting an agent guess pixel coordinates or fight brittle HTML exports, you give it a clean, typed JSON format. Rune Deck checks every slide for overflow, contrast, and fit—then renders crisp 1080p PNGs, selectable vector PDFs, single-file HTML, or a live native window from one binary.

[3-minute flagship demo](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) · [All 30 layouts](docs/catalogue.md) · [Sample vector PDF](docs/agent-deck.pdf) · [Agent skill (`SKILL.md`)](SKILL.md)

---

## See It in Action

https://github.com/user-attachments/assets/9be64a59-0763-4638-be12-d2f5a35dbf65

*111-second tour. Want everything? Watch the [3-minute flagship showcase](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) covering all 30 layouts and 4 themes.*

---

## Why It Exists

AI agents are great at structuring ideas and terrible at eyeballing slide layouts. Rune Deck closes that gap by treating a presentation like compiled code:

- **One renderer, zero drift.** What you see in the native viewer is the exact same layout exported to 1080p PNGs, video, and selectable vector PDFs—no browser engine, no system font surprises.
- **No broken slides.** `deck check` catches clipped titles, overflowing code blocks, bad contrast, and stale data before a human ever opens the deck, returning exact JSON paths and fix hints.
- **Built for agent workflows.** Agents can scaffold from templates, patch a single slide atomically, diff visual changes, or talk directly over MCP using predictable exit codes (`0` clean, `1` layout/content issue, `2` invalid input).

---

## Layout Gallery

| | | |
| :---: | :---: | :---: |
| ![Code slide with filename and highlight](docs/code-filename.png)<br>**Code & line highlights** | ![Data-bound donut chart](docs/donut.png)<br>**Native vector charts** | ![Native Mermaid diagram](docs/mermaid.png)<br>**Mermaid diagrams** |
| ![Unified diff](docs/unified-diff.png)<br>**Unified diffs** | ![Rich inline text](docs/rich.png)<br>**Rich inline text & icons** | ![LaTeX math](docs/math.png)<br>**LaTeX math** |
| ![Interactive overview grid](docs/overview.png)<br>**Overview grid** | ![Light theme](docs/light.png)<br>**Themes & grids** | ![Brand kit](docs/brand.png)<br>**Custom brand kits** |

---

## What Agents Can Build

- **30 typed layouts:** Covers, agendas, timelines, KPI grids, 2x2 matrices, feature cards, split panes, 12x6 bento dashboards, quotes, and tables—see all 30 in the [visual catalogue](docs/catalogue.md).
- **Code, diagrams & math:** Syntax highlighting for 80 languages, unified diffs, step-by-step reveals, native Mermaid and flow diagrams, and display or inline `$math$`.
- **Live data & charts:** Native bar, line, scatter, donut, stacked, area, heatmap, and waterfall charts—bound directly to local CSV or JSON files with optional data assertions.
- **Themes, brand kits & RTL:** 4 WCAG AA themes (`dark`, `paper`, `light`, `high-contrast`), per-slide style overrides, custom font/logo brand kits, reusable variables/includes, and automatic Arabic/Hebrew RTL support.
- **Flexible exports:** 1080p PNGs, byte-identical vector PDFs, self-contained interactive HTML, audio/WebVTT narration pipelines, and portable ZIP bundles.

[![All slides contact sheet](docs/contact-sheet.png)](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4)

---

## Quickstart

### 1. Install the `deck` binary

Download a prebuilt archive from [Releases](https://github.com/Raghav-Kochhar/rune-decks/releases), or run the checksum-verified installer from this repo:

```sh
# Linux (x86_64)
sh scripts/install.sh

# Windows (PowerShell)
powershell -ExecutionPolicy Bypass -File scripts/install.ps1
```

### 2. Scaffold, check, and build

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

Rune is pinned as a git dependency at `9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776`; no sibling checkout is required.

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
deck schema --list                               # compact layout/pane field index
deck schema --layout code                        # scoped JSON Schema for one layout
deck inspect deck.json --json                    # element tree and bounding boxes
deck list deck.json --json                       # slide IDs, titles, reveal states

# Export & package
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --themes paper,dark,examples/brand-kit.json
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck bundle deck.json --out dist/bundle.zip

# Edit, import & integrate
deck import notes.md --out deck.json --check     # Markdown -> typed deck
deck patch deck.json --slide 3 --set slide.json  # atomic single-slide update
deck diff base.json head.json --max-changed-slides 1 --json
deck mcp                                         # stdio MCP server
```

**Viewer shortcuts (`deck app`):** `Space`/`Right` advance, `Left` back, `O` overview grid, `G` + number to jump, `B` blackout, `F` fullscreen.

---

## Verified by Design

- **244 automated tests (`cargo test`)** covering layout containment, overflow budgets, contrast, CLI contracts, and fuzzing.
- **Identical PDFs across OSes:** `scripts/linux-headless.sh` verifies byte-identical vector PDF hashes between Windows and fontless headless Linux.
- **Fresh-agent smoke tested:** `scripts/agent-smoke.sh` verifies a 6-slide deck authored from scratch by an agent given only [SKILL.md](SKILL.md) and the release binary (`benchmarks/agent-smoke-deck.json`), alongside checksum-verified install tests (`scripts/cold-start-verify.sh`) and GPU/software raster comparisons (`scripts/dev/cross-gpu.ps1`).

---

## Explore More

- **Demos:** [3-minute flagship](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/everything-demo.mp4) · [111s tour](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/demo.mp4) · [74s interactive walkthrough](https://github.com/Raghav-Kochhar/rune-decks/releases/download/v1.0.0/showcase-demo.mp4) · [Cover preview](docs/01-cover.png)
- **For Agents:** [SKILL.md](SKILL.md) · [JSON Schema](deck.schema.json) · [Golden RFC Benchmark](benchmarks/README.md)
- **Examples:** [All 30 layouts catalogue](docs/catalogue.md) · [Example decks](examples/)

*What Rune Deck is not: no WYSIWYG editor, no drag-and-drop coordinates, no multiplayer sync, and no embedded browser.*

## License

MIT — see [LICENSE](LICENSE). Bundled DejaVu Sans (Arabic/Hebrew fallback) is licensed under the Bitstream Vera license ([assets/DejaVu-LICENSE.txt](assets/DejaVu-LICENSE.txt)).
