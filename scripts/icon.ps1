# Draws assets\icon.ico: a wide monitor with its center zone filled.
Add-Type -AssemblyName System.Drawing

function New-RoundedPath([float]$x, [float]$y, [float]$width, [float]$height, [float]$radius) {
    $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $side = 2 * $radius
    $path.AddArc($x, $y, $side, $side, 180, 90)
    $path.AddArc($x + $width - $side, $y, $side, $side, 270, 90)
    $path.AddArc($x + $width - $side, $y + $height - $side, $side, $side, 0, 90)
    $path.AddArc($x, $y + $height - $side, $side, $side, 90, 90)
    $path.CloseFigure()
    $path
}

function New-Picture([int]$size) {
    $picture = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $paint = [System.Drawing.Graphics]::FromImage($picture)
    $paint.SmoothingMode = 'AntiAlias'
    $paint.PixelOffsetMode = 'HighQuality'

    $stroke = [Math]::Max(2, [Math]::Round($size / 14))
    $height = [Math]::Round($size * 0.62)
    $top = [Math]::Floor(($size - $height) / 2)

    # A middle gray, readable on dark and light taskbars.
    $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(128, 128, 128), $stroke)
    $half = $stroke / 2
    $outline = New-RoundedPath $half ($top + $half) ($size - $stroke) ($height - $stroke) ([Math]::Max(1.5, $size / 10))
    $paint.DrawPath($pen, $outline)

    $gap = [Math]::Max(1, [Math]::Round($size / 20))
    $inset = $stroke + $gap
    $width = [Math]::Round($size * 0.44 / 2) * 2
    $zone = New-RoundedPath (($size - $width) / 2) ($top + $inset) $width ($height - 2 * $inset) ([Math]::Max(0.5, $size / 32))
    $blue = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(0, 120, 212))
    $paint.FillPath($blue, $zone)

    $paint.Dispose()
    $picture
}

# An icon image as Windows has always had them: header, pixels from the bottom up and an empty mask.
function Get-Bitmap([System.Drawing.Bitmap]$picture) {
    $size = $picture.Width
    $stream = [System.IO.MemoryStream]::new()
    $writer = [System.IO.BinaryWriter]::new($stream)
    $writer.Write([int]40)
    $writer.Write([int]$size)
    $writer.Write([int](2 * $size))
    $writer.Write([int16]1)
    $writer.Write([int16]32)
    $writer.Write([byte[]]::new(24))
    for ($y = $size - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $size; $x++) {
            $writer.Write([int]$picture.GetPixel($x, $y).ToArgb())
        }
    }
    $writer.Write([byte[]]::new([Math]::Floor(($size + 31) / 32) * 4 * $size))
    , $stream.ToArray()
}

$sizes = 16, 20, 24, 32, 48, 256
$images = foreach ($size in $sizes) {
    $picture = New-Picture $size
    if ($size -lt 256) {
        , (Get-Bitmap $picture)
    } else {
        $png = [System.IO.MemoryStream]::new()
        $picture.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
        , $png.ToArray()
    }
    $picture.Dispose()
}

$file = [System.IO.MemoryStream]::new()
$writer = [System.IO.BinaryWriter]::new($file)
$writer.Write([int16]0)
$writer.Write([int16]1)
$writer.Write([int16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $side = [byte]($sizes[$i] % 256)
    $writer.Write($side)
    $writer.Write($side)
    $writer.Write([int16]0)
    $writer.Write([int16]1)
    $writer.Write([int16]32)
    $writer.Write([int]$images[$i].Length)
    $writer.Write([int]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) {
    $writer.Write([byte[]]$image)
}

$path = Join-Path (Split-Path $PSScriptRoot) 'assets\icon.ico'
[System.IO.File]::WriteAllBytes($path, $file.ToArray())
Write-Output "wrote $path"
