param([string]$Dir, [string]$Out)
Add-Type -AssemblyName System.Drawing
$strips = @(
    @('bottom-centre', 2300, 1598, 754, 80),
    @('bottom-centre-waiting', 2300, 1598, 754, 80),
    @('bottom-left', 2300, 1598, 754, 80),
    @('bottom-small', 2300, 1598, 754, 80),
    @('bottom-small-waiting', 2300, 1598, 754, 80),
    @('bottom-autohide', 2300, 1598, 754, 80),
    @('bottom-autohide-revealed', 2300, 1598, 754, 80),
    @('top', 2300, 0, 754, 80),
    @('top-waiting', 2300, 0, 754, 80)
)
$sides = @(
    @('left', 0, 1200, 220, 478),
    @('left-waiting', 0, 1200, 220, 478),
    @('right', 2834, 1200, 220, 478),
    @('right-waiting', 2834, 1200, 220, 478)
)
$label = 22
$w = 754 + 4 * 224
$h = [Math]::Max($strips.Count * (80 + $label), 478 + $label)
$sheet = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.Clear([System.Drawing.Color]::FromArgb(255, 40, 40, 40))
$font = New-Object System.Drawing.Font 'Segoe UI', 11
$brush = [System.Drawing.Brushes]::White
function Draw([string]$name, [int]$x, [int]$y, [int]$cw, [int]$ch, [int]$dx, [int]$dy) {
    $path = Join-Path $Dir "$name.png"
    $g.DrawString($name, $font, $brush, $dx, $dy)
    if (-not (Test-Path $path)) { return }
    $img = [System.Drawing.Image]::FromFile($path)
    $g.DrawImage($img, (New-Object System.Drawing.Rectangle $dx, ($dy + $label), $cw, $ch), (New-Object System.Drawing.Rectangle $x, $y, $cw, $ch), [System.Drawing.GraphicsUnit]::Pixel)
    $img.Dispose()
}
$y = 0
foreach ($s in $strips) { Draw $s[0] $s[1] $s[2] $s[3] $s[4] 0 $y; $y += 80 + $label }
$x = 758
foreach ($s in $sides) { Draw $s[0] $s[1] $s[2] $s[3] $s[4] $x 0; $x += 224 }
$sheet.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $sheet.Dispose()
"saved $Out"
