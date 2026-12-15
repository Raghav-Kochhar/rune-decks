# Rune Deck agent skill

Rune Deck is an agents-only presentation system: one `deck.json` renders deterministically to
PNG, vector PDF, single-file HTML, narrated video timelines and shareable bundles. Every layout
is budget-checked before pixels are written. Release archives contain one self-contained
executable, `deck` (`deck.exe` on Windows): it is the agent CLI, the native presenter/renderer
and the CI gate (`deck check`). `deck app` launches the presenter or Rune headless tooling
(`--snap`, `--video`, `--script`, `--scene`, ...).

## Fast loop

```sh
deck init deck.json --template technical   # or architecture-rfc, qbr, product-launch, exec, postmortem
deck budgets --json                         # machine-readable limits, layouts and languages
deck check deck.json --json                 # exit 0 clean, 1 content violations, 2 malformed
deck patch deck.json --patch change.json    # RFC 6902 JSON Patch, validated before writing
deck build deck.json --out dist --json      # PNGs + manifest.json
```

Read `violations[].pointer`, `hint` and `rule_id` from `deck check --json` and patch the exact
field. Do not guess coordinates: layouts are typed and content-budgeted.

## Useful build modes

```sh
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --themes paper,dark,brand-kit.json
deck build deck.json --out dist --html --single-file
deck build deck.json --out dist --include-tags core,exec
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck diff base.json head.json --max-changed-slides 1 --out-diffs diffs --json
```

## Slide contract

- Supported layouts: `cover statement bullets code compare table bars line image quote agenda
  timeline kpi_grid diagram math media donut stacked area heatmap waterfall mermaid section stat
  flow split bento cards matrix_2x2 end`.
- Data slides (`table`, `bars`, `line`, `stat`) accept `data: {src, filter, sort, limit, columns,
  fresh_within_secs}` and `assert: [{expr, message}]` evaluated with Rhai against `rows`.
- `split` slides place two panes from an allowlist: `code bullets bars line table mermaid image
  kpi_grid stat` with a `ratio` such as `45:55`.
- Decks use `"schema_version": "1.0"` (legacy `"version": 1` still loads and canonicalizes on
  `deck fmt`/`deck migrate`). Release archives install with `scripts/install.sh` or
  `scripts/install.ps1`, which verify the archive and extracted files against `SHA256SUMS`.
- Any slide accepts `tags` and `variants.<tag>` overlays; select them with `--include-tags` and
  `--exclude-tags`.
- Any deck/slide accepts `style` overrides: `theme` (preset), `accent` (`#RRGGBB`, contrast
  checked), `chrome` (`full|minimal|none`), `background` (`dots|grid|tint` + optional colour and
  opacity), `transition` (`slide|fade|push|none`), `reveal_style` (`instant|fade_up`) and `dir`
  (`auto|ltr|rtl`; `auto` follows first strong Arabic/Hebrew text, titles and bullets mirror in
  RTL; inline tokens and mixed directional phrases stay isolated, code and page counters stay
  LTR). See `examples/customize-deck.json` and `examples/rtl-deck.json`.
- Brand kits can bundle `fonts: { display, body, mono }` with relative `.ttf`/`.otf` paths
  (4 MiB max per face; family names are read from the font) for custom deck typography. Latin
  brand faces must cover the typographic punctuation used on a slide (`· — … → ↑ ↓`) or
  `deck check` reports a `content/missing_glyph` violation instead of silently falling back.
- Deck `vars` fill `{{name}}` placeholders (built-ins: `title`, `theme`, `version`,
  `slide_count`); `{"include": "shared/slide.json"}` splices a sandboxed slide fragment (optional
  `id_prefix`). Violations on included slides add `source_file` and `source_pointer` pointing
  at the fragment location to patch; `deck bundle` packs the included fragment files too.
- `bento` places 1-8 typed panes on an integer grid: `title`, optional `cols` 6-12, `rows` 3-8,
  `cells: [{col, row, col_span, row_span, pane}]` (1-based, no overlap; code/table/mermaid need
  >=5x3, line >=4x3, all others >=3x2).
- `cards` flows 2-6 items `{icon, title, body, tone, badge, featured}` in one or two rows.
- `matrix_2x2` takes `x_axis` [low, high], `y_axis` [low, high], 4 `quadrants` [TL,TR,BL,BR] and
  1-8 `items` `{label, x, y, tone}` with x/y in 0..1.
- Split and bento panes may also use `{"type":"callout","tone","icon","title","body"}`; rich text
  everywhere (cover lines, titles and body copy) accepts `[badge:LABEL|tone]`, `[icon:name|tone]`
  and inline `$math$` (`tone`: accent, neutral, good, bad; icon names are Lucide names with
  nearest-name suggestions on typos). Inline `$...$` TeX becomes Unicode math copy in STIX Two
  Math (scripts, `\frac`, `\sqrt`, Greek/operators, `\mathbb` alphabets). Invalid TeX and
  unknown `[icon:name]` tokens are exit-1 `deck check` violations (`content/invalid_math` /
  `content/unknown_icon`) with exact JSON pointers and include `source_file` / `source_pointer`;
  `\$` and backtick code spans stay literal.
- Speaker notes go in `notes` on every slide; on-slide captions use `note` where the layout
  supports it (`statement`, `code`, `compare`, data/chart layouts, `quote`, `agenda`, `timeline`,
  `kpi_grid`, `diagram`, `math`, `media`, `mermaid`, `section`, `flow`, `split`, `bento`,
  `cards`, `matrix_2x2`; `cover`, `bullets` and `end` do not accept `note`, and only `cover`
  has `meta`). Every data assertion failure and stale source is a `deck check` violation with a
  JSON pointer and stable `rule_id`.

## Rules of thumb

1. Prefer one idea per slide and keep titles under 60 characters.
2. Put speaker copy in `notes`; the layout budget only measures what the audience reads.
3. Run `deck check --strict --rhythm --json` before calling a deck done; rhythm flags three or
   more consecutive body slides of the same layout and requires the last slide to be `end`.
4. Use `deck schema --list` or `deck schema --layout NAME` / `--pane NAME` for scoped schema
   lookups, and `deck budgets --layout NAME --json` for one layout; `deck budgets --json` reports
   artboard, content margins, supported layouts/languages/themes and optional `max_slides`, while
   per-layout limits (title/body widths, pane spans, line counts) surface as `deck check`
   violations with pointers.
5. Use `model` in `deck text --json` to review copy and notes without vision tokens.
