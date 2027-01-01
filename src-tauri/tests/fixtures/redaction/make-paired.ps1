# Draws pairs of pictures that differ only in their made-up secret, across
# fonts, sizes, light and dark, turned text and display scales, for the
# redaction tests (SMO-450). The header in the top 60 px (times the scale) is
# the same in both and is never redacted.
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot 'paired'
New-Item -ItemType Directory -Force $out | Out-Null

function Write-Picture($path, $font, $size, $dark, $turn, $scale, $secret) {
    $bitmap = New-Object System.Drawing.Bitmap ([int](420 * $scale)), ([int](200 * $scale))
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $back = if ($dark) { [System.Drawing.Color]::FromArgb(30, 30, 30) } else { [System.Drawing.Color]::White }
    $graphics.Clear($back)
    $graphics.ScaleTransform($scale, $scale)
    $graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $ink = if ($dark) { [System.Drawing.Brushes]::White } else { [System.Drawing.Brushes]::Black }
    $head = New-Object System.Drawing.Font 'Segoe UI', 22, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
    $graphics.DrawString('Owl redaction test', $head, $ink, 20, 12)
    $body = New-Object System.Drawing.Font $font, $size, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
    $graphics.TranslateTransform(30, 100)
    $graphics.RotateTransform($turn)
    $graphics.DrawString($secret, $body, $ink, 0, 0)
    $graphics.Dispose()
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

#        name             font               size dark   turn scale
$cases = @(
    @('segoe-10',        'Segoe UI',         10, $false,  0, 1.0),
    @('times-16',        'Times New Roman',  16, $false,  0, 1.0),
    @('consolas-24-dark','Consolas',         24, $true,   0, 1.0),
    @('arial-48',        'Arial',            36, $false,  0, 1.0),
    @('segoe-18-turned', 'Segoe UI',         18, $false, -9, 1.0),
    @('georgia-14-dark', 'Georgia',          14, $true,   0, 1.25),
    @('segoe-14-150',    'Segoe UI',         14, $false,  0, 1.5),
    @('calibri-12-200',  'Calibri',          12, $false,  0, 2.0)
)
foreach ($case in $cases) {
    $name, $font, $size, $dark, $turn, $scale = $case
    if ($name -eq 'arial-48') { $size = 48; $first = '4417 8265'; $second = '9052 1146' }
    else { $first = '4417 8265 harbor tulip'; $second = '9052 1146 walnut river' }
    Write-Picture (Join-Path $out "$name-a.png") $font $size $dark $turn $scale $first
    Write-Picture (Join-Path $out "$name-b.png") $font $size $dark $turn $scale $second
}
