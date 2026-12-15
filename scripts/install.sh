#!/usr/bin/env sh
# Install prebuilt Rune Deck binaries from a GitHub release archive.
# Usage: RUNE_DECK_VERSION=v1.0.0 sh scripts/install.sh   (default: latest release)
#
# Offline / mirror options:
#   RUNE_DECK_ARCHIVE       local release ZIP to install instead of downloading
#   RUNE_DECK_SHA256SUMS    local or URL checksum manifest (default: sibling SHA256SUMS or <base>/SHA256SUMS)
#   RUNE_DECK_BASE_URL      release download base URL (default: GitHub release download URL)
# Every archive is verified against SHA256SUMS before unpacking, then the extracted payload is
# verified against the SHA256SUMS inside the archive.
set -eu

repo="${RUNE_DECK_REPO:-Raghav-Kochhar/rune-decks}"
version="${RUNE_DECK_VERSION:-latest}"
install_dir="${RUNE_DECK_INSTALL_DIR:-$HOME/.local/bin}"
archive_override="${RUNE_DECK_ARCHIVE:-}"
sums_override="${RUNE_DECK_SHA256SUMS:-}"
base_override="${RUNE_DECK_BASE_URL:-}"

case "$(uname -s)" in
  Linux*)  os="unknown-linux-gnu" ;;
  Darwin*) echo "macOS release archives are not published yet; use Linux/Windows or build from source" >&2; exit 2 ;;
  MINGW*|MSYS*|CYGWIN*) os="pc-windows-msvc" ;;
  *) echo "unsupported OS: $(uname -s)" >&2; exit 2 ;;
esac
case "$(uname -m)" in
  x86_64|amd64) arch="x86_64" ;;
  aarch64|arm64) arch="aarch64" ;;
  *) echo "unsupported architecture: $(uname -m)" >&2; exit 2 ;;
esac
target="${arch}-${os}"

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO- "$1"
  else
    echo "need curl or wget" >&2
    exit 2
  fi
}

fetch_to() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -q "$1" -O "$2"
  else
    echo "need curl or wget" >&2
    exit 2
  fi
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$1" | awk '{print $NF}'
  elif command -v python3 >/dev/null 2>&1; then
    python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1"
  else
    echo "no SHA-256 tool available (need sha256sum, shasum, openssl or python3)" >&2
    exit 2
  fi
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if [ -n "$archive_override" ]; then
  archive="$archive_override"
  asset="$(basename "$archive")"
  if [ ! -f "$archive" ]; then
    echo "archive not found: $archive" >&2
    exit 2
  fi
  if [ -n "$sums_override" ]; then
    sums_source="$sums_override"
  else
    sums_source="$(dirname "$archive")/SHA256SUMS"
  fi
else
  if [ "$version" = "latest" ]; then
    tag="$(fetch "https://api.github.com/repos/${repo}/releases/latest" |
      sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)"
    if [ -z "$tag" ]; then
      echo "could not resolve the latest release tag for ${repo}" >&2
      exit 2
    fi
    version="$tag"
  fi
  ver="${version#v}"
  asset="rune-decks-${ver}-${target}.zip"
  base="${base_override:-https://github.com/${repo}/releases/download/${version}}"
  base="${base%/}"
  url="${base}/${asset}"
  archive="$tmp/$asset"
  echo "downloading ${url}"
  fetch_to "$url" "$archive"
  if [ -n "$sums_override" ]; then
    sums_source="$sums_override"
  else
    sums_source="$tmp/SHA256SUMS"
    fetch_to "${base}/SHA256SUMS" "$sums_source"
  fi
fi

sums_file="$tmp/SHA256SUMS"
if [ -f "$sums_source" ]; then
  cp "$sums_source" "$sums_file"
else
  fetch_to "$sums_source" "$sums_file"
fi
expected="$(awk -v asset="$asset" '{ sub(/\r$/, ""); name=$2; sub(/^\*/, "", name); if (name == asset) { print tolower($1); exit } }' "$sums_file")"
if [ -z "$expected" ]; then
  echo "SHA256SUMS has no entry for ${asset}" >&2
  exit 2
fi
actual="$(sha256_of "$archive" | tr 'A-Z' 'a-z')"
if [ "$actual" != "$expected" ]; then
  echo "checksum mismatch for ${asset}: expected ${expected}, got ${actual}" >&2
  exit 2
fi
echo "verified sha256 ${actual} for ${asset}"

if command -v unzip >/dev/null 2>&1; then
  unzip -q "$archive" -d "$tmp/out"
else
  python3 -m zipfile -e "$archive" "$tmp/out"
fi
if [ ! -f "$tmp/out/SHA256SUMS" ]; then
  echo "release archive is missing SHA256SUMS" >&2
  exit 2
fi
inner_ok=0
if command -v sha256sum >/dev/null 2>&1; then
  if (cd "$tmp/out" && sha256sum -c SHA256SUMS >/dev/null 2>&1); then inner_ok=1; fi
elif command -v shasum >/dev/null 2>&1; then
  if (cd "$tmp/out" && shasum -a 256 -c SHA256SUMS >/dev/null 2>&1); then inner_ok=1; fi
elif command -v python3 >/dev/null 2>&1; then
  if python3 - "$tmp/out" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
for line in (root / 'SHA256SUMS').read_text().splitlines():
    if not line.strip():
        continue
    expected, name = line.split('  ', 1)
    if hashlib.sha256((root / name).read_bytes()).hexdigest() != expected:
        raise SystemExit(1)
PY
  then inner_ok=1; fi
fi
if [ "$inner_ok" -ne 1 ]; then
  echo "extracted files failed SHA256SUMS verification" >&2
  exit 2
fi
echo "verified extracted payload against archive SHA256SUMS"

mkdir -p "$install_dir"
if [ -f "$tmp/out/deck" ]; then
  cp "$tmp/out/deck" "$install_dir/deck"
  chmod +x "$install_dir/deck"
elif [ -f "$tmp/out/deck.exe" ]; then
  cp "$tmp/out/deck.exe" "$install_dir/deck.exe"
fi
echo "installed ${asset} into ${install_dir}; add it to PATH if needed"
