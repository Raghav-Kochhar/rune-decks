# Compose out/slides/*.png into one contact sheet at docs/contact-sheet.png.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dir = Join-Path $root "out\slides"
$files = Get-ChildItem -Path $dir -Filter *.png | Sort-Object Name
if ($files.Count -eq 0) { throw "no slides in $dir; run scripts/dev/snap-all.ps1 first" }

$thumbW = 480
$thumbH = 270
$gap = 12
$cols = 3
$rows = [math]::Ceiling($files.Count / $cols)
$sheetW = $cols * $thumbW + ($cols + 1) * $gap
$sheetH = $rows * $thumbH + ($rows + 1) * $gap

$sheet = New-Object System.Drawing.Bitmap $sheetW, $sheetH
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.Clear([System.Drawing.Color]::FromArgb(10, 11, 15))

for ($i = 0; $i -lt $files.Count; $i++) {
    $col = $i % $cols
    $row = [math]::Floor($i / $cols)
    $x = $gap + $col * ($thumbW + $gap)
    $y = $gap + $row * ($thumbH + $gap)
    $img = [System.Drawing.Image]::FromFile($files[$i].FullName)
    $g.DrawImage($img, $x, $y, $thumbW, $thumbH)
    $img.Dispose()
}

$g.Dispose()
$docs = Join-Path $root "docs"
New-Item -ItemType Directory -Force -Path $docs | Out-Null
$target = Join-Path $docs "contact-sheet.png"
$sheet.Save($target, [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()
Write-Host "wrote $target ($sheetW x $sheetH) from $($files.Count) slides"
