# Rune Deck Agent Skill

Rune Deck compiles one declarative `deck.json` into 1080p PNGs, selectable vector PDFs, single-file HTML, narrated video timelines, and native GPU playback. Every slide is checked against content, contrast, and containment budgets before output is written.

Release archives ship a single self-contained binary: `deck` (`deck.exe` on Windows). It handles the agent CLI, CI contract (`deck check`), and native renderer (`deck app` / `deck present`, plus Rune headless flags like `--snap`, `--video`, `--script`, `--scene`).

---

## Core Authoring Loop

```sh
deck init deck.json --template architecture-rfc   # technical|exec|postmortem|architecture-rfc|qbr|product-launch
deck schema --list                                # compact index of all 30 layouts and 10 panes
deck schema --layout bento                        # scoped JSON Schema (or --pane callout)
deck budgets --layout code --json                 # artboard, margins, and metadata for one layout
deck check deck.json --strict --rhythm --json     # 0 clean | 1 violations | 2 malformed
deck patch deck.json --patch change.json          # RFC 6902 patch (or --slide N --set slide.json)
deck build deck.json --out dist --json            # incremental PNGs + manifest.json
```

When `deck check --json` exits `1`, read `violations[].pointer`, `hint`, and `rule_id` (plus `source_file` and `source_pointer` on included fragments) and patch the exact field. Never guess pixel coordinates. Per-layout limits (title/body widths, pane spans, line counts) surface as `deck check` violations with pointers.

---

## Common Build & Verification Commands

```sh
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --themes paper,dark,brand-kit.json
deck build deck.json --out dist --html --single-file
deck build deck.json --out dist --include-tags core,exec
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck build --batch decks/ --out dist --jobs 4
deck diff base.json head.json --max-changed-slides 1 --out-diffs diffs --json
deck import notes.md --out deck.json --check
deck text deck.json --json                        # review plain copy and notes without vision tokens
deck inspect deck.json --json                     # element tree, rects, and roles
deck bundle deck.json --out dist/bundle.zip       # self-contained reproducible archive
deck mcp                                          # stdio MCP server
```

---

## Schema & Layout Contract

- **Schema version & length:** Use `"schema_version": "1.0"` (legacy `"version": 1` loads and canonicalizes via `deck fmt` / `deck migrate`). Decks have no hard 18-slide limit; `"max_slides"` is optional, and the overview grid paginates at 18 cards per page. Release archives install with `scripts/install.sh` or `scripts/install.ps1`, which verify the archive and extracted files against `SHA256SUMS`.
- **30 layouts:** `cover`, `section`, `statement`, `bullets`, `code`, `compare`, `table`, `bars`, `line`, `donut`, `stacked`, `area`, `heatmap`, `waterfall`, `stat`, `quote`, `agenda`, `timeline`, `kpi_grid`, `cards`, `matrix_2x2`, `flow`, `diagram`, `mermaid`, `math`, `image`, `media`, `split`, `bento`, `end`.
- **Composed panes (`split` & `bento`):**
  - Shared pane allowlist: `code`, `bullets`, `bars`, `line`, `table`, `mermaid`, `image`, `kpi_grid`, `stat`, `callout`.
  - `split`: two side-by-side panes with a `ratio` like `"45:55"`.
  - `bento`: `title`, optional `cols` (`6..=12`, default `12`), `rows` (`3..=8`, default `6`), and `1..=8` non-overlapping 1-based `cells: [{col, row, col_span, row_span, pane}]`. Minimum spans: `code`/`table`/`mermaid` `>= 5x3`, `line` `>= 4x3`, all others `>= 3x2`.
  - `callout` pane: `{"type": "callout", "tone": "neutral|accent|good|bad", "icon": "lucide-name", "title": "...", "body": "..."}`.
- **Executive layouts:**
  - `cards`: `2..=6` items `{icon, title, body, tone, badge, featured}` in 1 or 2 rows.
  - `matrix_2x2`: `x_axis: [low, high]`, `y_axis: [low, high]`, 4 `quadrants: [TL, TR, BL, BR]`, `1..=8` `items: [{label, x, y, tone}]` with `x`/`y` in `0..=1`.
- **Data binding & assertions:** `table`, `bars`, `line`, and `stat` accept `data: {src, filter, sort, limit, columns, fresh_within_secs}` (sandboxed CSV/JSON) and `assert: [{expr, message}]` evaluated with Rhai against `rows`. Failures emit exit-1 violations (`data/assertion_failed`, `data/stale`).
- **Style cascade (deck or slide):** `style` accepts `theme` (`dark|paper|light|high-contrast` or relative brand-kit path), `accent` (`#RRGGBB`, WCAG AA gated), `chrome` (`full|minimal|none`), `background` (`dots|grid|tint` plus optional colour and opacity), `transition` (`slide|fade|push|none`), `reveal_style` (`instant|fade_up`), and `dir` (`auto|ltr|rtl`). `dir: auto` follows the first strong Arabic/Hebrew character; code panels and page counters stay LTR islands, and mixed-direction phrases stay isolated.
- **Brand kits:** Set `"theme": "brand-kit.json"` to override tokens, logo, `footer_label`, and `fonts: {display, body, mono}` (sandboxed `.ttf`/`.otf`, 4 MiB max per face, family names read from the font). Latin brand faces must cover used typographic punctuation (`· — … → ↑ ↓`) or fail with `content/missing_glyph` (exit `1`).
- **Variables, includes & variants:**
  - `vars` substitutes `{{name}}` (built-ins: `title`, `theme`, `version`, `slide_count`).
  - `{"include": "shared/slide.json", "id_prefix": "..."}` splices sandboxed fragments; `deck bundle` packs them automatically.
  - Any slide accepts `tags` and `variants.<tag>` overlays filtered with `--include-tags` / `--exclude-tags`.
- **Rich inline text (cover lines, titles, body):** `**bold**`, `_italic_`, `` `code` ``, `[label](url)`, `[badge:LABEL|tone]`, `[icon:name|tone]` (Lucide icons with typo suggestions), `$math$` (STIX Two Math: scripts, fractions, roots, Greek/operators, `\mathbb` alphabets), and `[^1]` footer footnotes. Tones: `accent`, `neutral`, `good`, `bad`. Invalid TeX (`content/invalid_math`) and unknown icons (`content/unknown_icon`) exit `1` with JSON pointers; `\$` and backtick spans stay literal.
- **Notes vs. captions vs. metadata:**
  - `notes` (non-rendered speaker notes) works on **every** slide.
  - `note` (on-slide caption) works on all layouts **except** `cover`, `bullets`, and `end`.
  - `meta` works **only** on `cover`.

---

## Authoring Rules of Thumb

1. Keep one clear idea per slide and aim for titles under 60 characters.
2. Put spoken commentary in `notes`; layout budgets only measure on-slide copy.
3. Always run `deck check --strict --rhythm --json` before finishing—rhythm flags 3+ consecutive body slides of the same layout and requires the final slide to be `end`.
4. Pull only the schema you need (`deck schema --list`, `--layout NAME`, `--pane NAME`, `deck budgets --layout NAME --json`) to keep context small.
5. Inspect copy with `deck text --json` and geometry with `deck inspect --json` before spending vision tokens on PNGs.
