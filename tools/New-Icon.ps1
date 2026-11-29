<#
    Génère l'icône multi-résolution (ICO, images PNG intégrées) et le logo PNG d'Edge Manager
    à partir du dessin vectoriel (bouclier + symbole marche/arrêt).
#>
param([string]$OutDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'assets'))

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase

function New-LogoPng {
    param([int]$Size)
    $small = $Size -le 24
    $stroke = if ($Size -le 16) { 30 } elseif ($Size -le 24) { 27 } elseif ($Size -le 48) { 24 } else { 21 }

    $dv = New-Object System.Windows.Media.DrawingVisual
    $dc = $dv.RenderOpen()
    $scale = $Size / 256.0
    $dc.PushTransform((New-Object System.Windows.Media.ScaleTransform($scale, $scale)))

    $shield = [System.Windows.Media.Geometry]::Parse('M128,12 C162,30 196,38 228,42 L228,118 C228,182 188,226 128,246 C68,226 28,182 28,118 L28,42 C60,38 94,30 128,12 Z')
    $grad = New-Object System.Windows.Media.LinearGradientBrush
    $grad.StartPoint = New-Object System.Windows.Point(0.1, 0)
    $grad.EndPoint = New-Object System.Windows.Point(0.9, 1)
    $grad.GradientStops.Add((New-Object System.Windows.Media.GradientStop([System.Windows.Media.ColorConverter]::ConvertFromString('#3D7BFF'), 0)))
    $grad.GradientStops.Add((New-Object System.Windows.Media.GradientStop([System.Windows.Media.ColorConverter]::ConvertFromString('#2563EB'), 0.45)))
    $grad.GradientStops.Add((New-Object System.Windows.Media.GradientStop([System.Windows.Media.ColorConverter]::ConvertFromString('#0EA5A0'), 1)))
    $dc.DrawGeometry($grad, $null, $shield)

    if (-not $small) {
        $gloss = [System.Windows.Media.Geometry]::Parse('M128,12 C162,30 196,38 228,42 L228,118 C228,130 226.5,141.5 223.6,152.4 C190,120 150,104 100,100 C70,98 46,104 28,112 L28,42 C60,38 94,30 128,12 Z')
        $gg = New-Object System.Windows.Media.LinearGradientBrush
        $gg.StartPoint = New-Object System.Windows.Point(0, 0)
        $gg.EndPoint = New-Object System.Windows.Point(0, 1)
        $gg.GradientStops.Add((New-Object System.Windows.Media.GradientStop([System.Windows.Media.Color]::FromArgb(0x33, 255, 255, 255), 0)))
        $gg.GradientStops.Add((New-Object System.Windows.Media.GradientStop([System.Windows.Media.Color]::FromArgb(0, 255, 255, 255), 1)))
        $dc.DrawGeometry($gg, $null, $gloss)
    }

    $pen = New-Object System.Windows.Media.Pen([System.Windows.Media.Brushes]::White, $stroke)
    $pen.StartLineCap = 'Round'
    $pen.EndLineCap = 'Round'
    $power = [System.Windows.Media.Geometry]::Parse('M157.4,88.7 A54,54 0 1 1 98.6,88.7 M128,66 L128,126')
    $dc.DrawGeometry($null, $pen, $power)
    $dc.Pop()
    $dc.Close()

    $bmp = New-Object System.Windows.Media.Imaging.RenderTargetBitmap($Size, $Size, 96, 96, [System.Windows.Media.PixelFormats]::Pbgra32)
    $bmp.Render($dv)
    $enc = New-Object System.Windows.Media.Imaging.PngBitmapEncoder
    $enc.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($bmp))
    $ms = New-Object System.IO.MemoryStream
    $enc.Save($ms)
    return , $ms.ToArray()
}

if (-not (Test-Path $OutDir)) { New-Item -ItemType Directory -Path $OutDir | Out-Null }

$sizes = @(16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
$images = @()
foreach ($s in $sizes) { $images += , (New-LogoPng $s) }

# Format ICO : ICONDIR + ICONDIRENTRY[] + données PNG
$ico = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($ico)
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32)
    $w.Write([UInt32]$images[$i].Length); $w.Write([UInt32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write($img) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $OutDir 'EdgeManager.ico'), $ico.ToArray())
[IO.File]::WriteAllBytes((Join-Path $OutDir 'logo-512.png'), (New-LogoPng 512))
[IO.File]::WriteAllBytes((Join-Path $OutDir 'logo-256.png'), $images[-1])
Write-Host "  Icône générée : $(Join-Path $OutDir 'EdgeManager.ico') ($($sizes -join ', ') px)"
