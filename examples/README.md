# Example Decks

Every JSON deck in this folder passes `deck check` and is packaged inside release archives. Run any example with `deck check examples/<name>.json` or preview it with `DECK_FILE=examples/<name>.json deck app`.

## Canonical Showcase Decks

| Deck | What it demonstrates |
| --- | --- |
| `agent-deck.json` | Ten-slide starter deck used by CLI tests and as a clean reference |
| `everything-deck.json` | Chapter-bridge deck for the 3-minute flagship showcase video |
| `demo-deck.json` | 18-slide tour covering charts, Mermaid, math, diffs, tables, and overview |
| `capabilities-deck.json` | 18-slide deeper layout tour (charts, diagrams, media, timeline, KPI, flow) |
| `customize-deck.json` | Variables, includes, `bento`, `cards`, `matrix_2x2`, and per-slide style overrides |
| `brand-deck.json` + `brand-kit.json` | External brand kit with Geist fonts, logo, footer label, and contrast gates |
| `rtl-deck.json` | Arabic and Hebrew RTL, forced direction, and mixed bidi isolation |
| `inline-math-deck.json` | Inline `$math$` spans alongside display LaTeX math |
| `media-deck.json` | Video/audio slots, 96-bin waveform, WebVTT captions, and headless poster fallback |

## Focused Test & Import Fixtures

- **Single-feature decks:** `charts-deck.json`, `diagrams-deck.json`, `diff-deck.json`, `exec-deck.json`, `paper-deck.json`, `showcase-deck.json`, `split-deck.json`, `chapters-deck.json`.
- **Markdown import sources:** `sample.md` and `diagrams.md` (compile with `deck import examples/sample.md --out out.json --check`).
- **Supporting files:** Local images, fonts, and media clips live in `assets/`; sample CSV data lives in `data/`; reusable slide fragments live in `shared/`.
