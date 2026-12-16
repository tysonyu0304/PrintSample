param([switch]$Uninstall)

$ErrorActionPreference = 'Stop'
$guid = '{F5BC3FA5-F366-4C2A-BB91-10116B25D69D}'
$key = "HKLM:\SOFTWARE\SOLIDWORKS\AddIns\$guid"
$regasm = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\RegAsm.exe'
$install = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'PrintSampleOrca'
$assembly = Join-Path $install 'PrintSampleOrca.dll'
$sizes = @(20, 32, 40, 64, 96, 128)
$images = @($sizes | ForEach-Object { "Main_$_.png"; "Commands_$_.png" })
$payload = @('PrintSampleOrca.dll', 'OrcaLauncher.exe')

try {
    if (-not [Environment]::Is64BitProcess) { throw 'Run the 64-bit installer on Windows x64.' }
    if (Get-Process -Name SLDWORKS -ErrorAction SilentlyContinue) {
        throw 'Close SOLIDWORKS before installing, updating, or uninstalling the add-in.'
    }
    if (-not (Test-Path -LiteralPath $regasm -PathType Leaf)) {
        throw 'Microsoft .NET Framework 4.x is required.'
    }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $windowsPowerShell = Join-Path $PSHOME 'powershell.exe'
        $arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $PSCommandPath + '"'
        if ($Uninstall) { $arguments += ' -Uninstall' }
        $elevated = Start-Process -FilePath $windowsPowerShell -ArgumentList $arguments -Verb RunAs -Wait -PassThru
        if ($elevated.ExitCode -eq 0) {
            if ($Uninstall) { Write-Host 'PrintSample was uninstalled.' }
            else { Write-Host 'PrintSample was installed. Enable it in SOLIDWORKS under Tools > Add-Ins.' }
        } else {
            Write-Host 'Setup did not finish. Review the result in the administrator window.'
        }
        exit $elevated.ExitCode
    }

    if ($Uninstall) {
        if (Test-Path -LiteralPath $assembly -PathType Leaf) {
            & $regasm $assembly /unregister /nologo
            if ($LASTEXITCODE -ne 0) { throw "COM unregistration failed ($LASTEXITCODE)." }
        }
        if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key }
        foreach ($file in $payload + @('PrintSampleOrca.tlb')) {
            $path = Join-Path $install $file
            if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
        }
        foreach ($file in $images) {
            $path = Join-Path (Join-Path $install 'Icons') $file
            if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
        }
        foreach ($dir in @((Join-Path $install 'Icons'), $install)) {
            if ((Test-Path -LiteralPath $dir -PathType Container) -and
                -not (Get-ChildItem -LiteralPath $dir -Force | Select-Object -First 1)) {
                Remove-Item -LiteralPath $dir
            }
        }
        Write-Host 'Uninstalled. Your OrcaSlicer choice and exported models are still in LocalAppData.'
    } else {
        if (-not (Test-Path -LiteralPath 'Registry::HKEY_CLASSES_ROOT\SldWorks.Application\CLSID')) {
            throw 'Install SOLIDWORKS before installing the add-in.'
        }
        foreach ($file in $payload + @($images | ForEach-Object { "Icons\$_" })) {
            if (-not (Test-Path -LiteralPath (Join-Path $PSScriptRoot $file) -PathType Leaf)) {
                throw "Missing $file. Extract all files from the distribution ZIP before opening Install.cmd."
            }
        }
        $icons = Join-Path $install 'Icons'
        New-Item -ItemType Directory -Path $icons -Force | Out-Null
        foreach ($file in $payload) {
            Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination (Join-Path $install $file) -Force
        }
        foreach ($file in $images) {
            Copy-Item -LiteralPath (Join-Path (Join-Path $PSScriptRoot 'Icons') $file) -Destination (Join-Path $icons $file) -Force
        }
        & $regasm $assembly /codebase /nologo
        if ($LASTEXITCODE -ne 0) { throw "COM registration failed ($LASTEXITCODE)." }
        New-Item -Path $key -Force | Out-Null
        Set-Item -LiteralPath $key -Value 0
        New-ItemProperty -LiteralPath $key -Name 'Title' -PropertyType String -Value 'PrintSample for OrcaSlicer' -Force | Out-Null
        New-ItemProperty -LiteralPath $key -Name 'Description' -PropertyType String -Value 'Export the active SOLIDWORKS part to OrcaSlicer as 3MF.' -Force | Out-Null
        Write-Host 'Installed. Open SOLIDWORKS and enable PrintSample for OrcaSlicer under Tools > Add-Ins.'
    }
} catch {
    Write-Host $_.Exception.Message -ForegroundColor Red
    $elevatedIdentity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $elevatedPrincipal = New-Object Security.Principal.WindowsPrincipal($elevatedIdentity)
    if ($elevatedPrincipal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        Write-Host 'Press Enter to close.'
        [void][Console]::ReadLine()
    }
    exit 1
}
