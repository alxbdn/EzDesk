# Builds brand\ezdesk.ico (the app icon embedded in EzDesk.exe) from the geometry of brand\ezdesk.svg.
# Each size is drawn from vectors, not scaled down from a bitmap. 16-24 px use a pixel-snapped
# variant: the "Ez" monogram is unreadable there, so the monitor frame and stand carry the logo.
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
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'; $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.Clear([Drawing.Color]::Transparent)
    if ($s -le 32) {
        # Pixel grid: whole-pixel frame edges with 1 px corners cut, a stand two rows below it.
        Tile $g 0 0 $s ($s * 0.22)
        $g.SmoothingMode = 'None'; $g.PixelOffsetMode = 'Default'
        $p = if ($s -le 24) { 1 } else { 2 }
        $fx = [math]::Round($s * 0.19); $fy = [math]::Round($s * 0.20)
        $fw = $s - 2 * $fx; $fh = [math]::Round($s * 0.45)
        $wb = [Drawing.Brushes]::White
        $g.FillRectangle($wb, $fx + 1, $fy, $fw - 2, $p)
        $g.FillRectangle($wb, $fx + 1, $fy + $fh - $p, $fw - 2, $p)
        $g.FillRectangle($wb, $fx, $fy + 1, $p, $fh - 2)
        $g.FillRectangle($wb, $fx + $fw - $p, $fy + 1, $p, $fh - 2)
        $sx = [math]::Round($s * 0.34)
        $g.FillRectangle($wb, $sx, [math]::Round($s * 0.78), $s - 2 * $sx, $p)
        if ($s -ge 24) {
            $g.SmoothingMode = 'AntiAlias'
            $path = New-Object Drawing.Drawing2D.GraphicsPath
            $path.AddString('Ez', (New-Object Drawing.FontFamily 'Segoe UI'), 1, 100, (New-Object Drawing.PointF 0, 0), [Drawing.StringFormat]::GenericTypographic)
            $b = $path.GetBounds(); $k = [math]::Round(($fh - 2 * $p) * 0.55) / $b.Height
            $m = New-Object Drawing.Drawing2D.Matrix
            $m.Translate($s / 2, $fy + $fh / 2); $m.Scale($k, $k); $m.Translate(-($b.X + $b.Width / 2), -($b.Y + $b.Height / 2))
            $path.Transform($m); $g.FillPath($wb, $path)
        }
    } else {
        $u = $s / 100.0
        Tile $g (5 * $u) (5 * $u) (90 * $u) (22 * $u)
        $pen = New-Object Drawing.Pen $white, (4.5 * $u)
        $g.DrawPath($pen, (RoundRect (19 * $u) (22 * $u) (62 * $u) (44 * $u) (9 * $u)))
        $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
        $g.DrawLine($pen, [float](34 * $u), [float](77 * $u), [float](66 * $u), [float](77 * $u))
        $family = try { New-Object Drawing.FontFamily 'Segoe UI Variable Text' } catch { New-Object Drawing.FontFamily 'Segoe UI' }
        $path = New-Object Drawing.Drawing2D.GraphicsPath
        $path.AddString('Ez', $family, 1, 100, (New-Object Drawing.PointF 0, 0), [Drawing.StringFormat]::GenericTypographic)
        $b = $path.GetBounds(); $k = (17.5 * $u) / $b.Height
        $m = New-Object Drawing.Drawing2D.Matrix
        $m.Translate(50 * $u, 44 * $u); $m.Scale($k, $k); $m.Translate(-($b.X + $b.Width / 2), -($b.Y + $b.Height / 2))
        $path.Transform($m); $g.FillPath([Drawing.Brushes]::White, $path)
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
Write-Host "Wrote $Out ($($sizes -join ', ') px)"
