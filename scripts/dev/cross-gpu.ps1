param(
    [string]$Deck = "examples/agent-deck.json",
    [string]$Out = "out/cross-gpu",
    [string]$Hardware = "Intel",
    [string]$Software = "Microsoft Basic Render Driver",
    [int]$MaxDelta = 4
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$deckExe = Join-Path $root 'target\debug\deck.exe'
$outRoot = Join-Path $root $Out

function Render([string]$Adapter, [string]$Dir, [string]$Log) {
    $env:WGPU_ADAPTER_NAME = $Adapter
    $env:RUNE_GPU_LOG = '1'
    # deck build silences its slide children, so probe once directly to record which adapter
    # Rune actually selected, then build the deck under the same environment.
    $env:DECK_FILE = (Resolve-Path $Deck).Path
    $env:DECK_SLIDE = '1'
    & $deckExe app --snap (Join-Path $Dir 'probe.png') --size 1280x720 --scale 1 --settle 2> $Log | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "probe failed on adapter `"$Adapter`" (see $Log)"
    }
    if (-not (Select-String -Path $Log -Pattern ([regex]::Escape($Adapter)) -Quiet)) {
        throw "the log never names adapter `"$Adapter`"; it was not selected"
    }
    & $deckExe build $Deck --out $Dir | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "render failed on adapter `"$Adapter`" (see $Log)"
    }
}

if (-not (Test-Path $deckExe)) {
    Write-Host 'cross-gpu: build target/debug/deck first (cargo build)' -ForegroundColor Red
    exit 2
}

$hwDir = Join-Path $outRoot 'hardware'
$swDir = Join-Path $outRoot 'software'
$hwLog = Join-Path $outRoot 'hardware.log'
$swLog = Join-Path $outRoot 'software.log'
New-Item -ItemType Directory -Force -Path $hwDir, $swDir | Out-Null

$savedAdapter = $env:WGPU_ADAPTER_NAME
$savedLog = $env:RUNE_GPU_LOG
try {
    Render $Hardware $hwDir $hwLog
    Write-Host "cross-gpu: rendered on $Hardware"
    Render $Software $swDir $swLog
    Write-Host "cross-gpu: rendered on $Software"
} finally {
    if ($null -eq $savedAdapter) { Remove-Item Env:WGPU_ADAPTER_NAME -ErrorAction SilentlyContinue }
    else { $env:WGPU_ADAPTER_NAME = $savedAdapter }
    if ($null -eq $savedLog) { Remove-Item Env:RUNE_GPU_LOG -ErrorAction SilentlyContinue }
    else { $env:RUNE_GPU_LOG = $savedLog }
    Remove-Item Env:DECK_FILE -ErrorAction SilentlyContinue
    Remove-Item Env:DECK_SLIDE -ErrorAction SilentlyContinue
}

$hw = Get-ChildItem $hwDir -Filter '*.png' | Where-Object { $_.Name -match '^\d+\.png$' } | Sort-Object Name
$sw = Get-ChildItem $swDir -Filter '*.png' | Where-Object { $_.Name -match '^\d+\.png$' } | Sort-Object Name
if ($hw.Count -eq 0 -or $hw.Count -ne $sw.Count) {
    Write-Host "cross-gpu: expected the same slide count, got $($hw.Count) and $($sw.Count)" -ForegroundColor Red
    exit 1
}

$failed = 0
foreach ($slide in $hw) {
    $other = Join-Path $swDir $slide.Name
    $report = & $deckExe compare $slide.FullName $other --max-delta $MaxDelta --json
    if ($LASTEXITCODE -ne 0) {
        Write-Host ("cross-gpu: {0} differs: {1}" -f $slide.Name, $report) -ForegroundColor Red
        $failed++
        continue
    }
    $metrics = $report | ConvertFrom-Json
    Write-Host ("cross-gpu: {0} max delta {1}, {2} pixel(s) differ" -f $slide.Name, $metrics.max_delta, $metrics.differing)
}

if ($failed -gt 0) {
    Write-Host "cross-gpu: $failed of $($hw.Count) slides exceed delta $MaxDelta" -ForegroundColor Red
    exit 1
}
Write-Host "cross-gpu: $($hw.Count) slides agree within delta $MaxDelta ($Hardware vs $Software)"
exit 0
