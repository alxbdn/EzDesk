# Builds brand\ezdesk.ico (the app icon embedded in EzDesk.exe) from the geometry of brand\ezdesk.svg.
# Also draws brand\ezdesk-128.png (reports) and brand\ezdesk-1080.png (Store) next to it.
# Each size is drawn from vectors, not scaled down from a bitmap. 16-32 px use a pixel-snapped
# variant, because the dots under the screen blur there.
# Usage: .\.github\scripts\make-app-icon.ps1 [-Out brand\ezdesk.ico] [-PreviewDir <folder>]
param([string]$Out, [string]$PreviewDir)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path (Split-Path $PSScriptRoot)
if (-not $Out) { $Out = Join-Path $root 'brand\ezdesk.ico' }
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$red = [Drawing.ColorTranslator]::FromHtml('#E53935')
$darkRed = [Drawing.ColorTranslator]::FromHtml('#B71C1C')
$white = [Drawing.Color]::White

function RoundRect([double]$x, [double]$y, [double]$w, [double]$h, [double]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = [math]::Max(0.5, $r * 2)
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return ,$p
}

function Tile([Drawing.Graphics]$g, [double]$x, [double]$y, [double]$w, [double]$r) {
    $brush = New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.PointF $x, $y), (New-Object Drawing.PointF ($x + $w), ($y + $w)), $red, $darkRed
    $g.FillPath($brush, (RoundRect $x $y $w $w $r))
}

function Frame([int]$s) {
    $bmp = New-Object Drawing.Bitmap $s, $s, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([Drawing.Color]::Transparent)
    Tile $g 0 0 $s ($s * 112 / 512)
    $wb = [Drawing.Brushes]::White
    if ($s -le 32) {
        # Pixel grid: whole-pixel screen edges, and a pager of whole pixels mirrored around the centre.
        $d = if ($s -lt 28) { 2 } else { 3 }
        $gap = if ($s -lt 24) { 1 } else { 2 }
        $x = [math]::Round($s * 0.11); $y = [math]::Round($s * 0.15); $h = [math]::Round($s * 0.5)
        $g.FillPath($wb, (RoundRect $x $y ($s - 2 * $x) $h ($s * 0.11)))
        $pill = 2 * [math]::Round($s * 0.12)
        $px = ($s - $pill) / 2; $py = $y + $h + $gap
        $side = $gap + $d
        $g.SmoothingMode = 'None'; $g.PixelOffsetMode = 'Default'
        $g.FillRectangle($wb, [int]$px, [int]$py, [int]$pill, $d)
        $g.FillRectangle($wb, [int]($px - $side), [int]$py, $d, $d)
        $g.FillRectangle($wb, [int]($px + $pill + $gap), [int]$py, $d, $d)
    } else {
        $u = $s / 512.0
        $g.FillPath($wb, (RoundRect (56 * $u) (76 * $u) (400 * $u) (260 * $u) (64 * $u)))
        $g.FillPath($wb, (RoundRect (196 * $u) (386 * $u) (120 * $u) (40 * $u) (20 * $u)))
        $g.FillEllipse($wb, [float](116 * $u), [float](386 * $u), [float](40 * $u), [float](40 * $u))
        $g.FillEllipse($wb, [float](356 * $u), [float](386 * $u), [float](40 * $u), [float](40 * $u))
    }
    $g.Dispose()
    return $bmp
}

$frames = foreach ($s in $sizes) {
    $bmp = Frame $s
    if ($PreviewDir) { New-Item -ItemType Directory -Force $PreviewDir | Out-Null; $bmp.Save((Join-Path $PreviewDir "ezdesk-$s.png"), [Drawing.Imaging.ImageFormat]::Png) }
    $ms = New-Object IO.MemoryStream; $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    ,@($s, $ms.ToArray())
}

# ICO container: header, one directory entry per size, then the PNG-compressed images.
$ico = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $ico
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($f in $frames) {
    $s = $f[0]; $data = $f[1]
    $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$data.Length); $w.Write([uint32]$offset)
    $offset += $data.Length
}
foreach ($f in $frames) { $w.Write([byte[]]$f[1]) }
[IO.File]::WriteAllBytes($Out, $ico.ToArray())
foreach ($s in 128, 1080) {
    $bmp = Frame $s
    $bmp.Save((Join-Path (Split-Path $Out) "ezdesk-$s.png"), [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
Write-Host "Wrote $Out ($($sizes -join ', ') px)"
