#!/usr/bin/env sh
# Record the comprehensive 1920x1080 60 fps product showcase video.
# Covers all 30 layouts, all four themes, charts, diagrams, data binding, code diffs,
# math, bento/cards/matrix, split panes, media, brand fonts, RTL and runtime interactions.
#
# Requires ffmpeg and ffprobe on PATH (or set FFMPEG / FFPROBE).
# Output: docs/everything-demo.mp4
set -eu

FFMPEG="${FFMPEG:-ffmpeg}"
FFPROBE="${FFPROBE:-ffprobe}"
# Debug builds include Rune's keys-overlay feature used by the scripted deck clips;
# build with `cargo build --bins` (or pass APP to a binary that has keys-overlay enabled).
if [ -x target/debug/deck ]; then
  APP="${APP:-target/debug/deck}"
elif [ -x target/debug/deck.exe ]; then
  APP="${APP:-target/debug/deck.exe}"
elif [ -x target/release/deck ]; then
  APP="${APP:-target/release/deck}"
elif [ -x target/release/deck.exe ]; then
  APP="${APP:-target/release/deck.exe}"
else
  echo "record-everything: build deck first (cargo build --bins)" >&2
  exit 2
fi

OUT="${EVERYTHING_OUT:-out/everything}"
rm -rf "$OUT"
mkdir -p "$OUT" docs

CAP="--fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --crf 14"
KEYS="--keys bottom --keys-theme light"

# Static intro, chapter cards and outro from the purpose-built bridge deck.
DECK_FILE=examples/everything-deck.json DECK_SLIDE=1 "$APP" app --video "$OUT/01-intro.mp4" $CAP --duration 3.4
DECK_FILE=examples/everything-deck.json DECK_SLIDE=2 "$APP" app --video "$OUT/02-ch-layouts.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=3 "$APP" app --video "$OUT/04-ch-narrative.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=4 "$APP" app --video "$OUT/06-ch-compose.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=5 "$APP" app --video "$OUT/09-ch-media.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=6 "$APP" app --video "$OUT/11-ch-brand.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=7 "$APP" app --video "$OUT/15-ch-agent.mp4" $CAP --duration 2.1
DECK_FILE=examples/everything-deck.json DECK_SLIDE=8 "$APP" app --video "$OUT/16-outro.mp4" $CAP --duration 3.8

# 01) Data-bound charts, native Mermaid diagrams, math, code diffs and overview.
DECK_FILE=examples/demo-deck.json DECK_SLIDE=3 "$APP" app --script scripts/playback/everything-demo.json \
  --video "$OUT/03-demo.mp4" $CAP $KEYS --duration 45.1

# 02) Narrative layouts, scatter/line charts, image slot, timelines, KPI grid, goto + blackout.
DECK_FILE=examples/capabilities-deck.json DECK_SLIDE=2 "$APP" app --script scripts/playback/everything-capabilities.json \
  --video "$OUT/05-capabilities.mp4" $CAP $KEYS --duration 50.45

# 03) Variables, includes, bento grids, callout, cards, matrix and style cascade overrides.
DECK_FILE=examples/customize-deck.json "$APP" app --script scripts/playback/demo-customize.json \
  --video "$OUT/07-customize.mp4" $CAP $KEYS --duration 22.5

# Split panes (Mermaid + code, bullets + bars) in the light theme.
DECK_FILE=examples/split-deck.json "$APP" app --script scripts/playback/everything-split.json \
  --video "$OUT/08-split.mp4" $CAP $KEYS --duration 10.1

# 04) Native media: poster/video, waveform and WebVTT captions.
DECK_FILE=examples/media-deck.json "$APP" app --script scripts/playback/everything-media.json \
  --video "$OUT/10-media.mp4" $CAP $KEYS --duration 14.2

# 05) Brand kit with Geist fonts, logo, palette and contrast gate.
DECK_FILE=examples/brand-deck.json "$APP" app --script scripts/playback/everything-brand.json \
  --video "$OUT/12-brand.mp4" $CAP $KEYS --duration 10.0

# Arabic + Hebrew RTL, auto/forced direction and mixed bidi isolation.
DECK_FILE=examples/rtl-deck.json "$APP" app --script scripts/playback/everything-rtl.json \
  --video "$OUT/13-rtl.mp4" $CAP $KEYS --duration 13.0

# Inline math in flow + full display math.
DECK_FILE=examples/inline-math-deck.json "$APP" app --script scripts/playback/everything-inline-math.json \
  --video "$OUT/14-inline-math.mp4" $CAP $KEYS --duration 6.6

# Final master: gentle fade in/out on every chapter clip, concat, high-quality H.264.
set -- \
  "$OUT/01-intro.mp4" "$OUT/02-ch-layouts.mp4" "$OUT/03-demo.mp4" "$OUT/04-ch-narrative.mp4" \
  "$OUT/05-capabilities.mp4" "$OUT/06-ch-compose.mp4" "$OUT/07-customize.mp4" "$OUT/08-split.mp4" \
  "$OUT/09-ch-media.mp4" "$OUT/10-media.mp4" "$OUT/11-ch-brand.mp4" "$OUT/12-brand.mp4" \
  "$OUT/13-rtl.mp4" "$OUT/14-inline-math.mp4" "$OUT/15-ch-agent.mp4" "$OUT/16-outro.mp4"
n=$#
inputs=""
filter=""
concat=""
i=0
for f in "$@"; do
  dur=$("$FFPROBE" -v error -show_entries format=duration -of csv=p=0 "$f")
  fade_out=$(awk -v d="$dur" 'BEGIN { s = d - 0.22; if (s < 0) s = 0; printf "%.3f", s }')
  inputs="$inputs -i $f"
  filter="${filter}[${i}:v]fade=t=in:st=0:d=0.22,fade=t=out:st=${fade_out}:d=0.22,format=yuv420p[v${i}];"
  concat="${concat}[v${i}]"
  i=$((i + 1))
done
filter="${filter}${concat}concat=n=${n}:v=1:a=0[v]"
# shellcheck disable=SC2086
"$FFMPEG" -y $inputs -filter_complex "$filter" -map "[v]" \
  -c:v libx264 -preset slow -crf 18 -pix_fmt yuv420p -r 60 -movflags +faststart docs/everything-demo.mp4

if [ "${EVERYTHING_KEEP:-0}" != "1" ]; then
  rm -rf "$OUT"
fi
echo "wrote docs/everything-demo.mp4 ($(wc -c < docs/everything-demo.mp4) bytes)"
