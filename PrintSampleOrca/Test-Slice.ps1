param(
    [Parameter(Mandatory=$true)][string]$Package,
    [Parameter(Mandatory=$true)][string]$Orca,
    [Parameter(Mandatory=$true)][string]$Sample,
    [Parameter(Mandatory=$true)][string]$Output,
    [switch]$OpenPreview
)

$ErrorActionPreference = 'Stop'
$job = [IO.Path]::Combine([IO.Path]::GetFullPath($Output), [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $job | Out-Null
$inputFile = [IO.Path]::Combine($job, 'Test Cuboid.3mf')
Copy-Item -LiteralPath $Sample -Destination $inputFile
$orcaPath = [IO.Path]::GetFullPath($Orca)
$bbl = Join-Path (Split-Path -Parent $orcaPath) 'resources\profiles\BBL'
if (-not (Test-Path -LiteralPath (Join-Path $bbl 'machine'))) {
    $bbl = Join-Path $env:APPDATA 'OrcaSlicer\system\BBL'
}
$selection = [IO.Path]::Combine($job, 'preset-test.txt')
[IO.File]::WriteAllLines($selection, @(
    "$bbl\machine\Bambu Lab P1S 0.4 nozzle.json",
    "$bbl\process\0.20mm Standard @BBL X1C.json",
    "$bbl\filament\Bambu PLA Basic @BBL X1C.json"
))
if (-not (Test-Path -LiteralPath (Join-Path $bbl 'machine'))) {
    $snapshot = Join-Path $job 'SavedSlicePresets'
    New-Item -ItemType Directory -Path $snapshot | Out-Null
    foreach ($kind in 'machine','process','filament') {
        $preset = Join-Path (Split-Path -Parent $Sample) "$kind.json"
        Copy-Item -LiteralPath $preset -Destination $snapshot
    }
}

$dll = [IO.Path]::Combine([IO.Path]::GetFullPath($Package), 'PrintSampleOrca.dll')
$assembly = [Reflection.Assembly]::LoadFrom($dll)
$type = $assembly.GetType('PrintSampleOrca.SlicePresets', $true)
$load = $type.GetMethod('Load', [Reflection.BindingFlags]'Static,NonPublic')
$write = $type.GetMethod('WriteJob', [Reflection.BindingFlags]'Instance,NonPublic')
$presets = $load.Invoke($null, @($selection, $orcaPath))
if ($null -eq $presets) { throw 'The test P1S preset combination was rejected.' }
$write.Invoke($presets, @($job))

$addin = $assembly.GetType('PrintSampleOrca.OrcaAddIn', $true)
$start = $addin.GetMethod('StartLauncherProcess', [Reflection.BindingFlags]'Static,NonPublic')
$previewType = $assembly.GetType('PrintSampleOrca.SlicePreview', $true)
$verify = $previewType.GetMethod('VerifySlice', [Reflection.BindingFlags]'Static,NonPublic')
$runner = $start.Invoke($null, @($orcaPath, $inputFile, $true))
try {
    if (-not $runner.WaitForExit(90000) -or $runner.ExitCode -ne 0) {
        $details = Join-Path $job 'launch-error.txt'
        $log = Join-Path $job 'slice.log'
        if (Test-Path -LiteralPath $details) { Get-Content -LiteralPath $details }
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 18 }
        throw "The slice did not finish. Job folder is $job."
    }
} finally { $runner.Dispose() }
$result = $verify.Invoke($null, @($inputFile))
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($result)
try {
    foreach ($entry in $archive.Entries | Where-Object FullName -like '*.gcode') {
        Write-Host ("Verified {0}, {1} bytes" -f $entry.FullName, $entry.Length)
    }
    $modelEntry = $archive.GetEntry('3D/3dmodel.model')
    $reader = [IO.StreamReader]::new($modelEntry.Open())
    try {
        [xml]$model = $reader.ReadToEnd()
        if ($model.SelectNodes("//*[local-name()='build']/*[local-name()='item']").Count -gt 0) {
            throw 'The sliced 3MF still opens as editable geometry instead of Preview.'
        }
    } finally { $reader.Dispose() }
    $project = $archive.GetEntry('Metadata/project_settings.config')
    if ($project) {
        $reader = [IO.StreamReader]::new($project.Open())
        try {
            $settings = $reader.ReadToEnd() | ConvertFrom-Json
            if ($settings.printer_settings_id -notlike '*P1S*') {
                throw 'Sliced project did not record the intended P1S preset.'
            }
            Write-Host ("Printer {0}; process {1}" -f $settings.printer_settings_id, $settings.print_settings_id)
        } finally { $reader.Dispose() }
    }
} finally { $archive.Dispose() }
Get-Item -LiteralPath $result | Select-Object Name,Length
if ($OpenPreview) {
    $profile = $type.GetMethod('PreviewDataDirectory', [Reflection.BindingFlags]'Static,NonPublic').Invoke($null,
        @($job, $true))
    $preview = $previewType.GetMethod('Open', [Reflection.BindingFlags]'Static,NonPublic').Invoke($null,
        @($orcaPath, $result, $profile))
    try { Write-Host ("Started isolated OrcaSlicer Preview process {0}" -f $preview.Id) }
    finally { $preview.Dispose() }
}
