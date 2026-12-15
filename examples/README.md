# Example decks

All JSON decks here are checked by `deck check` and included in release archives. Start with the
canonical showcase set:

| Deck | What it shows |
| --- | --- |
| `agent-deck.json` | Ten-slide starter deck used by CLI tests and as a template |
| `everything-deck.json` | Chapter-bridge deck for the flagship showcase video |
| `demo-deck.json` | 18-slide tour of charts, Mermaid, math, diffs, tables and overview |
| `capabilities-deck.json` | 18-slide deeper layout tour (charts, diagrams, media, timeline, KPI, flow) |
| `customize-deck.json` | Variables, includes, bento, cards, matrix, styles and overrides |
| `brand-deck.json` + `brand-kit.json` | External brand kit with Geist fonts, logo and contrast gates |
| `rtl-deck.json` | Arabic/Hebrew RTL, forced direction and mixed bidi isolation |
| `inline-math-deck.json` | Inline `$math$` and display LaTeX math |
| `media-deck.json` | Video/audio slots, waveform, WebVTT captions and poster fallback |

Focused regression decks used by tests and scripts: `charts-deck.json`, `diagrams-deck.json`,
`diff-deck.json`, `exec-deck.json`, `paper-deck.json`, `showcase-deck.json`, `split-deck.json`,
`chapters-deck.json`, plus Markdown import fixtures `sample.md` and `diagrams.md`. Local assets,
sample CSV data and shared include fragments live in `assets/`, `data/` and `shared/`.
