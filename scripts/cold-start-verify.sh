#!/usr/bin/env sh
# Cold-start verification from a release archive:
#   checksum-verified install -> deck init --template architecture-rfc
#   -> deck check --strict -> deck build --pdf --pdf-mode vector.
# Also proves a tampered archive is rejected before anything is installed.
#
# Usage:
#   COLD_ARCHIVE=dist/release/rune-decks-1.0.0-x86_64-unknown-linux-gnu.zip \
#   COLD_SUMS=dist/release/SHA256SUMS sh scripts/cold-start-verify.sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ] && command -v xvfb-run >/dev/null 2>&1; then
  exec xvfb-run -a --server-args="-screen 0 1280x720x24" sh "$0" "$@"
fi
cd "$ROOT"
ARCHIVE="${COLD_ARCHIVE:-}"
SUMS="${COLD_SUMS:-}"
OUT="${COLD_OUT:-out/cold-start}"
if [ -z "$ARCHIVE" ]; then
  echo "missing COLD_ARCHIVE (release ZIP path)" >&2
  exit 2
fi
if [ ! -f "$ARCHIVE" ]; then
  echo "archive not found: $ARCHIVE" >&2
  exit 2
fi
if [ -z "$SUMS" ]; then
  SUMS="$(dirname "$ARCHIVE")/SHA256SUMS"
fi
if [ ! -f "$SUMS" ]; then
  echo "checksum manifest not found: $SUMS" >&2
  exit 2
fi
ARCHIVE="$(CDPATH= cd -- "$(dirname -- "$ARCHIVE")" && pwd)/$(basename -- "$ARCHIVE")"
SUMS="$(CDPATH= cd -- "$(dirname -- "$SUMS")" && pwd)/$(basename -- "$SUMS")"

rm -rf "$OUT"
mkdir -p "$OUT/work"
OUT="$(CDPATH= cd -- "$OUT" && pwd)"
INSTALL_DIR="${COLD_INSTALL_DIR:-$OUT/bin}"
mkdir -p "$INSTALL_DIR"
INSTALL_DIR="$(CDPATH= cd -- "$INSTALL_DIR" && pwd)"

# 1) Successful verified install.
if ! RUNE_DECK_ARCHIVE="$ARCHIVE" RUNE_DECK_SHA256SUMS="$SUMS" RUNE_DECK_INSTALL_DIR="$INSTALL_DIR" \
  sh scripts/install.sh > "$OUT/install.log" 2>&1; then
  cat "$OUT/install.log" >&2
  exit 1
fi
cat "$OUT/install.log"
DECK="$INSTALL_DIR/deck"
if [ ! -x "$DECK" ] && [ -x "$DECK.exe" ]; then
  DECK="$DECK.exe"
fi
if [ ! -x "$DECK" ]; then
  echo "FAIL: installer did not place deck in $INSTALL_DIR" >&2
  exit 1
fi

# 2) Tampered archive must fail checksum verification without installing binaries.
mkdir -p "$OUT/tampered"
TAMPERED="$OUT/tampered/$(basename -- "$ARCHIVE")"
cp "$ARCHIVE" "$TAMPERED"
printf 'x' >> "$TAMPERED"
TAMPER_DIR="$OUT/tampered-bin"
if RUNE_DECK_ARCHIVE="$TAMPERED" RUNE_DECK_SHA256SUMS="$SUMS" RUNE_DECK_INSTALL_DIR="$TAMPER_DIR" \
  sh scripts/install.sh > "$OUT/tamper.log" 2>&1; then
  echo "FAIL: installer accepted a tampered archive" >&2
  exit 1
fi
if [ -e "$TAMPER_DIR/deck" ] || [ -e "$TAMPER_DIR/deck.exe" ]; then
  echo "FAIL: tampered archive installed binaries" >&2
  exit 1
fi
if ! grep -qi "checksum mismatch" "$OUT/tamper.log"; then
  echo "FAIL: tampered archive failed for an unexpected reason" >&2
  cat "$OUT/tamper.log" >&2
  exit 1
fi
echo "tampered archive rejected before install"

# 3) Cold-start authoring flow with the installed binaries only.
cd "$OUT/work"
"$DECK" init --out deck.json --template architecture-rfc > "$OUT/init.log"
if ! grep -q '"schema_version": "1.0"' deck.json; then
  echo "FAIL: architecture-rfc template did not emit schema_version 1.0" >&2
  exit 1
fi
"$DECK" check deck.json --strict --json > "$OUT/check.json"
if ! grep -q '"ok":true' "$OUT/check.json"; then
  echo "FAIL: architecture-rfc did not pass strict check" >&2
  cat "$OUT/check.json" >&2
  exit 1
fi
"$DECK" build deck.json --out build --pdf --pdf-mode vector --checksums --json > "$OUT/build.json"
if [ ! -s build/deck.pdf ]; then
  echo "FAIL: vector PDF build produced no deck.pdf" >&2
  exit 1
fi
if ! grep -q '"schema": "1.0"' build/manifest.json; then
  echo "FAIL: build manifest did not record schema 1.0" >&2
  exit 1
fi
if ! grep -q '"pdf_mode": "vector"' build/manifest.json; then
  echo "FAIL: build manifest did not record vector PDF mode" >&2
  exit 1
fi
if ! grep -q 'deck.pdf' build/BLAKE3SUMS; then
  echo "FAIL: BLAKE3SUMS missing deck.pdf hash" >&2
  exit 1
fi
echo "cold-start verification passed: $("$DECK" --version), schema 1.0, vector PDF $(wc -c < build/deck.pdf) bytes"
