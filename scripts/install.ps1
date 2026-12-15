# Install prebuilt Rune Deck binaries from a GitHub release archive.
# Usage: $env:RUNE_DECK_VERSION="v1.0.0"; .\scripts\install.ps1   (default: latest release)
# Offline / mirror options: RUNE_DECK_ARCHIVE, RUNE_DECK_SHA256SUMS, RUNE_DECK_BASE_URL.
param(
  [string]$Repo = $(if ($env:RUNE_DECK_REPO) { $env:RUNE_DECK_REPO } else { "Raghav-Kochhar/rune-decks" }),
  [string]$Version = $(if ($env:RUNE_DECK_VERSION) { $env:RUNE_DECK_VERSION } else { "latest" }),
  [string]$InstallDir = $(if ($env:RUNE_DECK_INSTALL_DIR) { $env:RUNE_DECK_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }),
  [string]$Archive = $(if ($env:RUNE_DECK_ARCHIVE) { $env:RUNE_DECK_ARCHIVE } else { "" }),
  [string]$Sha256Sums = $(if ($env:RUNE_DECK_SHA256SUMS) { $env:RUNE_DECK_SHA256SUMS } else { "" }),
  [string]$BaseUrl = $(if ($env:RUNE_DECK_BASE_URL) { $env:RUNE_DECK_BASE_URL } else { "" })
)
$ErrorActionPreference = "Stop"

if ([Environment]::Is64BitOperatingSystem -and $env:PROCESSOR_ARCHITECTURE -eq "ARM64") {
  $arch = "aarch64"
} else {
  $arch = "x86_64"
}
if ($IsLinux) {
  $os = "unknown-linux-gnu"
} elseif ($IsMacOS) {
  throw "macOS release archives are not published yet; use Linux/Windows or build from source"
} else {
  $os = "pc-windows-msvc"
}
$target = "$arch-$os"

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("rune-deck-install-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  if ($Archive) {
    if (-not (Test-Path -LiteralPath $Archive -PathType Leaf)) { throw "archive not found: $Archive" }
    $archivePath = (Resolve-Path -LiteralPath $Archive).Path
    $asset = Split-Path -Leaf $archivePath
    if ($Sha256Sums) {
      $sumsSource = $Sha256Sums
    } else {
      $sumsSource = Join-Path (Split-Path -Parent $archivePath) "SHA256SUMS"
    }
  } else {
    if ($Version -eq "latest") {
      $headers = @{ "User-Agent" = "rune-deck-install" }
      $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
      $Version = $release.tag_name
      if (-not $Version) { throw "could not resolve the latest release tag for $Repo" }
    }
    $ver = $Version.TrimStart("v")
    $asset = "rune-decks-$ver-$target.zip"
    $base = if ($BaseUrl) { $BaseUrl } else { "https://github.com/$Repo/releases/download/$Version" }
    $base = $base.TrimEnd("/")
    $url = "$base/$asset"
    $archivePath = Join-Path $tmp $asset
    Write-Host "downloading $url"
    Invoke-WebRequest -Uri $url -OutFile $archivePath
    if ($Sha256Sums) {
      $sumsSource = $Sha256Sums
    } else {
      $sumsSource = "$base/SHA256SUMS"
    }
  }

  $sumsPath = Join-Path $tmp "SHA256SUMS"
  if (Test-Path -LiteralPath $sumsSource -PathType Leaf) {
    Copy-Item -LiteralPath $sumsSource -Destination $sumsPath -Force
  } else {
    Invoke-WebRequest -Uri $sumsSource -OutFile $sumsPath
  }
  $pattern = "^([0-9a-fA-F]{64})\s+\*?" + [regex]::Escape($asset) + "$"
  $expected = $null
  foreach ($line in Get-Content -LiteralPath $sumsPath) {
    if ($line -match $pattern) { $expected = $Matches[1].ToLowerInvariant(); break }
  }
  if (-not $expected) { throw "SHA256SUMS has no entry for $asset" }
  $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $archivePath).Hash.ToLowerInvariant()
  if ($actual -ne $expected) {
    throw "checksum mismatch for ${asset}: expected $expected, got $actual"
  }
  Write-Host "verified sha256 $actual for $asset"

  $out = Join-Path $tmp "out"
  Expand-Archive -Path $archivePath -DestinationPath $out -Force
  $innerSums = Join-Path $out "SHA256SUMS"
  if (-not (Test-Path -LiteralPath $innerSums -PathType Leaf)) {
    throw "release archive is missing SHA256SUMS"
  }
  foreach ($line in Get-Content -LiteralPath $innerSums) {
    if (-not $line.Trim()) { continue }
    if ($line -notmatch "^([0-9a-fA-F]{64})\s+(.+)$") { throw "malformed SHA256SUMS line: $line" }
    $expectedInner = $Matches[1].ToLowerInvariant()
    $relative = $Matches[2]
    $file = Join-Path $out $relative
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "missing extracted file: $relative" }
    $actualInner = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    if ($actualInner -ne $expectedInner) { throw "extracted file failed checksum: $relative" }
  }
  Write-Host "verified extracted payload against archive SHA256SUMS"

  New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
  foreach ($name in @("deck.exe", "deck")) {
    $src = Join-Path $out $name
    if (Test-Path -LiteralPath $src -PathType Leaf) { Copy-Item -LiteralPath $src -Destination (Join-Path $InstallDir $name) -Force }
  }
  Write-Host "installed $asset into $InstallDir; add it to PATH if needed"
} finally {
  Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
