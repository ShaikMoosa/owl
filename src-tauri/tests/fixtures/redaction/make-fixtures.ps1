# Draws the two pictures the redaction recovery tests read. Every word in them
# is made up. They differ only in what is to be redacted.
Add-Type -AssemblyName System.Drawing

function Write-Fixture($name, $account, $password) {
    $bitmap = New-Object System.Drawing.Bitmap 720, 240
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.Clear([System.Drawing.Color]::White)
    $graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $font = New-Object System.Drawing.Font 'Segoe UI', 30, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
    $ink = [System.Drawing.Brushes]::Black
    $graphics.DrawString('Owl redaction test', $font, $ink, 30, 20)
    $graphics.DrawString("Account $account", $font, $ink, 30, 100)
    $graphics.DrawString("Password $password", $font, $ink, 30, 160)
    $graphics.Dispose()
    $bitmap.Save((Join-Path $PSScriptRoot $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

Write-Fixture 'secret-a.png' '4417 8265 3901 7742' 'harbor tulip seven'
Write-Fixture 'secret-b.png' '9052 1146 6683 2209' 'walnut river nine'
