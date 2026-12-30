# Draws assets\icon.ico: someone peeking out, between the corners of a selection.
Add-Type -AssemblyName System.Drawing

function New-Picture([int]$size) {
    $picture = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $paint = [System.Drawing.Graphics]::FromImage($picture)
    $paint.SmoothingMode = 'AntiAlias'
    $paint.PixelOffsetMode = 'HighQuality'

    # Designed in a square of 1024, and fitted to whole pixels: the small ones would be blurry otherwise.
    $scale = $size / 1024
    $stroke = [Math]::Max(1, [Math]::Round(60 * $scale))
    $edge = [Math]::Round(66 * $scale)
    $arm = [Math]::Round(250 * $scale)
    $round = [Math]::Round(220 * $scale)
    $left = [Math]::Round(232 * $scale)
    $top = [Math]::Round(248 * $scale)
    $bottom = [Math]::Round(792 * $scale)
    $eye = [Math]::Max(2, [Math]::Round(120 * $scale))
    $eyeLeft = $size / 2 - $eye - [Math]::Max(2, [Math]::Round(80 * $scale)) / 2
    $eyeTop = [Math]::Floor(476 * $scale)

    $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(0, 120, 212), $stroke)
    # Round ends need more than one pixel.
    if ($stroke -gt 1) { $pen.StartCap = $pen.EndCap = 'Round' }
    $near = $edge + $stroke / 2
    $corner = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $corner.AddLine($near, $edge + $arm, $near, $near + $round / 2)
    $corner.AddArc($near, $near, $round, $round, 180, 90)
    $corner.AddLine($near + $round / 2, $near, $edge + $arm, $near)
    foreach ($flip in @(1, 1), @(-1, 1), @(1, -1), @(-1, -1)) {
        $paint.ResetTransform()
        $paint.TranslateTransform($size / 2, $size / 2)
        $paint.ScaleTransform($flip[0], $flip[1])
        $paint.TranslateTransform(-$size / 2, -$size / 2)
        $paint.DrawPath($pen, $corner)
    }
    $paint.ResetTransform()

    $width = $size - 2 * $left
    $body = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $body.AddArc($left, $top, $width, $width, 180, 180)
    $body.AddLine($left + $width, $bottom, $left, $bottom)
    $body.CloseFigure()
    $paint.FillPath([System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(77, 184, 255)), $body)

    $dark = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(15, 43, 70))
    foreach ($x in $eyeLeft, ($size - $eyeLeft - $eye)) {
        if ($eye -lt 3) {
            $paint.FillRectangle($dark, $x, $eyeTop, $eye, $eye)
        } else {
            $paint.FillEllipse($dark, $x, $eyeTop, $eye, $eye)
        }
    }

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
