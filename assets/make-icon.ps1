# Dessine l'icône (D : rond, « JW » et flèche) : icon.ico, icon.rgba (fenêtre) et logo.png.
Add-Type -AssemblyName System.Drawing
$dir = $PSScriptRoot

function New-Icon([int]$n) {
    $bmp = New-Object System.Drawing.Bitmap($n, $n, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.ScaleTransform($n / 160.0, $n / 160.0)
    $g.FillEllipse((New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(31, 58, 95))), 0, 0, 160, 160)

    # Lettres « JW », ajustées à leur cadre
    $text = New-Object System.Drawing.Drawing2D.GraphicsPath
    $text.AddString('JW', (New-Object System.Drawing.FontFamily('Segoe UI')), 1, 100, (New-Object System.Drawing.PointF(0, 0)), [System.Drawing.StringFormat]::GenericTypographic)
    $r = $text.GetBounds()
    $k = 48.0 / $r.Height
    $m = New-Object System.Drawing.Drawing2D.Matrix
    $m.Translate(80 - $r.Width * $k / 2, 28); $m.Scale($k, $k); $m.Translate(-$r.X, -$r.Y)
    $text.Transform($m)
    $g.FillPath([System.Drawing.Brushes]::White, $text)

    $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(127, 209, 255), 12)
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'; $pen.LineJoin = 'Round'
    $g.DrawLine($pen, 80, 90, 80, 128)
    $g.DrawLines($pen, [System.Drawing.PointF[]]@((New-Object System.Drawing.PointF(61, 110)), (New-Object System.Drawing.PointF(80, 129)), (New-Object System.Drawing.PointF(99, 110))))
    $g.Dispose()
    return $bmp
}

$sizes = 16, 24, 32, 48, 64, 128, 256
$pngs = foreach ($n in $sizes) {
    $b = New-Icon $n; $s = New-Object IO.MemoryStream
    $b.Save($s, [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
    , $s.ToArray()
}
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $side = [byte]($sizes[$i] % 256)
    $w.Write($side); $w.Write($side); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$pngs[$i].Length); $w.Write([uint32]$offset)
    $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $w.Write([byte[]]$p) }
[IO.File]::WriteAllBytes("$dir\icon.ico", $out.ToArray())

$b = New-Icon 256
$raw = New-Object byte[] (256 * 256 * 4); $i = 0
for ($y = 0; $y -lt 256; $y++) { for ($x = 0; $x -lt 256; $x++) { $c = $b.GetPixel($x, $y); $raw[$i++] = $c.R; $raw[$i++] = $c.G; $raw[$i++] = $c.B; $raw[$i++] = $c.A } }
[IO.File]::WriteAllBytes("$dir\icon.rgba", $raw)
$b.Save("$dir\logo.png", [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
