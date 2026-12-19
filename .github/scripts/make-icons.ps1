# Generates the fallback tray icons in EzDesign style: dark zinc tile (#18181B), hairline border
# (#3F3F46), pure white number (#FAFAFA), and #E53935 brand accent bar underneath.
# Usage: .\.github\scripts\make-icons.ps1 -OutDir <folder> [-Outline 0|1|2] [-Ink '#RRGGBB']
param([Parameter(Mandatory)] [string]$OutDir, [double]$Outline = 0, [string]$Ink = '#FAFAFA',
      [int[]]$Sizes = @(16, 20, 24, 32, 40, 48, 64),
      [string[]]$Labels = @('1','2','3','4','5','6','7','8','9','+'))
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force $OutDir | Out-Null

$sizes = $Sizes
$labels = $Labels
$bg = [System.Drawing.ColorTranslator]::FromHtml('#18181B')
$border = [System.Drawing.ColorTranslator]::FromHtml('#3F3F46')
$brand = [System.Drawing.ColorTranslator]::FromHtml('#E53935')
$inkColor = [System.Drawing.ColorTranslator]::FromHtml($Ink)

function RoundRect([double]$x, [double]$y, [double]$w, [double]$h, [double]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = [math]::Max(1.0, $r * 2)
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return ,$p
}

function New-IconFrame([string]$text, [int]$s) {
    $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.PixelOffsetMode = 'Half'
    $g.Clear([System.Drawing.Color]::Transparent)

    $m = [math]::Max(0.5, [math]::Round($s * 0.04))
    $r = [math]::Max(2.0, $s * 0.22)
    $side = $s - 2 * $m
    $g.FillPath((New-Object System.Drawing.SolidBrush $bg), (RoundRect $m $m $side $side $r))

    $bw = [math]::Max(1.0, [math]::Round($s / 24.0))
    $pen = [System.Drawing.Pen]::new($border, [single]$bw)
    $g.DrawPath($pen, (RoundRect ($m + $bw / 2) ($m + $bw / 2) ($side - $bw) ($side - $bw) ([math]::Max(1.0, $r - $bw / 2))))
    $pen.Dispose()

    # Centred number slightly above midline to leave room for the brand underline
    $fam = New-Object System.Drawing.FontFamily 'Segoe UI'
    $tp = New-Object System.Drawing.Drawing2D.GraphicsPath
    $tp.AddString($text, $fam, [int][System.Drawing.FontStyle]::Bold, [float]($s * 0.58), (New-Object System.Drawing.PointF 0, 0), [System.Drawing.StringFormat]::GenericTypographic)
    $b = $tp.GetBounds()
    $mx = New-Object System.Drawing.Drawing2D.Matrix
    $mx.Translate(($s - $b.Width) / 2 - $b.X, ($s * 0.43 - $b.Height / 2) - $b.Y)
    $tp.Transform($mx)
    $g.FillPath([System.Drawing.SolidBrush]::new($inkColor), $tp)
    $tp.Dispose(); $fam.Dispose()

    # EzDesign brand red accent bar at bottom
    $barW = $s * 0.42
    $barH = [math]::Max(1.5, $s * 0.095)
    $barX = ($s - $barW) / 2.0
    $barY = $s - $m - $bw - $barH * 1.15
    $g.FillPath([System.Drawing.SolidBrush]::new($brand), (RoundRect $barX $barY $barW $barH ($barH / 2.0)))

    $g.Dispose()
    $data = $bmp.LockBits((New-Object System.Drawing.Rectangle 0, 0, $s, $s), 'ReadOnly', ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb))
    $stride = $data.Stride
    $raw = New-Object byte[] ($stride * $s)
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $raw, 0, $raw.Length)
    $bmp.UnlockBits($data); $bmp.Dispose()

    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter $ms
    $w.Write([uint32]40); $w.Write([int32]$s); $w.Write([int32]($s * 2))
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]0)
    $w.Write([uint32]0); $w.Write([int32]0); $w.Write([int32]0); $w.Write([uint32]0); $w.Write([uint32]0)
    for ($y = $s - 1; $y -ge 0; $y--) { $w.Write($raw, $y * $stride, $s * 4) }
    $maskRow = [int]([math]::Ceiling($s / 32) * 4)
    $w.Write((New-Object byte[] ($maskRow * $s)))
    $w.Flush()
    return ,$ms.ToArray()
}

foreach ($label in $labels) {
    $frames = foreach ($s in $sizes) { ,(New-IconFrame $label $s) }
    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter $ms
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $s = $sizes[$i]; $len = $frames[$i].Length
        $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256)); $w.Write([byte]0); $w.Write([byte]0)
        $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$len); $w.Write([uint32]$offset)
        $offset += $len
    }
    foreach ($f in $frames) { $w.Write($f) }
    $name = if ($label -eq '+') { 'more' } else { $label }
    [System.IO.File]::WriteAllBytes((Join-Path $OutDir "$name.ico"), $ms.ToArray())
}
Get-ChildItem $OutDir -Filter *.ico | Select-Object Name, Length
