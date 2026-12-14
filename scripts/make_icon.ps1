param([string]$Src, [string]$OutDir)
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force $OutDir | Out-Null

$img = [System.Drawing.Bitmap]::FromFile($Src)
$side = [Math]::Max($img.Width, $img.Height)
$bg = $img.GetPixel(2, 2)

# Lienzo cuadrado con el color de fondo de la imagen, imagen centrada.
$sq = New-Object System.Drawing.Bitmap $side, $side, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($sq)
$g.Clear($bg)
$g.DrawImage($img, [int](($side - $img.Width) / 2), [int](($side - $img.Height) / 2), $img.Width, $img.Height)
$g.Dispose(); $img.Dispose()

function Resize([System.Drawing.Bitmap]$bmp, [int]$n) {
    $o = New-Object System.Drawing.Bitmap $n, $n, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $gg = [System.Drawing.Graphics]::FromImage($o)
    $gg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $gg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $gg.DrawImage($bmp, 0, 0, $n, $n)
    $gg.Dispose()
    return ,$o
}

# --- icon.ico (PNG embebido por tamaño) ---
$sizes = 16, 24, 32, 48, 64, 128, 256
$pngs = @()
foreach ($n in $sizes) {
    $b = Resize $sq $n
    $ms = New-Object System.IO.MemoryStream
    $b.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngs += ,$ms.ToArray()
    $b.Dispose(); $ms.Dispose()
}
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = $sizes[$i]
    $dim = if ($n -ge 256) { 0 } else { $n }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$pngs[$i].Length); $w.Write([uint32]$offset)
    $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $w.Write($p) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $OutDir "icon.ico"), $out.ToArray())

# --- icon_64.rgba (para el icono de la ventana en runtime) ---
$b64 = Resize $sq 64
$rgba = New-Object byte[] (64 * 64 * 4)
$k = 0
for ($y = 0; $y -lt 64; $y++) {
    for ($x = 0; $x -lt 64; $x++) {
        $c = $b64.GetPixel($x, $y)
        $rgba[$k++] = $c.R; $rgba[$k++] = $c.G; $rgba[$k++] = $c.B; $rgba[$k++] = $c.A
    }
}
[System.IO.File]::WriteAllBytes((Join-Path $OutDir "icon_64.rgba"), $rgba)
$b64.Dispose(); $sq.Dispose()
"ok bg=$($bg.R),$($bg.G),$($bg.B),$($bg.A)"
