# Render every slide to PNG at 1920x1080, from a deck file or the built-in deck.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$exe = Join-Path $root "target\debug\deck.exe"
if (-not (Test-Path $exe)) {
    throw "build first: cargo build --bin deck (missing $exe)"
}

$deckFile = $env:DECK_FILE
if (-not $deckFile -and (Test-Path "deck.json")) { $deckFile = "deck.json" }
$useDeckFile = $deckFile -and (Test-Path $deckFile)
if ($useDeckFile) {
    $deck = Get-Content $deckFile -Raw | ConvertFrom-Json
    $count = @($deck.slides).Count
    if ($count -eq 0) { throw "$deckFile has no slides" }
    $out = Join-Path $root "out\slides"
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    Remove-Item (Join-Path $out "*.png") -ErrorAction SilentlyContinue
    $env:DECK_FILE = (Resolve-Path $deckFile).Path
    $names = 0..($count - 1) | ForEach-Object { "{0:D2}" -f ($_ + 1) }
    $mode = "deck file $deckFile"
} else {
    $scenes = @(& $exe app --list-scenes)
    if ($LASTEXITCODE -ne 0) { throw "could not list scenes (exit $LASTEXITCODE)" }
    if ($scenes.Count -eq 0) { throw "the binary reported no scenes" }
    $out = Join-Path $root "out\slides"
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    Remove-Item (Join-Path $out "*.png") -ErrorAction SilentlyContinue
    $names = $scenes
    $mode = "built-in scenes"
}

foreach ($name in $names) {
    $png = Join-Path $out "$name.png"
    if ($useDeckFile) {
        $env:DECK_SLIDE = "$([int]$name)"
        & $exe app --snap $png --size 1280x720 --scale 1.5 --settle
    } else {
        & $exe app --scene $name --snap $png --size 1280x720 --scale 1.5 --settle
    }
    if ($LASTEXITCODE -ne 0) { throw "snap failed for $name (exit $LASTEXITCODE)" }
    if (-not (Test-Path $png)) { throw "no file written for $name" }

    $img = [System.Drawing.Image]::FromFile($png)
    $w = $img.Width
    $h = $img.Height
    $img.Dispose()
    if ($w -ne 1920 -or $h -ne 1080) { throw "$name is ${w}x${h}, expected 1920x1080" }
    $bytes = (Get-Item $png).Length
    if ($bytes -lt 10000) { throw "suspiciously small PNG for ${name}: $bytes bytes" }
    Write-Host ("{0,-14} {1}x{2}  {3,8:N0} bytes" -f $name, $w, $h, $bytes)
}

if ($useDeckFile) { Remove-Item Env:DECK_SLIDE -ErrorAction SilentlyContinue }
Write-Host "wrote $($names.Count) slides from $mode to $out"
