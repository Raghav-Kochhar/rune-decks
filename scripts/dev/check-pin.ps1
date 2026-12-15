# Verify the Rune checkout the app is built against is the revision this deck was verified on.
$ErrorActionPreference = "Stop"

$pin = "9c93bd27c9ec5c4f309cf9ef704cd7b8ff34d776"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$src = Join-Path $root "..\rune-src"

if (-not (Test-Path (Join-Path $src ".git"))) {
    throw "no Rune checkout at $src; see README.md"
}

$head = (& git -C $src rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw "git rev-parse failed in $src" }
if ($head -ne $pin) {
    throw "rune-src is at $head, this deck was verified on $pin"
}
Write-Host "rune-src is pinned at $pin"
