param(
    [string]$Rev = "",
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$rune = (Resolve-Path (Join-Path $root '..\rune-src')).Path
$deck = Join-Path $root 'examples\agent-deck.json'
$deckExe = Join-Path $root 'target\debug\deck.exe'

function Stop-Harness([string]$Message) {
    Write-Host "upgrade: $Message" -ForegroundColor Red
    exit 1
}

function Get-Pin {
    $text = Get-Content (Join-Path $root 'src\deck.rs') -Raw
    $match = [regex]::Match($text, 'RUNE_REV: &str = "([0-9a-f]{40})"')
    if (-not $match.Success) { Stop-Harness 'RUNE_REV not found in src/deck.rs' }
    $match.Groups[1].Value
}

$pinned = Get-Pin
$head = (& git -C $rune rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { Stop-Harness 'cannot read the rune-src checkout' }

if ($Check) {
    if ($head -ne $pinned) {
        Stop-Harness "rune-src HEAD $head does not match RUNE_REV $pinned"
    }
    Write-Host "upgrade: HEAD and RUNE_REV agree at $pinned"
} else {
    if ($Rev -notmatch '^[0-9a-f]{40}$') {
        Stop-Harness 'pass -Rev as a full 40-character commit hash, or use -Check'
    }
    if ($head -ne $pinned) {
        Stop-Harness "rune-src is at $head but the tool pins $pinned; check out the pin first"
    }
    if ($Rev -eq $pinned) {
        Stop-Harness "rune-src is already at $Rev"
    }
}

& cargo build --manifest-path (Join-Path $root 'Cargo.toml') --quiet --bin deck
if ($LASTEXITCODE -ne 0) { Stop-Harness 'baseline build failed' }

# Golden pixels from the current pin, named by stable slide id.
$goldens = Join-Path $root "out\upgrade\$pinned-goldens"
& $deckExe build $deck --out (Join-Path $root 'out\upgrade\baseline') --goldens $goldens --update-goldens --json | Out-Null
if ($LASTEXITCODE -ne 0) { Stop-Harness 'baseline render failed' }
Write-Host "upgrade: baseline goldens written to $goldens"

if (-not $Check) {
    & git -C $rune checkout --quiet $Rev
    if ($LASTEXITCODE -ne 0) { Stop-Harness "cannot check out $Rev" }

    $source = Join-Path $root 'src\deck.rs'
    $text = Get-Content $source -Raw
    $updated = $text.Replace($pinned, $Rev)
    if ($updated -eq $text) { Stop-Harness 'RUNE_REV replacement made no change' }
    Set-Content -Path $source -Value $updated -NoNewline
    Write-Host "upgrade: rune-src $pinned -> $Rev; RUNE_REV updated"

    & cargo build --manifest-path (Join-Path $root 'Cargo.toml') --quiet --bin deck
    if ($LASTEXITCODE -ne 0) { Stop-Harness "build failed at $Rev (pin left at the new revision for review)" }

    & cargo test --manifest-path (Join-Path $root 'Cargo.toml') --quiet
    if ($LASTEXITCODE -ne 0) { Stop-Harness "tests failed at $Rev (pin left at the new revision for review)" }
}

$after = Join-Path $root 'out\upgrade\after'
& $deckExe build $deck --out $after --goldens $goldens --json | Out-Null
if ($LASTEXITCODE -ne 0) { Stop-Harness 'pixel goldens differ from the baseline; inspect the images' }
Write-Host "upgrade: $(Split-Path -Leaf $after) matches every baseline PNG"

& $deckExe check $deck | Out-Null
if ($LASTEXITCODE -ne 0) { Stop-Harness 'deck check failed' }
& $deckExe app --list-scenes | Out-Null
if ($LASTEXITCODE -ne 0) { Stop-Harness 'built-in scene list failed' }

if ($Check) {
    Write-Host "upgrade: self-check passed at $pinned"
} else {
    Write-Host "upgrade: $pinned -> $Rev passed; review the diff and commit"
}
exit 0
