#!/usr/bin/env sh
# Re-record docs/demo.mp4, docs/showcase-demo.mp4 and docs/media-demo.mp4 from the current build.
# Requires ffmpeg on PATH (or set FFMPEG). Run from the repository root.
set -eu
FFMPEG="${FFMPEG:-ffmpeg}"
APP="target/debug/deck"
OUT="out"
mkdir -p "$OUT"

# Shared capture flags: 1280x720 artboard at 1.5x, visible keycaps anchored bottom-center.
CAP="--fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --keys bottom --keys-theme light"

# 1) Paper demo deck (42 s)
DECK_FILE=examples/demo-deck.json "$APP" app --script scripts/playback/demo.json \
  --video "$OUT/demo-seg1.mp4" $CAP --duration 42

# 2) Chapter cards (0.8 s each; dark, high-contrast, dark, light, paper)
DECK_FILE=examples/chapters-deck.json DECK_THEME=dark DECK_SLIDE=1 "$APP" app \
  --video "$OUT/demo-ch1.mp4" --fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --duration 0.8
DECK_FILE=examples/chapters-deck.json DECK_THEME=high-contrast DECK_SLIDE=2 "$APP" app \
  --video "$OUT/demo-ch2.mp4" --fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --duration 0.8
DECK_FILE=examples/chapters-deck.json DECK_THEME=dark DECK_SLIDE=3 "$APP" app \
  --video "$OUT/demo-ch3.mp4" --fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --duration 0.8
DECK_FILE=examples/chapters-deck.json DECK_THEME=light DECK_SLIDE=4 "$APP" app \
  --video "$OUT/demo-ch4.mp4" --fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --duration 0.8
DECK_FILE=examples/chapters-deck.json DECK_THEME=paper DECK_SLIDE=5 "$APP" app \
  --video "$OUT/demo-ch5.mp4" --fps 60 --video-fps 60 --size 1280x720 --scale 1.5 --duration 0.8

# 3) Brand kit deck (9 s)
DECK_FILE=examples/brand-deck.json "$APP" app --script scripts/playback/demo-brand.json \
  --video "$OUT/demo-seg2.mp4" $CAP --duration 9

# 4) Dark theme mini-tour (3.6 s)
DECK_FILE=examples/exec-deck.json DECK_THEME=dark "$APP" app --script scripts/playback/demo-dark.json \
  --video "$OUT/demo-dark.mp4" $CAP --duration 3.6

# 5) Media deck (18 s)
DECK_FILE=examples/media-deck.json "$APP" app --script scripts/playback/media-demo.json \
  --video "$OUT/demo-seg3.mp4" $CAP --duration 18
cp "$OUT/demo-seg3.mp4" docs/media-demo.mp4

# 6) Split layouts in the light theme (12 s)
DECK_FILE=examples/split-deck.json "$APP" app --script scripts/playback/demo-light.json \
  --video "$OUT/demo-light.mp4" $CAP --duration 12

# 7) Variables, includes, bento grids, cards, matrix and style overrides (22.5 s)
DECK_FILE=examples/customize-deck.json "$APP" app --script scripts/playback/demo-customize.json \
  --video "$OUT/demo-customize.mp4" $CAP --duration 22.5

# 8) Showcase deck (74 s)
DECK_FILE=examples/showcase-deck.json "$APP" app --script scripts/playback/showcase.json \
  --video docs/showcase-demo.mp4 $CAP --duration 74

# 9) Concatenate the eleven 1920x1080 segments into the 111.1 s tour.
"$FFMPEG" -y \
  -i "$OUT/demo-ch1.mp4" -i "$OUT/demo-seg1.mp4" -i "$OUT/demo-ch2.mp4" \
  -i "$OUT/demo-seg2.mp4" -i "$OUT/demo-ch3.mp4" -i "$OUT/demo-dark.mp4" -i "$OUT/demo-seg3.mp4" \
  -i "$OUT/demo-ch4.mp4" -i "$OUT/demo-light.mp4" -i "$OUT/demo-ch5.mp4" -i "$OUT/demo-customize.mp4" \
  -filter_complex "[0:v]fps=60,format=yuv420p[a];[1:v]fps=60,format=yuv420p[b];[2:v]fps=60,format=yuv420p[c];[3:v]fps=60,format=yuv420p[d];[4:v]fps=60,format=yuv420p[e];[5:v]fps=60,format=yuv420p[f];[6:v]fps=60,format=yuv420p[g];[7:v]fps=60,format=yuv420p[h];[8:v]fps=60,format=yuv420p[i];[9:v]fps=60,format=yuv420p[j];[10:v]fps=60,format=yuv420p[k];[a][b][c][d][e][f][g][h][i][j][k]concat=n=11:v=1:a=0[v]" \
  -map "[v]" -c:v libx264 -preset fast -crf 22 -movflags +faststart docs/demo.mp4
