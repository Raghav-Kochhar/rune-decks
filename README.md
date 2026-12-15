# Rune Deck

[![Linux headless CI](https://github.com/Raghav-Kochhar/rune-decks/actions/workflows/linux-headless.yml/badge.svg)](https://github.com/Raghav-Kochhar/rune-decks/actions/workflows/linux-headless.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)

**Showcase:** [3-minute demo video](docs/everything-demo.mp4) · [30 layout screenshots](docs/catalogue.md) · [sample vector PDF](docs/agent-deck.pdf) · [agent skill](SKILL.md)

A native technical presentation app built on [Rune](https://github.com/anomalyco/rune): fourteen
slides of built-in content, any `deck.json` you point it at, one view function, no web view, and a
layout contract that fails the build when copy stops fitting the frame.

![cover](docs/01-cover.png)

## The claim

A deck normally has two renderers: the one on screen and the one that exports the PDF. They
disagree. Rune has one instance stream, so the window, the PNG export and the video capture are the
same pixels through the same pipeline. That makes the visual result testable, which is the whole
point of this app.

Three things follow, and all three are checkable in this repository:

1. **Deterministic export.** `--snap --scene 04-hello --scale 1.5` renders a 1920x1080 PNG from the
   same binary that opens the window, with no display server.
2. **Content budgets.** `cargo run --bin deck -- check` recomputes every slide's copy, wrapped notes,
   cover stack and flow row against the artboard, horizontally and vertically, and exits non-zero
   before a human sees a clipped title.
3. **Rendered containment.** The same command lays each slide out alone and unclipped, asserts every
   element it lays out sits inside the artboard, and fails on any warning from Rune's own overflow
   walk (`Runtime::overflow_warnings`).

![code slide](docs/04-hello.png)

[![all fourteen slides](docs/contact-sheet.png)](docs/everything-demo.mp4)

_Click the contact sheet to watch the flagship demo video._

## Run it

The app depends on a local Rune checkout at exactly
`9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776`. A branch clone is not a pin: `dev` moves. Keep this
repository and Rune side by side:

```sh
git clone https://github.com/Raghav-Kochhar/rune-decks
cd rune-decks
git clone --filter=blob:none https://github.com/anomalyco/rune ../rune-src
git -C ../rune-src checkout 9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776
powershell -File scripts/check-pin.ps1   # fails if the checkout drifted
cargo run --bin deck -- app
```

Prebuilt `deck` binaries are published on the [Releases page](https://github.com/Raghav-Kochhar/rune-decks/releases).
The Linux CI workflow checks out Rune at the same pinned revision and verifies the text/pixel
contract, cross-platform vector PDF goldens, installers and fresh-agent smoke deck.

The prebuilt `deck` executable from `deck release` archives can be installed with `scripts/install.ps1` on
Windows or `sh scripts/install.sh` on Unix (set `RUNE_DECK_VERSION` / `RUNE_DECK_INSTALL_DIR`).
Both installers fetch `SHA256SUMS`, verify the downloaded archive before unpacking it, and then
verify every extracted file against the `SHA256SUMS` inside the archive; missing or mismatched
checksums fail closed. `RUNE_DECK_ARCHIVE` / `RUNE_DECK_SHA256SUMS` / `RUNE_DECK_BASE_URL` allow
offline or mirror installs. `sh scripts/cold-start-verify.sh` installs a release archive into a
clean directory, rejects a tampered copy, then runs `deck init --template architecture-rfc`,
`deck check --strict` and a vector PDF build. `sh scripts/agent-smoke.sh` installs the same
release archive into a clean directory and verifies the six-slide deck a fresh agent authored
from [SKILL.md](SKILL.md) and the single release binary (`benchmarks/agent-smoke-deck.json`):
`deck check --strict --rhythm --json` must report zero violations/warnings/rhythm findings and the
vector PDF build must succeed with a schema-1.0 manifest. The agent-facing quick reference is
[SKILL.md](SKILL.md).

`scripts/upgrade-rune.ps1 -Check` verifies the checkout matches `RUNE_REV` and re-renders the
sample deck against goldens from that pin. To move the pin, run
`scripts/upgrade-rune.ps1 -Rev <40-character hash>`: it records golden pixels from the old pin,
checks out the new revision, rewrites `RUNE_REV`, rebuilds, runs the full test suite, compares every
slide against the baseline, and leaves the new pin in place for review if any step fails.

`scripts/cross-gpu.ps1` renders the sample deck twice, once on the display GPU and once on the
software rasterizer (`WGPU_ADAPTER_NAME="Microsoft Basic Render Driver"`), proves each adapter was
selected from Rune's own `RUNE_GPU_LOG`, and compares every slide with `deck compare`. On this
machine eight slides differ by at most one channel level and one table slide has two pixels at
three levels; the harness allows four. This catches shader or rasterizer drift that exact hashes
would miss between adapters while still rejecting visible changes.

Navigate with `Right` / `Down` / `PageDown` / `Space` / `Enter` to advance, `Left` / `Up` /
`PageUp` / `Backspace` to go back, `Home` and `End` to jump, `O` for the slide overview, `B` or `.`
for blackout, and `F` or `F11` for full screen. On a
stepped slide, advancing reveals the next step before the deck moves on; backing into a slide lands
on its fully revealed state.

## The agent interface

Agents do not need a window; they need commands that answer in JSON and exit codes.

```sh
deck check deck.json --json [--strict] [--rhythm] [--include-tags ...]
deck list  deck.json --json              # ids, titles, types, reveal states
deck text  deck.json --json              # copy and notes, no layout
deck inspect deck.json --json            # element tree, rectangles, roles
deck build deck.json --out dist --json   # PNGs + manifest.json with hashes
deck build deck.json --out dist --goldens goldens/   # pixel-hash gate
deck build deck.json --out dist --pdf --pdf-mode vector
deck build deck.json --out dist --themes paper,dark,brand.json
deck build deck.json --out dist --html --single-file
deck build deck.json --out dist --include-tags core,exec
deck build deck.json --out dist --narrate --tts-cmd "tts-cli --out {out}"
deck build --batch decks/ --out dist --jobs 4   # every *.json, in parallel
deck diff base.json head.json --max-changed-slides 1 --out-diffs diffs --json
deck diff old/manifest.json new/manifest.json --json
deck fmt deck.json [--check]             # canonical field order
deck patch deck.json --slide 3 --set slide.json   # replace one slide atomically
deck patch deck.json --patch change.json        # or RFC 6902 JSON Patch
deck import notes.md --out deck.json --check   # Markdown -> typed deck (code, tables, Mermaid, math)
deck migrate deck.json                   # add the current schema version
deck schema | deck budgets --json        # generated JSON Schema + machine-readable limits
deck init deck.json --template exec      # technical | exec | postmortem | architecture-rfc | qbr | product-launch
deck mcp                                 # stdio MCP server for agents
deck watch deck.json                     # restart the app when the file changes
deck bundle deck.json --out dist/bundle.zip   # build, then pack a portable archive
deck release --out dist/release           # binaries, schema, examples, SHA256SUMS, ZIP
deck compare a.png b.png --max-delta 4    # pixel tolerance between two renders
```

Copy that needs a system font fallback (CJK, Hangul, Arabic, Devanagari, Thai, emoji) earns an
advisory warning, because glyph coverage then depends on the machine; `--strict` turns it into a
failure. The bundled Inter covers Latin, Greek, Cyrillic and punctuation.

`deck build` also takes `--slide N`, `--reveal K`, `--reveals` (every reveal frame), `--size WxH`,
`--dry-run` (run the contract and print the plan, write nothing), `--html` (an image index),
`--html --single-file` (one self-contained HTML file with inline PNGs, arrow navigation, an
overview grid, notes toggle and embedded narration audio), `--timings`, `--checksums`
(`BLAKE3SUMS`), `--grid` (`contact-sheet.png`), `--timeline` (`timeline.json` with copy and notes),
`--narrate --tts-cmd` (per-slide audio, timeline, `narration.vtt`, concat lists and `mux.sh`) and
`--include-tags`/`--exclude-tags` for audience builds. `--pdf-mode vector` emits real vector paths
and selectable embedded text via `krilla` + `parley`; `--themes` builds one subfolder per theme
plus a shared manifest. Manifests carry stable slide ids, notes, theme, size, tool and Rune
revisions, the deck hash, a BLAKE3 hash per PNG, and an `assets` array with each image's path,
hash, byte size and dimensions. `deck diff` compares two manifests or two deck files, optionally
emitting highlighted PNG diffs and gating on `--max-changed-slides N` or
`--fail-on-visual-change`. `deck patch` supports both `--slide N --set FILE` and RFC 6902
`--patch FILE`, validates the whole deck plus assets, and refuses to write if a content budget
breaks; it uses the `json-patch` crate. The CLI is parsed with `clap` and `deck schema` is
generated from the typed model with `schemars`. `deck patch --dry-run` prints the canonical result.

`deck build --pdf` writes `deck.pdf` via `krilla`: one 960x540-pt page per slide, deterministic
with no timestamps. The text is raster rather than selectable; that is the documented trade for
a portable artifact. A nine-slide sample is at [docs/agent-deck.pdf](docs/agent-deck.pdf).

Builds are incremental: a full rebuild reuses any slide whose JSON and PNG are unchanged. On this
machine a nine-slide rebuild is about 0.15 s cached instead of several seconds, and editing one
slide renders only that slide (all others reused).

`deck bundle` runs that build with PDF, timeline, checksums and a contact sheet, then writes a
store-only ZIP with fixed 1980-01-01 timestamps, CRC32 per entry, sorted names and no platform
metadata. It contains `deck.json`, every PNG, `manifest.json`, `deck.pdf`, `timeline.json`,
`BLAKE3SUMS`, `contact-sheet.png` and any image assets under their source paths; paths inside the
JSON files are rewritten to entry names so the archive is self-describing and can be unzipped and
re-run. Two runs of the same command produce byte-identical archives
(SHA-256 match); Python's `zipfile.testzip()` reads every CRC. The staging directory defaults to
`<zip>-stage` and can be set with `--stage`.

`deck release` copies the single `deck` executable (whatever sits next to the running binary,
overridable with `--bin-dir`), plus the schema, README and example decks into one directory;
writes `SHA256SUMS`; and packs a store-only `rune-decks-<version>-<target>.zip` with the same fixed
timestamps. `sha256sum -c SHA256SUMS` passes on every entry. Build with `cargo build --release`
before releasing to keep the archive small.

`deck build` runs the full contract first, then renders one 1920x1080 PNG per slide and writes
`dist/manifest.json` with each slide's index, title, type, reveal states, path, dimensions, byte
size and BLAKE3 hash. The stdout is the manifest itself when `--json` is passed, so an agent can
pipe it into a diff or a downstream step. Exit codes are part of the contract:

| Code | Meaning |
| --- | --- |
| 0 | clean |
| 1 | content violations, listed with slide numbers |
| 2 | malformed JSON, missing file, or an unknown command |

## Author a deck without rebuilding

Drop a `deck.json` in the working directory (or point `DECK_FILE` at one) and the app presents it instead
of the built-in deck. The thirty layouts, type scale and layout contract are compiled in; the copy,
order and reveal thresholds are not.

```json
{
  "schema_version": "1.0",
  "title": "Agent Deck",
  "slides": [
    {"type": "cover", "kicker": "AGENT DECK", "title": ["A deck an", "agent wrote."],
     "lead": "Five slides of JSON.", "meta": "deck.json"},
    {"type": "code", "kicker": "THE FORMAT", "title": "Code is an array of lines",
     "lang": "rust", "label": "rust", "reveal": [1],
     "code": ["fn main() {", "}"], "note": "One entry per line."},
    {"type": "end", "title": ["Edit the file.", "Restart. Done."],
     "lead": "No compile step.", "url": "deck.json"}
  ]
}
```

`lang` accepts any lexer name or alias from the `rune-highlights` crate (80 languages); the
bundled names cover `rust`, `shell`, `python`, `typescript`, `json`, `sql`, `text`, `c`, `cpp`,
`go`, `java`, `ruby`, `yaml`, `markdown`, `html` and `css`, and the audit measures the result.

A `table` slide takes 2-4 columns and 1-6 rows of plain text, so tabular claims are a primitive
rather than an image:

![a table written in JSON](docs/table.png)

Every canonical deck starts with `"schema_version": "1.0"`; legacy `"version": 1` decks still
load, and `deck fmt` / `deck migrate` rewrite them to `"schema_version": "1.0"` (newer or unknown
schema versions fail with a migrate hint).

A deck may set `"max_slides": N` (1..18) to enforce a length below the renderer's hard cap of
eighteen; a deck over its own cap fails to parse, before any rendering. The paper sample sets
`9` for its nine slides.

Body copy supports inline markers: `**strong**`, `` `code` ``, `_italic_`,
`[label](https://example.com)`, `$math$`, `[badge:LABEL|tone]` and `[icon:name|tone]` in cover
lines, slide titles and body copy. Inline `$...$` converts TeX math to compact Unicode math copy
(scripts, fractions, roots, Greek/operators, accents and `\mathbb`/`\mathcal`/`\mathfrak`
alphabets) set in the bundled STIX Two Math face; invalid TeX and unknown icon tokens are exit-1
`content/invalid_math` / `content/unknown_icon` violations with exact JSON pointers, while `\$`
and backtick code spans stay literal. A `[^1]` marker becomes a Unicode superscript and
pairs with the slide's `"footnotes"` array (up to three); the numbered entries render in the footer
in place of the brand line. Unmatched markers and unreferenced footnotes fail to parse. Markers are
stripped for width checks and `deck text`, so the assurance is on the visible copy; Rune styles the
byte ranges inside one wrapped text element. Links take the accent colour and an underline. `\*`
escapes a marker and `snake_case` is left alone.

A `line` slide plots one to four series against shared labels, with axes, gridlines and a legend
drawn as one resolution-independent vector `Shape`; `"scatter": true` keeps the points and drops the
connecting lines. Values must be finite and non-negative, every series must match the label count,
and the axis maximum is the next round step (1, 1.5, 2, 2.5, 3, 4, 5, 6, 8 or 10 times a power of
ten), so the chart is deterministic and never clips.

A `donut`, `stacked`, `area`, `heatmap` or `waterfall` slide adds native vector charts to the
line/bars family: an annular donut with optional centre copy and a compact legend (2-6 slices),
stacked vertical bars with totals and headroom above the tallest bar, filled area charts sharing
the line axes, an 8x8 heatmap with contrast-aware ink and a 6% colour floor, and waterfall bridges
with totals, signed deltas and connectors. Every renderer is deterministic geometry on the theme
palette. See [examples/charts-deck.json](examples/charts-deck.json):
[donut](docs/donut.png), [stacked](docs/stacked.png), [area](docs/area.png),
[heatmap](docs/heatmap.png), [waterfall](docs/waterfall.png).

An `image` slide shows one PNG, JPEG, WebP or GIF (first frame) from the deck's directory with `"fit": "contain"` or `"cover"`.
Paths are relative, forward-slashed and may not contain `.` or `..`; the loader canonicalizes the
file, rejects anything outside the deck directory, caps it at 16 MiB and 8192 px per side, and
checks the PNG header. `alt` is required and becomes the image's accessible label. Add
`"side": true` for a split layout with the copy on the left and the image on the right. Each asset
is decoded once per process and cached, and an edited asset invalidates only its slide in the
incremental build. The paper sample uses `examples/assets/line.png` in the side slot.

A `media` slide plays a sandboxed local video or audio file with an optional poster image:
`"kind": "video"` mounts Rune's native `Player` over the poster in the windowed app (MP4/H.264,
MOV, WMV; WebM depends on Media Foundation codecs), `"kind": "audio"` plays audio while its slide
is active. Only the current slide creates or plays a clip; leaving pauses every player, and
headless captures (`--snap`, PNG/PDF/video exports) never open a decoder — they render the poster
with a neutral `POSTER` badge or the audio card with a neutral duration, so exports stay
deterministic. A real windowed decoder failure shows a red `UNAVAILABLE` badge and a
`media failed: ...` strip instead of silently falling back to the poster. `waveform: true` draws a
deterministic 96-bin waveform decoded with Rune's `AudioClip` (the bundled `tone.wav` is a 5-second
modulated clip with phrase envelopes), and `captions` embeds a sandboxed WebVTT file parsed with
the `vtt` crate. See [examples/media-deck.json](examples/media-deck.json) and
`examples/assets/demo.mp4` (5-second 1280x720 H.264 loop), `tone.wav` and `tone.vtt`;
[docs/media-demo.mp4](docs/media-demo.mp4) is an 18-second capture of the deck showing the poster,
waveform and caption cues.

A `quote` slide is an editorial pull-quote with a vertical accent bar and em-dash attribution.
An `agenda` slide numbers 2-7 chapters and can highlight one active item. A `timeline` slide lays
3-6 milestones along a horizontal rail with `done`, `active` and `planned` states and a progress
segment. A `kpi_grid` slide shows 2-4 metric cards with inline delta pills and optional
mini-sparklines. See [examples/exec-deck.json](examples/exec-deck.json).

A `math` slide renders a TeX subset — Greek letters, operators/relations, `\frac`, `\sqrt[n]{}`,
superscripts/subscripts, `\text{}` and `matrix`/`pmatrix`/`bmatrix` environments — as native Rune
elements with stacked fractions and square-root bars. Unknown commands fail at parse with an exact
byte offset, inputs over 4000 bytes are rejected, and a pure size estimate must fit the 1040x282 pt
math panel before rendering. Inline `$...$` math in rich copy uses `latex-rust`'s AST converted to
Unicode math text in STIX Two Math, so it wraps with paragraphs and exports to vector PDF with
`/ToUnicode` maps. See [examples/inline-math-deck.json](examples/inline-math-deck.json).

`deck import notes.md --out deck.json [--check] [--theme NAME]` compiles Markdown deterministically:
`---` splits slides, frontmatter sets title/theme/max_slides, the first `#` slide becomes a cover,
headings become titles (a second `##` or `###` heading becomes note text), bullet lists/GFM tables/
fenced code/blockquotes map to typed layouts, `<!-- notes: ... -->` becomes speaker notes, and
fences of three or more backticks or tildes are respected (a four-backtick fence can contain
ordinary fences). Fenced code keeps its language name for all sixteen tokenizers. `mermaid` fences
stay raw in `deck.json` and render natively through the `rune-mermaid` crate (flowcharts, sequence,
state, class, entity-relationship, gantt, pie, mindmap, timeline, journey, git, quadrant, XY,
sankey, block, requirement and C4 diagrams). `math` fences become `math` slides. See `examples/sample.md`
and [examples/diagrams.md](examples/diagrams.md) -> [examples/diagrams-deck.json](examples/diagrams-deck.json).

A `diagram` slide draws 1-8 typed nodes and up to 12 edges: box, pill or cylinder shapes;
neutral, accent, good or bad tones; solid or dashed edges with arrowheads and optional
bidirectional heads; centred edge-label pills. Placement is deterministic longest-path layering
(LR or TB) or explicit `col`/`row`; unknown node ids, self-loops and excess budgets fail at parse.

Mermaid sequence, class, ER and state diagrams are rendered by `rune-mermaid` from their raw
source in `mermaid` slides. See [sequence](docs/sequence.png), [entities](docs/entities.png) and
[state machine](docs/state-diagram.png).

New agent-facing features: `kpi_grid` cards accept an optional Lucide `icon` (unknown names fail
`deck check` with exit 1 and the nearest valid suggestion); `media` slides accept
`waveform: true` and `captions: "assets/file.vtt"`; `deck check --rhythm --json` lints
consecutive layouts and missing closing slides; `deck build --pdf --pdf-mode vector` emits
selectable text and vector paths via `krilla`/`parley`; `deck build --themes
paper,dark,brand.json` writes one subfolder per theme plus a shared index manifest; and `deck
init --template` offers `architecture-rfc`, `qbr` and `product-launch`. A `split` slide places two
compact panes side by side from an allowlist (`code`, `bullets`, `bars`, `line`, `table`, `mermaid`,
`image`, `kpi_grid`, `stat`, `callout`) with a `ratio` such as `45:55`; every pane stays inside the same
layout contract. A `bento` slide places 1-8 typed panes on a 12x6 integer grid (columns/rows
configurable, spans must not overlap, and panes carry per-type minimum spans: code/table/mermaid
need >=5 columns x >=3 rows, line >=4x3, the rest >=3x2) with the same pane allowlist, giving
agents asymmetric dashboard and keynote compositions without freeform coordinates. `split` and `bento` bring the
A `cards` slide flows 2-6 icon-headed pillar cards (badge, tone, optional featured accent) in one or two rows; `matrix_2x2` plots 1-8 labeled items at normalized coordinates across four quadrant titles with deterministic label nudging. A `callout` pane joins the split/bento pane allowlist, and inline `[badge:LABEL|tone]` and `[icon:name|tone]` tokens render as tinted spans and Lucide glyph spans wherever rich text appears, including cover lines, slide titles and body copy (unknown icon names become `content/unknown_icon` violations with nearest-name suggestions and JSON pointers). Text-only surfaces (`deck text`, list/manifest titles, overview cards) strip markup and icon glyphs through `rich::copy`. A shared `RichRun` IR drives Rune rendering and the vector PDF exporter, which reproduces bold/italic/code/link spans, inline `$math$` STIX Two Math runs, badge backgrounds, Lucide icon faces and variable-font weight instances with inverted `avar` maps (`/ToUnicode` maps stay selectable). Mixed-direction rich copy scopes UAX #9 LRI/RLI/FSI..PDI isolates around inline tokens and whole directional phrases, so multi-word Latin names, `-v` flags, math, badges and Arabic/Hebrew phrases keep their order in both native shaping and vector PDF; `deck inspect` copy and PDF `/ToUnicode` stay free of invisible isolate controls. Every runtime registers the shipped faces and disables host system fonts (`use_embedded_fonts`), binds deck body/mono families consistently and uses deterministic `libm` trig/power for chart paths, so layout rects and vector PDF bytes match across Windows and Linux. Split and bento panes share one `PaneContext` (geometry, key stems, palette, syntax colours, line pane renderer and the kicker/title/note stack), and vector PDF capture consolidates shapes, images and rich paints into one per-slide `DisplayList` instead of parallel keyed registries. `cards` and `matrix_2x2` bring the layout count to 30; [examples/rtl-deck.json](examples/rtl-deck.json) exercises auto and forced RTL copy in Arabic and Hebrew. Every deck and slide accepts a `style` block: `theme` (preset), `accent`
(`#RRGGBB`, WCAG AA checked against the resolved background and panel), `chrome`
(`full`/`minimal`/`none`), `background` (`dots`, `grid` or `tint` with optional colour and
opacity), `transition` (`slide`/`fade`/`push`/`none`), `reveal_style` (`instant`/`fade_up`) and
`dir` (`auto`/`ltr`/`rtl`). `dir: auto` follows the first strong character of the slide copy
(Arabic/Hebrew -> right-to-left artboard), while `rtl`/`ltr` force the direction for a deck or
slide; titles, bullets, chrome and rich text mirror with RTL base shaping, inline tokens and
directional phrases stay isolated (leading `-v`, mixed `English mixed 2026`, math and badges),
code panels and the page counter stay LTR islands, and the embedded DejaVu Sans face covers
Arabic/Hebrew in native playback and vector PDF (which embeds the subset with `/ToUnicode` maps
and no control-character copy artifacts).
Transitions drive native playback and scripted video captures; static PNG/PDF/HTML exports stay
settled on the final frame. Brand kits may also bundle sandboxed `.ttf`/`.otf` packs (`fonts: { display, body, mono }`,
4 MiB per face): families are parsed with `ttf-parser`, registered with Rune's app font slots
and Parley/Krilla for vector PDF, applied to display/headline styles through `Pal::display_font`,
and hashed into `theme_blake3`; vector PDF embeds the matching variable-axis instances for each weight. Latin brand faces must cover the Rune Deck typographic punctuation (`· — … → ↑ ↓`) used on a slide; a missing used glyph is a `content/missing_glyph` exit-1 violation instead of silently borrowing an embedded fallback glyph. See [examples/brand-kit.json](examples/brand-kit.json) (Geist +
Geist Mono). Deck-level `vars` substitute `{{name}}` placeholders (built-ins: `title`, `theme`,
`version`, `slide_count`) across every authored string, and `{"include": "shared/slide.json"}`
splices sandboxed JSON slide fragments (single slide, array or `slides` wrapper, optional
`id_prefix`, cycle/traversal checks). Violations on included slides keep `/slides/N` plus
`source_file` and `source_pointer` fields pointing at the fragment JSON location (`""` for a
single slide object, `/0` for an array, `/slides/0` for a wrapper), and `deck bundle` packs the
included fragment files so the unzipped archive checks cleanly. See
[examples/customize-deck.json](examples/customize-deck.json)
and [examples/shared/customize-end.json](examples/shared/customize-end.json). Slides may carry
`tags` plus `variants.<tag>` overrides; `deck build --include-tags core,exec` (and
`--exclude-tags`) compiles an audience-specific deck from one source of truth. `deck build --html --single-file` produces an
interactive shareable deck; `deck build --narrate --tts-cmd` compiles notes to audio, timeline,
WebVTT and a deterministic FFmpeg mux script; `deck diff` is a visual regression gate with
per-slide pixel stats and diff PNGs. Agent onboarding lives in [SKILL.md](SKILL.md) and the
[golden benchmark](benchmarks/README.md); `scripts/install.sh` and `scripts/install.ps1` fetch
prebuilt release archives. Models take note: one self-contained `deck` executable combines CLI,
presenter/renderer and CI gate; `clap`, `schemars`, `csv`, `rhash` via `rhai`, `json-patch`,
`strsim`, `base64`, `zip`, `sha2`, `blake3`, `shlex`, `winsplit`, `walkdir`, `hex`, `vtt`,
`hhmmss_rs`, `textwrap`, `regex`, `ttf-parser`, `image`, `html-escape`, `gray_matter`, `slug`,
`path-clean`, `unidiff`, `pulldown-cmark`, `pulldown-cmark-to-cmark`, `krilla`, `parley`,
`latex-rust` and `proptest` replace handwritten utility/format/parsing code.

Tables, bars, line charts and stats can bind data instead of inlining numbers: a `data` block
names a relative CSV/JSON file (sandboxed to the deck directory, 8 MiB cap) with optional
`filter`, `sort`, `limit`, `fresh_within_secs`, `columns` with `{:.Nf}` formatting, `x`/`series`
for line charts or `pointer`/`format` for stats. A slide can add `assert: [{"expr": "...",
"message": "..."}]` using the `rhai` engine over typed `rows`; failures are `content`/`data`
violations with `rule_id: "data/assertion_failed"` or `"data/stale"` and a JSON pointer. Data
resolves at load time into the same inline layout IR, so `deck text`, `fmt`, `patch` and the
contract all work unchanged; manifest `data_files` and the incremental cache hash the source file.
See [examples/paper-deck.json](examples/paper-deck.json) and `examples/data/bench.csv`.

A `section` slide is a divider with a large number; a `code` slide with `"diff": true` colours
lines by their `+`/`-` prefix, `"filename"` labels the panel, and `"highlight": [2, 3]` tints
1-based lines and their gutter numbers. Text width estimates are script-aware: CJK, Hangul and full-width
glyphs count as about an em, so a Chinese title that would pass a Latin-average estimate fails the
audit instead of overflowing on a projector. With `"diff": true`, a source that carries unified-diff
headers (`--- `, `+++ `, `@@ `) is parsed into old/new line numbers, hunk separators and tinted
add/remove rows; plain `+`/`-`/space prefixed diffs keep the simpler single-gutter layout. See
[examples/diff-deck.json](examples/diff-deck.json) and [docs/unified-diff.png](docs/unified-diff.png).

A `bars` slide turns numbers into a chart with no image assets:

![a bar chart written in JSON](docs/bars.png)

A `stat` slide can carry a `"trend"` array (2-24 non-negative numbers), drawn as a small vector
sparkline under the number; `deck text` lists the values as well.

The full schema is [deck.schema.json](deck.schema.json); a working nine-slide deck is
[examples/agent-deck.json](examples/agent-deck.json):

![a deck written in JSON](docs/agent-deck.png)

![Python with real tokens](docs/agent-python.png)

```sh
cargo run --bin deck -- check examples/agent-deck.json
DECK_FILE=examples/agent-deck.json cargo run --bin deck -- app
DECK_FILE=examples/agent-deck.json powershell -File scripts/snap-all.ps1   # out/slides/01.png ...
```

A malformed file fails before the window opens, with a position an author can act on:

```
$ DECK_FILE=out/broken.json deck check out/broken.json
deck: out/broken.json: expected `,` or `}` at line 3 column 35
```

### The agent loop

1. Write or edit `deck.json`.
2. `deck check` — parse errors, unknown fields, budget failures, each naming its slide.
3. `snap-all` — one 1920x1080 PNG per slide in `out/slides`.
4. Look at the PNGs, adjust, repeat.

No compile and no rebuild between steps. `DECK_SLIDE=N` selects a 1-based slide, fully revealed,
for a quick look. `deck check --json` reports every slide, and `deck app --list-scenes` lists the built-in scenes. Decks are limited to 18
slides in this version, because the overview fits eighteen cards without overflowing the artboard.
The built-in deck remains the default when no file is present.


## Export

```sh
# one slide, 1920x1080, no display server
target/debug/deck app --scene 04-hello --snap out/04-hello.png \
    --size 1280x720 --scale 1.5 --settle

# every slide
powershell -File scripts/snap-all.ps1

# a transition as video
target/debug/deck app --scene 06-trade --video out/trade.mp4 --fps 120 --video-fps 60 --until-idle 0.4
```

## Demo videos

[docs/everything-demo.mp4](docs/everything-demo.mp4) is the flagship 191.75-second, 1920x1080
60fps showcase (H.264, video-only, 13.8 MB), recorded by
[scripts/record-everything.sh](scripts/record-everything.sh) from
[examples/everything-deck.json](examples/everything-deck.json) and the example decks. It covers all
30 layouts and all four theme presets: data-bound charts (donut, stacked, area, heatmap,
waterfall, bars, line, scatter, sparklines), native Mermaid and diagram layouts, display and
inline math, code diffs and reveal steps, data tables, KPI grids, quotes, image slots, timelines,
flows, bento grids, callouts, cards, matrix 2x2, split panes, native media playback with waveform
and WebVTT captions, brand kits with Geist fonts/logo/palette gates, Arabic and Hebrew RTL with
mixed bidi isolation, keyboard go-to HUD, overview grid, blackout and fade transitions.

[docs/demo.mp4](docs/demo.mp4) is the current 111.1-second, 1920x1080 60fps tour (H.264, video-only,
6.4 MB). It opens and closes with chapter cards and includes dark, light and paper theme mini-tours:

1. `0:00-0:00.8` - chapter card `01 Layouts that think` on the dark theme.
2. `0:00.8-0:42.8` - the 18-slide [examples/demo-deck.json](examples/demo-deck.json) on the paper
   theme, driven by [scripts/demo.json](scripts/demo.json): charts, native Mermaid diagrams, the
   build pipeline, math, a unified diff, a stepped Go code reveal, the data-bound table, KPI cards
   with Lucide icons, quote, flow, and the opaque overview grid with wireframe thumbnails.
3. `0:42.8-0:43.6` - chapter card `02 Brand kits` on the high-contrast theme.
4. `0:43.6-0:52.6` - the 5-slide brand deck ([examples/brand-deck.json](examples/brand-deck.json)
   + `examples/brand-kit.json`), driven by [scripts/demo-brand.json](scripts/demo-brand.json).
5. `0:52.6-0:53.4` - chapter card `03 Themes and media` on the dark theme.
6. `0:53.4-0:57.0` - a dark-theme [examples/exec-deck.json](examples/exec-deck.json) mini-tour
   driven by [scripts/demo-dark.json](scripts/demo-dark.json).
7. `0:57.0-1:15.0` - the 18-second [examples/media-deck.json](examples/media-deck.json) capture
   with neutral headless `POSTER`/`AUDIO 0:05` badges, the 5-second modulated waveform, WebVTT
   captions and end slide.
8. `1:15.0-1:15.8` - chapter card `04 Split layouts` on the light theme.
9. `1:15.8-1:27.8` - the 12-second light-theme [examples/split-deck.json](examples/split-deck.json)
   capture driven by [scripts/demo-light.json](scripts/demo-light.json): a Mermaid-and-code split at
   55:45, a bullets-and-bars split at 45:55, and the end slide.
10. `1:27.8-1:28.6` - chapter card `05 Make it yours` on the paper theme.
11. `1:28.6-1:51.1` - the 22.5-second [examples/customize-deck.json](examples/customize-deck.json)
    capture driven by [scripts/demo-customize.json](scripts/demo-customize.json): variables, an
    included end slide, two asymmetric bento grids (with a callout pane and inline badge), a cards
    slide, a 2x2 matrix, per-slide theme/accent/chrome/background overrides, and minimal chrome.

Reproduce every segment and the concatenation with [scripts/record-demo.sh](scripts/record-demo.sh)
(ffmpeg on PATH). Keycaps use `--keys bottom --keys-theme light` consistently across segments so
they never cover footer copy.

[docs/media-demo.mp4](docs/media-demo.mp4) is the 18-second 1920x1080 capture of
[examples/media-deck.json](examples/media-deck.json) driven by
[scripts/media-demo.json](scripts/media-demo.json). It has no audio track.

[docs/showcase-demo.mp4](docs/showcase-demo.mp4) is the current 74-second 1920x1080 60fps capture of
[examples/showcase-deck.json](examples/showcase-deck.json) driven by [scripts/showcase.json](scripts/showcase.json)
and recorded by [scripts/record-demo.sh](scripts/record-demo.sh): 18 of the 30 layouts, including
statement, bullets, section, compare, bars, line, an image side slot, timeline and stat, plus the
data-bound table, footnotes, reveal steps, the opaque overview grid, `G 12` jump, blackout and return.
Across the current videos, all 30 layouts and all four theme presets appear; `split` and the light
theme preset are shown in the split-deck segment of [docs/demo.mp4](docs/demo.mp4), and `bento`,
`cards`, `matrix_2x2`, callouts, inline badges, variables, includes and style cascade overrides in
the customize segment.

`--scale 1.5` on a 1280x720 artboard is a 1920x1080 slide. `--settle` finishes active springs before
the capture, so exports are never mid-transition.

## Step reveal

Five slides build in place. A code slide or bullet list carries thresholds, one per press:

```rust
Slide::Code { lines: HELLO, steps: &[3, 9], .. }   // 3 lines, then 9, then all 13
Slide::Bullets { items: &[..], steps: &[2, 3], .. } // 2 items, then 3, then all 4
```

Unrevealed rows are laid out and painted at zero opacity, so revealing a step never moves the
content above it. A fresh render at step 0 vs the last step keeps the panel and every visible row
at identical rects (`code_steps_reveal_monotonically_without_reflow`).

Scenes render completed slides, so a step capture rewinds from the finished state:

```sh
target/debug/deck app --scene 04-hello --script scripts/back.json --snap out/hello-0.png --at 2.60 --size 1280x720 --scale 1.5 --settle
```

Step 0 of the code slide, then the second step of the bullet slide:

![first step](docs/step-0.png)

![second step](docs/step-1.png)

Scenes render the **completed** slide, so the deck's own PNG/MP4 exports and the contact sheet show
the final composition. A scripted capture rewinds to any step, and presenters start at step 0 from
the normal state. A slide leaving the stage keeps its revealed rows; only the current slide follows
the step. The counter in the footer reads `03 / 14  2/3` on a stepped slide.

The cursor is a small state machine with tests for the parts that go wrong in decks:

- `the_cursor_visits_every_step_in_order` walks every `(slide, step)` forward, asserts no repeats,
  and checks that rewinding retraces the same path.
- `code_steps_reveal_monotonically_without_reflow` and `bullet_steps_reveal_monotonically` assert
  that every row below the threshold is opaque, every row above is transparent, and the panel and
  first row never move.
- `a_step_survives_a_resize_and_keeps_the_zoom` resizes mid-slide and checks the step, the fit zoom
  and the reveal state.
- `audit_catches_a_malformed_reveal_threshold` rejects thresholds that decrease or exceed the slide.

## Overview

`O` opens a slide picker for the part of a talk that is not linear: Q&A, a detour, a demo that
needs slide 11 again. Arrows move the ring, `Enter` opens, `Esc` closes.

![overview](docs/overview.png)

The rule is deliberate: **linear navigation enters a slide at step 0, a jump from the overview enters
it fully revealed.** During Q&A a presenter wants the finished diagram, not to mash the next key
through its build. `commit_overview` is a separate method from `goto` for exactly that reason, and
`overview_selection_clamps_and_commits_to_a_finished_slide` pins it.

The grid is not thumbnails: each card is the slide's full accessible title at deck type, so it stays
legible at any window size, costs one layout, and reuses the fit zoom.

## Themes

Four presets: `dark` (default), `paper` (warm light), `light` (clean white) and `high-contrast`
(black, white ink, yellow accent). Agents pick a name, not colours: every foreground is
contrast-checked against every background in `cargo test`, for all four presets.

![paper theme](docs/paper.png)

### Brand kits

A deck may point `"theme"` at a JSON brand kit relative to the deck directory instead of a preset
name. The kit requires `schema_version: "1.0"`, a `name`, an optional `extends` preset (default
`dark`), optional `tokens` overriding any of `bg`, `panel`, `line`, `text`, `muted`, `dim`, `accent`,
`good` or `bad` as `#RRGGBB`, an optional `logo` (`src`, `max_height_px` clamped 12..=64, default 22;
`show_on_cover`, default true) and an optional `footer_label` (defaults to the kit name and replaces
`RUNE DECK` in the footer). Text tokens (`text`, `muted`, `accent`, `good`, `bad`) are contrast-gated
against both `bg` and `panel` at WCAG AA 4.5:1; a failing pair is a load error with the measured
ratio (exit 2). Syntax colours keep the inherited preset. The logo is sandboxed and decoded like any
other image, drawn right-aligned to the content margin on every slide (skipped on the cover when
`show_on_cover` is false). See [examples/brand-kit.json](examples/brand-kit.json) and
[examples/brand-deck.json](examples/brand-deck.json):

![brand kit deck](docs/brand.png)

## Scaling

The window can be any size; the deck fits it. A 1920x1200 window scales the artboard to 1920x1080
and letterboxes 60 px top and bottom, with the same pixels as the 1080p export:

![16:10 letterbox](docs/16x10.png)

That is checked, not asserted. `scales_to_fit_every_viewport` covers 720p, 1080p, 16:10, 21:9 and an
800x600 window; `resizing_returns_to_the_same_frame` round-trips the viewport and expects the original
rect; `letterbox_preserves_content_and_bars` exports 1080p and 16:10, verifies every bar pixel is the
deck background, and compares all 1080 content rows; `the_fit_zoom_is_identical_to_the_dpi_export`
requires the two 1920x1080 renders to be byte-identical.

```sh
target/debug/deck app --scene 01-cover --snap out/16x10.png --size 1920x1200 --scale 1 --settle
```

## Verify

```sh
cargo test                        # budgets, containment, navigation, accessibility
cargo run --bin deck -- check examples/agent-deck.json   # the same contract with a report and an exit code
powershell -File scripts/check-pin.ps1
powershell -File scripts/snap-all.ps1   # exports, asserting 1920x1080 per slide
```

`deck check` prints one line on success (and the legacy `deck-check` argv0 alias still works):

```
ok: 14 slides, 0 violations
```

and lists each violation with its slide number otherwise. The full 48-item catalogue audit is
[docs/catalogue.md](docs/catalogue.md). JSON violations also carry an RFC 6901 `pointer`
(`/slides/1/title`) and a short fix `hint`, so an agent can patch the right field; inline markup
findings use `rule_id` `content/unknown_icon` / `content/invalid_math` and included slides add
`source_file` + `source_pointer`. Copy that reads as more than 110 words, repeated bullet terms,
a cover after slide one, an end slide before the last, and decks estimated over thirty minutes
are advisory content findings. `deck build --checksums` also writes the `deck.pdf` BLAKE3 hash
into `BLAKE3SUMS` when `--pdf` is enabled.

## What this run verified

On Windows 11, D3D12, Intel UHD (headless), Rune at `9c93bd2`:

```
$ cargo test
test result: ok. 157 passed (unit: model schema/data/validate/patch, renderers, charts, code,
                            math, rich text, captions, icons, rhythm, grid, PNG diff, media,
                            assets, themes, brand kits, state, fit fixed point, loading, avar,
                            PaneContext keys/geometry, DisplayList capture)
test result: ok. 7 passed   (bin: presenter keys, overview keys, blackout/fullscreen, goto,
                            scenes, single-binary launch dispatch)
test result: ok. 30 passed  (cli: JSON commands, exit codes, diff, patch, bundle, release,
                            compare, batch, import, rhythm, vector PDF, themes, icons, v1.0
                            contract fixtures, missing renderer error)
test result: ok. 20 passed  (features: assertions/freshness, split, bento + style cascade + vars/includes,
                            cards/matrix/callout + inline badges, transitions/reveal presets,
                            custom font packs + variable-weight vector-PDF parity, rich inline
                            vector-PDF parity, inline math copy + STIX vector-PDF parity, RTL
                            direction + DejaVu fallback + ToUnicode parity, include source
                            attribution + bundle roundtrip + bento pane floors, audience variants,
                            visual diff gate, narration, single-file HTML, RFC 6902 patch, schema,
                            golden benchmark, custom-deck errors, invalid executive layouts,
                            brand font missing-glyph violation)
test result: ok. 24 passed  (layout: budgets, artboard, footer, panels, neighbours, containment,
                            engine overflow, a11y names, scaling, steps, overview, images)
test result: ok. 2 passed   (proptest: generated decks and random JSON never panic the contract)
$ cargo run --bin deck -- check examples/agent-deck.json
ok: 14 slides, 0 violations

$ powershell -File scripts/snap-all.ps1
wrote 14 slides to out\slides        # each 1920x1080, 50-140 KB

$ target/debug/deck app --scene 01-cover --script scripts/forward.json --video out/transition.mp4 \
      --fps 120 --video-fps 60 --until-idle 0.4
rune: wrote out/transition.mp4 (270 frames at 120 fps)
```

The windowed app also launches and stays running on the same build (eight seconds, no panic, GPU
on the primary display).

The mid-transition capture (`out/mid-transition.png`) is a scripted `Right` key at t=0.10 captured at
t=0.22: the cover is part-way off-stage and the statement part-way on, which is the spring, not a
hard cut.

The contract fails loudly. A scripted probe applied six deliberate breaks, rebuilt, and required
`deck check` to exit 1 each time:

| Deliberate break | What `deck check` says |
| --- | --- |
| Fifth flow card | `5 flow steps need 1312 pt of width, 1088 available` |
| Fourth cover title line | `cover stack needs 460 pt, 380 available` |
| 400-character code note | `13 code lines and a 3-line note need 571 pt, 556 available` |
| 140-character byline | `cover byline ... exceeds the content width` |
| 50-character comparison row | `... does not fit a comparison card` |
| 119-character slide title | `title ... exceeds the content width` and `bullet list needs 645 pt` |

The first five are locked in as unit tests (`audit_catches_*`), so `cargo test` rejects them without
a GPU or a human.

## Not claimed

- **Bit-identical PNGs across machines.** The export is authoritative for this machine. Rune's own
  golden suite compares layout JSON rather than pixels, and the only pixel oracle in the repo is a
  CPU-vs-GPU drift check with a channel tolerance. Cross-machine goldens would need per-OS captures.
- **Cross-platform.** Only Windows/D3D12 was built and rendered here. The code has no Windows-only
  view path, but that is a design claim, not evidence.
- **Speaker notes, an editor, or collaboration.** This is one talk, rendered natively, with its
  export and verification path wired end to end.

## Two details worth knowing

**Checks read the second frame.** `cargo test` and `deck check` step one settling frame before
reading geometry, and captures use `--settle` for the same reason: assertions and pixels should come
from a committed layout, not the initial one.

**Windows needs a bigger stack.** Rune compiles its uber shader from WGSL at run time, and Naga's
WGSL parser is recursive. A debug build on Windows' 1 MiB main-thread stack overflows before the
parser reaches its own recursion limit, so `build.rs` asks the MSVC linker for a 64 MiB main-thread
reserve (`/STACK:67108864`). Rune's own worker threads use the same size for the same reason. A big
spawned thread is not an option here: winit refuses to create an event loop off the main thread.

## Structure

| File | What it holds |
| --- | --- |
| `src/deck.rs` | Runtime slide/deck model, loading, built-in deck and budget audit |
| `src/model/` | Serde schema, Rune lowering, data binding/assertions, validation, patch, migrate, style cascade, vars/includes |
| `src/render/` | Slide renderers split by chrome, text, data, media, split panes and bento grid |
| `src/cli/` | clap command model and check/build/import/mcp/watch commands |
| `src/theme.rs` | Palette, syntax colours, type scale, spacing and code-panel geometry |
| `src/code.rs` | Syntax tokenizers backed by `rune-highlights` |
| `src/diff.rs` | Unified diff parser (`unidiff`) |
| `src/charts.rs` | Native vector chart renderers (donut, stacked, area, heatmap, waterfall) |
| `src/theme_file.rs` | Brand kit loader and WCAG contrast gate |
| `src/captions.rs` | WebVTT parser/writer and audio duration helper via `vtt` + `AudioClip` |
| `src/math.rs` | Block TeX renderer backed by `latex-rust` + `roxmltree` |
| `src/math_inline.rs` | Inline `$...$` TeX AST to Unicode math copy for STIX Two Math |
| `src/import.rs` | Markdown to deck compiler backed by `pulldown-cmark` |
| `src/asset.rs` | Sandboxed image/media validation and decoding |
| `src/main.rs` | Single `deck` executable: CLI dispatch, native presenter `AppSpec` (state, scenes, keys), legacy `deck-check` gate |
| `src/contract.rs` | The layout contract shared by the CLI, presenter and `deck-check` gate |
| `src/pngdiff.rs` | Deterministic pixel diffs for `deck compare` and `deck diff` |
| `src/model/patch.rs` | RFC 6902 patching via `json-patch` |
| `SKILL.md` | Token-efficient agent skill for Rune Deck workflows |
| `benchmarks/` | Golden RFC prompt, fresh-agent smoke deck, metrics CSV and reference deck |
| `scripts/record-demo.sh` | Reproducible recording/concatenation of the demo videos |
| `scripts/record-everything.sh` | Records the flagship `docs/everything-demo.mp4` showcase covering all 30 layouts and features |
| `scripts/install.sh`, `scripts/install.ps1` | Prebuilt release installers |
| `scripts/linux-headless.sh` | Linux release-binary verification: checks, Lavapipe/Xvfb snapshot, deterministic vector PDFs and cross-platform BLAKE3 goldens (`scripts/vector-pdf-goldens.txt`); verified on Linux with Windows-matching PDF hashes |
| `scripts/cold-start-verify.sh` | Release archive install with SHA256SUMS verification, tampered-archive rejection, `deck init --template architecture-rfc`, strict check and vector PDF build |
| `scripts/agent-smoke.sh` | Checksum-verified release install plus fresh-agent deck gate: 6 slides, strict+rhythm clean, vector PDF and manifest |
| `deck.schema.json` | Generated JSON Schema from `schemars` |
| `examples/agent-deck.json` | A five-slide deck written entirely in JSON |
| `tests/layout.rs`, `tests/features.rs`, `tests/proptest.rs` | Contract, feature and property tests |
| `tests/fixtures/v1.0/` | Frozen v1.0 schema/budgets/version snapshots and stripped brand-font glyph fixture |

## Design notes

- **One artboard, scaled to fit.** Slides are 1280x720 points. The view computes
  `min(window_w / 1280, window_h / 720)` and applies it with `Cx::zoom`, so a 1080p, 16:10, ultrawide
  or 4K window shows the same layout at device resolution, letterboxed in the deck's background. It
  never reflows. Text is re-rasterized rather than upscaled: the 1920x1080 render through zoom 1.5
  is byte-identical to the 1280x720 render at DPI 1.5 (`the_fit_zoom_is_identical_to_the_dpi_export`).
  The fit is also a fixed point: a 1e-5 dead band keeps the commit's second pass from requesting a
  one-ulp different zoom, which would otherwise restart the layout on the next interaction and cut a
  transition. `the_fit_zoom_is_a_fixed_point` covers 3322x929 (the size that exposed it) and
  `fifty_thousand_window_sizes_never_oscillate` sweeps the range.
- **Up to three mounted slides.** Only the current slide and its neighbours exist in the tree. Motion
  between them is a spring on the absolute offset, so a deck of any length costs three slides of
  layout per frame.
- **Copy is data.** Every string, including the comparison tagline, lives in `deck.rs`; the view
  never decides content, which is what makes the audit possible.
- **The audit is conservative.** Text width is estimated at 0.56 em per character for the sans face
  and 0.60 for the mono face, deliberately overestimating so a build fails before a real overflow.

## What this is not

No speaker notes, no editor, no multiplayer. It is one talk, rendered natively, with the export and
verification path wired end to end.

MIT. The bundled DejaVu Sans fallback face for Arabic and Hebrew is distributed under the
Bitstream Vera license; see [assets/DejaVu-LICENSE.txt](assets/DejaVu-LICENSE.txt).
