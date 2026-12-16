param(
    [Parameter(Mandatory=$true)][string]$ApiFolder,
    [Parameter(Mandatory=$true)][string]$Csc,
    [string]$Rustc = 'rustc.exe',
    [string]$OutputDirectory,
    [string]$StrongNameKey
)

$ErrorActionPreference = 'Stop'
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $PSScriptRoot 'package' }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
$source = Join-Path $PSScriptRoot 'src'
$icons = Join-Path $OutputDirectory 'Icons'
New-Item -ItemType Directory -Path $icons -Force | Out-Null
$references = @('sldworks', 'swpublished', 'swconst') | ForEach-Object {
    '/link:' + (Join-Path $ApiFolder "SolidWorks.Interop.$_.dll")
}
$compile = @('/nologo', '/target:library', '/platform:x64', '/optimize+', '/codepage:65001',
    "/out:$OutputDirectory\PrintSampleOrca.dll", '/reference:System.Windows.Forms.dll',
    '/reference:System.Web.Extensions.dll', '/reference:System.Drawing.dll',
    '/reference:System.IO.Compression.dll', '/reference:System.IO.Compression.FileSystem.dll')
if ($StrongNameKey) { $compile += "/keyfile:$StrongNameKey" }
& $Csc @compile @references (Join-Path $source 'OrcaAddIn.cs') (Join-Path $source 'SlicePresets.cs') (Join-Path $source 'SlicePreview.cs')
if ($LASTEXITCODE -ne 0) { throw 'C# compilation failed.' }
$rustArgs = @('--edition=2021', '-O', '-C', 'target-feature=+crt-static', '-C', 'strip=symbols',
    '-o', (Join-Path $OutputDirectory 'OrcaLauncher.exe'), (Join-Path $source 'orca_launcher.rs'))
& $Rustc @rustArgs
if ($LASTEXITCODE -ne 0) { throw 'Rust compilation failed.' }

Add-Type -AssemblyName System.Drawing
foreach ($size in @(20, 32, 40, 64, 96, 128)) {
    foreach ($strip in @($false, $true)) {
        $width = if ($strip) { 3 * $size } else { $size }
        $bitmap = New-Object System.Drawing.Bitmap($width, $size)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $pen = New-Object Drawing.Pen([Drawing.Color]::FromArgb(14, 138, 124), 1.8)
        $secondary = New-Object Drawing.Pen([Drawing.Color]::FromArgb(52, 94, 114), 1.65)
        try {
            $graphics.SmoothingMode = 'AntiAlias'
            $graphics.ScaleTransform($size / 20.0, $size / 20.0)
            $graphics.DrawLine($pen, 3, 15, 16, 15)
            $graphics.DrawLine($pen, 5, 17, 14, 17)
            $graphics.DrawLine($pen, 9.5, 3, 9.5, 12)
            $graphics.DrawLine($pen, 5.5, 8, 9.5, 12)
            $graphics.DrawLine($pen, 13.5, 8, 9.5, 12)
            if ($strip) {
                foreach ($y in @(5, 10, 15)) { $graphics.DrawLine($secondary, 23, $y, 37, $y) }
                $graphics.DrawEllipse($secondary, 27, 3, 3, 3)
                $graphics.DrawEllipse($secondary, 32, 8, 3, 3)
                $graphics.DrawEllipse($secondary, 25, 13, 3, 3)
                foreach ($y in @(5, 9, 13, 17)) {
                    $graphics.DrawLine($pen, 43, $y, 56, $y)
                }
                $graphics.DrawLine($secondary, 52, 3, 57, 8)
            }
            $prefix = if ($strip) { 'Commands' } else { 'Main' }
            $bitmap.Save((Join-Path $icons ('{0}_{1}.png' -f $prefix, $size)), [Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $secondary.Dispose()
            $pen.Dispose()
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }
}
foreach ($file in @('Install.cmd', 'Uninstall.cmd', 'Setup.ps1', 'README.md')) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination $OutputDirectory -Force
}
