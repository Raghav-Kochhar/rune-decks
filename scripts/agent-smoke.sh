#!/usr/bin/env sh
# Fresh-agent smoke test: verify a deck authored from SKILL.md + the release binary alone
# through a checksum-verified install from the release archive.
#   verified install -> deck inspect/list -> strict+rhythm check -> vector PDF build
# The default deck (`benchmarks/agent-smoke-deck.json`) is the output of a fresh agent given
# only SKILL.md and `deck` in an empty sandbox.
#
# Usage:
#   AGENT_SMOKE_ARCHIVE=dist/release/rune-decks-1.0.0-x86_64-unknown-linux-gnu.zip \
#   AGENT_SMOKE_SUMS=dist/release/SHA256SUMS sh scripts/agent-smoke.sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ] && command -v xvfb-run >/dev/null 2>&1; then
  exec xvfb-run -a --server-args="-screen 0 1280x720x24" sh "$0" "$@"
fi
cd "$ROOT"
ARCHIVE="${AGENT_SMOKE_ARCHIVE:-}"
if [ -z "$ARCHIVE" ]; then
  version="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)"
  case "$(uname -s)" in
    Linux*) ARCHIVE="dist/release/rune-decks-${version}-x86_64-unknown-linux-gnu.zip" ;;
    MINGW*|MSYS*|CYGWIN*) ARCHIVE="dist/release/rune-decks-${version}-x86_64-pc-windows-msvc.zip" ;;
    *) echo "set AGENT_SMOKE_ARCHIVE (no default for $(uname -s))" >&2; exit 2 ;;
  esac
fi
if [ ! -f "$ARCHIVE" ]; then
  echo "archive not found: $ARCHIVE" >&2
  exit 2
fi
SUMS="${AGENT_SMOKE_SUMS:-$(dirname "$ARCHIVE")/SHA256SUMS}"
if [ ! -f "$SUMS" ]; then
  echo "checksum manifest not found: $SUMS" >&2
  exit 2
fi
DECK_SRC="${AGENT_SMOKE_DECK:-benchmarks/agent-smoke-deck.json}"
if [ ! -f "$DECK_SRC" ]; then
  echo "agent smoke deck not found: $DECK_SRC" >&2
  exit 2
fi
OUT="${AGENT_SMOKE_OUT:-out/agent-smoke}"
ARCHIVE="$(CDPATH= cd -- "$(dirname -- "$ARCHIVE")" && pwd)/$(basename -- "$ARCHIVE")"
SUMS="$(CDPATH= cd -- "$(dirname -- "$SUMS")" && pwd)/$(basename -- "$SUMS")"
DECK_SRC="$(CDPATH= cd -- "$(dirname -- "$DECK_SRC")" && pwd)/$(basename -- "$DECK_SRC")"

rm -rf "$OUT"
mkdir -p "$OUT/work"
OUT="$(CDPATH= cd -- "$OUT" && pwd)"
INSTALL_DIR="$OUT/bin"
mkdir -p "$INSTALL_DIR"

if ! RUNE_DECK_ARCHIVE="$ARCHIVE" RUNE_DECK_SHA256SUMS="$SUMS" RUNE_DECK_INSTALL_DIR="$INSTALL_DIR" \
  sh scripts/install.sh > "$OUT/install.log" 2>&1; then
  cat "$OUT/install.log" >&2
  exit 1
fi
DECK="$INSTALL_DIR/deck"
if [ ! -x "$DECK" ] && [ -x "$DECK.exe" ]; then
  DECK="$DECK.exe"
fi
if [ ! -x "$DECK" ]; then
  echo "FAIL: installer did not place deck in $INSTALL_DIR" >&2
  exit 1
fi

# Run in a clean work directory containing only the authored deck.
cd "$OUT/work"
cp "$DECK_SRC" deck.json
if ! "$DECK" list deck.json --json > "$OUT/list.json"; then
  echo "FAIL: smoke deck could not be listed" >&2
  cat "$OUT/list.json" >&2
  exit 1
fi
slide_count="$(grep -oF '"index":' "$OUT/list.json" | wc -l | tr -d ' ')"
if [ "$slide_count" != "6" ]; then
  echo "FAIL: smoke deck has $slide_count slides, expected 6" >&2
  cat "$OUT/list.json" >&2
  exit 1
fi
if ! "$DECK" check deck.json --strict --rhythm --json > "$OUT/check.json"; then
  echo "FAIL: smoke deck check exited non-zero" >&2
  cat "$OUT/check.json" >&2
  exit 1
fi
for expect in '"ok":true' '"slides":6' '"violations":[]' '"warnings":[]' '"rhythm":[]'; do
  if ! grep -qF "$expect" "$OUT/check.json"; then
    echo "FAIL: smoke deck check missing $expect" >&2
    cat "$OUT/check.json" >&2
    exit 1
  fi
done
"$DECK" build deck.json --out build --pdf --pdf-mode vector --checksums --json > "$OUT/build.json"
if [ ! -s build/deck.pdf ]; then
  echo "FAIL: smoke deck vector PDF build produced no deck.pdf" >&2
  exit 1
fi
if ! grep -q '"schema": "1.0"' build/manifest.json; then
  echo "FAIL: smoke deck manifest did not record schema 1.0" >&2
  exit 1
fi
if ! grep -q '"pdf_mode": "vector"' build/manifest.json; then
  echo "FAIL: smoke deck manifest did not record vector PDF mode" >&2
  exit 1
fi
if ! grep -q 'deck.pdf' build/BLAKE3SUMS; then
  echo "FAIL: smoke deck BLAKE3SUMS missing deck.pdf hash" >&2
  exit 1
fi
if [ ! -s build/01.png ] || [ ! -s build/06.png ]; then
  echo "FAIL: smoke deck native slides 01/06 missing" >&2
  exit 1
fi
echo "agent smoke passed: $("$DECK" --version), 6 slides, strict+rhythm clean, vector PDF $(wc -c < build/deck.pdf) bytes, $(ls build/*.png | wc -l | tr -d ' ') slides rendered"
