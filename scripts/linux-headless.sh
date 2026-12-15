#!/usr/bin/env sh
# Verify Linux headless behavior with the release binaries and Lavapipe/Xvfb:
# contract checks, strict rhythm gates, deterministic vector PDFs, cross-platform PDF goldens,
# native headless snapshot and inline-markup content violations. Run from the repository root
# after `cargo build --release --locked --bins`.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
DECK_BIN="${DECK_BIN:-target/release/deck}"
OUT="${OUT:-out/linux-headless}"
GOLDENS="${VECTOR_PDF_GOLDENS:-scripts/vector-pdf-goldens.txt}"

export RUNE_GPU_BACKEND="${RUNE_GPU_BACKEND:-vulkan}"
export WGPU_BACKEND="${WGPU_BACKEND:-vulkan}"
if [ -z "${VK_ICD_FILENAMES:-}" ]; then
  for icd in /usr/share/vulkan/icd.d/lvp_icd.x86_64.json /usr/share/vulkan/icd.d/lvp_icd.json; do
    if [ -f "$icd" ]; then
      VK_ICD_FILENAMES="$icd"
      export VK_ICD_FILENAMES
      break
    fi
  done
fi
if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ] && command -v xvfb-run >/dev/null 2>&1; then
  exec xvfb-run -a --server-args="-screen 0 1280x720x24" sh "$0" "$@"
fi
[ -x "$DECK_BIN" ] || {
  echo "missing $DECK_BIN; build with cargo build --release --locked --bins" >&2
  exit 2
}
rm -rf "$OUT"
mkdir -p "$OUT"
echo "uname: $(uname -srm)"
echo "vulkan icd: ${VK_ICD_FILENAMES:-auto}"
echo "system fonts visible to fontconfig: $(fc-list 2>/dev/null | wc -l)"

DECKS="examples/customize-deck.json examples/inline-math-deck.json examples/brand-deck.json examples/rtl-deck.json"
for deck in $DECKS; do
  name=$(basename "$deck" .json)
  "$DECK_BIN" check "$deck" --json > "$OUT/$name-check.json"
  "$DECK_BIN" check "$deck" --strict --rhythm --json > "$OUT/$name-strict.json"
  echo "contract clean: $name"
done

for deck in $DECKS; do
  name=$(basename "$deck" .json)
  for run in a b; do
    "$DECK_BIN" build "$deck" --out "$OUT/$name-$run" \
      --pdf --pdf-mode vector --checksums --json > "$OUT/$name-$run.manifest.json"
    cp "$OUT/$name-$run/deck.pdf" "$OUT/$name-$run.pdf"
  done
  if cmp -s "$OUT/$name-a.pdf" "$OUT/$name-b.pdf"; then
    echo "deterministic vector PDF: $name"
  else
    echo "FAIL: vector PDF differs between runs: $name" >&2
    exit 1
  fi
  actual=$(awk '$2 == "deck.pdf" { print $1; exit }' "$OUT/$name-a/BLAKE3SUMS")
  expected=$(awk -v name="$name" '$1 !~ /^#/ && $2 == name { print $1; exit }' "$GOLDENS")
  if [ -z "$actual" ]; then
    echo "FAIL: no deck.pdf BLAKE3 hash for $name" >&2
    exit 1
  fi
  if [ -n "$expected" ] && [ "$actual" != "$expected" ]; then
    echo "FAIL: $name vector PDF hash $actual != golden $expected" >&2
    exit 1
  fi
  echo "vector PDF golden ok: $name $actual"
done

DECK_FILE=examples/inline-math-deck.json DECK_SLIDE=1 "$DECK_BIN" app \
  --snap "$OUT/inline-math-slide1.png" --at 1 --settle > "$OUT/snap.log" 2>&1
[ -s "$OUT/inline-math-slide1.png" ] || {
  echo "FAIL: deck app --snap produced no PNG" >&2
  cat "$OUT/snap.log" >&2
  exit 1
}
echo "native headless snapshot: $OUT/inline-math-slide1.png ($(wc -c < "$OUT/inline-math-slide1.png") bytes)"

"$DECK_BIN" text examples/inline-math-deck.json --json > "$OUT/inline-math-text.json"
if grep -Fq '$\frac' "$OUT/inline-math-text.json"; then
  echo "FAIL: inline TeX source leaked into deck text" >&2
  exit 1
fi
if ! grep -Fq 'QKᵀ/√(dₖ)' "$OUT/inline-math-text.json"; then
  echo "FAIL: Unicode inline math missing from deck text" >&2
  exit 1
fi
echo "text-only inline math copy ok"

printf '%s\n' '{"version":1,"title":"Bad","slides":[{"type":"bullets","kicker":"K","title":"T","items":[{"term":"A","desc":"[icon:zapp] and $\\frac{1}$"}]}]}' > "$OUT/bad-markup.json"
set +e
"$DECK_BIN" check "$OUT/bad-markup.json" --json > "$OUT/bad-markup-check.json"
code=$?
set -e
if [ "$code" -ne 1 ]; then
  echo "FAIL: invalid inline markup expected exit 1, got $code" >&2
  cat "$OUT/bad-markup-check.json" >&2
  exit 1
fi
grep -q 'content/unknown_icon' "$OUT/bad-markup-check.json" || {
  echo "FAIL: missing content/unknown_icon violation" >&2
  exit 1
}
grep -q 'content/invalid_math' "$OUT/bad-markup-check.json" || {
  echo "FAIL: missing content/invalid_math violation" >&2
  exit 1
}
echo "inline markup content violations ok (exit 1, rule ids present)"

echo "linux headless verification passed"
