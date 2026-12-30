# Draws assets\icon.ico and the images of the Microsoft Store package: a monitor that looks at one side of itself.
Add-Type -AssemblyName System.Drawing

function New-Picture([int]$size) {
    $picture = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $paint = [System.Drawing.Graphics]::FromImage($picture)
    $paint.SmoothingMode = 'AntiAlias'
    $paint.PixelOffsetMode = 'HighQuality'

    # Designed in a square of 16, and fitted to whole pixels: the small ones would be blurry otherwise.
    $scale = $size / 16
    function Get-Pixels([double]$units) { [Math]::Round($units * $scale, [MidpointRounding]::AwayFromZero) }
    function Add-Box([string]$color, [double]$x, [double]$y, [double]$width, [double]$height, [double]$radius) {
        $brush = [System.Drawing.SolidBrush]::new([System.Drawing.ColorTranslator]::FromHtml($color))
        if ($radius -lt 1) {
            $paint.FillRectangle($brush, $x, $y, $width, $height)
            return
        }
        $round = 2 * $radius
        $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
        $path.AddArc($x, $y, $round, $round, 180, 90)
        $path.AddArc($x + $width - $round, $y, $round, $round, 270, 90)
        $path.AddArc($x + $width - $round, $y + $height - $round, $round, $round, 0, 90)
        $path.AddArc($x, $y + $height - $round, $round, $round, 90, 90)
        $path.CloseFigure()
        $paint.FillPath($brush, $path)
    }

    $screen = Get-Pixels 13
    $base = Get-Pixels 14
    $neck = Get-Pixels 6
    $foot = Get-Pixels 3
    Add-Box '#0078d4' $neck ($screen - 1) ($size - 2 * $neck) ($base - $screen + 2) 0
    Add-Box '#0078d4' $foot $base ($size - 2 * $foot) ($size - $base) (0.8 * $scale)
    Add-Box '#4db8ff' 0 0 $size $screen (3 * $scale)
    $eye = Get-Pixels 2
    # Round eyes need more than two pixels.
    $round = if ($eye -gt 2) { $eye / 2 } else { 0 }
    foreach ($x in 7, 12) {
        Add-Box '#0f2b46' (Get-Pixels $x) (Get-Pixels 4) $eye (Get-Pixels 4) $round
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

$images = @{
    'StoreLogo.scale-100' = 50; 'StoreLogo.scale-200' = 100; 'StoreLogo.scale-400' = 200
    'Square150x150Logo.scale-100' = 150; 'Square150x150Logo.scale-200' = 300
    'Square44x44Logo.scale-100' = 44; 'Square44x44Logo.scale-200' = 88
}
# Without these, Windows draws a plate behind the icon.
foreach ($size in 16, 24, 32, 48, 256) { $images["Square44x44Logo.targetsize-${size}_altform-unplated"] = $size }
$assets = Join-Path (Split-Path $PSScriptRoot) 'msix\Assets'
[System.IO.Directory]::CreateDirectory($assets) | Out-Null
foreach ($name in $images.Keys) {
    $picture = New-Picture $images[$name]
    $picture.Save("$assets\$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
    $picture.Dispose()
}
Write-Output "wrote $assets"
