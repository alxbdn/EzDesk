# Makes the Microsoft Store, Start menu, and Apps list logos from brand\ezdesk-1080.png.
# The targetsize logos are the frames of brand\ezdesk.ico, so 16-32 px stay on the pixel grid.
# Generates standard scales plus Windows 11 targetsize + unplated variants so the icon renders
# full-bleed without a background plate in the Start menu, Apps list, and taskbar.
# Usage: .\store\make-store-assets.ps1 -OutDir <folder>
param([Parameter(Mandatory)] [string]$OutDir)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force $OutDir | Out-Null
$master = Join-Path (Split-Path $PSScriptRoot) 'brand\ezdesk-1080.png'

function New-Logo([int]$s, [double]$fill, [string]$path) {
    $src = [System.Drawing.Image]::FromFile($master)
    $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $side = [math]::Round($s * $fill); $o = [math]::Floor(($s - $side) / 2)
    $g.DrawImage($src, $o, $o, $side, $side)
    $g.Dispose(); $src.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

# Start menu tile & Store logos (100% and 200% DPI)
New-Logo 150 0.80 (Join-Path $OutDir 'Square150x150Logo.png')
New-Logo 300 0.80 (Join-Path $OutDir 'Square150x150Logo.scale-200.png')
New-Logo 44  1.00 (Join-Path $OutDir 'Square44x44Logo.png')
New-Logo 88  1.00 (Join-Path $OutDir 'Square44x44Logo.scale-200.png')
New-Logo 50  1.00 (Join-Path $OutDir 'StoreLogo.png')
New-Logo 100 1.00 (Join-Path $OutDir 'StoreLogo.scale-200.png')

# Apps list & taskbar targetsize + unplated variants (Windows 10/11 Start & taskbar)
$frames = Join-Path ([IO.Path]::GetTempPath()) "ezdesk-frames-$PID"
New-Item -ItemType Directory -Force $frames | Out-Null
try {
    & (Join-Path (Split-Path $PSScriptRoot) '.github\scripts\make-app-icon.ps1') -Out "$frames\ezdesk.ico" -PreviewDir $frames | Out-Null
    foreach ($sz in @(16, 20, 24, 32, 40, 48, 256)) {
        foreach ($form in '', 'altform-unplated_', 'altform-lightunplated_') {
            Copy-Item "$frames\ezdesk-$sz.png" (Join-Path $OutDir "Square44x44Logo.${form}targetsize-$sz.png")
        }
    }
} finally { Remove-Item $frames -Recurse -Force }

Get-ChildItem $OutDir -Filter *.png | ForEach-Object { "$($_.Name)  $($_.Length) bytes" }
