param([Parameter(Mandatory=$true)][string]$Archive, [switch]$Uninstall)

$ErrorActionPreference = 'Stop'
if (Get-Process -Name SLDWORKS -ErrorAction SilentlyContinue) { exit 2 }
if (-not $Uninstall -and -not (Test-Path -LiteralPath 'Registry::HKEY_CLASSES_ROOT\SldWorks.Application\CLSID')) { exit 3 }

$payload = Join-Path $PSScriptRoot 'Installer'
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::ExtractToDirectory($Archive, $payload)
$setup = Join-Path $payload 'Setup.ps1'
$arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $setup)
if ($Uninstall) { $arguments += '-Uninstall' }
& (Join-Path $PSHOME 'powershell.exe') @arguments
exit $LASTEXITCODE
